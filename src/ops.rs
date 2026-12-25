//! Rename, move, copy, delete (to trash) and restore.
//!
//! - Rename and move need `move` on the source; moving into a folder also needs `write` there.
//! - Copying needs `read` on the source and `write` in the folder it goes to.
//! - Delete needs `delete`. Nothing is erased: items go to `<volume>/.trash/<id>/<name>` (a dotfolder, so never
//!   listed or served), with `<id>/.origin` holding where they came from, so Undo can put them back.
//! - Volume roots and mount points can't be renamed, moved or deleted.
//! - Moving to another disk copies, then removes the original (see `across`).
//! - Names are never overwritten: a taken name gets " (1)".

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use axum::{
    Json,
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};

use super::{AppState, blocking, denied, identify, json_body, writable_dir};
use crate::{
    access::Perms,
    across,
    error::ApiError,
    upload::{free_name, valid_name},
    vfs::normalize,
};

pub(crate) struct Item {
    root: PathBuf,
    pub(crate) abs: PathBuf,
    /// Path inside the volume.
    rel: String,
}

/// An existing file or folder at URL path `path`, if the user has the permission `need` picks.
pub(crate) fn item(
    s: &AppState,
    user: &Option<String>,
    path: &str,
    need: fn(&Perms) -> bool,
) -> Result<Item, ApiError> {
    let path = normalize(path).ok_or(ApiError::BadPath)?;
    let (vol, rel) = s.vfs.locate(&path).ok_or(ApiError::NotFound)?;
    let fixed = || {
        ApiError::BadRequest("Volumes and the folders that hold them can’t be changed here.".into())
    };
    if s.vfs.holds_mount(&path) {
        return Err(fixed());
    }
    let p = vol.access.perms_for(user.as_deref(), &s.auth.groups);
    if !need(&p) {
        return Err(if p.any() {
            denied(user)
        } else {
            ApiError::NotFound
        });
    }
    let abs = s.vfs.resolve(vol, &rel)?;
    // The same again for where it really is: a link on disk may lead to such a folder.
    if s.vfs.holds_mount(&s.vfs.url_of(vol, &abs)) {
        return Err(fixed());
    }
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
        tracing::info!(from = %crate::log::path(&it.abs), to = %name, user = crate::log::who(&user), "renamed");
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
    /// Zip and unzip: bytes before and after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sizes: Option<(u64, u64)>,
    /// Unzip: entries that were left out. Pictures: already small.
    #[serde(default)]
    pub skipped: u64,
    /// Pictures that couldn't be read.
    #[serde(default)]
    pub failed: u64,
    /// A search for duplicates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found: Option<crate::dupes::Found>,
}

/// The answer for a move, or 202 with an id and how far it is (moves to another disk copy, which takes time).
pub(crate) fn move_reply(s: across::State) -> Response {
    match s {
        across::State::Done(m) => Json(Moved {
            names: m.names,
            sizes: m.sizes,
            skipped: m.skipped,
            failed: m.failed,
            found: m.found,
        })
        .into_response(),
        across::State::Running { id, done, total } => (
            StatusCode::ACCEPTED,
            Json(serde_json::json!({ "job": id, "done": done, "total": total })),
        )
            .into_response(),
    }
}

/// How a longer move is doing. The final answer is given once.
pub async fn mv_state(
    State(s): State<AppState>,
    axum::extract::Path(id): axum::extract::Path<String>,
    req: Request,
) -> Result<Response, ApiError> {
    let (parts, _) = req.into_parts();
    let user = identify(&s, &parts)?;
    s.moves.ask(&user, &id).await.map(move_reply)
}

/// Stop a job that only looks (a search for duplicates). Others carry on.
pub async fn mv_stop(
    State(s): State<AppState>,
    axum::extract::Path(id): axum::extract::Path<String>,
    req: Request,
) -> Result<StatusCode, ApiError> {
    let (parts, _) = req.into_parts();
    let user = identify(&s, &parts)?;
    s.moves.stop(&user, &id)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn mv(State(s): State<AppState>, req: Request) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: MoveBody = json_body(body, 1024 * 1024).await?;
    let dest = writable_dir(&s, &user, &b.to)?;
    let items = b
        .paths
        .iter()
        .map(|p| item(&s, &user, p, |p| p.mv))
        .collect::<Result<Vec<_>, _>>()?;
    s.moves
        .run(user, Duration::from_secs(1), move |p| {
            move_items(items, &dest, p)
        })
        .await
        .map(move_reply)
}

pub async fn copy(State(s): State<AppState>, req: Request) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: MoveBody = json_body(body, 1024 * 1024).await?;
    let dest = writable_dir(&s, &user, &b.to)?;
    // `item` also refuses folders that hold a volume: what is in there follows other rules.
    let items = b
        .paths
        .iter()
        .map(|p| item(&s, &user, p, |p| p.read))
        .collect::<Result<Vec<_>, _>>()?;
    s.moves
        .run(user.clone(), Duration::from_secs(1), move |p| {
            copy_items(items, &dest, p, &user)
        })
        .await
        .map(move_reply)
}

fn not_inside_itself(items: &[Item], dest: &Path) -> Result<(), ApiError> {
    match items.iter().find(|it| dest.starts_with(&it.abs)) {
        Some(it) => Err(ApiError::BadRequest(format!(
            "“{}” can’t go inside itself.",
            name_of(&it.abs)
        ))),
        None => Ok(()),
    }
}

fn copy_items(
    items: Vec<Item>,
    dest: &Path,
    p: &across::Progress,
    user: &Option<String>,
) -> across::Outcome {
    not_inside_itself(&items, dest)?;
    let mut total = 0;
    for it in &items {
        total += across::seen_size(&it.abs)?;
    }
    p.total.store(total, std::sync::atomic::Ordering::Relaxed);
    let disks = sysinfo::Disks::new_with_refreshed_list();
    if super::disk_space(&disks, dest).is_some_and(|(free, _)| free < total) {
        return Err(ApiError::NoSpace);
    }
    let mut names = Vec::new();
    for it in items {
        let name = across::copy_into(&it.abs, dest, p)?;
        tracing::info!(from = %crate::log::path(&it.abs), to = %crate::log::path(&dest.join(&name)), user = crate::log::who(user), "copied");
        names.push(name);
    }
    Ok(names.into())
}

fn move_items(items: Vec<Item>, dest: &Path, p: &across::Progress) -> across::Outcome {
    not_inside_itself(&items, dest)?;
    let mut names = Vec::new();
    // On another disk: done after the quick ones, when the sizes are known.
    let mut far = Vec::new();
    for it in items {
        if it.abs.parent() == Some(dest) {
            names.push(name_of(&it.abs));
            continue;
        }
        let name = free_name(dest, &name_of(&it.abs), &[]);
        match std::fs::rename(&it.abs, dest.join(&name)) {
            Ok(()) => names.push(name),
            Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => far.push(it.abs),
            Err(e) => return Err(e.into()),
        }
    }
    if far.is_empty() {
        return Ok(names.into());
    }
    let mut total = 0;
    for f in &far {
        total += across::size(f)?;
    }
    p.total.store(total, std::sync::atomic::Ordering::Relaxed);
    let disks = sysinfo::Disks::new_with_refreshed_list();
    if super::disk_space(&disks, dest).is_some_and(|(free, _)| free < total) {
        return Err(ApiError::NoSpace);
    }
    for f in far {
        let name = across::move_across(&f, dest, p)?;
        tracing::info!(from = %crate::log::path(&f), to = %crate::log::path(&dest.join(&name)), "moved to another disk");
        names.push(name);
    }
    Ok(names.into())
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

/// 8 random hex digits.
pub(crate) fn short_id() -> String {
    let mut b = [0u8; 4];
    getrandom::getrandom(&mut b).expect("OS random source");
    format!("{:08x}", u32::from_be_bytes(b))
}

fn trash_id() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{ms}-{}", short_id())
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
            tracing::info!(path = %crate::log::path(&it.abs), user = crate::log::who(&user), "moved to trash");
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
    let vol = vol.clone();
    blocking(move || {
        for id in b.ids {
            let slot = slot(&vol.root, &id)?;
            let back = home(&s, &vol, &slot.rel)?;
            std::fs::rename(&slot.item, &back)?;
            let _ = std::fs::remove_dir_all(&slot.dir);
            tracing::info!(path = %crate::log::path(&back), user = crate::log::who(&user), "restored from trash");
        }
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// Where a trashed item goes back to. Its folder is made again if it is gone too; a taken name is never overwritten.
fn home(s: &AppState, vol: &crate::vfs::Volume, rel: &str) -> Result<PathBuf, ApiError> {
    let rel = normalize(rel).ok_or(ApiError::BadPath)?;
    let (dir, name) = rel.rsplit_once('/').unwrap_or(("", &rel));
    // One step at a time, so every folder on the way passes the same checks as any other path.
    let mut done = String::new();
    let mut at = s.vfs.resolve(vol, "")?;
    for part in dir.split('/').filter(|p| !p.is_empty()) {
        if !done.is_empty() {
            done.push('/');
        }
        done.push_str(part);
        at = match s.vfs.resolve(vol, &done) {
            Err(ApiError::NotFound) if !at.join(part).exists() => {
                std::fs::create_dir(at.join(part))?;
                s.vfs.resolve(vol, &done)?
            }
            r => r?,
        };
    }
    let name = free_name(&at, name, &[]);
    Ok(at.join(name))
}

struct Slot {
    dir: PathBuf,
    /// Where the item was, inside the volume.
    rel: String,
    item: PathBuf,
}

/// One trashed item. The id is only ever a plain folder name inside `.trash`.
fn slot(root: &Path, id: &str) -> Result<Slot, ApiError> {
    if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return Err(ApiError::BadPath);
    }
    let dir = root.join(".trash").join(id);
    let rel = std::fs::read_to_string(dir.join(".origin")).map_err(|_| ApiError::NotFound)?;
    let item = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok())
        .find(|e| e.file_name() != ".origin")
        .ok_or(ApiError::NotFound)?
        .path();
    Ok(Slot { dir, rel, item })
}

#[derive(Serialize, Deserialize, Debug)]
pub struct TrashItem {
    /// URL path of the volume it is in, and its id there: what `restore` and `purge` take.
    pub vol: String,
    pub id: String,
    pub name: String,
    pub kind: super::Kind,
    /// URL path of the folder it was in.
    pub from: String,
    pub size: u64,
    /// Unix ms.
    pub deleted: u64,
    /// Something with this path exists now: this is an older version of it, or it has been replaced since.
    pub replaced: bool,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct TrashList {
    /// Newest first.
    pub items: Vec<TrashItem>,
    /// Items are removed for good after this many days.
    pub days: u64,
}

/// What is in the trash of every volume the user may delete from.
pub async fn trash_list(
    State(s): State<AppState>,
    req: Request,
) -> Result<Json<TrashList>, ApiError> {
    let (parts, _) = req.into_parts();
    let user = identify(&s, &parts)?;
    blocking(move || {
        let mut items = Vec::new();
        for vol in s.vfs.volumes() {
            let p = vol.access.perms_for(user.as_deref(), &s.auth.groups);
            if !p.delete {
                continue;
            }
            let Ok(rd) = std::fs::read_dir(vol.root.join(".trash")) else {
                continue;
            };
            for e in rd.flatten() {
                let id = e.file_name().to_string_lossy().into_owned();
                let Ok(slot) = slot(&vol.root, &id) else {
                    continue;
                };
                let Ok(m) = std::fs::symlink_metadata(&slot.item) else {
                    continue;
                };
                let (dir, name) = slot.rel.rsplit_once('/').unwrap_or(("", &slot.rel));
                items.push(TrashItem {
                    from: [vol.url.as_str(), dir]
                        .iter()
                        .filter(|p| !p.is_empty())
                        .copied()
                        .collect::<Vec<_>>()
                        .join("/"),
                    name: name.to_string(),
                    kind: if m.is_dir() {
                        super::Kind::Dir
                    } else {
                        super::Kind::File
                    },
                    size: across::size(&slot.item).unwrap_or(0),
                    deleted: id
                        .split('-')
                        .next()
                        .and_then(|t| t.parse().ok())
                        .unwrap_or(0),
                    replaced: s.vfs.resolve(vol, &slot.rel).is_ok(),
                    vol: vol.url.clone(),
                    id,
                });
            }
        }
        items.sort_by_key(|i| std::cmp::Reverse(i.deleted));
        Ok(Json(TrashList {
            items,
            days: crate::janitor::TRASH_DAYS,
        }))
    })
    .await
}

/// Remove items from the trash for good. Takes ids, never "everything": only what the person was looking at goes.
pub async fn purge(State(s): State<AppState>, req: Request) -> Result<StatusCode, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: RestoreBody = json_body(body, 1024 * 1024).await?;
    let path = normalize(&b.dir).ok_or(ApiError::BadPath)?;
    let (vol, _) = s.vfs.locate(&path).ok_or(ApiError::NotFound)?;
    if !vol.access.perms_for(user.as_deref(), &s.auth.groups).delete {
        return Err(denied(&user));
    }
    let root = vol.root.clone();
    blocking(move || {
        for id in b.ids {
            let slot = match slot(&root, &id) {
                Err(ApiError::NotFound) => continue, // gone already: that was the wish
                r => r?,
            };
            std::fs::remove_dir_all(&slot.dir)?;
            tracing::info!(path = %crate::log::path(&root.join(&slot.rel)), user = crate::log::who(&user), "removed from trash for good");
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
