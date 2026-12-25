//! Accounts, sign-in sessions and brute-force protection.
//!
//! - Passwords in the config are argon2 hashes (`rs-copyparty --hash-password`) or, for quick setups, plain text.
//! - Wrong user and wrong password take the same time and give the same message.
//! - Too many failures from one address → that address is locked out for a while (copyparty's defaults: 9 in 1 h → 24 h).
//! - Sessions live in memory: a restart signs everyone out (they move to the index DB in P8).

use std::{
    collections::{HashMap, HashSet, VecDeque},
    net::IpAddr,
    sync::Mutex,
    time::{Duration, Instant},
};

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use base64::Engine;
use subtle::ConstantTimeEq;

use crate::access::Groups;

pub const COOKIE: &str = "rcp_session";

#[derive(Clone, Debug)]
pub enum Secret {
    Hash(String),
    Plain(String),
}

impl Secret {
    pub fn from_config(s: &str) -> Secret {
        if s.starts_with("$argon2") {
            Secret::Hash(s.to_string())
        } else {
            Secret::Plain(s.to_string())
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuthConfig {
    pub attempts: u32,
    pub window: Duration,
    pub ban: Duration,
    pub session_ttl: Duration,
    /// Reverse proxies whose X-Forwarded-For names the real visitor.
    pub proxies: Vec<crate::proxy::Net>,
}

impl Default for AuthConfig {
    fn default() -> Self {
        AuthConfig {
            attempts: 9,
            window: Duration::from_secs(3600),
            ban: Duration::from_secs(24 * 3600),
            session_ttl: Duration::from_secs(30 * 24 * 3600),
            proxies: Vec::new(),
        }
    }
}

/// Sessions are kept by a hash of their token: the saved file never holds a usable cookie.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct Session {
    user: String,
    /// Unix ms.
    expires: u64,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn key(token: &str) -> String {
    blake3::hash(token.as_bytes()).to_hex().to_string()
}

#[derive(Default)]
struct Fails {
    times: VecDeque<Instant>,
    banned_until: Option<Instant>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LoginError {
    /// Wrong user or password. Deliberately not saying which.
    Bad,
    /// Locked out; minutes left (rounded up).
    Banned(u64),
}

pub struct Auth {
    users: HashMap<String, Secret>,
    pub groups: Groups,
    cfg: AuthConfig,
    sessions: Mutex<HashMap<String, Session>>,
    /// `<state>/sessions.json`, so sign-ins survive restarts.
    store: Option<std::path::PathBuf>,
    fails: Mutex<HashMap<IpAddr, Fails>>,
    /// Verified against when the user doesn't exist, so timing doesn't reveal valid names.
    dummy: String,
}

pub fn hash_password(pw: &str) -> String {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).expect("OS random source");
    let salt = SaltString::encode_b64(&b).expect("salt");
    Argon2::default()
        .hash_password(pw.as_bytes(), &salt)
        .expect("argon2 hash")
        .to_string()
}

pub(crate) fn check(secret: &Secret, pw: &str) -> bool {
    match secret {
        Secret::Plain(p) => p.as_bytes().ct_eq(pw.as_bytes()).into(),
        Secret::Hash(h) => PasswordHash::new(h)
            .map(|parsed| {
                Argon2::default()
                    .verify_password(pw.as_bytes(), &parsed)
                    .is_ok()
            })
            .unwrap_or(false),
    }
}

fn token() -> String {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).expect("OS random source");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

impl Auth {
    pub fn new(users: HashMap<String, Secret>, groups: Groups, cfg: AuthConfig) -> Auth {
        Auth {
            users,
            groups,
            cfg,
            sessions: Mutex::default(),
            store: None,
            fails: Mutex::default(),
            dummy: hash_password("not a real password"),
        }
    }

    pub fn anonymous_only() -> Auth {
        Auth::new(
            HashMap::new(),
            HashMap::<String, HashSet<String>>::new(),
            AuthConfig::default(),
        )
    }

    /// Keep sessions in `<dir>/sessions.json` (loaded now, saved on every change).
    pub fn with_store(mut self, dir: Option<&std::path::Path>) -> Auth {
        let Some(dir) = dir else { return self };
        let f = dir.join("sessions.json");
        if let Ok(text) = std::fs::read_to_string(&f) {
            let mut all: HashMap<String, Session> = serde_json::from_str(&text).unwrap_or_default();
            let now = now_ms();
            all.retain(|_, s| s.expires > now && self.users.contains_key(&s.user));
            *self.sessions.lock().unwrap() = all;
        }
        self.store = Some(f);
        self
    }

    fn save(&self, s: &HashMap<String, Session>) {
        let Some(f) = &self.store else { return };
        let tmp = f.with_extension("json.tmp");
        let res = std::fs::write(&tmp, serde_json::to_vec(s).expect("serializable"))
            .and_then(|_| std::fs::rename(&tmp, f));
        if let Err(e) = res {
            tracing::warn!(file = %crate::log::path(f), error = %e, "can't save sign-ins; they last until restart");
        }
    }

    /// The visitor's address, seen through trusted proxies.
    pub fn client_ip(&self, peer: IpAddr, headers: &axum::http::HeaderMap) -> IpAddr {
        crate::proxy::client(peer, headers, &self.cfg.proxies)
    }

    pub fn has_users(&self) -> bool {
        !self.users.is_empty()
    }

    pub fn knows(&self, user: &str) -> bool {
        self.users.contains_key(user)
    }

    pub fn session_ttl(&self) -> Duration {
        self.cfg.session_ttl
    }

    pub(crate) fn banned_minutes(&self, ip: IpAddr) -> Option<u64> {
        let mut fails = self.fails.lock().unwrap();
        let f = fails.get_mut(&ip)?;
        let until = f.banned_until?;
        let now = Instant::now();
        if until <= now {
            *f = Fails::default();
            return None;
        }
        Some((until - now).as_secs().div_ceil(60).max(1))
    }

    pub(crate) fn record_fail(&self, ip: IpAddr) {
        let mut fails = self.fails.lock().unwrap();
        let f = fails.entry(ip).or_default();
        let now = Instant::now();
        f.times.push_back(now);
        while f
            .times
            .front()
            .is_some_and(|t| now.duration_since(*t) > self.cfg.window)
        {
            f.times.pop_front();
        }
        if f.times.len() as u32 >= self.cfg.attempts {
            f.banned_until = Some(now + self.cfg.ban);
            tracing::warn!(%ip, "too many failed sign-ins; locked out");
        }
    }

    /// Check a username + password from `ip`. Counts failures and enforces the lockout.
    pub fn verify(&self, ip: IpAddr, user: &str, pw: &str) -> Result<(), LoginError> {
        if let Some(m) = self.banned_minutes(ip) {
            return Err(LoginError::Banned(m));
        }
        let ok = match self.users.get(user) {
            Some(secret) => check(secret, pw),
            None => {
                let _ = check(&Secret::Hash(self.dummy.clone()), pw);
                false
            }
        };
        if ok {
            self.fails.lock().unwrap().remove(&ip);
            Ok(())
        } else {
            self.record_fail(ip);
            match self.banned_minutes(ip) {
                Some(m) => Err(LoginError::Banned(m)),
                None => Err(LoginError::Bad),
            }
        }
    }

    pub fn login(&self, ip: IpAddr, user: &str, pw: &str) -> Result<String, LoginError> {
        self.verify(ip, user, pw)?;
        let t = token();
        let mut s = self.sessions.lock().unwrap();
        let now = now_ms();
        s.retain(|_, v| v.expires > now);
        s.insert(
            key(&t),
            Session {
                user: user.to_string(),
                expires: now + self.cfg.session_ttl.as_millis() as u64,
            },
        );
        self.save(&s);
        Ok(t)
    }

    pub fn session_user(&self, token: &str) -> Option<String> {
        let s = self.sessions.lock().unwrap();
        // A user removed from the config is signed out everywhere.
        s.get(&key(token))
            .filter(|v| v.expires > now_ms() && self.users.contains_key(&v.user))
            .map(|v| v.user.clone())
    }

    pub fn logout(&self, token: &str) {
        let mut s = self.sessions.lock().unwrap();
        if s.remove(&key(token)).is_some() {
            self.save(&s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auth(attempts: u32) -> Auth {
        let users = HashMap::from([
            (
                "noor".to_string(),
                Secret::from_config(&hash_password("s3cret")),
            ),
            ("sara".to_string(), Secret::from_config("plain-pw")),
        ]);
        Auth::new(
            users,
            Groups::new(),
            AuthConfig {
                attempts,
                ..Default::default()
            },
        )
    }
    const IP: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 9));

    #[test]
    fn hashed_and_plain_passwords_work() {
        let a = auth(9);
        assert!(a.verify(IP, "noor", "s3cret").is_ok());
        assert!(a.verify(IP, "sara", "plain-pw").is_ok());
        assert_eq!(a.verify(IP, "noor", "nope"), Err(LoginError::Bad));
        assert_eq!(
            a.verify(IP, "nobody", "s3cret"),
            Err(LoginError::Bad),
            "same answer for unknown users"
        );
    }

    #[test]
    fn lockout_after_too_many_failures_even_with_the_right_password() {
        let a = auth(3);
        assert_eq!(a.verify(IP, "noor", "x"), Err(LoginError::Bad));
        assert_eq!(a.verify(IP, "noor", "x"), Err(LoginError::Bad));
        assert!(matches!(a.verify(IP, "noor", "x"), Err(LoginError::Banned(m)) if m > 60));
        assert!(matches!(
            a.verify(IP, "noor", "s3cret"),
            Err(LoginError::Banned(_))
        ));
        let other = IpAddr::V4(std::net::Ipv4Addr::new(10, 0, 0, 10));
        assert!(
            a.verify(other, "noor", "s3cret").is_ok(),
            "only that address is locked out"
        );
    }

    #[test]
    fn sessions_survive_a_restart_and_the_file_holds_no_token() {
        let dir = tempfile::tempdir().unwrap();
        let a = auth(5).with_store(Some(dir.path()));
        let ip = "10.0.0.9".parse().unwrap();
        let t = a.login(ip, "noor", "s3cret").unwrap();
        let saved = std::fs::read_to_string(dir.path().join("sessions.json")).unwrap();
        assert!(!saved.contains(&t), "only a hash of the token is saved");
        let b = auth(5).with_store(Some(dir.path()));
        assert_eq!(b.session_user(&t).as_deref(), Some("noor"));
        b.logout(&t);
        let c = auth(5).with_store(Some(dir.path()));
        assert_eq!(c.session_user(&t), None);
    }

    #[test]
    fn sessions_round_trip() {
        let a = auth(9);
        let t = a.login(IP, "noor", "s3cret").unwrap();
        assert_eq!(a.session_user(&t).as_deref(), Some("noor"));
        a.logout(&t);
        assert_eq!(a.session_user(&t), None);
    }
}
