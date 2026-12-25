//! Zip and unzip on the server.
//!
//! - `POST /api/pack {dir, names}`: the named items become `<name>.zip` beside them. Needs `read` and `write`.
//!   Takes what a downloaded zip takes: no dot files, no links, no volumes the person can't read.
//! - `POST /api/unzip {path}`: a zip is unpacked into a folder of its own beside it. Needs `read` and `write`.
//! - Both run like a long move, with progress. The result is built under a hidden name and shows up only when it is
//!   complete; a taken name gets " (1)", nothing is ever overwritten and the originals stay.
//! - A zip is a stranger's file: names can't lead out of the new folder, links and names that can't be stored here are
//!   left out (and counted), and no file may grow past the size the zip says.

use std::{
    io::{self, BufReader, Read, Write},
    path::Path,
    sync::atomic::Ordering::Relaxed,
    time::Duration,
};

use axum::{
    extract::{Request, State},
    response::Response,
};
use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike};
use serde::Deserialize;
use zip::{CompressionMethod, ZipArchive, ZipWriter, result::ZipError, write::SimpleFileOptions};

use super::{
    AppState, disk_space, identify, json_body,
    ops::{item, move_reply, short_id},
    writable_dir,
    zip::{Root, Sink, add, pick},
};
use crate::{
    across::{Made, Outcome, Progress, remove},
    error::ApiError,
    upload::{free_name, valid_name},
    vfs::normalize,
};

const BUF: usize = 256 * 1024;
const MAX_ITEMS: usize = 500_000;

pub(crate) fn full(e: io::Error) -> ApiError {
    match e.kind() {
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => ApiError::NoSpace,
        _ => e.into(),
    }
}

fn free(dir: &Path) -> Option<u64> {
    disk_space(&sysinfo::Disks::new_with_refreshed_list(), dir).map(|x| x.0)
}

// ---------- zip ----------

/// Already compressed: trying again only costs time.
fn dense(name: &str) -> bool {
    const EXT: &[&str] = &[
        "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "jxl", "mp4", "m4v", "mov",
        "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "3gp", "ts", "mp3", "m4a", "m4b", "aac", "ogg",
        "opus", "flac", "wma", "zip", "jar", "war", "cbz", "cbr", "apk", "xpi", "whl", "epub",
        "gz", "tgz", "zst", "xz", "bz2", "7z", "rar", "docx", "xlsx", "pptx", "odt", "ods", "odp",
        "woff", "woff2",
    ];
    name.rsplit_once('.')
        .is_some_and(|(_, e)| EXT.contains(&e.to_lowercase().as_str()))
}

/// Adds up what will be read, and how much of it won't shrink.
#[derive(Default)]
struct Count {
    all: u64,
    dense: u64,
}

impl Sink for Count {
    fn dir(&mut self, _: &str, _: (u16, u16)) -> io::Result<()> {
        Ok(())
    }
    fn file(&mut self, name: &str, _: (u16, u16), len: u64, _: &Path) -> io::Result<()> {
        self.all += len;
        if dense(name) {
            self.dense += len;
        }
        Ok(())
    }
}

struct Packer<'a> {
    z: ZipWriter<std::fs::File>,
    p: &'a Progress,
}

fn options(when: (u16, u16)) -> SimpleFileOptions {
    let o = SimpleFileOptions::default();
    match zip::DateTime::try_from_msdos(when.1, when.0) {
        Ok(t) => o.last_modified_time(t),
        Err(_) => o,
    }
}

impl Sink for Packer<'_> {
    fn dir(&mut self, name: &str, when: (u16, u16)) -> io::Result<()> {
        Ok(self.z.add_directory(name, options(when))?)
    }
    fn file(&mut self, name: &str, when: (u16, u16), len: u64, abs: &Path) -> io::Result<()> {
        let method = if dense(name) {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        let o = options(when)
            .compression_method(method)
            .large_file(len >= u64::from(u32::MAX));
        // Opened first: a file that can't be read must not leave a half entry.
        let mut src = std::fs::File::open(abs)?.take(len);
        self.z.start_file(name, o)?;
        let mut buf = vec![0; BUF];
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            self.z.write_all(&buf[..n])?;
            self.p.done.fetch_add(n as u64, Relaxed);
        }
    }
}

#[derive(Deserialize)]
pub struct PackBody {
    dir: String,
    names: Vec<String>,
}

pub async fn pack(State(s): State<AppState>, req: Request) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: PackBody = json_body(body, 1024 * 1024).await?;
    if b.names.is_empty() {
        return Err(ApiError::BadRequest("Pick something to zip.".into()));
    }
    let url = normalize(&b.dir).ok_or(ApiError::BadPath)?;
    let dest = writable_dir(&s, &user, &b.dir)?;
    let picked = pick(&s, &parts, &user, &url, &b.names)?;
    let app = s.clone();
    s.moves
        .run(user.clone(), Duration::from_secs(1), move |p| {
            let made = pack_to(&app, &picked.roots, &picked.stem, &dest, p)?;
            tracing::info!(folder = %format!("/{url}"), zip = %made.names[0], user = crate::log::who(&user), "zipped");
            Ok(made)
        })
        .await
        .map(move_reply)
}

fn pack_to(s: &AppState, roots: &[Root], stem: &str, dest: &Path, p: &Progress) -> Outcome {
    let mut n = Count::default();
    for r in roots {
        add(s, &mut n, &r.abs, &r.name, &r.url)?;
    }
    p.total.store(n.all, Relaxed);
    // What won't shrink has to fit; how far the rest shrinks is known only afterwards.
    if free(dest).is_some_and(|f| f < n.dense) {
        return Err(ApiError::NoSpace);
    }
    let tmp = dest.join(format!(".zip.{}.part", short_id()));
    let build = || -> io::Result<(String, u64)> {
        let mut to = Packer {
            z: ZipWriter::new(std::fs::File::create_new(&tmp)?),
            p,
        };
        for r in roots {
            add(s, &mut to, &r.abs, &r.name, &r.url)?;
        }
        let size = to.z.finish()?.metadata()?.len();
        let name = free_name(dest, &format!("{stem}.zip"), &[]);
        std::fs::rename(&tmp, dest.join(&name))?;
        Ok((name, size))
    };
    match build() {
        Ok((name, size)) => Ok(Made {
            names: vec![name],
            sizes: Some((n.all, size)),
            skipped: 0,
            failed: 0,
        }),
        Err(e) => {
            let _ = remove(&tmp);
            Err(full(e))
        }
    }
}

// ---------- unzip ----------

#[derive(Deserialize)]
pub struct UnzipBody {
    path: String,
}

pub async fn unzip(State(s): State<AppState>, req: Request) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: UnzipBody = json_body(body, 16 * 1024).await?;
    let path = normalize(&b.path).ok_or(ApiError::BadPath)?;
    let it = item(&s, &user, &path, |p| p.read)?;
    let dest = writable_dir(&s, &user, path.rsplit_once('/').map_or("", |x| x.0))?;
    if !it.abs.is_file() {
        return Err(ApiError::BadRequest(
            "Only zip files can be unpacked.".into(),
        ));
    }
    s.moves
        .run(user.clone(), Duration::from_secs(1), move |p| {
            let made = unpack(&it.abs, &dest, p)?;
            tracing::info!(zip = %crate::log::path(&it.abs), to = %made.names[0], left_out = made.skipped, user = crate::log::who(&user), "unzipped");
            Ok(made)
        })
        .await
        .map(move_reply)
}

fn say(t: &str) -> ApiError {
    ApiError::BadRequest(t.into())
}

fn bad_zip(e: ZipError) -> ApiError {
    match e {
        ZipError::Io(e) if e.kind() == io::ErrorKind::PermissionDenied => e.into(),
        ZipError::UnsupportedArchive(_) => {
            say("This zip is packed in a way the server can’t read. Unpack it on your computer.")
        }
        _ => {
            say("This isn’t a zip that can be opened. It may be damaged or only partly downloaded.")
        }
    }
}

fn damaged(name: &str) -> ApiError {
    ApiError::BadRequest(format!(
        "This zip is damaged at “{name}”, so nothing was unpacked."
    ))
}

/// Where an entry goes, as safe path parts. None: left out. Empty: nothing anybody would miss.
fn parts_of(name: &str) -> Option<Vec<String>> {
    let name = name.replace('\\', "/");
    let mut out = Vec::new();
    for part in name.split('/') {
        match part {
            "" | "." => continue,
            // Files a Mac adds for itself.
            "__MACOSX" | ".DS_Store" => return Some(vec![]),
            // `valid_name` refuses "..", dot files, drive letters and streams (":").
            p if !valid_name(p) => return None,
            p => out.push(p.to_string()),
        }
    }
    Some(out)
}

fn when(t: Option<zip::DateTime>) -> Option<std::time::SystemTime> {
    let t = t?;
    let day = NaiveDate::from_ymd_opt(t.year().into(), t.month().into(), t.day().into())?;
    let at = day.and_hms_opt(t.hour().into(), t.minute().into(), t.second().into())?;
    Some(Local.from_local_datetime(&at).earliest()?.into())
}

/// A zip says local time without saying whose; ours is as good a guess as any, and right for zips made here.
pub(crate) fn local_dos(secs: i64) -> (u16, u16) {
    let Some(t) = Local.timestamp_opt(secs, 0).single() else {
        return (0, (1 << 5) | 1);
    };
    if t.year() < 1980 {
        return (0, (1 << 5) | 1); // 1980-01-01, the earliest a zip can say
    }
    (
        ((t.hour() << 11) | (t.minute() << 5) | (t.second() / 2)) as u16,
        (((t.year().min(2107) as u32 - 1980) << 9) | (t.month() << 5) | t.day()) as u16,
    )
}

fn unpack(from: &Path, dest: &Path, p: &Progress) -> Outcome {
    let file = std::fs::File::open(from)?;
    let packed = file.metadata()?.len();
    let mut z = ZipArchive::new(BufReader::with_capacity(BUF, file)).map_err(bad_zip)?;
    if z.len() > MAX_ITEMS {
        return Err(say("This zip holds too many files to unpack here."));
    }
    let mut total = 0u64;
    for i in 0..z.len() {
        let e = z.by_index_raw(i).map_err(bad_zip)?;
        if e.encrypted() {
            return Err(say(
                "This zip has a password. Download it and unpack it on your computer.",
            ));
        }
        total = total.saturating_add(e.size());
    }
    // A small file that claims to hold terabytes is made to fill a disk. Honest zips stay far below this.
    if total > 10_000_000_000 && total / packed.max(1) > 500 {
        return Err(say(
            "This zip would become far bigger than any normal one, so it was not unpacked.",
        ));
    }
    if free(dest).is_some_and(|f| f < total) {
        return Err(ApiError::NoSpace);
    }
    p.total.store(total, Relaxed);
    let tmp = dest.join(format!(".unzip.{}.part", short_id()));
    let done = (|| {
        std::fs::create_dir(&tmp)?;
        let skipped = fill(&mut z, &tmp, p)?;
        Ok((settle(from, &tmp, dest)?, skipped))
    })();
    match done {
        Ok((name, skipped)) => Ok(Made {
            names: vec![name],
            sizes: Some((packed, total)),
            skipped,
            failed: 0,
        }),
        Err(e) => {
            let _ = remove(&tmp);
            Err(match e {
                ApiError::Io(e) => full(e),
                e => e,
            })
        }
    }
}

/// Unpack every entry into `tmp`. Returns how many were left out.
fn fill(
    z: &mut ZipArchive<BufReader<std::fs::File>>,
    tmp: &Path,
    p: &Progress,
) -> Result<u64, ApiError> {
    let mut skipped = 0;
    let mut buf = vec![0; BUF];
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(bad_zip)?;
        let at = match parts_of(e.name()) {
            Some(at) if at.is_empty() => continue,
            Some(at) if !e.is_symlink() => at,
            _ => {
                skipped += 1;
                continue;
            }
        };
        let (name, dirs) = at.split_last().expect("not empty");
        let dir = dirs.iter().fold(tmp.to_path_buf(), |d, x| d.join(x));
        let folder = if e.is_dir() {
            dir.join(name)
        } else {
            dir.clone()
        };
        match std::fs::create_dir_all(&folder) {
            Ok(()) => {}
            // The zip has a file and a folder with the same name.
            Err(x)
                if matches!(
                    x.kind(),
                    io::ErrorKind::AlreadyExists | io::ErrorKind::NotADirectory
                ) || dir.ancestors().any(|a| a.is_file()) =>
            {
                skipped += 1;
                continue;
            }
            Err(x) => return Err(x.into()),
        }
        if e.is_dir() {
            continue;
        }
        let mut path = dir.join(name);
        let mut out = match std::fs::File::create_new(&path) {
            Err(x) if x.kind() == io::ErrorKind::AlreadyExists || path.exists() => {
                path = dir.join(free_name(&dir, name, &[]));
                std::fs::File::create_new(&path)?
            }
            r => r?,
        };
        let size = e.size();
        let mut got = 0;
        loop {
            // Reading checks the entry's checksum at its end.
            let n = match e.read(&mut buf) {
                Ok(n) => n,
                Err(x) if x.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(damaged(name)),
            };
            if n == 0 {
                break;
            }
            got += n as u64;
            if got > size {
                return Err(damaged(name));
            }
            out.write_all(&buf[..n])?;
            p.done.fetch_add(n as u64, Relaxed);
        }
        if got < size {
            return Err(damaged(name));
        }
        if let Some(t) = when(e.last_modified()) {
            let _ = out.set_modified(t);
        }
    }
    Ok(skipped)
}

/// Give the unpacked folder its real name. A zip that holds one folder becomes that folder, not a folder in a folder.
fn settle(from: &Path, tmp: &Path, dest: &Path) -> Result<String, ApiError> {
    let mut inside = std::fs::read_dir(tmp)?;
    let (first, more) = (inside.next().transpose()?, inside.next().is_some());
    let Some(first) = first else {
        return Err(say(
            "Nothing in this zip can be unpacked here: it is empty, or holds only hidden files and links.",
        ));
    };
    if !more && first.file_type()?.is_dir() {
        let name = free_name(dest, &first.file_name().to_string_lossy(), &[]);
        std::fs::rename(first.path(), dest.join(&name))?;
        let _ = std::fs::remove_dir(tmp);
        return Ok(name);
    }
    let stem = from
        .file_stem()
        .map(|n| n.to_string_lossy().trim_end_matches(['.', ' ']).to_string())
        .filter(|n| valid_name(n))
        .unwrap_or_else(|| "Unzipped".into());
    let name = free_name(dest, &stem, &[]);
    std::fs::rename(tmp, dest.join(&name))?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make(at: &Path, entries: &[(&str, &[u8])]) {
        let mut z = ZipWriter::new(fs::File::create(at).unwrap());
        for (n, data) in entries {
            if n.ends_with('/') {
                z.add_directory(*n, options((0, 0))).unwrap();
            } else {
                z.start_file(*n, options(local_dos(1_700_000_000))).unwrap();
                z.write_all(data).unwrap();
            }
        }
        z.finish().unwrap();
    }

    fn tree(d: &Path) -> Vec<String> {
        let mut out = vec![];
        let mut todo = vec![d.to_path_buf()];
        while let Some(p) = todo.pop() {
            for e in fs::read_dir(p).unwrap() {
                let e = e.unwrap().path();
                out.push(
                    e.strip_prefix(d)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
                if e.is_dir() {
                    todo.push(e);
                }
            }
        }
        out.sort();
        out
    }

    #[test]
    fn dates_come_back_as_they_were() {
        // Summer and winter, and a day before zips existed.
        for secs in [1_797_536_530, 1_751_371_200] {
            let (t, d) = local_dos(secs);
            let back = when(Some(zip::DateTime::try_from_msdos(d, t).unwrap())).unwrap();
            assert_eq!(
                back.duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs(),
                secs as u64
            );
        }
        assert_eq!(local_dos(0), (0, 33));
    }

    #[test]
    fn names_from_a_zip_stay_inside_the_new_folder() {
        let d = tempfile::tempdir().unwrap();
        let box_ = d.path().join("box");
        fs::create_dir(&box_).unwrap();
        let zip = box_.join("evil.zip");
        make(
            &zip,
            &[
                ("ok.txt", b"ok"),
                ("../out.txt", b"no"),
                ("a/../../out.txt", b"no"),
                ("a\\..\\..\\out.txt", b"no"),
                ("C:/out.txt", b"no"),
                ("/abs.txt", b"inside"),
                (".env", b"no"),
                ("sub/.git/config", b"no"),
                ("bad:stream", b"no"),
                ("__MACOSX/._ok.txt", b"no"),
                ("win\\path.txt", b"yes"),
            ],
        );
        let m = unpack(&zip, &box_, &Progress::default()).unwrap();
        assert_eq!((m.names[0].as_str(), m.skipped), ("evil", 7));
        assert_eq!(
            tree(&box_),
            [
                "evil",
                "evil.zip",
                "evil/abs.txt",
                "evil/ok.txt",
                "evil/win",
                "evil/win/path.txt"
            ]
        );
        assert_eq!(tree(d.path()).len(), 7, "nothing outside");
    }

    #[test]
    fn one_folder_inside_is_not_wrapped_and_nothing_is_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("photos-export.zip");
        make(
            &zip,
            &[
                ("Trip/", b""),
                ("Trip/a.txt", b"A"),
                ("Trip/A.txt", b"other"),
                ("Trip/empty/", b""),
            ],
        );
        for want in ["Trip", "Trip (1)"] {
            let m = unpack(&zip, d.path(), &Progress::default()).unwrap();
            assert_eq!(m.names, [want]);
            assert_eq!(fs::read(d.path().join(want).join("a.txt")).unwrap(), b"A");
            assert_eq!(fs::read_dir(d.path().join(want)).unwrap().count(), 3);
        }
        let t = fs::metadata(d.path().join("Trip/a.txt"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(
            t.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(),
            1_700_000_000
        );
        assert_eq!(
            tree(d.path())
                .iter()
                .filter(|n| n.contains(".part"))
                .count(),
            0
        );
    }

    #[test]
    fn broken_zips_leave_nothing_behind() {
        let d = tempfile::tempdir().unwrap();
        let zip = d.path().join("x.zip");
        let err = |z: &Path| match unpack(z, d.path(), &Progress::default()) {
            Err(e) => e.to_string(),
            Ok(m) => panic!("unpacked {:?}", m.names),
        };
        fs::write(&zip, "not a zip").unwrap();
        assert!(err(&zip).contains("isn’t a zip"));
        // One byte of the data turned over: the checksum notices.
        let data: Vec<u8> = (0..50_000u32).map(|i| ((i * 7919) >> 5) as u8).collect();
        let mut w = ZipWriter::new(fs::File::create(&zip).unwrap());
        w.start_file(
            "data.bin",
            options((0, 0)).compression_method(CompressionMethod::Stored),
        )
        .unwrap();
        w.write_all(&data).unwrap();
        w.finish().unwrap();
        let mut raw = fs::read(&zip).unwrap();
        raw[20_000] ^= 1;
        fs::write(&zip, &raw).unwrap();
        assert!(err(&zip).contains("damaged at “data.bin”"));
        fs::write(&zip, &raw[..30_000]).unwrap();
        assert!(err(&zip).contains("damaged"));
        make(&zip, &[(".hidden", b"x")]);
        assert!(err(&zip).contains("Nothing in this zip"));
        assert_eq!(tree(d.path()), ["x.zip"]);
    }
}
