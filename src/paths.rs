//! Turn a URL path into a disk path that can never leave the volume root.

use std::path::{Component, Path, PathBuf};

use crate::error::ApiError;

/// Resolve `rel` (a `/`-separated URL path) inside `root`.
///
/// Rules:
/// - Only normal path parts are allowed: no `..`, no drive prefix, no root.
/// - Empty parts and `.` are ignored, so `a//b/./c` is `a/b/c`.
/// - If the target exists, its real path (after symlinks) must still be inside `root`.
///
/// `root` must already be canonical.
pub fn resolve(root: &Path, rel: &str) -> Result<PathBuf, ApiError> {
    let mut out = root.to_path_buf();
    for part in rel.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        let mut comps = Path::new(part).components();
        match (comps.next(), comps.next()) {
            // Dot names (.git, .env, our own .rcp) are never served.
            (Some(Component::Normal(_)), None) if part.starts_with('.') => {
                return Err(ApiError::NotFound);
            }
            (Some(Component::Normal(p)), None) => out.push(p),
            _ => return Err(ApiError::BadPath),
        }
    }

    match out.canonicalize() {
        Ok(real) if real.starts_with(root) => Ok(real),
        Ok(_) => Err(ApiError::BadPath),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(ApiError::NotFound),
        Err(e) => Err(ApiError::Io(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("a/b")).unwrap();
        std::fs::write(dir.path().join("a/b/f.txt"), "hi").unwrap();
        let canon = dir.path().canonicalize().unwrap();
        (dir, canon)
    }

    #[test]
    fn normal_paths_resolve() {
        let (_d, r) = root();
        assert_eq!(resolve(&r, "").unwrap(), r);
        assert_eq!(
            resolve(&r, "a/b/f.txt").unwrap(),
            r.join("a").join("b").join("f.txt")
        );
        assert_eq!(resolve(&r, "/a//./b/").unwrap(), r.join("a").join("b"));
    }

    #[test]
    fn escapes_are_rejected() {
        let (_d, r) = root();
        for bad in ["..", "a/../..", "a/..", "../etc/passwd", "a\\..\\.."] {
            assert!(
                matches!(resolve(&r, bad), Err(ApiError::BadPath)),
                "{bad} should be rejected"
            );
        }
    }

    /// A drive name is refused on Windows. Elsewhere it is an ordinary name inside the root.
    #[test]
    fn drive_names_stay_inside() {
        let (_d, r) = root();
        for bad in ["C:", "C:\\Windows"] {
            let e = resolve(&r, bad).unwrap_err();
            if cfg!(windows) {
                assert!(matches!(e, ApiError::BadPath), "{bad}");
            } else {
                assert!(matches!(e, ApiError::NotFound), "{bad}");
            }
        }
        #[cfg(not(windows))]
        {
            std::fs::write(r.join("C:"), "x").unwrap();
            assert_eq!(resolve(&r, "C:").unwrap(), r.join("C:"));
        }
    }

    #[test]
    fn dot_names_are_hidden() {
        let (_d, r) = root();
        std::fs::write(r.join(".env"), "secret").unwrap();
        assert!(matches!(resolve(&r, ".env"), Err(ApiError::NotFound)));
        assert!(matches!(
            resolve(&r, "a/.git/config"),
            Err(ApiError::NotFound)
        ));
    }

    #[test]
    fn missing_is_not_found() {
        let (_d, r) = root();
        assert!(matches!(resolve(&r, "nope"), Err(ApiError::NotFound)));
    }
}
