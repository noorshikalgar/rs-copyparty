//! Who may do what on a volume.
//!
//! Config grants look like `read = ["*"]`, `rw = ["noor", "@family"]`, `get = ["*", "-guest"]`.
//! - Keys are words (read, write/upload, move, delete, admin, get, dots, all) or copyparty-style letters
//!   (r w m d a g . and A for all), so both beginners and copyparty users feel at home.
//! - People: `*` everyone (also signed-out), `@acct` everyone signed in, `@group`, `user`,
//!   and `-user` / `-@group` to take someone back out.
//! - A user's permissions are the union of every grant that matches them.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Perms {
    /// List folders, download, zip.
    pub read: bool,
    /// Upload, make folders, move things in.
    pub write: bool,
    /// Move or rename things out of here.
    #[serde(rename = "move")]
    pub mv: bool,
    pub delete: bool,
    /// See uploader details, reload config.
    pub admin: bool,
    /// Download with an exact link, but no listing.
    pub get: bool,
    /// See dotfiles (reserved; dotfiles are always hidden for now).
    pub dots: bool,
}

impl Perms {
    pub const ALL: Perms = Perms {
        read: true,
        write: true,
        mv: true,
        delete: true,
        admin: true,
        get: true,
        dots: true,
    };

    pub fn any(&self) -> bool {
        self.read || self.write || self.mv || self.delete || self.admin || self.get
    }
    /// May fetch a file by its URL.
    pub fn can_download(&self) -> bool {
        self.read || self.get
    }
    pub fn union(self, o: Perms) -> Perms {
        Perms {
            read: self.read || o.read,
            write: self.write || o.write,
            mv: self.mv || o.mv,
            delete: self.delete || o.delete,
            admin: self.admin || o.admin,
            get: self.get || o.get,
            dots: self.dots || o.dots,
        }
    }

    /// Parse a grant key: a word, or a run of letters.
    pub fn parse(key: &str) -> Result<Perms, String> {
        let k = key.trim();
        let word = match k.to_ascii_lowercase().as_str() {
            "read" => Some(Perms {
                read: true,
                ..Default::default()
            }),
            "write" | "upload" => Some(Perms {
                write: true,
                ..Default::default()
            }),
            "move" => Some(Perms {
                mv: true,
                ..Default::default()
            }),
            "delete" => Some(Perms {
                delete: true,
                ..Default::default()
            }),
            "admin" => Some(Perms {
                admin: true,
                ..Default::default()
            }),
            "get" => Some(Perms {
                get: true,
                ..Default::default()
            }),
            "dots" => Some(Perms {
                dots: true,
                ..Default::default()
            }),
            "all" => Some(Perms::ALL),
            _ => None,
        };
        if let Some(p) = word {
            return Ok(p);
        }
        if k.is_empty() {
            return Err("an empty permission key".into());
        }
        let mut p = Perms::default();
        for c in k.chars() {
            match c {
                'r' => p.read = true,
                'w' => p.write = true,
                'm' => p.mv = true,
                'd' => p.delete = true,
                'a' => p.admin = true,
                'g' => p.get = true,
                '.' => p.dots = true,
                'A' => p = Perms::ALL,
                _ => {
                    return Err(format!(
                        "unknown permission \"{key}\" (use read, write, move, delete, admin, get, all, or letters r w m d a g A)"
                    ));
                }
            }
        }
        Ok(p)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Principal {
    Everyone,
    SignedIn,
    Group(String),
    User(String),
}

#[derive(Clone, Debug)]
pub struct Grant {
    pub perms: Perms,
    /// (subtract?, who)
    pub who: Vec<(bool, Principal)>,
}

pub type Groups = HashMap<String, HashSet<String>>;

impl Principal {
    pub fn parse(s: &str) -> Result<(bool, Principal), String> {
        let s = s.trim();
        let (neg, s) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s),
        };
        let p = match s {
            "*" => Principal::Everyone,
            "@acct" => Principal::SignedIn,
            _ if s.starts_with('@') && s.len() > 1 => Principal::Group(s[1..].to_string()),
            _ if !s.is_empty() => Principal::User(s.to_string()),
            _ => return Err("an empty name".into()),
        };
        Ok((neg, p))
    }

    fn matches(&self, user: Option<&str>, groups: &Groups) -> bool {
        match self {
            Principal::Everyone => true,
            Principal::SignedIn => user.is_some(),
            Principal::Group(g) => {
                user.is_some_and(|u| groups.get(g).is_some_and(|m| m.contains(u)))
            }
            Principal::User(n) => user == Some(n.as_str()),
        }
    }
}

impl Grant {
    fn matches(&self, user: Option<&str>, groups: &Groups) -> bool {
        let mut yes = false;
        for (neg, p) in &self.who {
            if p.matches(user, groups) {
                if *neg {
                    return false;
                }
                yes = true;
            }
        }
        yes
    }
}

#[derive(Clone, Debug, Default)]
pub struct Access {
    pub grants: Vec<Grant>,
}

impl Access {
    /// Read for everyone: the zero-config default.
    pub fn public_read() -> Access {
        Access {
            grants: vec![Grant {
                perms: Perms {
                    read: true,
                    ..Default::default()
                },
                who: vec![(false, Principal::Everyone)],
            }],
        }
    }

    pub fn perms_for(&self, user: Option<&str>, groups: &Groups) -> Perms {
        self.grants
            .iter()
            .filter(|g| g.matches(user, groups))
            .fold(Perms::default(), |acc, g| acc.union(g.perms))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grant(key: &str, who: &[&str]) -> Grant {
        Grant {
            perms: Perms::parse(key).unwrap(),
            who: who.iter().map(|w| Principal::parse(w).unwrap()).collect(),
        }
    }

    #[test]
    fn keys_parse_as_words_or_letters() {
        assert_eq!(
            Perms::parse("rw").unwrap(),
            Perms {
                read: true,
                write: true,
                ..Default::default()
            }
        );
        assert_eq!(
            Perms::parse("upload").unwrap(),
            Perms {
                write: true,
                ..Default::default()
            }
        );
        assert_eq!(Perms::parse("A").unwrap(), Perms::ALL);
        assert!(
            Perms::parse("rx")
                .unwrap_err()
                .contains("unknown permission")
        );
    }

    #[test]
    fn grants_combine_and_subtract() {
        let mut groups = Groups::new();
        groups.insert(
            "family".into(),
            ["noor".to_string(), "sara".to_string()].into(),
        );
        let a = Access {
            grants: vec![
                grant("read", &["*", "-guest"]),
                grant("rw", &["@family", "-sara"]),
                grant("delete", &["@acct"]),
            ],
        };
        let anon = a.perms_for(None, &groups);
        assert!(anon.read && !anon.write && !anon.delete);
        let guest = a.perms_for(Some("guest"), &groups);
        assert!(
            !guest.read && guest.delete,
            "guest taken out of read, but still signed in"
        );
        let noor = a.perms_for(Some("noor"), &groups);
        assert!(noor.read && noor.write && noor.delete);
        let sara = a.perms_for(Some("sara"), &groups);
        assert!(
            sara.read && !sara.write,
            "sara subtracted from the family write grant"
        );
    }
}
