//! Filename search across volumes.
//!
//! - In memory: each volume is walked at startup (in the background), then kept fresh by a file watcher.
//!   A slow full rescan (every 15 min) catches what a watcher can miss (network drives, overflowed event queues).
//! - Skips dotfiles/dotfolders (so `.trash`), symlinks, and folders another volume is mounted over.
//! - Results are filtered per user: only volumes they can read.
//! - Matching: every word of the query must appear in the path (case-insensitive); names that match rank first.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, UNIX_EPOCH},
};

use axum::{
    Json,
    extract::{Query, Request, State},
};
use serde::{Deserialize, Serialize};

use super::{AppState, identify};
use crate::{error::ApiError, vfs::Vfs};

#[derive(Clone)]
struct Item {
    lower: String,
    dir: bool,
    size: u64,
    modified: Option<u64>,
}

struct VolIndex {
    /// Volume URL ("" = root).
    url: String,
    root: PathBuf,
    /// Paths (relative to the root) other volumes are mounted over: hidden here.
    shadow: Vec<String>,
    items: RwLock<BTreeMap<String, Item>>,
}

pub struct Index {
    vols: Vec<VolIndex>,
    /// `<state>/search.json`: the last full walk, so a restart is searchable at once (then walked again).
    file: Option<PathBuf>,
    ready: AtomicBool,
    _watcher: Mutex<Option<notify::RecommendedWatcher>>,
}

const RESCAN: Duration = Duration::from_secs(15 * 60);
const MAX_RESULTS: usize = 200;

fn hidden(name: &str) -> bool {
    name.starts_with('.')
}

impl VolIndex {
    fn excluded(&self, rel: &str) -> bool {
        rel.split('/').any(hidden)
            || self
                .shadow
                .iter()
                .any(|s| rel == s || rel.starts_with(&format!("{s}/")))
    }

    fn rel_of(&self, abs: &Path) -> Option<String> {
        let r = abs.strip_prefix(&self.root).ok()?;
        let s = r.to_string_lossy().replace('\\', "/");
        (!s.is_empty()).then_some(s)
    }

    /// Walk `start` (absolute, inside the root) and return what's under it.
    fn walk(&self, start: &Path, out: &mut BTreeMap<String, Item>) {
        let mut stack = vec![start.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if hidden(&name) {
                    continue;
                }
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_symlink() {
                    continue;
                }
                let p = e.path();
                let Some(rel) = self.rel_of(&p) else { continue };
                if self.excluded(&rel) {
                    continue;
                }
                let Ok(m) = e.metadata() else { continue };
                if ft.is_dir() {
                    stack.push(p);
                }
                out.insert(rel.clone(), item(&rel, &m));
            }
        }
    }

    fn rescan(&self) {
        let mut fresh = BTreeMap::new();
        self.walk(&self.root, &mut fresh);
        *self.items.write().expect("lock") = fresh;
    }

    /// A watcher said something changed at `abs`: look again.
    fn touch(&self, abs: &Path) {
        let Some(rel) = self.rel_of(abs) else { return };
        if self.excluded(&rel) {
            return;
        }
        let meta = std::fs::symlink_metadata(abs)
            .ok()
            .filter(|m| !m.file_type().is_symlink());
        let mut items = self.items.write().expect("lock");
        // Drop it and anything under it, then add back what is there now.
        let prefix = format!("{rel}/");
        let gone: Vec<String> = items
            .range(rel.clone()..)
            .take_while(|(k, _)| *k == &rel || k.starts_with(&prefix))
            .map(|(k, _)| k.clone())
            .collect();
        for k in gone {
            items.remove(&k);
        }
        if let Some(m) = meta {
            items.insert(rel.clone(), item(&rel, &m));
            if m.is_dir() {
                let mut sub = BTreeMap::new();
                drop(items);
                self.walk(abs, &mut sub);
                self.items.write().expect("lock").extend(sub);
            }
        }
    }
}

fn item(rel: &str, m: &std::fs::Metadata) -> Item {
    Item {
        lower: rel.to_lowercase(),
        dir: m.is_dir(),
        size: if m.is_dir() { 0 } else { m.len() },
        modified: m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64),
    }
}

/// On disk: volume root → (relative path → (is dir, size, modified ms)).
type Saved = BTreeMap<String, BTreeMap<String, (bool, u64, Option<u64>)>>;

impl Index {
    fn load_saved(&self) -> bool {
        let Some(saved) = self
            .file
            .as_ref()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice::<Saved>(&b).ok())
        else {
            return false;
        };
        let mut any = false;
        for v in &self.vols {
            if let Some(items) = saved.get(&v.root.display().to_string()) {
                let map = items
                    .iter()
                    .filter(|(k, _)| !v.excluded(k))
                    .map(|(k, &(dir, size, modified))| {
                        (
                            k.clone(),
                            Item {
                                lower: k.to_lowercase(),
                                dir,
                                size,
                                modified,
                            },
                        )
                    })
                    .collect();
                *v.items.write().expect("lock") = map;
                any = true;
            }
        }
        any
    }

    fn save(&self) {
        let Some(f) = &self.file else { return };
        let saved: Saved = self
            .vols
            .iter()
            .map(|v| {
                let items = v
                    .items
                    .read()
                    .expect("lock")
                    .iter()
                    .map(|(k, i)| (k.clone(), (i.dir, i.size, i.modified)))
                    .collect();
                (v.root.display().to_string(), items)
            })
            .collect();
        let tmp = f.with_extension("json.tmp");
        let res = serde_json::to_vec(&saved)
            .map_err(std::io::Error::other)
            .and_then(|b| std::fs::write(&tmp, b))
            .and_then(|_| std::fs::rename(&tmp, f));
        if let Err(e) = res {
            tracing::warn!(error = %e, "could not save the search index");
        }
    }

    /// Build the index in the background and start watching. `watch` is off in tests.
    /// With a state folder, the last saved index is used until the first walk finishes.
    pub fn start(vfs: &Vfs, watch: bool, state: Option<&Path>) -> Arc<Index> {
        let all: Vec<_> = vfs
            .volumes()
            .map(|v| (v.url.clone(), v.root.clone()))
            .collect();
        let vols = all
            .iter()
            .map(|(url, root)| {
                // Other volumes whose URL sits below this one hide the folder they're mounted at.
                let shadow = all
                    .iter()
                    .filter_map(|(u, _)| {
                        if u == url {
                            return None;
                        }
                        if url.is_empty() {
                            Some(u.clone())
                        } else {
                            u.strip_prefix(&format!("{url}/")).map(String::from)
                        }
                    })
                    .collect();
                VolIndex {
                    url: url.clone(),
                    root: root.clone(),
                    shadow,
                    items: RwLock::default(),
                }
            })
            .collect();
        let idx = Arc::new(Index {
            vols,
            file: state.map(|d| d.join("search.json")),
            ready: AtomicBool::new(false),
            _watcher: Mutex::new(None),
        });

        if idx.load_saved() {
            idx.ready.store(true, Ordering::Release);
            tracing::info!(
                "search ready from the saved index; checking the disk again in the background"
            );
        }
        let me = idx.clone();
        std::thread::Builder::new()
            .name("index".into())
            .spawn(move || {
                let t = std::time::Instant::now();
                for v in &me.vols {
                    v.rescan();
                }
                me.ready.store(true, Ordering::Release);
                me.save();
                let n: usize = me
                    .vols
                    .iter()
                    .map(|v| v.items.read().expect("lock").len())
                    .sum();
                tracing::info!(
                    items = n,
                    ms = t.elapsed().as_millis() as u64,
                    "search index ready"
                );
                if !watch {
                    return;
                }
                loop {
                    std::thread::sleep(RESCAN);
                    for v in &me.vols {
                        v.rescan();
                    }
                    me.save();
                }
            })
            .expect("index thread");
        if watch {
            idx.watch();
        }
        idx
    }

    fn watch(self: &Arc<Self>) {
        use notify::{RecursiveMode, Watcher};
        let me = Arc::downgrade(self);
        let handler = move |res: notify::Result<notify::Event>| {
            let (Ok(ev), Some(me)) = (res, me.upgrade()) else {
                return;
            };
            if ev.kind.is_access() {
                return;
            }
            for p in &ev.paths {
                // The deepest root holding the path owns it.
                if let Some(v) = me
                    .vols
                    .iter()
                    .filter(|v| p.starts_with(&v.root))
                    .max_by_key(|v| v.root.as_os_str().len())
                {
                    v.touch(p);
                }
            }
        };
        match notify::recommended_watcher(handler) {
            Ok(mut w) => {
                for v in &self.vols {
                    if let Err(e) = w.watch(&v.root, RecursiveMode::Recursive) {
                        tracing::warn!(root = %v.root.display(), error = %e, "can't watch for changes; search updates every 15 min");
                    }
                }
                *self._watcher.lock().expect("lock") = Some(w);
            }
            Err(e) => tracing::warn!(error = %e, "no file watcher; search updates every 15 min"),
        }
    }

    /// Wait until the first walk is done (tests).
    pub fn wait_ready(&self) {
        while !self.ready.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[derive(Deserialize)]
pub struct SearchQuery {
    q: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Hit {
    /// URL path of the item.
    pub path: String,
    pub name: String,
    pub kind: crate::Kind,
    pub size: u64,
    pub modified: Option<u64>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Results {
    pub hits: Vec<Hit>,
    /// More matched than were sent.
    pub more: bool,
    /// The first walk isn't finished: results may be missing.
    pub indexing: bool,
}

pub async fn search(
    State(s): State<AppState>,
    Query(q): Query<SearchQuery>,
    req: Request,
) -> Result<Json<Results>, ApiError> {
    let (parts, _) = req.into_parts();
    let user = identify(&s, &parts)?;
    let words: Vec<String> =
        q.q.to_lowercase()
            .split_whitespace()
            .map(String::from)
            .collect();
    if words.is_empty() || q.q.len() > 200 {
        return Ok(Json(Results {
            hits: vec![],
            more: false,
            indexing: !s.index.ready.load(Ordering::Acquire),
        }));
    }
    let readable: Vec<usize> = s
        .index
        .vols
        .iter()
        .enumerate()
        .filter(|(_, v)| {
            s.vfs.locate(&v.url).is_some_and(|(vol, _)| {
                vol.url == v.url && vol.access.perms_for(user.as_deref(), &s.auth.groups).read
            })
        })
        .map(|(i, _)| i)
        .collect();
    let idx = s.index.clone();
    let (hits, more) = tokio::task::spawn_blocking(move || {
        // (score, path, item): lower score ranks first.
        let mut found: Vec<(u32, String, Item)> = Vec::new();
        let mut count = 0usize;
        for i in readable {
            let v = &idx.vols[i];
            let vurl = v.url.to_lowercase();
            let items = v.items.read().expect("lock");
            for (rel, it) in items.iter() {
                if !words
                    .iter()
                    .all(|w| it.lower.contains(w.as_str()) || vurl.contains(w.as_str()))
                {
                    continue;
                }
                count += 1;
                let name = it.lower.rsplit('/').next().unwrap_or(&it.lower);
                let in_name = words.iter().filter(|w| name.contains(w.as_str())).count() as u32;
                let starts = u32::from(name.starts_with(words[0].as_str()));
                let score = (words.len() as u32 - in_name) * 1000
                    + (1 - starts) * 500
                    + (rel.matches('/').count() as u32) * 10
                    + (name.len() as u32).min(9);
                found.push((
                    score,
                    if v.url.is_empty() {
                        rel.clone()
                    } else {
                        format!("{}/{rel}", v.url)
                    },
                    it.clone(),
                ));
            }
        }
        found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let hits: Vec<Hit> = found
            .into_iter()
            .take(MAX_RESULTS)
            .map(|(_, path, it)| Hit {
                name: path.rsplit('/').next().unwrap_or(&path).to_string(),
                path,
                kind: if it.dir {
                    crate::Kind::Dir
                } else {
                    crate::Kind::File
                },
                size: it.size,
                modified: it.modified,
            })
            .collect();
        (hits, count > MAX_RESULTS)
    })
    .await
    .map_err(|e| ApiError::Io(std::io::Error::other(e)))?;
    Ok(Json(Results {
        hits,
        more,
        indexing: !s.index.ready.load(Ordering::Acquire),
    }))
}
