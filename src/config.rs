//! `rs-copyparty.toml`: server options, users, groups and volumes.
//! Every mistake is caught at startup with a message that names the exact place,
//! because a typo in a permission list is a security bug, not a style issue.
//!
//! ```toml
//! [server]
//! port = 3923
//!
//! [users]
//! noor = "$argon2id$v=19$..."   # from: rs-copyparty --hash-password
//! sara = "plain text works too"
//!
//! [groups]
//! family = ["noor", "sara"]
//!
//! [[volume]]
//! url = "/"
//! path = "D:/share"
//! access = { read = ["*"], rw = ["@family"], all = ["noor"] }
//! ```

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    net::IpAddr,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, bail};
use serde::Deserialize;

use crate::{
    access::{Access, Grant, Groups, Perms, Principal},
    auth::{AuthConfig, Secret},
    proxy::Net,
    vfs::{Vfs, Volume, normalize},
};

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    server: ServerFile,
    #[serde(default)]
    users: BTreeMap<String, String>,
    #[serde(default)]
    groups: BTreeMap<String, Vec<String>>,
    #[serde(default, rename = "volume")]
    volumes: Vec<VolumeFile>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct ServerFile {
    bind: Option<IpAddr>,
    port: Option<u16>,
    /// Failed sign-ins from one address within an hour before it is locked out.
    login_attempts: Option<u32>,
    /// How long a locked-out address waits, in minutes.
    lockout_minutes: Option<u64>,
    /// How long a sign-in lasts, in days.
    session_days: Option<u64>,
    /// Addresses or ranges of reverse proxies whose X-Forwarded-For is believed.
    #[serde(default)]
    trusted_proxies: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VolumeFile {
    url: String,
    path: PathBuf,
    name: Option<String>,
    /// Sidebar section label, e.g. "Family". Volumes with the same label are listed together.
    section: Option<String>,
    #[serde(default)]
    access: BTreeMap<String, Vec<String>>,
}

pub struct Settings {
    pub bind: Option<IpAddr>,
    pub port: Option<u16>,
    pub vfs: Vfs,
    pub users: HashMap<String, Secret>,
    pub groups: Groups,
    pub auth: AuthConfig,
    /// Where state files (shares.json) live; None = memory only.
    pub state: Option<PathBuf>,
    /// Things in the config worth a second look. Not mistakes: the server starts.
    pub warnings: Vec<String>,
}

fn display_name(root: &Path) -> String {
    root.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Files".into())
}

fn canonical_dir(p: &Path, what: &str) -> anyhow::Result<PathBuf> {
    let c = p
        .canonicalize()
        .with_context(|| format!("{what}: folder {} does not exist", p.display()))?;
    if !c.is_dir() {
        bail!("{what}: {} is a file, not a folder", p.display());
    }
    Ok(c)
}

/// Zero-config mode: one folder, readable by everyone, writable by no one.
pub fn quick(path: &Path) -> anyhow::Result<Settings> {
    let root = canonical_dir(path, "folder to serve")?;
    Ok(Settings {
        bind: None,
        port: None,
        vfs: Vfs::new(vec![Volume {
            url: String::new(),
            name: display_name(&root),
            root,
            section: None,
            access: Access::public_read(),
        }]),
        users: HashMap::new(),
        groups: Groups::new(),
        auth: AuthConfig::default(),
        state: None,
        warnings: Vec::new(),
    })
}

pub fn load(path: &Path) -> anyhow::Result<Settings> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read config {}", path.display()))?;
    let base = path.parent().unwrap_or(Path::new("."));
    let mut s = parse(&text, base).with_context(|| format!("config {}", path.display()))?;
    s.state = Some(if base.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        base.to_path_buf()
    });
    Ok(s)
}

fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && n.chars().all(|c| c.is_alphanumeric() || "_.-".contains(c))
}

/// Parse config text. Relative volume paths are relative to `base` (the config file's folder).
pub fn parse(text: &str, base: &Path) -> anyhow::Result<Settings> {
    let f: File = toml::from_str(text)?;

    for name in f.users.keys() {
        if !valid_name(name) {
            bail!("[users]: \"{name}\" is not a valid user name (letters, digits, _ . - only)");
        }
    }
    let users: HashMap<String, Secret> = f
        .users
        .iter()
        .map(|(k, v)| (k.clone(), Secret::from_config(v)))
        .collect();
    let mut warnings = Vec::new();
    let mut plain: Vec<_> = users
        .iter()
        .filter(|(_, s)| matches!(s, Secret::Plain(_)))
        .map(|(n, _)| n.as_str())
        .collect();
    plain.sort();
    if !plain.is_empty() {
        warnings.push(format!(
            "plain-text passwords in the config: {}. `rs-copyparty --hash-password` makes a hash to use instead",
            plain.join(", ")
        ));
    }
    let known_users = || {
        let mut v: Vec<_> = users.keys().cloned().collect();
        v.sort();
        if v.is_empty() {
            "none defined".to_string()
        } else {
            v.join(", ")
        }
    };

    let mut groups = Groups::new();
    for (g, members) in &f.groups {
        if g == "acct" {
            bail!("[groups]: \"acct\" is reserved (\"@acct\" already means every signed-in user)");
        }
        let mut set = HashSet::new();
        for m in members {
            if !users.contains_key(m) {
                bail!(
                    "[groups] {g}: \"{m}\" is not a user (users: {})",
                    known_users()
                );
            }
            set.insert(m.clone());
        }
        groups.insert(g.clone(), set);
    }

    if f.volumes.is_empty() {
        bail!("no [[volume]] sections: add at least one, e.g. url = \"/\", path = \"D:/share\"");
    }
    let mut seen = HashSet::new();
    let mut volumes = Vec::new();
    for v in &f.volumes {
        let url = normalize(&v.url).with_context(|| {
            format!(
                "[[volume]] url \"{}\": \".\" and \"..\" are not allowed",
                v.url
            )
        })?;
        let label = format!("[[volume]] url \"/{url}\"");
        if url.split('/').any(|s| s.starts_with('.')) {
            bail!("{label}: names starting with \".\" are reserved");
        }
        if !seen.insert(url.clone()) {
            bail!("{label}: two volumes use the same url");
        }
        let root = canonical_dir(&base.join(&v.path), &label)?;
        let mut grants = Vec::new();
        for (key, who) in &v.access {
            let perms: Perms =
                Perms::parse(key).map_err(|e| anyhow::anyhow!("{label} access: {e}"))?;
            let mut parsed = Vec::new();
            for w in who {
                let (neg, p) = Principal::parse(w)
                    .map_err(|e| anyhow::anyhow!("{label} access {key}: {e}"))?;
                match &p {
                    Principal::User(u) if !users.contains_key(u) => {
                        bail!(
                            "{label} access {key}: \"{u}\" is not a user (users: {}). Use \"*\" for everyone.",
                            known_users()
                        )
                    }
                    Principal::Group(g) if !groups.contains_key(g) => {
                        bail!("{label} access {key}: \"@{g}\" is not a group")
                    }
                    _ => {}
                }
                parsed.push((neg, p));
            }
            grants.push(Grant { perms, who: parsed });
        }
        if grants.is_empty() {
            warnings.push(format!(
                "{label} has no access rules, so nobody can open it"
            ));
        }
        volumes.push(Volume {
            name: v.name.clone().unwrap_or_else(|| {
                if url.is_empty() {
                    display_name(&root)
                } else {
                    url.rsplit('/').next().unwrap_or(&url).to_string()
                }
            }),
            url,
            root,
            section: v
                .section
                .as_deref()
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(String::from),
            access: Access { grants },
        });
    }

    let proxies = f
        .server
        .trusted_proxies
        .iter()
        .map(|p| {
            Net::parse(p).with_context(|| {
                format!("[server] trusted_proxies: \"{p}\" is not an address or a range like \"172.18.0.0/16\"")
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    let vfs = Vfs::new(volumes);
    for (url, other, outer) in vfs.also_reached() {
        warnings.push(format!(
            "the folder of volume /{url} can also be opened as /{other}, with the access rules of volume /{outer}. To lock it, use url = \"/{other}\""
        ));
    }

    let d = AuthConfig::default();
    Ok(Settings {
        bind: f.server.bind,
        port: f.server.port,
        vfs,
        users,
        groups,
        auth: AuthConfig {
            attempts: f.server.login_attempts.unwrap_or(d.attempts).max(1),
            window: d.window,
            ban: f
                .server
                .lockout_minutes
                .map(|m| Duration::from_secs(m * 60))
                .unwrap_or(d.ban),
            session_ttl: f
                .server
                .session_days
                .map(|x| Duration::from_secs(x * 86400))
                .unwrap_or(d.session_ttl),
            proxies,
        },
        state: None,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(text: &str) -> String {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("share")).unwrap();
        match parse(text, dir.path()) {
            Ok(_) => "ok".into(),
            Err(e) => format!("{e:#}"),
        }
    }

    #[test]
    fn good_config_loads() {
        let e = err(r#"
            [users]
            noor = "pw"
            [groups]
            family = ["noor"]
            [[volume]]
            url = "/"
            path = "share"
            access = { read = ["*"], rw = ["@family"] }
        "#);
        assert_eq!(e, "ok");
    }

    #[test]
    fn a_folder_reachable_past_its_lock_is_reported() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("media/Private")).unwrap();
        let at = |url: &str| {
            let t = format!(
                r#"
                [[volume]]
                url = "/media"
                path = "media"
                access = {{ read = ["*"] }}
                [[volume]]
                url = "{url}"
                path = "media/Private"
                access = {{ read = ["@acct"] }}
                "#
            );
            parse(&t, d.path()).unwrap().vfs.also_reached()
        };
        assert!(at("/media/Private").is_empty());
        assert!(at("/media/private").is_empty(), "letter case is forgiven");
        assert_eq!(
            at("/mine"),
            [("mine".into(), "media/Private".into(), "media".into())]
        );
    }

    #[test]
    fn mistakes_name_the_place() {
        let base = "[users]\nnoor = \"pw\"\n[[volume]]\nurl = \"/\"\npath = \"share\"\n";
        assert!(
            err(&format!("{base}access = {{ read = [\"nora\"] }}"))
                .contains("\"nora\" is not a user (users: noor)")
        );
        assert!(
            err(&format!("{base}access = {{ rx = [\"*\"] }}"))
                .contains("unknown permission \"rx\"")
        );
        assert!(
            err(&format!("{base}access = {{ read = [\"@fam\"] }}"))
                .contains("\"@fam\" is not a group")
        );
        assert!(err("[[volume]]\nurl = \"/\"\npath = \"missing\"").contains("does not exist"));
        assert!(err("[[volume]]\nurl = \"/a/../b\"\npath = \"share\"").contains("not allowed"));
        assert!(err("[[volume]]\nurl = \"/\"\npath = \"share\"\n[[volume]]\nurl = \"\"\npath = \"share\"").contains("same url"));
        assert!(err("").contains("no [[volume]]"));
        assert!(
            err(
                "[server]\ntrusted_proxies = [\"caddy\"]\n[[volume]]\nurl = \"/\"\npath = \"share\""
            )
            .contains("trusted_proxies: \"caddy\" is not an address")
        );
        assert!(err("[srever]\nport = 1").contains("unknown field"));
    }
}
