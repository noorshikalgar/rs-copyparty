//! Volumes mounted at URL paths: "/" → D:\share, "/music" → E:\music.
//! A URL belongs to the deepest volume whose mount path is a prefix of it, on whole segments.

use std::path::PathBuf;

use crate::access::{Access, Groups, Perms};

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

impl Vfs {
    pub fn new(mut volumes: Vec<Volume>) -> Vfs {
        volumes
            .sort_by_key(|v| std::cmp::Reverse(v.url.split('/').filter(|s| !s.is_empty()).count()));
        Vfs { volumes }
    }

    pub fn volumes(&self) -> impl Iterator<Item = &Volume> {
        self.volumes.iter()
    }

    /// The volume a (normalized) path lives in, and the path inside it.
    pub fn locate(&self, path: &str) -> Option<(&Volume, String)> {
        self.volumes.iter().find_map(|v| {
            if v.url.is_empty() {
                Some((v, path.to_string()))
            } else if path == v.url {
                Some((v, String::new()))
            } else {
                path.strip_prefix(&v.url)
                    .and_then(|rest| rest.strip_prefix('/'))
                    .map(|rest| (v, rest.to_string()))
            }
        })
    }

    /// Child names directly under `path` that lead to ANY mounted volume, visible or not.
    /// A mount hides a same-named folder on disk from everyone.
    pub fn mount_names(&self, path: &str) -> Vec<String> {
        let prefix = if path.is_empty() {
            String::new()
        } else {
            format!("{path}/")
        };
        let mut out: Vec<String> = Vec::new();
        for v in &self.volumes {
            if v.url.is_empty() || !v.url.starts_with(&prefix) || v.url.len() == prefix.len() {
                continue;
            }
            let child = v.url[prefix.len()..].split('/').next().unwrap_or_default();
            if !out.iter().any(|n| n == child) {
                out.push(child.to_string());
            }
        }
        out
    }

    /// Child names directly under `path` that lead to a mounted volume the user may see.
    /// `is_mount` is true when the child is itself a volume (not just a folder on the way to one).
    pub fn visible_children(
        &self,
        path: &str,
        user: Option<&str>,
        groups: &Groups,
    ) -> Vec<(String, bool)> {
        let prefix = if path.is_empty() {
            String::new()
        } else {
            format!("{path}/")
        };
        let mut out: Vec<(String, bool)> = Vec::new();
        for v in &self.volumes {
            if v.url.is_empty() || !v.url.starts_with(&prefix) || v.url.len() == prefix.len() {
                continue;
            }
            if !v.access.perms_for(user, groups).any() {
                continue;
            }
            let rest = &v.url[prefix.len()..];
            let (child, deeper) = match rest.split_once('/') {
                Some((c, _)) => (c, true),
                None => (rest, false),
            };
            match out.iter_mut().find(|(n, _)| n == child) {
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
