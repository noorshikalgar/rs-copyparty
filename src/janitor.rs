//! Housekeeping, a minute after start and then every 6 hours:
//! - Trash older than 30 days is deleted for good (`<volume>/.trash/<ms>-<rand>`).
//! - Pieces of uploads nobody touched for 2 days are deleted (`.<name>.<id8>.part`), and the same for moves
//!   between disks that were cut off.

use std::{
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const TRASH_DAYS: u64 = 30;
const PART_HOURS: u64 = 48;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `.name.0123abcd.part`
fn is_part(name: &str) -> bool {
    let Some(stem) = name.strip_prefix('.').and_then(|n| n.strip_suffix(".part")) else {
        return false;
    };
    stem.rsplit_once('.').is_some_and(|(n, id)| {
        !n.is_empty() && id.len() == 8 && id.bytes().all(|c| c.is_ascii_hexdigit())
    })
}

/// Clean one volume. Returns (trash slots removed, part files removed).
pub fn sweep(root: &Path, now: u64) -> (usize, usize) {
    let mut trash = 0;
    if let Ok(rd) = std::fs::read_dir(root.join(".trash")) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let born = name.split('-').next().and_then(|ms| ms.parse::<u64>().ok());
            if born.is_some_and(|b| now.saturating_sub(b) > TRASH_DAYS * 86_400_000)
                && std::fs::remove_dir_all(e.path()).is_ok()
            {
                trash += 1;
            }
        }
    }
    let mut parts = 0;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            // Folders too: a move from another disk that was cut off (`.move.<id8>.part`).
            if ft.is_dir() && !is_part(&name) {
                if name != ".trash" {
                    stack.push(e.path());
                }
            } else if !ft.is_symlink() && is_part(&name) {
                let old = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .is_some_and(|t| {
                        now.saturating_sub(t.as_millis() as u64) > PART_HOURS * 3_600_000
                    });
                let gone = |p: &Path| {
                    if ft.is_dir() {
                        std::fs::remove_dir_all(p).is_ok()
                    } else {
                        std::fs::remove_file(p).is_ok()
                    }
                };
                if old && gone(&e.path()) {
                    parts += 1;
                }
            }
        }
    }
    (trash, parts)
}

pub fn start(roots: Vec<std::path::PathBuf>) {
    std::thread::Builder::new()
        .name("janitor".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_secs(60));
            loop {
                for r in &roots {
                    let (t, p) = sweep(r, now_ms());
                    if t + p > 0 {
                        tracing::info!(volume = %crate::log::path(r), trash = t, parts = p, "cleaned up old trash and unfinished uploads");
                    }
                }
                std::thread::sleep(Duration::from_secs(6 * 3600));
            }
        })
        .expect("janitor thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_old_trash_and_stale_parts_only() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        let now = now_ms();
        let old = now - 31 * 86_400_000;
        std::fs::create_dir_all(r.join(format!(".trash/{old}-aabbccdd/x"))).unwrap();
        std::fs::create_dir_all(r.join(format!(".trash/{now}-aabbccdd"))).unwrap();
        std::fs::create_dir_all(r.join("a")).unwrap();
        std::fs::write(r.join("a/.big.bin.0123abcd.part"), "x").unwrap();
        std::fs::write(r.join("a/.env"), "keep").unwrap();
        std::fs::write(r.join("a/notes.part"), "keep").unwrap();
        // Fresh part: kept. Pretend we're 3 days later: removed.
        assert_eq!(sweep(r, now), (1, 0));
        std::fs::create_dir_all(r.join("a/.move.0123abcd.part/Sub")).unwrap();
        assert_eq!(sweep(r, now), (0, 0));
        assert_eq!(sweep(r, now + 3 * 86_400_000), (0, 2));
        assert!(!r.join("a/.move.0123abcd.part").exists());
        assert!(r.join("a/.env").exists() && r.join("a/notes.part").exists());
        assert!(r.join(format!(".trash/{now}-aabbccdd")).exists());
        assert!(is_part(".x.12345678.part") && !is_part(".x.part") && !is_part("x.12345678.part"));
    }
}
