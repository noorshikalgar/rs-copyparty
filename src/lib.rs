//! rs-copyparty: serve folders over HTTP with a calm web UI.

pub mod access;
mod across;
mod archive;
pub mod auth;
pub mod config;
mod dav;
mod disk;
pub mod dupes;
pub mod error;
mod exif;
pub mod have;
mod janitor;
pub mod log;
pub(crate) mod ops;
pub mod paths;
mod pictures;
pub mod proxy;
pub mod search;
pub mod share;
pub mod stats;
pub mod themes;
mod thumb;
mod zip;
mod zipout;
pub use ops::{Moved, Renamed, TrashList, Trashed};
pub mod save;
mod ui;
pub mod upload;
pub mod vfs;

use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::Arc,
    time::UNIX_EPOCH,
};

use axum::{
    Json, Router,
    extract::{ConnectInfo, DefaultBodyLimit, Query, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{any, get, post},
};
use base64::Engine;
use serde::{Deserialize, Serialize};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::{
    access::Perms,
    auth::{Auth, COOKIE, LoginError},
    config::Settings,
    error::ApiError,
    vfs::{Vfs, normalize},
};

/// Features this build has. The UI only offers what is listed here.
pub const FEATURES: &[&str] = &[
    "upload",
    "mkdir",
    "move",
    "copy",
    "delete",
    "trash",
    "edit",
    "zip",
    "thumbs",
    "share",
    "search",
    "dav",
    "stats",
    "pack",
    "pictures",
    "duplicates",
    "have",
];

#[derive(Clone)]
pub struct AppState {
    pub vfs: Arc<Vfs>,
    pub auth: Arc<Auth>,
    pub uploads: Arc<upload::Uploads>,
    pub moves: Arc<across::Jobs>,
    pub thumbs: Arc<thumb::Thumbs>,
    pub shares: Arc<share::Shares>,
    pub index: Arc<search::Index>,
    pub limit: Arc<disk::Limit>,
    pub keys: Arc<stats::Keys>,
    /// Where sessions, share links and user themes live (none in zero-config mode).
    pub state: Option<Arc<PathBuf>>,
}

/// Zero-config app: one folder, read-only for everyone.
pub fn app(root: PathBuf) -> Router {
    app_with(config::quick(&root).expect("folder to serve"))
}

pub fn app_with(s: Settings) -> Router {
    if let Some(d) = &s.state {
        let _ = std::fs::create_dir_all(d);
    }
    let index = search::Index::start(&s.vfs, true, s.state.as_deref());
    janitor::start(s.vfs.volumes().map(|v| v.root.clone()).collect());
    let limit = Arc::new(disk::Limit::load(s.state.as_deref()));
    disk::watch(
        limit.clone(),
        s.vfs
            .volumes()
            .map(|v| (v.name.clone(), v.root.clone()))
            .collect(),
    );
    let state = AppState {
        index,
        limit,
        keys: Arc::new(stats::Keys::load(s.state.clone())),
        vfs: Arc::new(s.vfs),
        auth: Arc::new(Auth::new(s.users, s.groups, s.auth).with_store(s.state.as_deref())),
        uploads: Arc::new(upload::Uploads::load(s.state.as_deref())),
        thumbs: Arc::default(),
        moves: Arc::default(),
        state: s.state.clone().map(Arc::new),
        shares: Arc::new(share::Shares::load(s.state)),
    };
    let inner = Router::new()
        .route("/api/info", get(info))
        .route("/api/ls", get(list))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/up", post(up_handshake))
        .route("/api/up/{id}/{i}", axum::routing::put(up_chunk))
        .route("/api/up/{id}", axum::routing::delete(up_cancel))
        .route("/api/mkdir", post(mkdir))
        .route("/api/rename", post(ops::rename))
        .route("/api/move", post(ops::mv))
        .route("/api/move/{id}", get(ops::mv_state).delete(ops::mv_stop))
        .route("/api/copy", post(ops::copy))
        .route("/api/trash", get(ops::trash_list))
        .route("/api/save", post(save::save))
        .route("/api/purge", post(ops::purge))
        .route("/api/delete", post(ops::delete))
        .route("/api/restore", post(ops::restore))
        .route("/api/zip", get(zip::zip))
        .route("/api/pack", post(archive::pack))
        .route("/api/unzip", post(archive::unzip))
        .route("/api/pictures", post(pictures::pictures))
        .route("/api/duplicates", post(dupes::duplicates))
        .route("/api/have", post(have::have))
        .route("/api/thumb", get(thumb::thumb))
        .route("/api/search", get(search::search))
        .route("/api/themes", get(themes::list))
        .route("/api/settings", post(disk::set))
        .route("/api/stats", get(stats::stats))
        .route(
            "/api/stats/key",
            get(stats::key)
                .post(stats::make_key)
                .delete(stats::drop_key),
        )
        .route("/dav", any(dav::handle).layer(DefaultBodyLimit::disable()))
        .route("/dav/", any(dav::handle).layer(DefaultBodyLimit::disable()))
        .route(
            "/dav/{*rest}",
            any(dav::handle).layer(DefaultBodyLimit::disable()),
        )
        .route("/api/shares", get(share::mine).post(share::create))
        .route("/api/shares/{id}", axum::routing::delete(share::revoke))
        .route("/api/s/{id}", get(share::info))
        .route("/.rcp/{*asset}", get(ui::asset))
        .fallback(serve_path)
        .with_state(state.clone());
    // Shared links: rewritten onto the routes above with a share::Grant attached.
    Router::new()
        .route("/api/s/{id}/{op}", get(share::api).post(share::unlock))
        .route("/s/{id}", get(share::files))
        .route("/s/{id}/", get(share::files))
        .route("/s/{id}/{*rest}", get(share::files))
        .with_state(share::Ctx {
            s: state,
            inner: inner.clone(),
        })
        .fallback_service(inner)
}

/// What `user` (or a share visitor) may do at `path` in `vol`.
fn perms_at(
    s: &AppState,
    parts: &Parts,
    user: &Option<String>,
    vol: &vfs::Volume,
    path: &str,
) -> Perms {
    match parts.extensions.get::<share::Grant>() {
        Some(g) => g.perms(&vol.url, path),
        None => vol.access.perms_for(user.as_deref(), &s.auth.groups),
    }
}

// ---------- who is asking ----------

fn client_ip(s: &AppState, parts: &Parts) -> IpAddr {
    let peer = parts
        .extensions
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip())
        .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    s.auth.client_ip(peer, &parts.headers)
}

fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

/// The signed-in user: `Authorization: Basic` (tools) or the session cookie (browsers).
/// Bad Basic credentials are an error; a stale cookie just means "signed out".
fn identify(s: &AppState, parts: &Parts) -> Result<Option<String>, ApiError> {
    if let Some(basic) = parts
        .headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Basic "))
    {
        let raw = base64::engine::general_purpose::STANDARD
            .decode(basic.trim())
            .map_err(|_| ApiError::BadLogin)?;
        let raw = String::from_utf8(raw).map_err(|_| ApiError::BadLogin)?;
        let (u, p) = raw.split_once(':').ok_or(ApiError::BadLogin)?;
        return match s.auth.verify(client_ip(s, parts), u, p) {
            Ok(()) => Ok(Some(u.to_string())),
            Err(LoginError::Bad) => Err(ApiError::BadLogin),
            Err(LoginError::Banned(m)) => Err(ApiError::Banned(m)),
        };
    }
    Ok(cookie(&parts.headers, COOKIE).and_then(|t| s.auth.session_user(t)))
}

/// What to say when `perms` don't allow an action.
fn denied(user: &Option<String>) -> ApiError {
    if user.is_some() {
        ApiError::Forbidden
    } else {
        ApiError::LoginRequired
    }
}

// ---------- /api/info ----------

#[derive(Serialize, Deserialize, Debug)]
pub struct Volume {
    /// URL path without slashes; "" is the root.
    pub url: String,
    pub name: String,
    pub perms: Perms,
    /// Sidebar section label, if the config gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    /// Free and total bytes on the disk holding the volume, if the OS says.
    pub free: Option<u64>,
    pub total: Option<u64>,
    /// Less than `disk_warn` left.
    #[serde(default)]
    pub low: bool,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Info {
    pub version: String,
    pub user: Option<String>,
    /// True when the server has accounts, so the UI offers "Sign in".
    pub accounts: bool,
    pub features: Vec<String>,
    pub volumes: Vec<Volume>,
    /// Warn below this many free bytes; null = off.
    #[serde(default)]
    pub disk_warn: Option<u64>,
    /// This person may change it.
    #[serde(default)]
    pub can_set: bool,
}

async fn info(State(s): State<AppState>, req: Request) -> Result<Json<Info>, ApiError> {
    let (parts, _) = req.into_parts();
    let user = identify(&s, &parts)?;
    let vols: Vec<(String, String, Perms, PathBuf, Option<String>)> = s
        .vfs
        .visible_volumes(user.as_deref(), &s.auth.groups)
        .into_iter()
        .map(|(v, p)| {
            (
                v.url.clone(),
                v.name.clone(),
                p,
                v.root.clone(),
                v.section.clone(),
            )
        })
        .collect();
    let limit = s.limit.clone();
    let volumes = tokio::task::spawn_blocking(move || {
        let disks = sysinfo::Disks::new_with_refreshed_list();
        vols.into_iter()
            .map(|(url, name, perms, root, section)| {
                let space = disk_space(&disks, &root);
                Volume {
                    url,
                    name,
                    perms,
                    section,
                    free: space.map(|x| x.0),
                    total: space.map(|x| x.1),
                    low: space.is_some_and(|x| limit.is_low(x.0)),
                }
            })
            .collect()
    })
    .await
    .map_err(|e| ApiError::Io(std::io::Error::other(e)))?;
    Ok(Json(Info {
        disk_warn: s.limit.get(),
        can_set: disk::may_set(&s, &user),
        version: env!("CARGO_PKG_VERSION").into(),
        user,
        accounts: s.auth.has_users(),
        features: FEATURES
            .iter()
            .map(|f| f.to_string())
            .chain(
                s.thumbs
                    .ffmpeg
                    .is_some()
                    .then(|| "thumbs-video".to_string()),
            )
            .collect(),
        volumes,
    }))
}

/// (free, total) of the disk whose mount point is the longest prefix of `path`.
fn disk_space(disks: &sysinfo::Disks, path: &Path) -> Option<(u64, u64)> {
    let plain = PathBuf::from(path.display().to_string().trim_start_matches(r"\\?\"));
    disks
        .list()
        .iter()
        .filter(|d| plain.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| (d.available_space(), d.total_space()))
}

// ---------- /api/ls ----------

#[derive(Deserialize)]
pub struct LsQuery {
    #[serde(default)]
    pub path: String,
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Dir,
    File,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    /// Bytes; 0 for folders.
    pub size: u64,
    /// Unix time in milliseconds, if the OS gives one.
    pub modified: Option<u64>,
    /// A mounted volume (or a folder leading to one), not a folder on disk.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mount: bool,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Listing {
    pub path: String,
    /// What the asking user may do in this folder.
    pub perms: Perms,
    pub entries: Vec<Entry>,
}

async fn list(
    State(s): State<AppState>,
    Query(q): Query<LsQuery>,
    req: Request,
) -> Result<Json<Listing>, ApiError> {
    let (parts, _) = req.into_parts();
    let user = identify(&s, &parts)?;
    let path = normalize(&q.path).ok_or(ApiError::BadPath)?;
    let grant = parts.extensions.get::<share::Grant>().cloned();
    // Through a share, other volumes are never listed.
    let mounts = if grant.is_some() {
        Vec::new()
    } else {
        s.vfs
            .visible_children(&path, user.as_deref(), &s.auth.groups)
    };

    let (perms, mut entries) = match s.vfs.locate(&path) {
        Some((vol, rel)) => {
            let perms = perms_at(&s, &parts, &user, vol, &path);
            // A folder that only exists as the way to a deeper mount (e.g. "private" for "/private/noor").
            let on_disk = s.vfs.resolve(vol, &rel);
            let virtual_only = !mounts.is_empty()
                && on_disk
                    .as_ref()
                    .is_err_and(|e| matches!(e, ApiError::NotFound));
            if perms.read && !virtual_only {
                let dir = on_disk?;
                if !dir.is_dir() {
                    return Err(ApiError::NotADir);
                }
                let entries = tokio::task::spawn_blocking(move || read_dir(&dir))
                    .await
                    .map_err(|e| ApiError::Io(std::io::Error::other(e)))??;
                (perms, entries)
            } else if perms.write && !virtual_only {
                // Upload only: the folder opens so files can be dropped in, but what is inside stays hidden.
                if !on_disk?.is_dir() {
                    return Err(ApiError::NotADir);
                }
                (perms, Vec::new())
            } else if !mounts.is_empty() {
                // Can't read this folder, but volumes mounted below it are visible: show just those.
                (Perms::default(), Vec::new())
            } else if perms.get {
                return Err(ApiError::GetOnly);
            } else {
                return Err(denied(&user));
            }
        }
        None if !mounts.is_empty() => (Perms::default(), Vec::new()),
        // The start page of a server where this person can open nothing: ask them to sign in.
        None if path.is_empty() && s.auth.has_users() => return Err(denied(&user)),
        None => return Err(ApiError::NotFound),
    };

    // Volumes show as folders and hide a same-named folder on disk, from everyone. A folder that only holds a
    // volume stays: who can't open that volume still has the rest of the folder.
    let mut hidden = s.vfs.mounts_in(&path);
    hidden.extend(mounts.iter().map(|(n, _)| n.clone()));
    entries.retain(|e| !hidden.iter().any(|h| vfs::same(h, &e.name)));
    entries.extend(mounts.into_iter().map(|(name, _)| Entry {
        name,
        kind: Kind::Dir,
        size: 0,
        modified: None,
        mount: true,
    }));
    sort_entries(&mut entries);
    if let Some(g) = grant {
        if let Some(only) = &g.only {
            entries.retain(|e| &e.name == only);
        }
        return Ok(Json(Listing {
            path: g.relative(&path),
            perms,
            entries,
        }));
    }
    Ok(Json(Listing {
        path,
        perms,
        entries,
    }))
}

fn sort_entries(v: &mut [Entry]) {
    v.sort_by(|a, b| {
        (a.kind != Kind::Dir)
            .cmp(&(b.kind != Kind::Dir))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

fn read_dir(dir: &Path) -> Result<Vec<Entry>, ApiError> {
    let mut out = Vec::new();
    for item in std::fs::read_dir(dir)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        // Dotfiles stay hidden: they are usually config or secrets (.git, .env).
        if name.starts_with('.') {
            continue;
        }
        // Skip entries we cannot stat (broken links, permission errors) instead of failing the list.
        let Ok(meta) = item.metadata() else { continue };
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64);
        out.push(Entry {
            name,
            kind: if meta.is_dir() { Kind::Dir } else { Kind::File },
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified,
            mount: false,
        });
    }
    sort_entries(&mut out);
    Ok(out)
}

// ---------- sign in / out ----------

#[derive(Deserialize)]
pub struct LoginBody {
    pub username: String,
    pub password: String,
}

async fn login(State(s): State<AppState>, req: Request) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    // JSON only: a plain HTML form on another site can't send it, which blocks login CSRF.
    let is_json = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"));
    if !is_json {
        return Err(ApiError::BadRequest(
            "Send JSON: {\"username\", \"password\"}.".into(),
        ));
    }
    let bytes = axum::body::to_bytes(body, 16 * 1024)
        .await
        .map_err(|_| ApiError::BadRequest("Body too large.".into()))?;
    let b: LoginBody = serde_json::from_slice(&bytes)
        .map_err(|_| ApiError::BadRequest("Send JSON: {\"username\", \"password\"}.".into()))?;
    let token = s
        .auth
        .login(client_ip(&s, &parts), b.username.trim(), &b.password)
        .map_err(|e| match e {
            LoginError::Bad => ApiError::BadLogin,
            LoginError::Banned(m) => ApiError::Banned(m),
        })?;
    let max_age = s.auth.session_ttl().as_secs();
    let mut res = StatusCode::NO_CONTENT.into_response();
    let c = format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}");
    res.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&c).expect("cookie"),
    );
    tracing::info!(user = %b.username.trim(), "signed in");
    Ok(res)
}

async fn logout(State(s): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(t) = cookie(&headers, COOKIE) {
        s.auth.logout(t);
    }
    let mut res = StatusCode::NO_CONTENT.into_response();
    let c = format!("{COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    res.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&c).expect("cookie"),
    );
    res
}

// ---------- uploads and new folders ----------

/// The folder at `dir` on disk, if the user may write there.
fn writable_dir(s: &AppState, user: &Option<String>, dir: &str) -> Result<PathBuf, ApiError> {
    let dir = normalize(dir).ok_or(ApiError::BadPath)?;
    let (vol, rel) = s.vfs.locate(&dir).ok_or(ApiError::NotFound)?;
    let perms = vol.access.perms_for(user.as_deref(), &s.auth.groups);
    if !perms.write {
        return Err(if perms.any() {
            denied(user)
        } else {
            ApiError::NotFound
        });
    }
    let p = s.vfs.resolve(vol, &rel)?;
    if !p.is_dir() {
        return Err(ApiError::NotADir);
    }
    Ok(p)
}

async fn json_body<T: serde::de::DeserializeOwned>(
    body: axum::body::Body,
    limit: usize,
) -> Result<T, ApiError> {
    let bytes = axum::body::to_bytes(body, limit)
        .await
        .map_err(|_| ApiError::BadRequest("Request too large.".into()))?;
    serde_json::from_slice(&bytes).map_err(|e| ApiError::BadRequest(format!("Bad JSON: {e}")))
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| ApiError::Io(std::io::Error::other(e)))?
}

async fn up_handshake(
    State(s): State<AppState>,
    req: Request,
) -> Result<Json<upload::HandshakeReply>, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let h: upload::Handshake = json_body(body, 8 * 1024 * 1024).await?;
    let dir = writable_dir(&s, &user, &h.dir)?;
    // "Already here" would tell someone who may only upload what is inside.
    let can_read = normalize(&h.dir)
        .and_then(|d| {
            s.vfs
                .locate(&d)
                .map(|(v, _)| v.access.perms_for(user.as_deref(), &s.auth.groups).read)
        })
        .unwrap_or(false);
    blocking(move || {
        let free = disk_space(&sysinfo::Disks::new_with_refreshed_list(), &dir).map(|x| x.0);
        s.uploads.handshake(user, dir, h, free, can_read)
    })
    .await
    .map(Json)
}

async fn up_chunk(
    State(s): State<AppState>,
    axum::extract::Path((id, i)): axum::extract::Path<(String, usize)>,
    req: Request,
) -> Result<Json<upload::ChunkReply>, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let data = axum::body::to_bytes(body, upload::MAX_CHUNK as usize)
        .await
        .map_err(|_| ApiError::BadRequest("Chunk too large.".into()))?;
    blocking(move || s.uploads.chunk(&user, &id, i, &data))
        .await
        .map(Json)
}

async fn up_cancel(
    State(s): State<AppState>,
    axum::extract::Path(id): axum::extract::Path<String>,
    req: Request,
) -> Result<StatusCode, ApiError> {
    let (parts, _) = req.into_parts();
    let user = identify(&s, &parts)?;
    blocking(move || {
        s.uploads.cancel(&user, &id);
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[derive(Deserialize)]
struct MkdirBody {
    dir: String,
    name: String,
}

async fn mkdir(State(s): State<AppState>, req: Request) -> Result<StatusCode, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: MkdirBody = json_body(body, 16 * 1024).await?;
    let name = b.name.trim().to_string();
    if !upload::valid_name(&name) {
        return Err(ApiError::BadName);
    }
    let dir = writable_dir(&s, &user, &b.dir)?;
    blocking(move || match std::fs::create_dir(dir.join(&name)) {
        Ok(()) => Ok(StatusCode::CREATED),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(ApiError::Exists),
        Err(e) => Err(e.into()),
    })
    .await
}

// ---------- clean URLs: /Photos/cat.jpg ----------

/// Every other GET is a path:
/// - a folder (real or virtual) → the web UI, which lists it via /api/ls and shows any access problem;
/// - a file → the file, if the user may download it (Range supported; `?dl` forces a download);
/// - missing → 404 (the UI for browsers, JSON for tools).
async fn serve_path(State(s): State<AppState>, req: Request) -> Response {
    // Windows' WebDAV client asks the server root what it supports before mapping /dav.
    if req.method() == Method::OPTIONS {
        let mut r = StatusCode::OK.into_response();
        let h = r.headers_mut();
        h.insert(
            header::ALLOW,
            HeaderValue::from_static("GET, HEAD, OPTIONS"),
        );
        h.insert("dav", HeaderValue::from_static("1, 2"));
        h.insert("ms-author-via", HeaderValue::from_static("DAV"));
        return r;
    }
    if req.method() != Method::GET && req.method() != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let (parts, body) = req.into_parts();
    let wants_html = parts
        .headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("text/html"));
    let fail = |e: ApiError| {
        if wants_html {
            ui::index(e.status())
        } else {
            e.into_response()
        }
    };

    let path = match percent_decode(parts.uri.path()).map(|p| normalize(&p)) {
        Ok(Some(p)) => p,
        _ => return fail(ApiError::BadPath),
    };
    let user = match identify(&s, &parts) {
        Ok(u) => u,
        Err(e) => return fail(e),
    };
    let shared = parts.extensions.get::<share::Grant>().is_some();
    let has_mounts = !shared
        && !s
            .vfs
            .visible_children(&path, user.as_deref(), &s.auth.groups)
            .is_empty();
    let Some((vol, rel)) = s.vfs.locate(&path) else {
        return if has_mounts || (path.is_empty() && s.auth.has_users()) {
            ui::index(StatusCode::OK)
        } else {
            fail(ApiError::NotFound)
        };
    };
    let target = match s.vfs.resolve(vol, &rel) {
        Ok(t) => t,
        Err(ApiError::NotFound) if has_mounts => return ui::index(StatusCode::OK),
        Err(e) => return fail(e),
    };
    if shared && target.is_dir() && !perms_at(&s, &parts, &user, vol, &path).read {
        return fail(ApiError::NotFound);
    }
    if target.is_dir() {
        // The UI shows sign-in or "no access" itself after asking /api/ls.
        return ui::index(StatusCode::OK);
    }
    let perms = perms_at(&s, &parts, &user, vol, &path);
    if !perms.can_download() {
        return fail(if shared {
            ApiError::NotFound
        } else {
            denied(&user)
        });
    }
    let download = parts
        .uri
        .query()
        .is_some_and(|q| q.split('&').any(|p| p == "dl"));
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let req = Request::from_parts(parts, body);
    let mut res = match ServeFile::new(&target).oneshot(req).await {
        Ok(res) => res.into_response(),
        Err(never) => match never {},
    };
    if download {
        if let Ok(v) = HeaderValue::from_str(&content_disposition(&name)) {
            res.headers_mut().insert(header::CONTENT_DISPOSITION, v);
        }
    }
    res
}

/// Decode `%xx` in a URL path. Invalid UTF-8 is a bad path.
fn percent_decode(path: &str) -> Result<String, ApiError> {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).map_err(|_| ApiError::BadPath)?;
            out.push(u8::from_str_radix(hex, 16).map_err(|_| ApiError::BadPath)?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| ApiError::BadPath)
}

/// `attachment; filename="ascii"; filename*=UTF-8''pct-encoded` (RFC 6266).
fn content_disposition(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut enc = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            enc.push(b as char);
        } else {
            enc.push_str(&format!("%{b:02X}"));
        }
    }
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{enc}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_paths() {
        assert_eq!(percent_decode("/a%20b/%E0%A4%95").unwrap(), "/a b/क");
        assert!(percent_decode("/%ff").is_err());
        assert!(percent_decode("/%zz").is_err());
        assert_eq!(percent_decode("/100%").unwrap(), "/100%");
    }

    #[test]
    fn disposition_is_safe() {
        assert_eq!(
            content_disposition("ईद \"x\".jpg"),
            "attachment; filename=\"__ _x_.jpg\"; filename*=UTF-8''%E0%A4%88%E0%A4%A6%20%22x%22.jpg"
        );
    }

    #[test]
    fn cookie_parsing() {
        let mut h = HeaderMap::new();
        h.insert(
            header::COOKIE,
            HeaderValue::from_static("a=1; rcp_session=tok; b=2"),
        );
        assert_eq!(cookie(&h, "rcp_session"), Some("tok"));
        assert_eq!(cookie(&h, "nope"), None);
    }
}
