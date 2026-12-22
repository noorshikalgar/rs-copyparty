//! Rename, move, delete (to trash) and restore.
//!
//! - Rename and move need `move` on the source; moving into a folder also needs `write` there.
//! - Delete needs `delete`. Nothing is erased: items go to `<volume>/.trash/<id>/<name>` (a dotfolder, so never
//!   listed or served), with `<id>/.origin` holding where they came from, so Undo can put them back.
//! - Volume roots and mount points can't be renamed, moved or deleted.
//! - Names are never overwritten: a taken name gets " (1)".

use std::path::{Path, PathBuf};

use axum::{
    Json,
    extract::{Request, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};

use super::{AppState, blocking, denied, identify, json_body, writable_dir};
use crate::{
    access::Perms,
    error::ApiError,
    paths,
    upload::{free_name, valid_name},
    vfs::normalize,
};

struct Item {
    root: PathBuf,
    abs: PathBuf,
    /// Path inside the volume.
    rel: String,
}

/// An existing file or folder at URL path `path`, if the user has the permission `need` picks.
fn item(
    s: &AppState,
    user: &Option<String>,
    path: &str,
    need: fn(&Perms) -> bool,
) -> Result<Item, ApiError> {
    let path = normalize(path).ok_or(ApiError::BadPath)?;
    let (vol, rel) = s.vfs.locate(&path).ok_or(ApiError::NotFound)?;
    if rel.is_empty()
        || !s.vfs.mount_names(&path).is_empty()
        || s.vfs.volumes().any(|v| v.url == path)
    {
        return Err(ApiError::BadRequest(
            "Volumes and the folders that hold them can’t be changed here.".into(),
        ));
    }
    let p = vol.access.perms_for(user.as_deref(), &s.auth.groups);
    if !need(&p) {
        return Err(if p.any() {
            denied(user)
        } else {
            ApiError::NotFound
        });
    }
    let abs = paths::resolve(&vol.root, &rel)?;
    Ok(Item {
        root: vol.root.clone(),
        abs,
        rel,
    })
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[derive(Deserialize)]
pub struct RenameBody {
    path: String,
    name: String,
}

#[derive(Serialize, Deserialize)]
pub struct Renamed {
    pub name: String,
}

pub async fn rename(State(s): State<AppState>, req: Request) -> Result<Json<Renamed>, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: RenameBody = json_body(body, 16 * 1024).await?;
    let name = b.name.trim().to_string();
    if !valid_name(&name) {
        return Err(ApiError::BadName);
    }
    let it = item(&s, &user, &b.path, |p| p.mv)?;
    blocking(move || {
        let dest = it.abs.with_file_name(&name);
        // Changing only the letter case is fine on Windows (same file), so only refuse a different file.
        if dest.exists() && !name_of(&it.abs).eq_ignore_ascii_case(&name) {
            return Err(ApiError::Exists);
        }
        std::fs::rename(&it.abs, &dest)?;
        tracing::info!(from = %it.abs.display(), to = %name, user = ?user, "renamed");
        Ok(Json(Renamed { name }))
    })
    .await
}

#[derive(Deserialize)]
pub struct MoveBody {
    paths: Vec<String>,
    to: String,
}

#[derive(Serialize, Deserialize)]
pub struct Moved {
    pub names: Vec<String>,
}

pub async fn mv(State(s): State<AppState>, req: Request) -> Result<Json<Moved>, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: MoveBody = json_body(body, 1024 * 1024).await?;
    let dest = writable_dir(&s, &user, &b.to)?;
    let items = b
        .paths
        .iter()
        .map(|p| item(&s, &user, p, |p| p.mv))
        .collect::<Result<Vec<_>, _>>()?;
    blocking(move || {
        for it in &items {
            if dest.starts_with(&it.abs) {
                return Err(ApiError::BadRequest(format!(
                    "“{}” can’t go inside itself.",
                    name_of(&it.abs)
                )));
            }
        }
        let mut names = Vec::new();
        for it in items {
            if it.abs.parent() == Some(dest.as_path()) {
                names.push(name_of(&it.abs));
                continue;
            }
            let name = free_name(&dest, &name_of(&it.abs), &[]);
            std::fs::rename(&it.abs, dest.join(&name)).map_err(|e| {
                if e.kind() == std::io::ErrorKind::CrossesDevices {
                    ApiError::BadRequest("Moving between disks arrives in a later version.".into())
                } else {
                    e.into()
                }
            })?;
            names.push(name);
        }
        Ok(Json(Moved { names }))
    })
    .await
}

#[derive(Deserialize)]
pub struct PathsBody {
    paths: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Trashed {
    /// One id per item, for Undo.
    pub ids: Vec<String>,
}

fn trash_id() -> String {
    let mut b = [0u8; 4];
    getrandom::getrandom(&mut b).expect("OS random source");
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{ms}-{:02x}{:02x}{:02x}{:02x}", b[0], b[1], b[2], b[3])
}

pub async fn delete(State(s): State<AppState>, req: Request) -> Result<Json<Trashed>, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: PathsBody = json_body(body, 1024 * 1024).await?;
    let items = b
        .paths
        .iter()
        .map(|p| item(&s, &user, p, |p| p.delete))
        .collect::<Result<Vec<_>, _>>()?;
    blocking(move || {
        let mut ids = Vec::new();
        for it in items {
            let id = trash(&it.root, &it.rel, &it.abs)?;
            tracing::info!(path = %it.abs.display(), user = ?user, "moved to trash");
            ids.push(id);
        }
        Ok(Json(Trashed { ids }))
    })
    .await
}

#[derive(Deserialize)]
pub struct RestoreBody {
    /// Any path inside the volume the items were deleted from (the folder they were in).
    dir: String,
    ids: Vec<String>,
}

pub async fn restore(State(s): State<AppState>, req: Request) -> Result<StatusCode, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: RestoreBody = json_body(body, 1024 * 1024).await?;
    let path = normalize(&b.dir).ok_or(ApiError::BadPath)?;
    let (vol, _) = s.vfs.locate(&path).ok_or(ApiError::NotFound)?;
    let p = vol.access.perms_for(user.as_deref(), &s.auth.groups);
    if !p.delete {
        return Err(denied(&user));
    }
    let root = vol.root.clone();
    blocking(move || {
        for id in b.ids {
            if !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
                return Err(ApiError::BadPath);
            }
            let slot = root.join(".trash").join(&id);
            let rel =
                std::fs::read_to_string(slot.join(".origin")).map_err(|_| ApiError::NotFound)?;
            let back = paths::resolve(&root, &rel).or_else(|e| match e {
                // The original is gone (that's the point): resolve its folder and rejoin the name.
                ApiError::NotFound => {
                    let (dir, name) = rel.rsplit_once('/').unwrap_or(("", &rel));
                    Ok(paths::resolve(&root, dir)?.join(name))
                }
                e => Err(e),
            })?;
            let dir = back.parent().ok_or(ApiError::BadPath)?.to_path_buf();
            let name = free_name(&dir, &name_of(&back), &[]);
            let inner = std::fs::read_dir(&slot)?
                .filter_map(|e| e.ok())
                .find(|e| e.file_name() != ".origin")
                .ok_or(ApiError::NotFound)?;
            std::fs::rename(inner.path(), dir.join(name))?;
            let _ = std::fs::remove_dir_all(&slot);
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Before a file is written over: put a copy of it in the trash. A copy, not a move, so the file keeps its owner
/// and rights on disk. Returns the trash folder made for it.
pub(crate) fn keep_copy(root: &Path, rel: &str, abs: &Path) -> std::io::Result<PathBuf> {
    let slot = root.join(".trash").join(trash_id());
    std::fs::create_dir_all(&slot)?;
    let copy = || -> std::io::Result<()> {
        std::fs::write(slot.join(".origin"), rel)?;
        let to = slot.join(name_of(abs));
        std::fs::copy(abs, &to)?;
        // Keep its date too; not worth failing over.
        if let (Ok(m), Ok(f)) = (
            std::fs::metadata(abs).and_then(|m| m.modified()),
            std::fs::OpenOptions::new().write(true).open(&to),
        ) {
            let _ = f.set_modified(m);
        }
        Ok(())
    };
    copy().inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&slot);
    })?;
    Ok(slot)
}

/// Move `abs` (at `rel` in the volume at `root`) into the volume's trash. Returns the trash id (for restore).
pub(crate) fn trash(root: &Path, rel: &str, abs: &Path) -> std::io::Result<String> {
    let id = trash_id();
    let slot = root.join(".trash").join(&id);
    std::fs::create_dir_all(&slot)?;
    std::fs::write(slot.join(".origin"), rel)?;
    std::fs::rename(abs, slot.join(name_of(abs)))?;
    Ok(id)
}
