//! POST /api/have {dir, files: [{size, edges}]}: which of these files does the server hold already?
//!
//! For the photo backup: a phone can say this for thousands of photos in seconds, because it only reads the first and
//! last 64 KB of each. Names don't matter, and photos that were sorted into other folders of the volume count too.
//! Nothing is decided by it but what to leave out of an upload the person is about to start.
//! Needs `read` and `write` on `dir`: without `read` it would tell what is there.

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Request, State},
};
use serde::{Deserialize, Serialize};

use super::{AppState, blocking, denied, identify, json_body, writable_dir};
use crate::{error::ApiError, vfs::normalize};

const MAX_FILES: usize = 5000;

#[derive(Deserialize)]
pub struct Mine {
    size: u64,
    /// BLAKE3 hex of the first 64 KB and the last 64 KB (of what is left after the first).
    edges: String,
}

#[derive(Deserialize)]
pub struct Body {
    dir: String,
    files: Vec<Mine>,
}

#[derive(Serialize, Deserialize)]
pub struct Have {
    /// Positions in the list that was sent.
    pub have: Vec<usize>,
}

pub async fn have(State(s): State<AppState>, req: Request) -> Result<Json<Have>, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: Body = json_body(body, 1024 * 1024).await?;
    if b.files.len() > MAX_FILES {
        return Err(ApiError::BadRequest(format!("At most {MAX_FILES} files.")));
    }
    let dir = normalize(&b.dir).ok_or(ApiError::BadPath)?;
    writable_dir(&s, &user, &dir)?;
    let (vol, _) = s.vfs.locate(&dir).ok_or(ApiError::NotFound)?;
    if !vol.access.perms_for(user.as_deref(), &s.auth.groups).read {
        return Err(denied(&user));
    }
    let url = vol.url.clone();
    blocking(move || {
        let mut want: HashMap<u64, Vec<(usize, &str)>> = HashMap::new();
        for (i, f) in b.files.iter().enumerate() {
            want.entry(f.size).or_default().push((i, &f.edges));
        }
        let mut have = Vec::new();
        // From the search index. What it hasn't seen yet is sent, and the upload itself notices the same bytes.
        for f in s.index.volume(&s, user.as_deref(), &url) {
            let Some(w) = want.get_mut(&f.size) else {
                continue;
            };
            if w.is_empty() {
                continue;
            }
            let Ok(h) = crate::dupes::edges(&f.abs, f.size) else {
                continue;
            };
            let h = h.to_hex();
            w.retain(|(i, e)| {
                let same = *e == h.as_str();
                if same {
                    have.push(*i);
                }
                !same
            });
        }
        have.sort_unstable();
        Ok(Json(Have { have }))
    })
    .await
}
