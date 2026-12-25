//! Moving to another disk: copy, check, then remove the original.
//!
//! A rename can't cross disks (or two mounts of one disk, as in Docker). The rules here: nothing half-finished is ever
//! visible, and the original goes only after a complete copy is in place.
//! 1. Copy to a hidden `.name.<id8>.part` in the target folder (the janitor removes it if the server dies here).
//! 2. Give the copy its real name.
//! 3. Hide the original, so nobody adds to it, and compare it with what was copied. Changed meanwhile = put it back.
//! 4. Remove the hidden original.
//!
//! Copying uses steps 1 and 2, and takes only what a person can see: no dot files, no links.

use std::{
    collections::HashMap,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant, SystemTime},
};

use tokio::task::JoinHandle;

use crate::{error::ApiError, upload::free_name};

#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    /// Somebody asked it to stop. Only work that changes nothing looks at this.
    pub stop: AtomicBool,
    /// When somebody last asked how far it is.
    asked: Mutex<Option<Instant>>,
    ended: OnceLock<Instant>,
}

impl Progress {
    /// Stopped, or nobody has been watching for a while (the page was closed).
    pub fn unwanted(&self) -> bool {
        self.stop.load(Relaxed)
            || self
                .asked
                .lock()
                .unwrap()
                .is_some_and(|t| t.elapsed() > Duration::from_secs(600))
    }
}

/// What a file or folder holds: path inside it, size and date. Two equal lists = nothing changed.
type Seen = Vec<(PathBuf, u64, Option<SystemTime>)>;

fn look(root: &Path) -> std::io::Result<Seen> {
    let mut out = Seen::new();
    let mut todo = vec![PathBuf::new()];
    while let Some(rel) = todo.pop() {
        let p = if rel.as_os_str().is_empty() {
            root.to_path_buf()
        } else {
            root.join(&rel)
        };
        let m = std::fs::symlink_metadata(&p)?;
        if m.is_dir() {
            for e in std::fs::read_dir(&p)? {
                todo.push(rel.join(e?.file_name()));
            }
            out.push((rel, 0, None));
        } else if m.is_file() || m.is_symlink() {
            out.push((rel, m.len(), m.modified().ok()));
        } else {
            return Err(std::io::Error::other(format!(
                "“{}” is not a normal file",
                p.display()
            )));
        }
    }
    out.sort();
    Ok(out)
}

fn copy_file(from: &Path, to: &Path, p: &Progress, sync: bool) -> std::io::Result<()> {
    let mut src = std::fs::File::open(from)?;
    let meta = src.metadata()?;
    let mut dst = std::fs::File::create_new(to)?;
    let mut buf = vec![0; 1 << 20];
    loop {
        let n = match src.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        dst.write_all(&buf[..n])?;
        p.done.fetch_add(n as u64, Relaxed);
    }
    // On the disk for real before the original may go.
    if sync {
        dst.sync_all()?;
    }
    if let Ok(m) = meta.modified() {
        let _ = dst.set_modified(m);
    }
    drop(dst);
    let _ = std::fs::set_permissions(to, meta.permissions());
    Ok(())
}

#[cfg(unix)]
fn copy_link(from: &Path, to: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(std::fs::read_link(from)?, to)
}
#[cfg(windows)]
fn copy_link(from: &Path, to: &Path) -> std::io::Result<()> {
    let target = std::fs::read_link(from)?;
    if from.is_dir() {
        std::os::windows::fs::symlink_dir(target, to)
    } else {
        std::os::windows::fs::symlink_file(target, to)
    }
}

/// A folder keeps its mode; a group handed down by the target folder (setgid) stays too.
fn copy_dir_mode(from: &Path, to: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let (Ok(a), Ok(b)) = (std::fs::metadata(from), std::fs::metadata(to)) {
            let mode = a.permissions().mode() | (b.permissions().mode() & 0o2000);
            let _ = std::fs::set_permissions(to, std::fs::Permissions::from_mode(mode));
        }
    }
    let _ = (from, to);
}

fn copy_tree(from: &Path, to: &Path, p: &Progress) -> std::io::Result<()> {
    let t = std::fs::symlink_metadata(from)?.file_type();
    if t.is_symlink() {
        copy_link(from, to)
    } else if t.is_dir() {
        std::fs::create_dir(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            copy_tree(&e.path(), &to.join(e.file_name()), p)?;
        }
        copy_dir_mode(from, to);
        Ok(())
    } else if t.is_file() {
        copy_file(from, to, p, true)
    } else {
        Err(std::io::Error::other(format!(
            "“{}” is not a normal file",
            from.display()
        )))
    }
}

pub(crate) fn remove(p: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
        // A link to a folder needs remove_dir on Windows.
        Ok(m) if m.is_symlink() => std::fs::remove_file(p).or_else(|_| std::fs::remove_dir(p)),
        Ok(_) => std::fs::remove_file(p),
        Err(e) => Err(e),
    }
}

/// Bytes a move would copy.
pub fn size(from: &Path) -> std::io::Result<u64> {
    Ok(look(from)?.iter().map(|x| x.1).sum())
}

fn unseen(e: &std::fs::DirEntry) -> bool {
    e.file_name().to_string_lossy().starts_with('.')
}

/// Bytes a copy would write.
pub fn seen_size(from: &Path) -> std::io::Result<u64> {
    let m = std::fs::symlink_metadata(from)?;
    if !m.is_dir() {
        return Ok(if m.is_file() { m.len() } else { 0 });
    }
    let mut n = 0;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        if !unseen(&e) {
            n += seen_size(&e.path())?;
        }
    }
    Ok(n)
}

fn copy_seen(from: &Path, to: &Path, p: &Progress) -> std::io::Result<()> {
    let t = std::fs::symlink_metadata(from)?.file_type();
    if t.is_dir() {
        std::fs::create_dir(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            if !unseen(&e) {
                copy_seen(&e.path(), &to.join(e.file_name()), p)?;
            }
        }
        copy_dir_mode(from, to);
    } else if t.is_file() {
        copy_file(from, to, p, false)?;
    }
    Ok(())
}

/// Copy `from` into the folder `dir`. Returns the name it got there. It shows up only once it is complete.
pub fn copy_into(from: &Path, dir: &Path, p: &Progress) -> Result<String, ApiError> {
    let want = from
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or(ApiError::BadPath)?;
    let tmp = dir.join(format!(".copy.{}.part", crate::ops::short_id()));
    let done = copy_seen(from, &tmp, p).and_then(|_| {
        let name = free_name(dir, &want, &[]);
        std::fs::rename(&tmp, dir.join(&name))?;
        Ok(name)
    });
    done.map_err(|e| {
        let _ = remove(&tmp);
        match e.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ApiError::NoSpace,
            _ => e.into(),
        }
    })
}

/// Move `from` into the folder `dir` on another disk. Returns the name it got there.
pub fn move_across(from: &Path, dir: &Path, p: &Progress) -> Result<String, ApiError> {
    move_across_then(from, dir, p, || {})
}

fn move_across_then(
    from: &Path,
    dir: &Path,
    p: &Progress,
    copied: impl FnOnce(),
) -> Result<String, ApiError> {
    let want = from
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or(ApiError::BadPath)?;
    let id = crate::ops::short_id();
    // Short, so a long name plus the extras still fits the disk's limit.
    let part = format!(".move.{id}.part");
    let hidden = from.with_file_name(format!(".move.{id}.from"));
    // Can the original be removed from its folder at all? Find out before copying gigabytes.
    std::fs::create_dir(&hidden)?;
    std::fs::remove_dir(&hidden)?;

    let tmp = dir.join(&part);
    let before = look(from)?;
    let copy = copy_tree(from, &tmp, p);
    if let Err(e) = copy {
        let _ = remove(&tmp);
        return Err(match e.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => ApiError::NoSpace,
            _ => e.into(),
        });
    }
    let name = free_name(dir, &want, &[]);
    let dest = dir.join(&name);
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = remove(&tmp);
        return Err(e.into());
    }
    copied();
    if let Err(e) = std::fs::rename(from, &hidden) {
        let _ = remove(&dest);
        return Err(e.into());
    }
    if look(&hidden).ok().as_ref() != Some(&before) {
        // Put it back first: only then is it safe to drop the copy.
        std::fs::rename(&hidden, from).inspect_err(|e| {
            tracing::error!(original = %crate::log::path(&hidden), copy = %crate::log::path(&dest), error = %e, "changed while moving, and the original can't be put back: both are kept")
        })?;
        let _ = remove(&dest);
        return Err(ApiError::BadRequest(format!(
            "“{want}” changed while it was being moved, so it stays where it was. Try again."
        )));
    }
    if let Err(e) = remove(&hidden) {
        tracing::warn!(path = %crate::log::path(&hidden), error = %e, "moved, but the hidden original can't be removed yet; trying again later");
        // Under this name the janitor keeps trying.
        let _ = std::fs::rename(&hidden, from.with_file_name(&part));
    }
    Ok(name)
}

/// What a finished job gives.
#[derive(Default)]
pub struct Made {
    /// The new names.
    pub names: Vec<String>,
    /// Bytes before and after (zip, unzip).
    pub sizes: Option<(u64, u64)>,
    /// Entries of a zip that were left out; pictures already small.
    pub skipped: u64,
    /// Pictures that couldn't be read.
    pub failed: u64,
    /// A search for duplicates.
    pub found: Option<crate::dupes::Found>,
}

impl From<Vec<String>> for Made {
    fn from(names: Vec<String>) -> Made {
        Made {
            names,
            ..Default::default()
        }
    }
}

pub type Outcome = Result<Made, ApiError>;

struct Job {
    owner: Option<String>,
    progress: Arc<Progress>,
    task: JoinHandle<Outcome>,
}

/// Moves that take longer than a moment. The browser asks for their progress.
#[derive(Default)]
pub struct Jobs(Mutex<HashMap<String, Job>>);

pub enum State {
    Running { id: String, done: u64, total: u64 },
    Done(Made),
}

fn joined(r: Result<Outcome, tokio::task::JoinError>) -> Result<State, ApiError> {
    r.map_err(|e| ApiError::Io(std::io::Error::other(e)))?
        .map(State::Done)
}

fn running(id: &str, p: &Progress) -> State {
    State::Running {
        id: id.into(),
        done: p.done.load(Relaxed),
        total: p.total.load(Relaxed),
    }
}

impl Jobs {
    /// Run `work`. Answers with the result if it takes under `wait`, else with an id to ask about. It runs to the end
    /// even if nobody asks again.
    pub async fn run(
        &self,
        owner: Option<String>,
        wait: Duration,
        work: impl FnOnce(&Progress) -> Outcome + Send + 'static,
    ) -> Result<State, ApiError> {
        let progress = Arc::new(Progress::default());
        let p = progress.clone();
        let mut task = tokio::task::spawn_blocking(move || {
            let r = work(&p);
            let _ = p.ended.set(Instant::now());
            r
        });
        if let Ok(r) = tokio::time::timeout(wait, &mut task).await {
            return joined(r);
        }
        let mut b = [0u8; 16];
        getrandom::getrandom(&mut b).expect("OS random source");
        let id: String = b.iter().map(|x| format!("{x:02x}")).collect();
        let state = running(&id, &progress);
        *progress.asked.lock().unwrap() = Some(Instant::now());
        let mut map = self.0.lock().unwrap();
        // Results nobody came back for.
        map.retain(|_, j| {
            j.progress
                .ended
                .get()
                .is_none_or(|t| t.elapsed() < Duration::from_secs(600))
        });
        map.insert(
            id,
            Job {
                owner,
                progress,
                task,
            },
        );
        Ok(state)
    }

    pub fn stop(&self, owner: &Option<String>, id: &str) -> Result<(), ApiError> {
        let map = self.0.lock().unwrap();
        let j = map
            .get(id)
            .filter(|j| &j.owner == owner)
            .ok_or(ApiError::NotFound)?;
        j.progress.stop.store(true, Relaxed);
        Ok(())
    }

    pub async fn ask(&self, owner: &Option<String>, id: &str) -> Result<State, ApiError> {
        let job = {
            let mut map = self.0.lock().unwrap();
            let j = map
                .get(id)
                .filter(|j| &j.owner == owner)
                .ok_or(ApiError::NotFound)?;
            *j.progress.asked.lock().unwrap() = Some(Instant::now());
            if !j.task.is_finished() {
                return Ok(running(id, &j.progress));
            }
            map.remove(id).ok_or(ApiError::NotFound)?
        };
        joined(job.task.await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn names(d: &Path) -> Vec<String> {
        let mut v: Vec<_> = fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        fs::create_dir_all(a.join("Trip/Day 1/empty")).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("Trip/plan.txt"), "plan").unwrap();
        fs::write(a.join("Trip/Day 1/.hidden"), "dot").unwrap();
        fs::write(a.join("Trip/Day 1/zero"), "").unwrap();
        (d, a, b)
    }

    #[test]
    fn a_folder_arrives_whole_with_its_dates_and_the_original_goes() {
        let (_d, a, b) = setup();
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000);
        fs::OpenOptions::new()
            .write(true)
            .open(a.join("Trip/plan.txt"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        fs::create_dir(b.join("Trip")).unwrap();
        let p = Progress::default();
        assert_eq!(size(&a.join("Trip")).unwrap(), 7);
        assert_eq!(move_across(&a.join("Trip"), &b, &p).unwrap(), "Trip (1)");
        assert_eq!(names(&a), [""; 0]);
        assert_eq!(names(&b), ["Trip", "Trip (1)"]);
        let t = b.join("Trip (1)");
        assert_eq!(fs::read_to_string(t.join("plan.txt")).unwrap(), "plan");
        assert_eq!(
            fs::metadata(t.join("plan.txt"))
                .unwrap()
                .modified()
                .unwrap(),
            old
        );
        assert_eq!(names(&t.join("Day 1")), [".hidden", "empty", "zero"]);
        assert_eq!(p.done.load(Relaxed), 7);
        // One file.
        fs::write(a.join("one.txt"), "1").unwrap();
        assert_eq!(move_across(&a.join("one.txt"), &b, &p).unwrap(), "one.txt");
        assert_eq!((names(&a).len(), names(&b).len()), (0, 3));
    }

    #[test]
    fn a_change_while_copying_keeps_the_original_and_drops_the_copy() {
        for change in ["new.txt", "plan.txt"] {
            let (_d, a, b) = setup();
            let trip = a.join("Trip");
            let r = move_across_then(&trip, &b, &Progress::default(), || {
                fs::write(trip.join(change), "changed meanwhile").unwrap()
            });
            assert!(
                r.unwrap_err().to_string().contains("changed while"),
                "{change}"
            );
            assert_eq!(names(&a), ["Trip"]);
            assert_eq!(
                fs::read_to_string(trip.join(change)).unwrap(),
                "changed meanwhile"
            );
            assert_eq!(names(&b), [""; 0]);
        }
    }

    #[test]
    fn a_failed_copy_leaves_nothing_behind() {
        let (_d, a, b) = setup();
        assert!(move_across(&a.join("Trip"), &b.join("gone"), &Progress::default()).is_err());
        assert!(move_across(&a.join("nope"), &b, &Progress::default()).is_err());
        assert_eq!(names(&a), ["Trip"]);
        assert_eq!(names(&a.join("Trip")), ["Day 1", "plan.txt"]);
        assert_eq!(names(&b), [""; 0]);
    }

    #[test]
    fn a_copy_takes_what_can_be_seen_and_leaves_the_original() {
        let (_d, a, b) = setup();
        let p = Progress::default();
        assert_eq!(
            seen_size(&a.join("Trip")).unwrap(),
            4,
            "plan.txt, not .hidden"
        );
        assert_eq!(copy_into(&a.join("Trip"), &b, &p).unwrap(), "Trip");
        assert_eq!(copy_into(&a.join("Trip"), &b, &p).unwrap(), "Trip (1)");
        assert_eq!(names(&b.join("Trip/Day 1")), ["empty", "zero"]);
        assert_eq!(names(&a.join("Trip/Day 1")), [".hidden", "empty", "zero"]);
        assert_eq!(p.done.load(Relaxed), 8);
        assert!(copy_into(&a.join("nope"), &b, &p).is_err());
        assert_eq!(names(&b), ["Trip", "Trip (1)"], "nothing half-made stays");
    }

    #[tokio::test]
    async fn a_long_job_answers_with_an_id_only_its_owner_can_ask_about() {
        let jobs = Jobs::default();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let me = Some("noor".to_string());
        let r = jobs
            .run(me.clone(), Duration::from_millis(20), move |p| {
                p.total.store(9, Relaxed);
                rx.recv().unwrap();
                Ok(vec!["a".to_string()].into())
            })
            .await
            .unwrap();
        let State::Running { id, .. } = r else {
            panic!("should still run")
        };
        assert!(jobs.ask(&None, &id).await.is_err());
        assert!(matches!(
            jobs.ask(&me, &id).await.unwrap(),
            State::Running { total: 9, .. }
        ));
        tx.send(()).unwrap();
        let names = loop {
            match jobs.ask(&me, &id).await.unwrap() {
                State::Done(n) => break n,
                _ => tokio::time::sleep(Duration::from_millis(5)).await,
            }
        };
        assert_eq!(names.names, ["a"]);
        assert!(jobs.ask(&me, &id).await.is_err(), "told once");
        let quick = jobs
            .run(me, Duration::from_secs(5), |_| Err(ApiError::NoSpace))
            .await;
        assert!(matches!(quick, Err(ApiError::NoSpace)));
    }
}
