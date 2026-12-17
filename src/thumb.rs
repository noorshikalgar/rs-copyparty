//! GET /api/thumb?path=<file>&s=<320|640>&m=<modified>: a small preview of an image.
//!
//! - JPEG for opaque images, PNG when the image has transparency. Phone photos are turned upright (EXIF).
//! - Cached on disk under RCP_CACHE (default: the OS temp folder), keyed by path, size, date and length,
//!   so a changed file gets a new thumbnail. If the cache can't be written, thumbnails are still served.
//! - `m` only busts the browser cache; replies are cached for a year (the URL changes when the file does).
//! - At most one decode per CPU at a time; huge files are refused (decoding them costs too much memory).
//! - Video and HEIC need ffmpeg: later.

use std::{io::Cursor, path::PathBuf, sync::Arc};

use axum::{
    extract::{Query, Request, State},
    http::header,
    response::{IntoResponse, Response},
};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use serde::Deserialize;
use tokio::sync::Semaphore;

use super::{AppState, blocking, denied, identify, perms_at};
use crate::{error::ApiError, paths, vfs::normalize};

pub const SIZES: [u32; 2] = [320, 640];
const MAX_BYTES: u64 = 80 * 1024 * 1024;
const EXTS: [&str; 7] = ["jpg", "jpeg", "png", "gif", "webp", "bmp", "jfif"];

pub struct Thumbs {
    dir: Option<PathBuf>,
    gate: Arc<Semaphore>,
}

impl Default for Thumbs {
    fn default() -> Self {
        let dir = std::env::var_os("RCP_CACHE")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("rs-copyparty"))
            .join("thumbs");
        let dir = match std::fs::create_dir_all(&dir) {
            Ok(()) => Some(dir),
            Err(e) => {
                tracing::warn!(dir = %dir.display(), error = %e, "thumbnail cache off: folder can't be made");
                None
            }
        };
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2);
        Self {
            dir,
            gate: Arc::new(Semaphore::new(cpus)),
        }
    }
}

#[derive(Deserialize)]
pub struct ThumbQuery {
    path: String,
    s: u32,
}

pub fn supported(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, e)| EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

pub async fn thumb(
    State(s): State<AppState>,
    Query(q): Query<ThumbQuery>,
    req: Request,
) -> Result<Response, ApiError> {
    let (parts, _) = req.into_parts();
    let user = identify(&s, &parts)?;
    if !SIZES.contains(&q.s) {
        return Err(ApiError::BadRequest(format!("Thumbnail sizes: {SIZES:?}.")));
    }
    let path = normalize(&q.path).ok_or(ApiError::BadPath)?;
    let (vol, rel) = s.vfs.locate(&path).ok_or(ApiError::NotFound)?;
    let p = perms_at(&s, &parts, &user, vol, &path);
    if !p.can_download() {
        return Err(denied(&user));
    }
    if !supported(&rel) {
        return Err(ApiError::BadRequest(
            "No thumbnail for this kind of file.".into(),
        ));
    }
    let abs = paths::resolve(&vol.root, &rel)?;
    let meta = tokio::fs::metadata(&abs).await?;
    if !meta.is_file() {
        return Err(ApiError::NotFound);
    }
    if meta.len() > MAX_BYTES {
        return Err(ApiError::BadRequest("Too big for a thumbnail.".into()));
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let key =
        blake3::hash(format!("{}\n{}\n{}\n{}", abs.display(), q.s, mtime, meta.len()).as_bytes())
            .to_hex();
    let cached = s
        .thumbs
        .dir
        .as_ref()
        .map(|d| d.join(&key[..2]).join(&key[2..]));

    if let Some(c) = &cached
        && let Ok(bytes) = tokio::fs::read(c).await
    {
        return Ok(reply(bytes));
    }
    let _slot = s
        .thumbs
        .gate
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| ApiError::BadRequest("Shutting down.".into()))?;
    let size = q.s;
    let bytes = blocking(move || {
        let out = make(&abs, size).map_err(|e| {
            tracing::debug!(file = %abs.display(), error = %e, "no thumbnail");
            ApiError::BadRequest("This image can’t be read.".into())
        })?;
        if let Some(c) = cached {
            // Write then rename, so a half-written file is never served.
            let tmp = c.with_extension("tmp");
            let _ = std::fs::create_dir_all(c.parent().expect("has parent"))
                .and_then(|_| std::fs::write(&tmp, &out))
                .and_then(|_| std::fs::rename(&tmp, &c));
        }
        Ok(out)
    })
    .await?;
    Ok(reply(bytes))
}

fn reply(bytes: Vec<u8>) -> Response {
    // PNG starts with 0x89 'P'; everything else is JPEG.
    let kind = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else {
        "image/jpeg"
    };
    (
        [
            (header::CONTENT_TYPE, kind),
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            ),
        ],
        bytes,
    )
        .into_response()
}

fn make(abs: &std::path::Path, size: u32) -> anyhow::Result<Vec<u8>> {
    let mut r = ImageReader::open(abs)?.with_guessed_format()?;
    let mut lim = Limits::default();
    lim.max_image_width = Some(24_000);
    lim.max_image_height = Some(24_000);
    lim.max_alloc = Some(512 * 1024 * 1024);
    r.limits(lim);
    let mut dec = r.into_decoder()?;
    let orient = dec.orientation()?;
    let mut img = DynamicImage::from_decoder(dec)?;
    img.apply_orientation(orient);
    // Only shrink: a small image is sent at its own size.
    let img = if img.width() > size || img.height() > size {
        img.thumbnail(size, size)
    } else {
        img
    };
    let mut out = Cursor::new(Vec::new());
    if img.color().has_alpha() {
        img.write_to(&mut out, ImageFormat::Png)?;
    } else {
        let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
        rgb.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut out, 82,
        ))?;
    }
    Ok(out.into_inner())
}

#[cfg(test)]
mod tests {
    #[test]
    fn kinds() {
        assert!(super::supported("a/IMG_1.JPG"));
        assert!(super::supported("x.webp"));
        assert!(!super::supported("movie.mp4"));
        assert!(!super::supported("noext"));
    }
}
