//! rs-copyparty: serve a folder over HTTP with a calm web UI.

pub mod error;
pub mod paths;
mod ui;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::UNIX_EPOCH,
};

use axum::{
    Json, Router,
    extract::{Query, Request, State},
    http::{HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::error::ApiError;

#[derive(Clone)]
pub struct AppState {
    /// Canonical root folder of the (single, for now) volume.
    pub root: Arc<PathBuf>,
    /// Display name of the volume (the folder name).
    pub name: Arc<str>,
}

/// Build the router for a canonical `root`.
pub fn app(root: PathBuf) -> Router {
    let name: Arc<str> = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.display().to_string())
        .into();
    let state = AppState { root: Arc::new(root), name };
    Router::new()
        .route("/api/info", get(info))
        .route("/api/ls", get(list))
        .route("/.rcp/{*asset}", get(ui::asset))
        .fallback(serve_path)
        .with_state(state)
}

// ---------- /api/info ----------

#[derive(Serialize, Deserialize, Debug)]
pub struct Volume {
    /// URL prefix; "" is the root.
    pub url: String,
    pub name: String,
    /// True until write support lands (P3/P4): safe by default.
    pub read_only: bool,
    /// Free and total bytes on the disk holding the volume, if the OS says.
    pub free: Option<u64>,
    pub total: Option<u64>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Info {
    pub version: String,
    pub volumes: Vec<Volume>,
}

async fn info(State(s): State<AppState>) -> Json<Info> {
    let root = s.root.clone();
    let space = tokio::task::spawn_blocking(move || disk_space(&root)).await.ok().flatten();
    Json(Info {
        version: env!("CARGO_PKG_VERSION").into(),
        volumes: vec![Volume {
            url: String::new(),
            name: s.name.to_string(),
            read_only: true,
            free: space.map(|x| x.0),
            total: space.map(|x| x.1),
        }],
    })
}

/// (free, total) of the disk whose mount point is the longest prefix of `path`.
fn disk_space(path: &Path) -> Option<(u64, u64)> {
    let plain = PathBuf::from(path.display().to_string().trim_start_matches(r"\\?\"));
    let disks = sysinfo::Disks::new_with_refreshed_list();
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
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Listing {
    pub path: String,
    pub entries: Vec<Entry>,
}

async fn list(
    State(s): State<AppState>,
    Query(q): Query<LsQuery>,
) -> Result<Json<Listing>, ApiError> {
    let dir = paths::resolve(&s.root, &q.path)?;
    if !dir.is_dir() {
        return Err(ApiError::NotADir);
    }
    let entries = tokio::task::spawn_blocking(move || read_dir(&dir))
        .await
        .map_err(|e| ApiError::Io(std::io::Error::other(e)))??;
    Ok(Json(Listing { path: q.path, entries }))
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
        });
    }
    // Folders first, then case-insensitive name.
    out.sort_by(|a, b| {
        (a.kind != Kind::Dir)
            .cmp(&(b.kind != Kind::Dir))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

// ---------- clean URLs: /Photos/cat.jpg ----------

/// Every other GET is a path in the volume.
/// - a folder → the web UI (the UI reads the URL and lists it);
/// - a file → the file, with Range support; `?dl` forces a download;
/// - missing → 404 (the UI for browsers, JSON for tools).
async fn serve_path(State(s): State<AppState>, uri: Uri, req: Request) -> Response {
    if req.method() != Method::GET && req.method() != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let wants_html = req
        .headers()
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("text/html"));
    let rel = percent_decode(uri.path());
    let target = match rel.and_then(|r| paths::resolve(&s.root, &r)) {
        Ok(t) => t,
        Err(e) if wants_html => return ui::index(e.status()),
        Err(e) => return e.into_response(),
    };
    if target.is_dir() {
        return ui::index(StatusCode::OK);
    }
    let download = uri.query().is_some_and(|q| q.split('&').any(|p| p == "dl"));
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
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
        .map(|c| if c.is_ascii_graphic() && c != '"' && c != '\\' || c == ' ' { c } else { '_' })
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
}
