//! The web UI, built by Vite into `web/dist` and embedded in the binary.
//! In debug builds rust-embed reads the folder from disk, so `pnpm build` needs no Rust rebuild.

use axum::{
    extract::Path,
    http::{HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "web/dist"]
struct Dist;

const MISSING: &str = "<!doctype html><meta charset=utf-8><title>rs-copyparty</title>\
<p style=\"font:15px system-ui;margin:48px\">The web UI is not built. Run <code>pnpm -C web build</code>.</p>";

/// The app page. Served for every folder URL.
pub fn index(status: StatusCode) -> Response {
    let body = Dist::get("index.html")
        .map(|f| String::from_utf8_lossy(&f.data).into_owned())
        .unwrap_or_else(|| MISSING.to_string());
    let mut res = (status, Html(body)).into_response();
    // The page is tiny and must pick up new asset hashes after an upgrade.
    res.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    res
}

/// `/.rcp/<asset>`: hashed Vite output, cached for a year.
pub async fn asset(Path(asset): Path<String>) -> Response {
    let Some(file) = Dist::get(&asset) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = if asset.ends_with(".webmanifest") {
        "application/manifest+json".to_string()
    } else {
        mime_guess::from_path(&asset)
            .first_or_octet_stream()
            .to_string()
    };
    let cache = if asset.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    (
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, cache.to_string()),
        ],
        file.data.into_owned(),
    )
        .into_response()
}
