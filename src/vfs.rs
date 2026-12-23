//! Volumes mounted at URL paths: "/" → D:\share, "/music" → E:\music.
//! A URL belongs to the deepest volume whose mount path is a prefix of it, on whole segments.

use std::path::{Path, PathBuf};

use crate::{
    access::{Access, Groups, Perms},
    error::ApiError,
    paths,
};

#[derive(Clone, Debug)]
pub struct Volume {
    /// Mount path without slashes; "" is the root. Segments are separated by "/".
    pub url: String,
    pub name: String,
    /// Canonical folder on disk.
    pub root: PathBuf,
    /// Sidebar section label from the config.
    pub section: Option<String>,
    pub access: Access,
}

#[derive(Clone, Debug, Default)]
pub struct Vfs {
    /// Deepest mount first, so the first match wins.
    volumes: Vec<Volume>,
}

/// "/a//b/" → "a/b". Returns None for "." or ".." segments (never valid in a URL path here).
pub fn normalize(path: &str) -> Option<String> {
    let mut out: Vec<&str> = Vec::new();
    for seg in path.split(['/', '\\']) {
        match seg {
            "" => continue,
            "." | ".." => return None,
            s => out.push(s),
        }
    }
    Some(out.join("/"))
}

/// Equal, leaving upper and lower case aside.
pub fn same(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

/// What is left of `path` below the folder `base` ("" when they are the same), or None when it isn't below it.
/// Whole segments, compared with [`same`].
pub fn below<'a>(base: &str, path: &'a str) -> Option<&'a str> {
    let mut rest = path;
    for want in base.split('/').filter(|s| !s.is_empty()) {
        let (first, more) = rest.split_once('/').unwrap_or((rest, ""));
        if !same(want, first) {
            return None;
        }
        rest = more;
    }
    Some(rest)
}

fn depth(url: &str) -> usize {
    url.split('/').filter(|s| !s.is_empty()).count()
}

impl Vfs {
    pub fn new(mut volumes: Vec<Volume>) -> Vfs {
        volumes.sort_by_key(|v| std::cmp::Reverse(depth(&v.url)));
        Vfs { volumes }
    }

    pub fn volumes(&self) -> impl Iterator<Item = &Volume> {
        self.volumes.iter()
    }

    /// The volume a (normalized) path lives in, and the path inside it.
    ///
    /// Upper and lower case count as the same here: on Windows and many network disks "/private" opens the folder
    /// "Private", so it must also find the rules of a volume at "/Private". An exact match wins over a loose one.
    pub fn locate(&self, path: &str) -> Option<(&Volume, String)> {
        let mut found: Option<(&Volume, &str)> = None;
        for v in &self.volumes {
            if let Some((best, _)) = found
                && depth(&v.url) < depth(&best.url)
            {
                break;
            }
            if let Some(rest) = below(&v.url, path) {
                if path.starts_with(&v.url) {
                    return Some((v, rest.to_string()));
                }
                found.get_or_insert((v, rest));
            }
        }
        found.map(|(v, rest)| (v, rest.to_string()))
    }

    /// Where `rel` in `vol` is on disk. Refused when the real place belongs to another volume: a short name
    /// ("PRIVAT~1") or a link on disk must not get around the rules of the volume mounted there.
    pub fn resolve(&self, vol: &Volume, rel: &str) -> Result<PathBuf, ApiError> {
        let abs = paths::resolve(&vol.root, rel)?;
        if self.owns(vol, &abs) {
            Ok(abs)
        } else {
            Err(ApiError::NotFound)
        }
    }

    /// The URL path of a real place on disk inside `vol`.
    pub fn url_of(&self, vol: &Volume, abs: &Path) -> String {
        let mut url = vol.url.clone();
        for c in abs.strip_prefix(&vol.root).unwrap_or(abs).components() {
            if !url.is_empty() {
                url.push('/');
            }
            url.push_str(&c.as_os_str().to_string_lossy());
        }
        url
    }

    /// True when the real place `abs` (inside `vol`'s folder) follows `vol`'s rules, not those of a volume below it.
    pub fn owns(&self, vol: &Volume, abs: &Path) -> bool {
        self.locate(&self.url_of(vol, abs))
            .is_some_and(|(v, _)| v.url == vol.url)
    }

    /// Volumes whose folder can also be reached through another volume, under a different address and with that one's
    /// rules: (its url, the other address, the other volume's url). Fine for an album made public on purpose, a hole
    /// when the folder was meant to be private.
    pub fn also_reached(&self) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        for inner in &self.volumes {
            for outer in &self.volumes {
                if inner.root == outer.root || !inner.root.starts_with(&outer.root) {
                    continue;
                }
                if self.owns(outer, &inner.root) {
                    let url = self.url_of(outer, &inner.root);
                    out.push((inner.url.clone(), url, outer.url.clone()));
                }
            }
        }
        out
    }

    /// Names directly under `path` that are volumes themselves, visible or not. A volume hides a same-named folder
    /// on disk from everyone. Compare with [`same`].
    pub fn mounts_in(&self, path: &str) -> Vec<String> {
        self.volumes
            .iter()
            .filter_map(|v| below(path, &v.url))
            .filter(|rest| !rest.is_empty() && !rest.contains('/'))
            .map(String::from)
            .collect()
    }

    /// True when `path` is a volume or a folder on the way to one. Those keep their place: moving them would change
    /// the address of what is inside, and with it the rules.
    pub fn holds_mount(&self, path: &str) -> bool {
        self.volumes.iter().any(|v| below(path, &v.url).is_some())
    }

    /// Child names directly under `path` that lead to a mounted volume the user may see.
    /// `is_mount` is true when the child is itself a volume (not just a folder on the way to one).
    pub fn visible_children(
        &self,
        path: &str,
        user: Option<&str>,
        groups: &Groups,
    ) -> Vec<(String, bool)> {
        let mut out: Vec<(String, bool)> = Vec::new();
        for v in &self.volumes {
            let Some(rest) = below(path, &v.url).filter(|r| !r.is_empty()) else {
                continue;
            };
            if !v.access.perms_for(user, groups).any() {
                continue;
            }
            let (child, deeper) = match rest.split_once('/') {
                Some((c, _)) => (c, true),
                None => (rest, false),
            };
            match out.iter_mut().find(|(n, _)| same(n, child)) {
                Some(e) => e.1 |= !deeper,
                None => out.push((child.to_string(), !deeper)),
            }
        }
        out
    }

    /// Volumes the user can do anything on, root first.
    pub fn visible_volumes<'a>(
        &'a self,
        user: Option<&str>,
        groups: &Groups,
    ) -> Vec<(&'a Volume, Perms)> {
        let mut v: Vec<_> = self
            .volumes
            .iter()
            .map(|v| (v, v.access.perms_for(user, groups)))
            .filter(|(_, p)| p.any())
            .collect();
        v.sort_by(|a, b| a.0.url.cmp(&b.0.url));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vol(url: &str) -> Volume {
        Volume {
            url: url.into(),
            name: url.into(),
            root: PathBuf::from("/x"),
            section: None,
            access: Access::public_read(),
        }
    }

    #[test]
    fn deepest_mount_wins_on_whole_segments() {
        let v = Vfs::new(vec![vol(""), vol("music"), vol("music/live")]);
        assert_eq!(
            v.locate("music/live/a.mp3")
                .map(|(v, r)| (v.url.as_str(), r)),
            Some(("music/live", "a.mp3".into()))
        );
        assert_eq!(
            v.locate("music").map(|(v, r)| (v.url.as_str(), r)),
            Some(("music", String::new()))
        );
        assert_eq!(
            v.locate("musicals/x").map(|(v, r)| (v.url.as_str(), r)),
            Some(("", "musicals/x".into()))
        );
    }

    #[test]
    fn letter_case_does_not_get_around_a_volume() {
        let v = Vfs::new(vec![vol(""), vol("Private"), vol("a"), vol("A/b")]);
        let at = |p: &str| v.locate(p).map(|(v, r)| (v.url.clone(), r)).unwrap();
        assert_eq!(at("private/x"), ("Private".into(), "x".into()));
        assert_eq!(at("a/x"), ("a".into(), "x".into()));
        assert_eq!(at("a/B/x"), ("A/b".into(), "x".into()), "deepest first");
        assert_eq!(at("privateer"), ("".into(), "privateer".into()));
        // Two names that differ only in case (possible on Linux): each keeps its own rules.
        let v = Vfs::new(vec![vol("music"), vol("Music")]);
        assert_eq!(v.locate("Music/x").unwrap().0.url, "Music");
        assert_eq!(v.locate("music/x").unwrap().0.url, "music");
        assert!(v.holds_mount("") && v.holds_mount("MUSIC") && !v.holds_mount("mus"));
    }

    #[test]
    fn no_root_means_virtual_parents() {
        let v = Vfs::new(vec![vol("a/b"), vol("c")]);
        assert!(v.locate("").is_none());
        assert!(v.locate("a").is_none());
        let g = Groups::new();
        assert_eq!(
            v.visible_children("", None, &g),
            vec![("a".to_string(), false), ("c".to_string(), true)]
        );
        assert_eq!(
            v.visible_children("a", None, &g),
            vec![("b".to_string(), true)]
        );
    }

    #[test]
    fn normalize_rejects_dots() {
        assert_eq!(normalize("/a//b/").as_deref(), Some("a/b"));
        assert_eq!(normalize("a/../b"), None);
        assert_eq!(normalize(""), Some(String::new()));
    }
}
