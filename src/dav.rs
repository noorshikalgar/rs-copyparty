//! WebDAV at /dav/: mount the server as a drive (Windows "Map network drive", macOS "Connect to Server", Linux).
//!
//! - Same volumes and permissions as the web app. Per request, a filesystem is built for the asking user;
//!   it maps each path to its volume and forwards to dav-server's LocalFs for that volume's folder.
//! - On a server with accounts, a request without a name and password gets a sign-in challenge (Basic).
//!   Lockout applies as for the web sign-in.
//! - Dotfiles stay hidden and unreachable, except the files macOS writes beside others (`._x`, `.DS_Store`):
//!   Finder fails copies when it can't. `.trash` is never reachable.
//! - DELETE moves to the volume's trash (like the app). Overwriting a file needs `delete` as well as `write`.
//! - Moves and copies stay inside one volume.

use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    body::Body,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use dav_server::{
    DavHandler,
    davpath::DavPath,
    fakels::FakeLs,
    fs::{
        DavDirEntry, DavFile, DavFileSystem, DavMetaData, FsError, FsFuture, FsResult, FsStream,
        OpenOptions, ReadDirMeta,
    },
    localfs::LocalFs,
};
use futures_util::{FutureExt, StreamExt, stream};

use super::{AppState, identify};
use crate::{
    access::Perms,
    error::ApiError,
    vfs::{normalize, same},
};

pub const PREFIX: &str = "/dav";

#[derive(Clone)]
struct VfsDav {
    s: AppState,
    user: Option<String>,
}

/// A name the DAV side may see: no dotfiles, except macOS's own sidecar files.
fn allowed(name: &str) -> bool {
    !name.starts_with('.') || ((name.starts_with("._") || name == ".DS_Store") && name != "._")
}

struct At {
    url: String,
    /// The folder or file itself is, or holds, a volume: it can't be renamed, moved or deleted.
    fixed: bool,
    perms: Perms,
    vol_url: String,
    fs: Box<LocalFs>,
    inner: DavPath,
}

impl VfsDav {
    fn url(&self, p: &DavPath) -> FsResult<String> {
        let s = std::str::from_utf8(p.as_bytes()).map_err(|_| FsError::NotFound)?;
        let url = normalize(s).ok_or(FsError::Forbidden)?;
        if !url.split('/').filter(|x| !x.is_empty()).all(allowed) {
            return Err(FsError::NotFound);
        }
        Ok(url)
    }

    /// The volume holding `p`, a LocalFs for it, and the path inside it.
    fn at(&self, p: &DavPath) -> FsResult<Option<At>> {
        let url = self.url(p)?;
        let Some((vol, rel)) = self.s.vfs.locate(&url) else {
            return Ok(None);
        };
        let perms = vol
            .access
            .perms_for(self.user.as_deref(), &self.s.auth.groups);
        let enc: String = rel
            .split('/')
            .filter(|x| !x.is_empty())
            .map(|x| format!("/{}", crate::zip::pct(x)))
            .collect();
        // LocalFs opens whatever the disk gives, so check here where the path really leads.
        let mut real = vol.root.join(&rel);
        let mut exists = true;
        let real = loop {
            match real.canonicalize() {
                Ok(p) => break p,
                // Not there (yet): the nearest folder that is decides.
                Err(_) if real != vol.root && real.pop() => exists = false,
                Err(_) => return Err(FsError::NotFound),
            }
        };
        if !real.starts_with(&vol.root) || !self.s.vfs.owns(vol, &real) {
            return Err(FsError::NotFound);
        }
        let fixed = self.s.vfs.holds_mount(&url)
            || (exists && self.s.vfs.holds_mount(&self.s.vfs.url_of(vol, &real)));
        let inner = DavPath::new(&format!(
            "{}{}",
            if enc.is_empty() { "/" } else { &enc },
            if p.is_collection() && !enc.is_empty() {
                "/"
            } else {
                ""
            }
        ))
        .map_err(|_| FsError::NotFound)?;
        Ok(Some(At {
            url,
            fixed,
            perms,
            vol_url: vol.url.clone(),
            fs: LocalFs::new(&vol.root, true, false, false),
            inner,
        }))
    }

    fn mounts(&self, url: &str) -> Vec<String> {
        self.s
            .vfs
            .visible_children(url, self.user.as_deref(), &self.s.auth.groups)
            .into_iter()
            .map(|(n, _)| n)
            .collect()
    }

    /// For a path that only exists as the way to volumes (or is one's mount point seen from above).
    fn virtual_dir(&self, url: &str) -> bool {
        !self.mounts(url).is_empty()
    }
}

#[derive(Debug, Clone)]
struct DirMeta;

impl DavMetaData for DirMeta {
    fn len(&self) -> u64 {
        0
    }
    fn modified(&self) -> FsResult<SystemTime> {
        Ok(UNIX_EPOCH)
    }
    fn is_dir(&self) -> bool {
        true
    }
    fn is_symlink(&self) -> bool {
        false
    }
}

struct MountEntry(String);

impl DavDirEntry for MountEntry {
    fn name(&self) -> Vec<u8> {
        self.0.as_bytes().to_vec()
    }
    fn metadata(&self) -> FsFuture<'_, Box<dyn DavMetaData>> {
        Box::pin(async { Ok(Box::new(DirMeta) as Box<dyn DavMetaData>) })
    }
}

fn need(ok: bool) -> FsResult<()> {
    if ok { Ok(()) } else { Err(FsError::Forbidden) }
}

impl DavFileSystem for VfsDav {
    fn open<'a>(
        &'a self,
        path: &'a DavPath,
        options: OpenOptions,
    ) -> FsFuture<'a, Box<dyn DavFile>> {
        async move {
            let a = self.at(path)?.ok_or(FsError::NotFound)?;
            let mut kept = None;
            let writing = options.write
                || options.append
                || options.create
                || options.create_new
                || options.truncate;
            if writing {
                need(a.perms.write)?;
                // Replacing an existing file is a delete plus a write.
                if let Ok(m) = a.fs.metadata(&a.inner).await {
                    need(a.perms.delete)?;
                    // The old version goes to the trash first. Empty files are placeholders some clients make.
                    if options.truncate && !options.create_new && m.is_file() && !m.is_empty() {
                        kept = self.keep(&a.url).await?;
                    }
                }
            } else {
                need(a.perms.can_download())?;
            }
            let res = a.fs.open(&a.inner, options).await;
            // Couldn't be written after all: the file is untouched, so its copy isn't needed.
            if let (Err(_), Some(slot)) = (&res, kept) {
                let _ = tokio::fs::remove_dir_all(slot).await;
            }
            res
        }
        .boxed()
    }

    fn read_dir<'a>(
        &'a self,
        path: &'a DavPath,
        meta: ReadDirMeta,
    ) -> FsFuture<'a, FsStream<Box<dyn DavDirEntry>>> {
        async move {
            let url = self.url(path)?;
            let mounts = self.mounts(&url);
            let mut disk: FsStream<Box<dyn DavDirEntry>> = Box::pin(stream::empty());
            if let Some(a) = self.at(path)? {
                let on_disk = a.fs.metadata(&a.inner).await.is_ok();
                if a.perms.read && on_disk {
                    let mut hide = self.s.vfs.mounts_in(&url);
                    hide.extend(mounts.iter().cloned());
                    let inner = a.fs.read_dir(&a.inner, meta).await?;
                    disk = Box::pin(inner.filter(move |e| {
                        let keep = match e {
                            Ok(e) => {
                                let n = String::from_utf8_lossy(&e.name()).into_owned();
                                allowed(&n) && !hide.iter().any(|h| same(h, &n))
                            }
                            Err(_) => true,
                        };
                        futures_util::future::ready(keep)
                    }));
                } else if mounts.is_empty() {
                    return Err(if a.perms.any() || on_disk {
                        FsError::Forbidden
                    } else {
                        FsError::NotFound
                    });
                }
            } else if mounts.is_empty() {
                return Err(FsError::NotFound);
            }
            let extra = stream::iter(
                mounts
                    .into_iter()
                    .map(|m| Ok(Box::new(MountEntry(m)) as Box<dyn DavDirEntry>)),
            );
            Ok(Box::pin(disk.chain(extra)) as FsStream<Box<dyn DavDirEntry>>)
        }
        .boxed()
    }

    fn metadata<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, Box<dyn DavMetaData>> {
        async move {
            let url = self.url(path)?;
            if let Some(a) = self.at(path)? {
                if a.perms.any() {
                    if let Ok(m) = a.fs.metadata(&a.inner).await {
                        // A get-only volume: files by name, never its folders.
                        if m.is_dir()
                            && !a.perms.read
                            && !self.virtual_dir(&url)
                            && a.url == a.vol_url
                        {
                            return Err(FsError::Forbidden);
                        }
                        return Ok(m);
                    }
                }
            }
            if self.virtual_dir(&url) || url.is_empty() {
                return Ok(Box::new(DirMeta) as Box<dyn DavMetaData>);
            }
            Err(FsError::NotFound)
        }
        .boxed()
    }

    fn symlink_metadata<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, Box<dyn DavMetaData>> {
        self.metadata(path)
    }

    fn create_dir<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, ()> {
        async move {
            let a = self.at(path)?.ok_or(FsError::Forbidden)?;
            need(a.perms.write && a.url != a.vol_url)?;
            a.fs.create_dir(&a.inner).await
        }
        .boxed()
    }

    fn remove_dir<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, ()> {
        self.remove(path)
    }

    fn remove_file<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, ()> {
        self.remove(path)
    }

    fn rename<'a>(&'a self, from: &'a DavPath, to: &'a DavPath) -> FsFuture<'a, ()> {
        async move {
            let (a, b) = (
                self.at(from)?.ok_or(FsError::NotFound)?,
                self.at(to)?.ok_or(FsError::Forbidden)?,
            );
            need(a.vol_url == b.vol_url && !a.fixed && !b.fixed)?;
            need(a.perms.mv && b.perms.write)?;
            a.fs.rename(&a.inner, &b.inner).await
        }
        .boxed()
    }

    fn copy<'a>(&'a self, from: &'a DavPath, to: &'a DavPath) -> FsFuture<'a, ()> {
        async move {
            let (a, b) = (
                self.at(from)?.ok_or(FsError::NotFound)?,
                self.at(to)?.ok_or(FsError::Forbidden)?,
            );
            need(a.vol_url == b.vol_url && b.url != b.vol_url)?;
            need(a.perms.read && b.perms.write)?;
            a.fs.copy(&a.inner, &b.inner).await
        }
        .boxed()
    }

    fn set_modified<'a>(&'a self, path: &'a DavPath, tm: SystemTime) -> FsFuture<'a, ()> {
        async move {
            let a = self.at(path)?.ok_or(FsError::NotFound)?;
            need(a.perms.write)?;
            a.fs.set_modified(&a.inner, tm).await
        }
        .boxed()
    }
}

impl VfsDav {
    /// Used when a MOVE/COPY overwrites: the old item goes to the trash, never straight away.
    fn remove<'a>(&'a self, path: &'a DavPath) -> FsFuture<'a, ()> {
        async move {
            let a = self.at(path)?.ok_or(FsError::NotFound)?;
            need(a.perms.delete && !a.fixed)?;
            self.trash(&a.url).map_err(|_| FsError::GeneralFailure)
        }
        .boxed()
    }

    /// A copy of the file at `url` in the trash, or None for the small dot files macOS writes (never kept).
    async fn keep(&self, url: &str) -> FsResult<Option<std::path::PathBuf>> {
        let (vol, rel) = self.s.vfs.locate(url).ok_or(FsError::NotFound)?;
        let root = vol.root.clone();
        let abs = match self.s.vfs.resolve(vol, &rel) {
            Ok(p) => p,
            Err(ApiError::NotFound) => return Ok(None),
            Err(_) => return Err(FsError::Forbidden),
        };
        tokio::task::spawn_blocking(move || crate::ops::keep_copy(&root, &rel, &abs))
            .await
            .map_err(|_| FsError::GeneralFailure)?
            .map(Some)
            .map_err(|e| {
                tracing::error!(path = %url, error = %e, "network drive: not saved, because the old version can't be kept in the trash");
                match e.kind() {
                    std::io::ErrorKind::StorageFull => FsError::InsufficientStorage,
                    std::io::ErrorKind::PermissionDenied => FsError::Forbidden,
                    _ => FsError::GeneralFailure,
                }
            })
    }

    fn trash(&self, url: &str) -> Result<(), ApiError> {
        let (vol, rel) = self.s.vfs.locate(url).ok_or(ApiError::NotFound)?;
        let abs = self.s.vfs.resolve(vol, &rel)?;
        crate::ops::trash(&vol.root, &rel, &abs)?;
        Ok(())
    }
}

pub async fn handle(State(s): State<AppState>, req: Request) -> Response {
    let (parts, body) = req.into_parts();
    let user = match identify(&s, &parts) {
        Ok(u) => u,
        Err(ApiError::Banned(m)) => return ApiError::Banned(m).into_response(),
        Err(_) => return challenge(),
    };
    if user.is_none() && s.auth.has_users() {
        return challenge();
    }
    let fs = VfsDav {
        s: s.clone(),
        user: user.clone(),
    };

    // DELETE: the whole item to the trash in one go (dav-server would remove a folder file by file).
    if parts.method == Method::DELETE {
        let p =
            match DavPath::from_uri(&parts.uri).and_then(|mut p| p.set_prefix(PREFIX).map(|_| p)) {
                Ok(p) => p,
                Err(_) => return StatusCode::BAD_REQUEST.into_response(),
            };
        let res = match fs.at(&p) {
            Ok(Some(a)) if a.perms.delete && !a.fixed => match fs.trash(&a.url) {
                Ok(()) => StatusCode::NO_CONTENT,
                Err(ApiError::NotFound) => StatusCode::NOT_FOUND,
                Err(_) => StatusCode::INTERNAL_SERVER_ERROR,
            },
            Ok(Some(a)) if a.perms.any() => StatusCode::FORBIDDEN,
            Ok(Some(_)) => StatusCode::FORBIDDEN,
            Ok(None) | Err(FsError::NotFound) => StatusCode::NOT_FOUND,
            Err(_) => StatusCode::FORBIDDEN,
        };
        if res == StatusCode::NO_CONTENT {
            tracing::info!(path = %parts.uri.path(), user = crate::log::who(&user), "moved to trash from the network drive");
        }
        return res.into_response();
    }

    // MOVE and COPY onto a folder first clear it out, item by item. A folder that holds a volume must not be
    // half emptied before the refusal, so refuse here.
    if matches!(parts.method.as_str(), "MOVE" | "COPY") {
        let to = parts
            .headers
            .get("destination")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<axum::http::Uri>().ok())
            .and_then(|u| DavPath::from_uri(&u).ok())
            .and_then(|mut p| p.set_prefix(PREFIX).ok().map(|_| p));
        // A destination that can't be read here is left to the handler, which answers for it.
        if to.is_some_and(|p| matches!(fs.at(&p), Ok(Some(a)) if a.fixed)) {
            return StatusCode::FORBIDDEN.into_response();
        }
    }

    let dav = DavHandler::builder()
        .filesystem(Box::new(fs))
        .locksystem(FakeLs::new())
        .strip_prefix(PREFIX)
        .hide_symlinks(true)
        .build_handler();
    let res = dav.handle(Request::from_parts(parts, body)).await;
    let (p, b) = res.into_parts();
    Response::from_parts(p, Body::new(b))
}

fn challenge() -> Response {
    let mut r = StatusCode::UNAUTHORIZED.into_response();
    r.headers_mut().insert(
        header::WWW_AUTHENTICATE,
        HeaderValue::from_static("Basic realm=\"rs-copyparty\", charset=\"UTF-8\""),
    );
    r
}
