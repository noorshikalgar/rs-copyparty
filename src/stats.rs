//! A few numbers for a dashboard (Yavka, Homepage, a script): `GET /api/stats` with a key.
//!
//! - Each signed-in person can make one key on the settings page. It counts only what that person can read, and it
//!   opens nothing else: no file names, no files. Making a new key ends the old one.
//! - The key goes in a header (`X-API-Key` or `Authorization: Bearer`), never in the address, so it stays out of logs.
//! - Only its hash is kept, in `<state>/stats.json`. The key is random and long, so a fast hash is enough.

use std::{collections::BTreeMap, path::PathBuf, sync::Mutex};

use axum::{
    Json,
    extract::{Request, State},
    http::{HeaderMap, StatusCode, header},
};
use chrono::{Local, TimeZone};
use serde::{Deserialize, Serialize};

use super::{AppState, blocking, disk_space, identify, share};
use crate::error::ApiError;

#[derive(Serialize, Deserialize, Clone)]
struct Key {
    /// BLAKE3 of the key.
    hash: String,
    /// Unix ms.
    created: u64,
}

#[derive(Default)]
pub struct Keys {
    file: Option<PathBuf>,
    /// By user.
    list: Mutex<BTreeMap<String, Key>>,
}

const PREFIX: &str = "rcp_";

impl Keys {
    pub fn load(dir: Option<PathBuf>) -> Keys {
        let file = dir.map(|d| d.join("stats.json"));
        let list = file
            .as_ref()
            .and_then(|f| std::fs::read(f).ok())
            .map(|b| {
                serde_json::from_slice(&b).unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "stats.json is broken; dashboard keys have to be made again");
                    BTreeMap::new()
                })
            })
            .unwrap_or_default();
        Keys {
            file,
            list: Mutex::new(list),
        }
    }

    fn change(&self, f: impl FnOnce(&mut BTreeMap<String, Key>)) -> Result<(), ApiError> {
        let mut list = self.list.lock().expect("lock");
        let mut next = list.clone();
        f(&mut next);
        if let Some(p) = &self.file {
            let tmp = p.with_extension("json.tmp");
            std::fs::write(
                &tmp,
                serde_json::to_vec_pretty(&next).expect("serializable"),
            )?;
            std::fs::rename(&tmp, p)?;
        }
        *list = next;
        Ok(())
    }

    fn owner(&self, key: &str) -> Option<String> {
        let hash = blake3::hash(key.as_bytes()).to_hex();
        self.list
            .lock()
            .expect("lock")
            .iter()
            .find(|(_, k)| k.hash == hash.as_str())
            .map(|(u, _)| u.clone())
    }
}

#[derive(Serialize, Deserialize, Debug)]
pub struct KeyInfo {
    /// When it was made (Unix ms); null = there is none.
    pub created: Option<u64>,
    /// Only in the answer that made it: it can't be shown again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

fn me(s: &AppState, req: Request) -> Result<String, ApiError> {
    identify(s, &req.into_parts().0)?.ok_or(ApiError::LoginRequired)
}

pub async fn key(State(s): State<AppState>, req: Request) -> Result<Json<KeyInfo>, ApiError> {
    let user = me(&s, req)?;
    let list = s.keys.list.lock().expect("lock");
    Ok(Json(KeyInfo {
        created: list.get(&user).map(|k| k.created),
        key: None,
    }))
}

pub async fn make_key(State(s): State<AppState>, req: Request) -> Result<Json<KeyInfo>, ApiError> {
    let user = me(&s, req)?;
    let key = format!("{PREFIX}{}", share::random_id(24));
    let created = share::now_ms();
    let hash = blake3::hash(key.as_bytes()).to_hex().to_string();
    s.keys.change(|l| {
        l.insert(user.clone(), Key { hash, created });
    })?;
    tracing::info!(user = %user, "dashboard key made");
    Ok(Json(KeyInfo {
        created: Some(created),
        key: Some(key),
    }))
}

pub async fn drop_key(State(s): State<AppState>, req: Request) -> Result<StatusCode, ApiError> {
    let user = me(&s, req)?;
    s.keys.change(|l| {
        l.remove(&user);
    })?;
    tracing::info!(user = %user, "dashboard key removed");
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Disk {
    /// The first volume on it.
    pub name: String,
    pub free: u64,
    pub total: u64,
    /// Below the limit set on the settings page.
    pub low: bool,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Stats {
    pub version: String,
    /// Each disk once, even when several volumes are on it.
    pub disks: Vec<Disk>,
    /// Null while the first look through the folders is still running.
    pub files: Option<u64>,
    /// Files that arrived since midnight, in the server's time zone.
    pub added_today: Option<u64>,
    /// Shared links that work now: your own, and everyone's on volumes you are an admin of.
    pub links: u64,
}

fn given(h: &HeaderMap) -> Option<&str> {
    let get = |n: &str| h.get(n).and_then(|v| v.to_str().ok()).map(str::trim);
    get("x-api-key").or_else(|| get(header::AUTHORIZATION.as_str())?.strip_prefix("Bearer "))
}

/// Volumes on one disk (or datasets of one pool) report the same free space, give or take what was just written.
fn same_disk(a: u64, b: u64) -> bool {
    a.abs_diff(b) <= a.max(b) / 1000
}

pub async fn stats(State(s): State<AppState>, headers: HeaderMap) -> Result<Json<Stats>, ApiError> {
    let user = given(&headers)
        .and_then(|k| s.keys.owner(k))
        .filter(|u| s.auth.knows(u))
        .ok_or(ApiError::BadKey)?;
    blocking(move || {
        let mut vols: Vec<_> = s
            .vfs
            .volumes()
            .filter(|v| v.access.perms_for(Some(&user), &s.auth.groups).read)
            .collect();
        // A disk is named after the volume highest up.
        vols.sort_by_key(|v| (v.url.len(), v.url.clone()));
        let found = sysinfo::Disks::new_with_refreshed_list();
        let mut disks: Vec<Disk> = Vec::new();
        for v in &vols {
            let Some((free, total)) = disk_space(&found, &v.root) else {
                continue;
            };
            if !disks.iter().any(|d| same_disk(d.free, free)) {
                disks.push(Disk {
                    name: v.name.clone(),
                    free,
                    total,
                    low: s.limit.is_low(free),
                });
            }
        }
        let midnight = Local::now()
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .and_then(|t| Local.from_local_datetime(&t).earliest())
            .map_or(0, |t| t.timestamp_millis() as u64);
        let urls: Vec<&str> = vols.iter().map(|v| v.url.as_str()).collect();
        let n = s.index.tally(&urls, midnight);
        Ok(Json(Stats {
            version: env!("CARGO_PKG_VERSION").into(),
            disks,
            files: n.map(|n| n.0),
            added_today: n.map(|n| n.1),
            links: share::count_live(&s, &user),
        }))
    })
    .await
}
