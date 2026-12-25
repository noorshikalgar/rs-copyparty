//! Saving a text file that was edited in the browser.
//!
//! - Needs `write` and `delete`: the old text is replaced (the network drive asks for the same).
//! - The page says which version it started from. If the file is a different one by now, nothing is written.
//! - The version before goes to the trash first. The file itself is written in place, so its owner and rights stay.

use std::{io::Write, path::Path};

use axum::{
    Json,
    extract::{Request, State},
};
use serde::{Deserialize, Serialize};

use super::{AppState, blocking, denied, identify, json_body};
use crate::{error::ApiError, ops::keep_copy, vfs::normalize};

/// The editor opens files up to 1 MB; this leaves room for what is added.
const MAX: usize = 4 * 1024 * 1024;

#[derive(Deserialize)]
pub struct SaveBody {
    path: String,
    text: String,
    /// BLAKE3 of the file as it was opened. Missing: write over whatever is there now.
    base: Option<String>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Saved {
    /// BLAKE3 of what is on disk now: the `base` of the next save.
    pub hash: String,
}

fn put(abs: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(abs)?;
    f.write_all(data)?;
    f.sync_all()
}

pub async fn save(State(s): State<AppState>, req: Request) -> Result<Json<Saved>, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    // Escaped text can be longer than the text.
    let b: SaveBody = json_body(body, MAX * 2).await?;
    if b.text.len() > MAX {
        return Err(ApiError::BadRequest(
            "This text is too long to save here (4 MB at most).".into(),
        ));
    }
    let path = normalize(&b.path).ok_or(ApiError::BadPath)?;
    let (vol, rel) = s.vfs.locate(&path).ok_or(ApiError::NotFound)?;
    let p = vol.access.perms_for(user.as_deref(), &s.auth.groups);
    if !p.any() {
        return Err(ApiError::NotFound);
    }
    if !(p.read && p.write && p.delete) {
        return Err(denied(&user));
    }
    let abs = s.vfs.resolve(vol, &rel)?;
    let root = vol.root.clone();
    blocking(move || {
        let m = std::fs::metadata(&abs)?;
        if !m.is_file() {
            return Err(ApiError::BadRequest("Only files can be edited.".into()));
        }
        if m.len() > MAX as u64 {
            return Err(ApiError::Changed); // it was small enough when it was opened
        }
        let old = std::fs::read(&abs)?;
        let now = blake3::hash(&old).to_hex();
        if b.base.is_some_and(|want| want != now.as_str()) {
            return Err(ApiError::Changed);
        }
        let new = b.text.as_bytes();
        if old != new {
            keep_copy(&root, &rel, &abs).map_err(full)?;
            if let Err(e) = put(&abs, new) {
                // Never leave half a file: the old text fits, it was just there.
                if let Err(e) = put(&abs, &old) {
                    tracing::error!(path = %crate::log::path(&abs), error = %e, "could not put the old text back; it is in the trash");
                }
                return Err(full(e));
            }
            tracing::info!(path = %crate::log::path(&abs), user = crate::log::who(&user), "edited");
        }
        Ok(Json(Saved {
            hash: blake3::hash(new).to_hex().to_string(),
        }))
    })
    .await
}

fn full(e: std::io::Error) -> ApiError {
    match e.kind() {
        std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => ApiError::NoSpace,
        _ => e.into(),
    }
}
