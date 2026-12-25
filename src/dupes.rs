//! POST /api/duplicates {dir}: files with exactly the same content, in a folder ("" = everywhere you can read).
//!
//! - Runs like a long move: ask `/api/move/{id}` how far it is, `DELETE` it to stop.
//! - The file list comes from the search index, so it holds what search can find: no dot files, no links.
//! - Same size first, then the first and last bytes, and only what is still equal is read to the end (BLAKE3).
//!   Nothing is called a duplicate on a guess.
//! - Two names for one file on disk (hard links) are one file: removing one would free nothing.
//! - It only looks. Deleting is `/api/delete`, with its own check and the trash.
//! - One search at a time for the whole server: two would only make the disk jump back and forth.
//!   The next one waits; until its turn the total is 0.

use std::{
    collections::{BTreeMap, HashMap},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Duration,
};

use axum::{
    extract::{Request, State},
    response::Response,
};
use serde::{Deserialize, Serialize};

use super::{AppState, identify, json_body, ops::move_reply};
use crate::{
    across::{Made, Progress},
    error::ApiError,
    vfs::normalize,
};

/// The groups that take the most space are sent; more than this nobody reads.
const MAX_GROUPS: usize = 500;
const EDGE: u64 = 64 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Copy {
    pub path: String,
    pub modified: Option<u64>,
    /// This person may move it to the trash.
    pub can_delete: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Group {
    pub size: u64,
    /// Oldest first.
    pub files: Vec<Copy>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Found {
    pub groups: Vec<Group>,
    /// Of all groups, also those that are not sent.
    pub count: usize,
    /// Bytes that all copies but one of each take.
    pub extra: u64,
    pub looked: usize,
}

pub(crate) struct Candidate {
    pub copy: Copy,
    pub abs: PathBuf,
    pub size: u64,
    pub added: Option<u64>,
}

#[derive(Deserialize)]
pub struct Body {
    dir: String,
}

static BUSY: AtomicBool = AtomicBool::new(false);
struct Turn;
impl Turn {
    fn wait(p: &Progress) -> Result<Turn, ApiError> {
        while BUSY.swap(true, Relaxed) {
            if p.unwanted() {
                return Err(ApiError::BadRequest("Stopped.".into()));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(Turn)
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        BUSY.store(false, Relaxed);
    }
}

pub async fn duplicates(State(s): State<AppState>, req: Request) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: Body = json_body(body, 16 * 1024).await?;
    let dir = normalize(&b.dir).ok_or(ApiError::BadPath)?;
    if !s.index.is_ready() {
        return Err(ApiError::BadRequest(
            "The server is still reading its list of files. Try again in a minute.".into(),
        ));
    }
    let app = s.clone();
    s.moves
        .run(user.clone(), Duration::from_secs(1), move |p| {
            let _turn = Turn::wait(p)?;
            let files = app.index.files(&app, user.as_deref(), &dir);
            let found = find(files, p)?;
            tracing::info!(folder = %format!("/{dir}"), files = found.looked, groups = found.count, user = crate::log::who(&user), "looked for duplicates");
            Ok(Made {
                found: Some(found),
                ..Default::default()
            })
        })
        .await
        .map(move_reply)
}

/// The same file on disk under two names has the same number.
#[cfg(unix)]
fn number(m: &std::fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    (m.nlink() > 1).then(|| (m.dev(), m.ino()))
}
#[cfg(not(unix))]
fn number(_: &std::fs::Metadata) -> Option<(u64, u64)> {
    None
}

fn stopped() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "stopped")
}

/// The first and last bytes. For a small file that is all of it.
pub(crate) fn edges(path: &Path, size: u64) -> io::Result<blake3::Hash> {
    let mut f = std::fs::File::open(path)?;
    let mut h = blake3::Hasher::new();
    let mut buf = Vec::new();
    f.by_ref().take(EDGE).read_to_end(&mut buf)?;
    if size > EDGE {
        f.seek(SeekFrom::Start(size - EDGE.min(size - EDGE)))?;
        f.take(EDGE).read_to_end(&mut buf)?;
    }
    h.update(&buf);
    Ok(h.finalize())
}

fn whole(path: &Path, size: u64, p: &Progress) -> io::Result<blake3::Hash> {
    let mut f = std::fs::File::open(path)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0; 1024 * 1024];
    let mut read = 0;
    loop {
        if p.unwanted() {
            return Err(stopped());
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        read += n as u64;
        p.done.fetch_add(n as u64, Relaxed);
    }
    if read != size {
        return Err(io::Error::other("changed while reading"));
    }
    Ok(h.finalize())
}

/// Split by a hash and keep what has company. Files that can't be read are nobody's duplicate.
fn split(
    files: Vec<Candidate>,
    p: &Progress,
    hash: impl Fn(&Candidate) -> io::Result<blake3::Hash>,
) -> Result<Vec<Vec<Candidate>>, ApiError> {
    let mut by: HashMap<blake3::Hash, Vec<Candidate>> = HashMap::new();
    for f in files {
        if p.unwanted() {
            return Err(ApiError::BadRequest("Stopped.".into()));
        }
        if let Ok(h) = hash(&f) {
            by.entry(h).or_default().push(f);
        }
    }
    Ok(by.into_values().filter(|g| g.len() > 1).collect())
}

fn find(files: Vec<Candidate>, p: &Progress) -> Result<Found, ApiError> {
    let mut out = Found {
        looked: files.len(),
        ..Default::default()
    };
    let mut sizes: BTreeMap<u64, Vec<Candidate>> = BTreeMap::new();
    for f in files {
        if f.size > 0 {
            sizes.entry(f.size).or_default().push(f);
        }
    }
    let sizes: Vec<_> = sizes.into_iter().filter(|(_, g)| g.len() > 1).collect();
    p.total
        .store(sizes.iter().map(|(n, g)| n * g.len() as u64).sum(), Relaxed);
    // The biggest first: they matter most, and the progress is honest early.
    for (size, mut group) in sizes.into_iter().rev() {
        let start = p.done.load(Relaxed);
        let all = size * group.len() as u64;
        let mut seen = std::collections::HashSet::new();
        group.retain(|f| {
            std::fs::symlink_metadata(&f.abs).is_ok_and(|m| {
                m.is_file() && m.len() == size && number(&m).is_none_or(|n| seen.insert(n))
            })
        });
        for g in split(group, p, |f| edges(&f.abs, size))? {
            let same = if size <= 2 * EDGE {
                vec![g]
            } else {
                split(g, p, |f| whole(&f.abs, size, p))?
            };
            for mut g in same {
                // Copies often keep the date of the original; then the one that got here first is the original.
                g.sort_by(|a, b| {
                    let k = |c: &Candidate| (c.copy.modified, c.added, c.copy.path.len());
                    k(a).cmp(&k(b)).then_with(|| a.copy.path.cmp(&b.copy.path))
                });
                out.extra += size * (g.len() as u64 - 1);
                out.groups.push(Group {
                    size,
                    files: g.into_iter().map(|c| c.copy).collect(),
                });
            }
        }
        p.done.store(start + all, Relaxed);
    }
    out.count = out.groups.len();
    out.groups
        .sort_by_key(|g| std::cmp::Reverse(g.size * (g.files.len() as u64 - 1)));
    out.groups.truncate(MAX_GROUPS);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn all(d: &Path) -> Vec<Candidate> {
        let mut v: Vec<_> = fs::read_dir(d)
            .unwrap()
            .map(|e| {
                let e = e.unwrap();
                Candidate {
                    copy: Copy {
                        path: e.file_name().to_string_lossy().into_owned(),
                        modified: Some(1),
                        can_delete: true,
                    },
                    abs: e.path(),
                    size: e.metadata().unwrap().len(),
                    added: None,
                }
            })
            .collect();
        v.sort_by(|a, b| a.copy.path.cmp(&b.copy.path));
        v
    }
    fn names(f: &Found) -> Vec<Vec<&str>> {
        f.groups
            .iter()
            .map(|g| g.files.iter().map(|c| c.path.as_str()).collect())
            .collect()
    }

    #[test]
    fn only_the_same_bytes_count() {
        let d = tempfile::tempdir().unwrap();
        let w = |n: &str, b: &[u8]| fs::write(d.path().join(n), b).unwrap();
        let big: Vec<u8> = (0..400_000u32).map(|i| (i % 251) as u8).collect();
        // Same size, same start, same end, one byte in the middle differs.
        let mut almost = big.clone();
        almost[200_000] ^= 1;
        w("film.mkv", &big);
        w("film (1).mkv", &big);
        w("other.mkv", &almost);
        w("a.txt", b"hello");
        w("b.txt", b"hello");
        w("c.txt", b"hello");
        w("d.txt", b"olleh");
        w("none1", b"");
        w("none2", b"");
        // Sizes around the edges that are read first.
        for (i, n) in [65_535, 65_536, 65_537, 131_072, 131_073]
            .iter()
            .enumerate()
        {
            let mut x = big[..*n].to_vec();
            w(&format!("s{i}"), &x);
            x[n / 2] ^= 1;
            w(&format!("t{i}"), &x);
        }
        let p = Progress::default();
        let f = find(all(d.path()), &p).unwrap();
        assert_eq!(
            names(&f),
            [
                vec!["film.mkv", "film (1).mkv"],
                vec!["a.txt", "b.txt", "c.txt"]
            ]
        );
        assert_eq!((f.count, f.extra), (2, 400_000 + 10));
        assert_eq!(p.done.load(Relaxed), p.total.load(Relaxed));

        let p = Progress::default();
        p.stop.store(true, Relaxed);
        assert!(find(all(d.path()), &p).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn two_names_for_one_file_are_not_a_duplicate() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("a"), "same").unwrap();
        fs::hard_link(d.path().join("a"), d.path().join("b")).unwrap();
        assert_eq!(find(all(d.path()), &Progress::default()).unwrap().count, 0);
        fs::write(d.path().join("c"), "same").unwrap();
        let f = find(all(d.path()), &Progress::default()).unwrap();
        assert_eq!(names(&f), [vec!["a", "c"]]);
    }
}
