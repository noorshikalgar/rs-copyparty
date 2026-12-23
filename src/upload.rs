//! Resumable uploads, up2k-style (see docs/study/copyparty.md), with BLAKE3.
//!
//! 1. Handshake: the browser hashes each chunk and sends {dir, name, size, lmod, hashes}.
//!    The server answers {id, name, chunk, need}: the chunks it still needs. Asking again with the
//!    same file (after a reload or a dropped connection) resumes: only missing chunks are listed.
//! 2. Chunks: PUT /api/up/{id}/{i}. Each is checked against its hash, then written at its offset
//!    into a hidden `.part` file next to the target.
//! 3. When the last chunk lands, the part file is renamed into place and gets the original date.
//!
//! A name that is taken gets " (1)", " (2)"… so an upload never overwrites anything.
//! If the folder already holds a file with the same bytes (same size, same chunk hashes), the upload is skipped
//! and the reply says `dup` with that file's name: dropping a folder again only sends what is new.
//!
//! Unfinished uploads are kept in `<state>/uploads.json`, so after a server restart the browser carries on
//! (same id, only the missing chunks). An entry whose `.part` file is gone (janitor, manual delete) is dropped.

use std::{
    collections::HashMap,
    io::{Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::error::ApiError;

pub const MIB: u64 = 1024 * 1024;
pub const MAX_CHUNK: u64 = 32 * MIB;

/// 1 MiB chunks, doubled until a file has at most 256 of them, capped at 32 MiB.
/// The browser uses the same rule (web/src/lib/upload.ts).
pub fn chunk_size(size: u64) -> u64 {
    let mut c = MIB;
    while size.div_ceil(c) > 256 && c < MAX_CHUNK {
        c *= 2;
    }
    c
}

/// A file name we are willing to create: one plain segment, no dot prefix, nothing Windows refuses.
pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 255
        && !n.starts_with('.')
        && !n.ends_with(['.', ' '])
        && !n
            .chars()
            .any(|c| c.is_control() || "/\\<>:\"|?*".contains(c))
}

#[derive(Deserialize)]
pub struct Handshake {
    pub dir: String,
    pub name: String,
    pub size: u64,
    /// Last-modified, Unix ms.
    pub lmod: Option<u64>,
    /// BLAKE3 hex of each chunk.
    pub hashes: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct HandshakeReply {
    pub id: String,
    /// Final name (may differ from the asked name if it was taken).
    pub name: String,
    pub chunk: u64,
    /// Chunk indexes still needed. Empty: the file is already complete.
    pub need: Vec<usize>,
    /// The same file (same bytes) is already in this folder as `name`: nothing was sent or written.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dup: bool,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ChunkReply {
    pub done: bool,
    pub name: String,
}

#[derive(Serialize, Deserialize)]
struct Up {
    owner: Option<String>,
    dir: PathBuf,
    asked: String,
    name: String,
    size: u64,
    chunk: u64,
    lmod: Option<u64>,
    hashes: Vec<String>,
    got: Vec<bool>,
    part: PathBuf,
}

#[derive(Default)]
pub struct Uploads {
    map: Mutex<HashMap<String, Up>>,
    file: Option<PathBuf>,
}

fn token() -> String {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).expect("OS random source");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A visible file in `dir` with exactly these bytes. Only files of the same size are read (the asked name first),
/// and reading stops at the first chunk that differs, so this is cheap unless the file really is there.
fn same_file(dir: &Path, want: &str, size: u64, chunk: u64, hashes: &[String]) -> Option<String> {
    use std::io::Read;
    let mut cands: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.metadata().is_ok_and(|m| m.is_file() && m.len() == size))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    cands.sort_by_key(|n| n != want);
    let mut buf = vec![0u8; chunk as usize];
    'next: for name in cands.into_iter().take(8) {
        let Ok(mut f) = std::fs::File::open(dir.join(&name)) else {
            continue;
        };
        for want_hash in hashes {
            let mut n = 0;
            while n < buf.len() {
                match f.read(&mut buf[n..]) {
                    Ok(0) => break,
                    Ok(k) => n += k,
                    Err(_) => continue 'next,
                }
            }
            if blake3::hash(&buf[..n]).to_hex().as_str() != want_hash {
                continue 'next;
            }
        }
        return Some(name);
    }
    None
}

/// "photo.jpg" → "photo (1).jpg", skipping names on disk and names other uploads have reserved.
pub fn free_name(dir: &Path, want: &str, reserved: &[&str]) -> String {
    let taken = |n: &str| dir.join(n).exists() || reserved.contains(&n);
    if !taken(want) {
        return want.to_string();
    }
    let (stem, ext) = match want.rfind('.') {
        Some(i) if i > 0 => (&want[..i], &want[i..]),
        _ => (want, ""),
    };
    (1..)
        .map(|k| format!("{stem} ({k}){ext}"))
        .find(|n| !taken(n))
        .expect("a free name")
}

fn finish(part: &Path, dir: &Path, name: &str, lmod: Option<u64>) -> std::io::Result<String> {
    let f = std::fs::OpenOptions::new().write(true).open(part)?;
    f.sync_all()?;
    if let Some(ms) = lmod {
        let _ = f.set_modified(UNIX_EPOCH + Duration::from_millis(ms));
    }
    drop(f);
    // Someone may have created the same name while we uploaded: never overwrite.
    let name = free_name(dir, name, &[]);
    std::fs::rename(part, dir.join(&name))?;
    Ok(name)
}

impl Uploads {
    /// Unfinished uploads from the last run (none without a state folder).
    pub fn load(dir: Option<&Path>) -> Uploads {
        let file = dir.map(|d| d.join("uploads.json"));
        let mut map: HashMap<String, Up> = file
            .as_ref()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        map.retain(|_, u| u.part.is_file() && u.got.len() == u.hashes.len());
        if !map.is_empty() {
            tracing::info!(
                count = map.len(),
                "unfinished uploads kept from the last run"
            );
        }
        let up = Uploads {
            map: Mutex::new(map),
            file,
        };
        up.save(&up.map.lock().unwrap());
        up
    }

    /// Write the unfinished list (tmp + rename). Called with the map locked, so writes never reorder.
    fn save(&self, map: &HashMap<String, Up>) {
        let Some(f) = &self.file else { return };
        let tmp = f.with_extension("json.tmp");
        let res = serde_json::to_vec(map)
            .map_err(std::io::Error::other)
            .and_then(|b| std::fs::write(&tmp, b))
            .and_then(|_| std::fs::rename(&tmp, f));
        if let Err(e) = res {
            tracing::warn!(error = %e, "could not save the upload list");
        }
    }

    /// Start or resume. `dir` is the canonical target folder, already permission-checked.
    pub fn handshake(
        &self,
        owner: Option<String>,
        dir: PathBuf,
        h: Handshake,
        free: Option<u64>,
        can_read: bool,
    ) -> Result<HandshakeReply, ApiError> {
        if !valid_name(&h.name) {
            return Err(ApiError::BadName);
        }
        let chunk = chunk_size(h.size);
        if h.hashes.len() as u64 != h.size.div_ceil(chunk)
            || h.hashes
                .iter()
                .any(|x| x.len() != 64 || !x.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err(ApiError::BadRequest(
                "Chunk hashes don’t match the file size.".into(),
            ));
        }
        if can_read
            && h.size > 0
            && let Some(name) = same_file(&dir, &h.name, h.size, chunk, &h.hashes)
        {
            return Ok(HandshakeReply {
                id: String::new(),
                name,
                chunk,
                need: vec![],
                dup: true,
            });
        }
        let mut map = self.map.lock().unwrap();
        if let Some((id, up)) = map.iter().find(|(_, u)| {
            u.owner == owner
                && u.dir == dir
                && u.asked == h.name
                && u.size == h.size
                && u.hashes == h.hashes
        }) {
            let need = up
                .got
                .iter()
                .enumerate()
                .filter(|(_, g)| !**g)
                .map(|(i, _)| i)
                .collect();
            return Ok(HandshakeReply {
                id: id.clone(),
                name: up.name.clone(),
                chunk,
                need,
                dup: false,
            });
        }
        if free.is_some_and(|f| f < h.size) {
            return Err(ApiError::NoSpace);
        }
        let reserved: Vec<&str> = map
            .values()
            .filter(|u| u.dir == dir)
            .map(|u| u.name.as_str())
            .collect();
        let name = free_name(&dir, &h.name, &reserved);
        let id = token();
        let part = dir.join(format!(".{name}.{}.part", &id[..8]));

        if h.size == 0 {
            std::fs::File::create(&part)?;
            let name = finish(&part, &dir, &name, h.lmod)?;
            return Ok(HandshakeReply {
                id,
                name,
                chunk,
                need: vec![],
                dup: false,
            });
        }
        let f = std::fs::File::create(&part)?;
        f.set_len(h.size)?;
        let n = h.hashes.len();
        map.insert(
            id.clone(),
            Up {
                owner,
                dir,
                asked: h.name,
                name: name.clone(),
                size: h.size,
                chunk,
                lmod: h.lmod,
                hashes: h.hashes,
                got: vec![false; n],
                part,
            },
        );
        self.save(&map);
        Ok(HandshakeReply {
            id,
            name,
            chunk,
            need: (0..n).collect(),
            dup: false,
        })
    }

    /// Store chunk `i`. Blocking file IO: call from spawn_blocking.
    pub fn chunk(
        &self,
        owner: &Option<String>,
        id: &str,
        i: usize,
        data: &[u8],
    ) -> Result<ChunkReply, ApiError> {
        let (part, offset, name) = {
            let map = self.map.lock().unwrap();
            let up = map
                .get(id)
                .filter(|u| &u.owner == owner)
                .ok_or(ApiError::UploadGone)?;
            let start = i as u64 * up.chunk;
            let want = up.chunk.min(up.size.saturating_sub(start));
            if i >= up.hashes.len() || data.len() as u64 != want {
                return Err(ApiError::BadRequest(
                    "That chunk has the wrong size.".into(),
                ));
            }
            if up.got[i] {
                return Ok(ChunkReply {
                    done: false,
                    name: up.name.clone(),
                });
            }
            if blake3::hash(data).to_hex().as_str() != up.hashes[i] {
                return Err(ApiError::HashMismatch);
            }
            (up.part.clone(), start, up.name.clone())
        };
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .open(&part)
            .map_err(|_| ApiError::UploadGone)?;
        f.seek(SeekFrom::Start(offset))?;
        f.write_all(data)?;
        drop(f);

        let done = {
            let mut map = self.map.lock().unwrap();
            let Some(up) = map.get_mut(id) else {
                return Err(ApiError::UploadGone);
            };
            up.got[i] = true;
            let done = if up.got.iter().all(|g| *g) {
                map.remove(id)
            } else {
                None
            };
            self.save(&map);
            done
        };
        match done {
            Some(up) => {
                let name = finish(&up.part, &up.dir, &up.name, up.lmod)?;
                tracing::info!(file = %crate::log::path(&up.dir.join(&name)), user = crate::log::who(&up.owner), "uploaded");
                Ok(ChunkReply { done: true, name })
            }
            None => Ok(ChunkReply { done: false, name }),
        }
    }

    pub fn cancel(&self, owner: &Option<String>, id: &str) {
        let up = {
            let mut map = self.map.lock().unwrap();
            match map.get(id) {
                Some(u) if &u.owner == owner => {
                    let up = map.remove(id);
                    self.save(&map);
                    up
                }
                _ => None,
            }
        };
        if let Some(up) = up {
            let _ = std::fs::remove_file(up.part);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_sizes_grow_and_cap() {
        assert_eq!(chunk_size(0), MIB);
        assert_eq!(chunk_size(256 * MIB), MIB);
        assert_eq!(chunk_size(256 * MIB + 1), 2 * MIB);
        assert_eq!(chunk_size(1 << 40), MAX_CHUNK);
    }

    #[test]
    fn names() {
        for bad in [
            "", ".env", "a/b", "a\\b", "con:", "x?", "trail.", "trail ", "\u{7}",
        ] {
            assert!(!valid_name(bad), "{bad:?}");
        }
        assert!(valid_name("ईद photo (1).jpg"));
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.txt"), "").unwrap();
        assert_eq!(free_name(d.path(), "a.txt", &[]), "a (1).txt");
        assert_eq!(free_name(d.path(), "a.txt", &["a (1).txt"]), "a (2).txt");
        assert_eq!(free_name(d.path(), "b", &[]), "b");
    }
}
