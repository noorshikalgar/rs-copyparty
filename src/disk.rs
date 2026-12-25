//! The warning when a disk is nearly full.
//!
//! - One limit for the whole server ("warn below 10 GB"), or off. Kept in `<state>/settings.json`.
//! - Volume admins set it on the settings page. Everyone who can add or delete files sees the warning.
//! - A line in the log too, once per disk, when it gets low and when there is room again.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

use axum::{
    extract::{Request, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};

use super::{AppState, blocking, denied, disk_space, identify, json_body};
use crate::error::ApiError;

/// Decimal, like every size on the page.
const GB: u64 = 1_000_000_000;
const DEFAULT: Option<u64> = Some(10 * GB);

#[derive(Serialize, Deserialize, Clone)]
struct Saved {
    /// Warn below this many free bytes; null = off.
    disk_warn: Option<u64>,
}

pub struct Limit {
    file: Option<PathBuf>,
    now: Mutex<Option<u64>>,
}

impl Limit {
    pub fn load(dir: Option<&Path>) -> Limit {
        let file = dir.map(|d| d.join("settings.json"));
        let now = match file.as_ref().map(std::fs::read_to_string) {
            Some(Ok(t)) => match serde_json::from_str::<Saved>(&t) {
                Ok(s) => s.disk_warn,
                Err(e) => {
                    tracing::warn!(error = %e, "settings.json is broken; using the defaults");
                    DEFAULT
                }
            },
            _ => DEFAULT,
        };
        Limit {
            file,
            now: Mutex::new(now),
        }
    }

    pub fn get(&self) -> Option<u64> {
        *self.now.lock().expect("lock")
    }

    pub fn is_low(&self, free: u64) -> bool {
        self.get().is_some_and(|n| free < n)
    }

    fn set(&self, to: Option<u64>) -> Result<(), ApiError> {
        let mut now = self.now.lock().expect("lock");
        if let Some(f) = &self.file {
            let tmp = f.with_extension("json.tmp");
            std::fs::write(
                &tmp,
                serde_json::to_vec_pretty(&Saved { disk_warn: to }).expect("serializable"),
            )?;
            std::fs::rename(&tmp, f)?;
        }
        *now = to;
        Ok(())
    }
}

/// Admin of at least one volume: they may change what applies to the whole server.
pub fn may_set(s: &AppState, user: &Option<String>) -> bool {
    user.is_some()
        && s.vfs
            .volumes()
            .any(|v| v.access.perms_for(user.as_deref(), &s.auth.groups).admin)
}

pub async fn set(State(s): State<AppState>, req: Request) -> Result<StatusCode, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    if !may_set(&s, &user) {
        return Err(denied(&user));
    }
    let b: Saved = json_body(body, 4096).await?;
    if b.disk_warn
        .is_some_and(|n| !(GB..=1_000_000 * GB).contains(&n))
    {
        return Err(ApiError::BadRequest(
            "Pick a limit of 1 GB or more, or turn the warning off.".into(),
        ));
    }
    blocking(move || {
        s.limit.set(b.disk_warn)?;
        tracing::info!(limit = %b.disk_warn.map_or("off".into(), gb), user = crate::log::who(&user), "disk warning changed");
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

fn gb(n: u64) -> String {
    format!("{:.1} GB", n as f64 / GB as f64)
}

/// Look every 10 minutes and say it in the log.
pub fn watch(limit: std::sync::Arc<Limit>, volumes: Vec<(String, PathBuf)>) {
    std::thread::Builder::new()
        .name("disk".into())
        .spawn(move || {
            let mut low = HashSet::new();
            loop {
                let disks = sysinfo::Disks::new_with_refreshed_list();
                for (name, root) in &volumes {
                    let Some((free, _)) = disk_space(&disks, root) else {
                        continue;
                    };
                    if !limit.is_low(free) {
                        if low.remove(root) {
                            tracing::info!(volume = %name, free = %gb(free), "enough free space again");
                        }
                    } else if low.insert(root.clone()) {
                        tracing::warn!(volume = %name, free = %gb(free), "disk is nearly full");
                    }
                }
                std::thread::sleep(Duration::from_secs(600));
            }
        })
        .expect("disk thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_is_kept_and_a_broken_file_is_not_the_end() {
        let d = tempfile::tempdir().unwrap();
        let l = Limit::load(Some(d.path()));
        assert!(l.is_low(10 * GB - 1) && !l.is_low(10 * GB));
        l.set(Some(50 * GB)).unwrap();
        assert!(Limit::load(Some(d.path())).is_low(49 * GB));
        l.set(None).unwrap();
        let off = Limit::load(Some(d.path()));
        assert!(!off.is_low(0) && off.get().is_none());
        std::fs::write(d.path().join("settings.json"), "{").unwrap();
        assert_eq!(Limit::load(Some(d.path())).get(), DEFAULT);
        assert_eq!(Limit::load(None).get(), DEFAULT);
    }
}
