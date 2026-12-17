//! rs-copyparty: serve a folder over HTTP with a calm web UI.

pub mod error;
pub mod paths;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::UNIX_EPOCH,
};

use axum::{
    Json, Router,
    extract::{Path as UrlPath, Query, Request, State},
    response::{Html, IntoResponse, Response},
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
}

/// Build the router for a canonical `root`.
pub fn app(root: PathBuf) -> Router {
    let state = AppState { root: Arc::new(root) };
    Router::new()
        .route("/", get(index))
        .route("/api/ls", get(list))
        .route("/f/{*path}", get(file))
        .with_state(state)
}

async fn index() -> Html<&'static str> {
    Html(include_str!("placeholder.html"))
}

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
        // Skip entries we cannot stat (broken links, permission errors) instead of failing the list.
        let Ok(meta) = item.metadata() else { continue };
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64);
        out.push(Entry {
            name: item.file_name().to_string_lossy().into_owned(),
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

async fn file(
    State(s): State<AppState>,
    UrlPath(path): UrlPath<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let target = paths::resolve(&s.root, &path)?;
    if !target.is_file() {
        return Err(ApiError::NotFound);
    }
    // ServeFile gives us Range, If-Modified-Since and content types for free.
    let res = match ServeFile::new(target).oneshot(req).await {
        Ok(res) => res,
        Err(never) => match never {},
    };
    Ok(res.into_response())
}
