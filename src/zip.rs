//! GET /api/zip?dir=<folder>&n=<name>&n=<name>: the named items of a folder (or all of it) as one zip,
//! streamed while it is written: no temp file, the download starts at once.
//!
//! - Needs `read` on the folder (a get-only folder can't be zipped: that would list it).
//! - Skips dotfiles, symlinks, and folders another volume is mounted over (like the listing does).
//! - Files are stored, not compressed: fast, and most big files (photos, video) don't shrink anyway.

use std::{
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use axum::{
    body::Body,
    extract::{RawQuery, Request, State},
    http::{header, request::Parts},
    response::Response,
};
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use super::{AppState, denied, identify, perms_at, share::Grant};
use crate::{
    error::ApiError,
    vfs::{normalize, same},
    zipout::ZipOut,
};

pub async fn zip(
    State(s): State<AppState>,
    RawQuery(q): RawQuery,
    req: Request,
) -> Result<Response, ApiError> {
    let (parts, _) = req.into_parts();
    let user = identify(&s, &parts)?;
    let mut dir = String::new();
    let mut names = Vec::new();
    for (k, v) in form_urlencoded::parse(q.unwrap_or_default().as_bytes()) {
        match &*k {
            "dir" => dir = v.into_owned(),
            "n" => names.push(v.into_owned()),
            _ => {}
        }
    }
    let url = normalize(&dir).ok_or(ApiError::BadPath)?;
    // A file share zips only its file, never the folder around it.
    if let Some(only) = parts.extensions.get::<Grant>().and_then(|g| g.only.clone()) {
        names.retain(|n| *n == only);
        if names.is_empty() {
            names.push(only);
        }
    }
    let picked = pick(&s, &parts, &user, &url, &names)?;
    let (roots, file) = (picked.roots, picked.stem);
    let (tx, rx) = mpsc::channel::<io::Result<Vec<u8>>>(8);
    let vfs = s.clone();
    tokio::task::spawn_blocking(move || {
        let out = Chan {
            tx: tx.clone(),
            buf: Vec::with_capacity(CHUNK),
        };
        let mut z = ZipOut::new(out);
        let res = (|| {
            for r in &roots {
                add(&vfs, &mut z, &r.abs, &r.name, &r.url)?;
            }
            z.finish()?.flush()
        })();
        if let Err(e) = res {
            // The client sees a broken download rather than a zip that looks whole.
            tracing::warn!(error = %e, "zip stopped");
            let _ = tx.blocking_send(Err(e));
        }
    });
    let items = if names.is_empty() {
        "all".to_string()
    } else {
        names.len().to_string()
    };
    tracing::info!(folder = %format!("/{url}"), items = %items, user = crate::log::who(&user), "zip download");
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, "application/zip")
        .header(
            header::CONTENT_DISPOSITION,
            format!(
                "attachment; filename*=UTF-8''{}",
                pct(&format!("{file}.zip"))
            ),
        )
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from_stream(ReceiverStream::new(rx)))
        .expect("valid response"))
}

/// One thing that goes into a zip: where it is, its name in there, and its real URL path.
pub(crate) struct Root {
    pub abs: PathBuf,
    pub name: String,
    pub url: String,
}

pub(crate) struct Picked {
    pub roots: Vec<Root>,
    /// What to call the zip, without ".zip".
    pub stem: String,
}

/// The named items of the folder `url` (or all of it), if this person may read them.
pub(crate) fn pick(
    s: &AppState,
    parts: &Parts,
    user: &Option<String>,
    url: &str,
    names: &[String],
) -> Result<Picked, ApiError> {
    let (vol, rel) = s.vfs.locate(url).ok_or(ApiError::NotFound)?;
    let p = perms_at(s, parts, user, vol, url);
    // Same answers as the listing: a zip would list the folder.
    if !p.read {
        return Err(if p.get {
            ApiError::GetOnly
        } else {
            denied(user)
        });
    }
    let base = s.vfs.resolve(vol, &rel)?;
    if !base.is_dir() {
        return Err(ApiError::NotADir);
    }
    // Pick what goes in: the named items, or the whole folder.
    let mut roots = Vec::new();
    if names.is_empty() {
        roots.push(Root {
            url: s.vfs.url_of(vol, &base),
            abs: base.clone(),
            name: String::new(),
        });
    } else {
        for n in names {
            if n.is_empty() || n.starts_with('.') || n.contains(['/', '\\']) {
                return Err(ApiError::BadPath);
            }
            // A named item can be a volume of its own, with its own rules. Never through a share link.
            let path = join(url, n);
            let (v, r) = s.vfs.locate(&path).ok_or(ApiError::NotFound)?;
            if v.url != vol.url && !perms_at(s, parts, user, v, &path).read {
                return Err(ApiError::NotFound);
            }
            let abs = s.vfs.resolve(v, &r)?;
            roots.push(Root {
                url: s.vfs.url_of(v, &abs),
                abs,
                name: n.clone(),
            });
        }
    }
    let stem = match (names.len(), names.first()) {
        (1, Some(n)) => n.clone(),
        _ => base
            .file_name()
            .map(|x| x.to_string_lossy().into_owned())
            .unwrap_or_else(|| vol.name.clone()),
    };
    Ok(Picked { roots, stem })
}

/// Where the files go: a zip that is streamed, one on disk, or only a count.
pub(crate) trait Sink {
    fn dir(&mut self, name: &str, when: (u16, u16)) -> io::Result<()>;
    fn file(&mut self, name: &str, when: (u16, u16), len: u64, abs: &Path) -> io::Result<()>;
}

impl<W: Write> Sink for ZipOut<W> {
    fn dir(&mut self, name: &str, when: (u16, u16)) -> io::Result<()> {
        ZipOut::dir(self, name, when)
    }
    fn file(&mut self, name: &str, when: (u16, u16), len: u64, abs: &Path) -> io::Result<()> {
        ZipOut::file(self, name, when, len, std::fs::File::open(abs)?.take(len))
    }
}

const CHUNK: usize = 256 * 1024;

pub(crate) fn add<S: Sink>(
    s: &AppState,
    z: &mut S,
    abs: &Path,
    name: &str,
    url: &str,
) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(abs)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    let secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let when = crate::archive::local_dos(secs);
    if meta.is_dir() {
        if !name.is_empty() {
            z.dir(&format!("{name}/"), when)?;
        }
        let hidden = s.vfs.mounts_in(url);
        let mut kids: Vec<(String, PathBuf)> = std::fs::read_dir(abs)?
            .filter_map(|e| e.ok())
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            .filter(|(n, _)| !n.starts_with('.') && !hidden.iter().any(|h| same(h, n)))
            .collect();
        kids.sort();
        for (n, p) in kids {
            let inner = if name.is_empty() {
                n.clone()
            } else {
                format!("{name}/{n}")
            };
            add(s, z, &p, &inner, &join(url, &n))?;
        }
    } else if meta.is_file() {
        z.file(name, when, meta.len(), abs)?;
    }
    Ok(())
}

fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else {
        format!("{a}/{b}")
    }
}

/// Sends bytes to the response in CHUNK-sized pieces. A closed channel means the client went away.
struct Chan {
    tx: mpsc::Sender<io::Result<Vec<u8>>>,
    buf: Vec<u8>,
}

impl Write for Chan {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.buf.extend_from_slice(b);
        if self.buf.len() >= CHUNK {
            self.flush()?;
        }
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        if !self.buf.is_empty() {
            let out = std::mem::replace(&mut self.buf, Vec::with_capacity(CHUNK));
            self.tx
                .blocking_send(Ok(out))
                .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "client left"))?;
        }
        Ok(())
    }
}

/// Percent-encode for a Content-Disposition filename*.
pub(crate) fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
