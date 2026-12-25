//! Filename search across volumes.
//!
//! - In memory: each volume is walked at startup (in the background), then kept fresh by a file watcher.
//!   A slow full rescan (every 15 min) catches what a watcher can miss (network drives, overflowed event queues).
//! - Skips dotfiles/dotfolders (so `.trash`), symlinks, and folders another volume is mounted over.
//! - Results are filtered per user: only volumes they can read.
//! - Filters: kind of file (by extension), size and date, with or without words.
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
use crate::{
    error::ApiError,
    vfs::{Vfs, below},
};

#[derive(Clone)]
struct Item {
    lower: String,
    dir: bool,
    size: u64,
    modified: Option<u64>,
    /// When it got here (Unix ms): uploads and copies keep the date the file was changed, so that says nothing.
    added: Option<u64>,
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
        rel.split('/').any(hidden) || self.shadow.iter().any(|s| below(s, rel).is_some())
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
        modified: ms(m.modified()),
        added: arrived(m),
    }
}

fn ms(t: std::io::Result<std::time::SystemTime>) -> Option<u64> {
    t.ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
}

/// When the file was made on this disk. Disks that don't keep it: when anything about it last changed.
fn arrived(m: &std::fs::Metadata) -> Option<u64> {
    let made = ms(m.created()).filter(|t| *t > 0);
    #[cfg(unix)]
    let made = made.or_else(|| {
        use std::os::unix::fs::MetadataExt;
        u64::try_from(m.ctime()).ok().map(|s| s * 1000)
    });
    made
}

/// On disk: volume root → (relative path → (is dir, size, modified ms, added ms)).
type Saved = BTreeMap<String, BTreeMap<String, (bool, u64, Option<u64>, Option<u64>)>>;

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
                    .map(|(k, &(dir, size, modified, added))| {
                        (
                            k.clone(),
                            Item {
                                lower: k.to_lowercase(),
                                dir,
                                size,
                                modified,
                                added,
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
                    .map(|(k, i)| (k.clone(), (i.dir, i.size, i.modified, i.added)))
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
                    .filter_map(|(u, _)| below(url, u))
                    .filter(|u| !u.is_empty())
                    .map(String::from)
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
                        tracing::warn!(root = %crate::log::path(&v.root), error = %e, "can't watch for changes; search updates every 15 min");
                    }
                }
                *self._watcher.lock().expect("lock") = Some(w);
            }
            Err(e) => tracing::warn!(error = %e, "no file watcher; search updates every 15 min"),
        }
    }

    /// How many files these volumes hold, and how many of them arrived at or after `since`. None: still counting.
    pub fn tally(&self, urls: &[&str], since: u64) -> Option<(u64, u64)> {
        if !self.ready.load(Ordering::Acquire) {
            return None;
        }
        let mut n = (0, 0);
        for v in self.vols.iter().filter(|v| urls.contains(&v.url.as_str())) {
            for it in v.items.read().expect("lock").values().filter(|i| !i.dir) {
                n.0 += 1;
                n.1 += u64::from(it.added.is_some_and(|t| t >= since));
            }
        }
        Some(n)
    }

    /// Wait until the first walk is done (tests).
    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    /// Every file of one volume, if this person can read it.
    pub(crate) fn volume(
        &self,
        s: &AppState,
        user: Option<&str>,
        url: &str,
    ) -> Vec<crate::dupes::Candidate> {
        let mut all = self.files(s, user, url);
        all.retain(|c| {
            s.vfs
                .locate(&c.copy.path)
                .is_some_and(|(vol, _)| vol.url == url)
        });
        all
    }

    /// Every file this person can read at or under the folder `dir` ("" = everywhere).
    pub(crate) fn files(
        &self,
        s: &AppState,
        user: Option<&str>,
        dir: &str,
    ) -> Vec<crate::dupes::Candidate> {
        let mut out = Vec::new();
        for v in &self.vols {
            let Some((vol, _)) = s.vfs.locate(&v.url).filter(|(vol, _)| vol.url == v.url) else {
                continue;
            };
            let p = vol.access.perms_for(user, &s.auth.groups);
            if !p.read {
                continue;
            }
            for (rel, it) in v.items.read().expect("lock").iter().filter(|x| !x.1.dir) {
                let path = if v.url.is_empty() {
                    rel.clone()
                } else {
                    format!("{}/{rel}", v.url)
                };
                if !dir.is_empty() && below(dir, &path).is_none() {
                    continue;
                }
                out.push(crate::dupes::Candidate {
                    copy: crate::dupes::Copy {
                        path,
                        modified: it.modified,
                        can_delete: p.delete,
                    },
                    abs: v.root.join(rel),
                    size: it.size,
                    added: it.added,
                });
            }
        }
        out
    }

    pub fn wait_ready(&self) {
        while !self.ready.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[derive(Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    q: String,
    /// "dir", "file", or extensions separated by commas ("jpg,png"). `-` in front means everything but those.
    #[serde(default)]
    ext: String,
    /// Bytes.
    min: Option<u64>,
    max: Option<u64>,
    /// Changed at or after this (Unix ms).
    after: Option<u64>,
    /// "size" (biggest first) or "new" (newest first); otherwise the best match first.
    #[serde(default)]
    sort: String,
}

enum Only {
    Any,
    Dirs,
    Files,
    Ext(Vec<String>),
    NotExt(Vec<String>),
}

impl SearchQuery {
    fn only(&self) -> Only {
        let list = |s: &str| {
            s.split(',')
                .filter(|e| !e.is_empty())
                .map(|e| format!(".{}", e.to_lowercase()))
                .collect()
        };
        match self.ext.as_str() {
            "" if self.min.is_some() || self.max.is_some() || self.sort == "size" => Only::Files,
            "" => Only::Any,
            "dir" => Only::Dirs,
            "file" => Only::Files,
            e => match e.strip_prefix('-') {
                Some(rest) => Only::NotExt(list(rest)),
                None => Only::Ext(list(e)),
            },
        }
    }

    /// Nothing asked: an empty answer, not the whole disk.
    fn idle(&self) -> bool {
        self.ext.is_empty()
            && self.min.is_none()
            && self.max.is_none()
            && self.after.is_none()
            && self.sort.is_empty()
    }

    fn keeps(&self, only: &Only, it: &Item) -> bool {
        let ends = |l: &[String]| l.iter().any(|e| it.lower.ends_with(e.as_str()));
        (match only {
            Only::Any => true,
            Only::Dirs => it.dir,
            Only::Files => !it.dir,
            Only::Ext(l) => !it.dir && ends(l),
            Only::NotExt(l) => !it.dir && !ends(l),
        }) && self.min.is_none_or(|n| it.size >= n)
            && self.max.is_none_or(|n| it.size <= n)
            && self
                .after
                .is_none_or(|t| it.modified.is_some_and(|m| m >= t))
    }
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

/// Names that match, start with the word, lie high up and are short come first.
fn score(words: &[String], rel: &str, it: &Item) -> u64 {
    let name = it.lower.rsplit('/').next().unwrap_or(&it.lower);
    let in_name = words.iter().filter(|w| name.contains(w.as_str())).count();
    let starts = words.first().is_some_and(|w| name.starts_with(w.as_str()));
    ((words.len() - in_name) * 1000
        + usize::from(!starts) * 500
        + rel.matches('/').count() * 10
        + name.len().min(9)) as u64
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
    if (words.is_empty() && q.idle()) || q.q.len() > 200 || q.ext.len() > 2000 {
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
        let only = q.only();
        let vols: Vec<_> = readable
            .into_iter()
            .map(|i| (&idx.vols[i], idx.vols[i].items.read().expect("lock")))
            .collect();
        // (rank, volume, path in it, item): the lowest rank comes first.
        let mut found: Vec<(u64, &str, &str, &Item)> = Vec::new();
        for (v, items) in &vols {
            let vurl = v.url.to_lowercase();
            for (rel, it) in items.iter() {
                if !q.keeps(&only, it)
                    || !words
                        .iter()
                        .all(|w| it.lower.contains(w.as_str()) || vurl.contains(w.as_str()))
                {
                    continue;
                }
                let rank = match q.sort.as_str() {
                    "size" => u64::MAX - it.size,
                    "new" => u64::MAX - it.modified.unwrap_or(0),
                    // Without words there is no best match: newest first.
                    _ if words.is_empty() => u64::MAX - it.modified.unwrap_or(0),
                    _ => score(&words, rel, it),
                };
                found.push((rank, &v.url, rel, it));
            }
        }
        let count = found.len();
        let order = |a: &(u64, &str, &str, &Item), b: &(u64, &str, &str, &Item)| {
            (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2))
        };
        // "All pictures" can be a lot: only the ones that are sent need sorting.
        if count > MAX_RESULTS {
            found.select_nth_unstable_by(MAX_RESULTS, order);
            found.truncate(MAX_RESULTS);
        }
        found.sort_by(order);
        let hits: Vec<Hit> = found
            .into_iter()
            .map(|(_, url, rel, it)| Hit {
                name: rel.rsplit('/').next().unwrap_or(rel).to_string(),
                path: if url.is_empty() {
                    rel.to_string()
                } else {
                    format!("{url}/{rel}")
                },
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
