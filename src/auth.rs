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
}

impl Default for AuthConfig {
    fn default() -> Self {
        AuthConfig {
            attempts: 9,
            window: Duration::from_secs(3600),
            ban: Duration::from_secs(24 * 3600),
            session_ttl: Duration::from_secs(30 * 24 * 3600),
        }
    }
}

struct Session {
    user: String,
    expires: Instant,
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

    pub fn has_users(&self) -> bool {
        !self.users.is_empty()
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
        let now = Instant::now();
        s.retain(|_, v| v.expires > now);
        s.insert(
            t.clone(),
            Session {
                user: user.to_string(),
                expires: now + self.cfg.session_ttl,
            },
        );
        Ok(t)
    }

    pub fn session_user(&self, token: &str) -> Option<String> {
        let s = self.sessions.lock().unwrap();
        s.get(token)
            .filter(|v| v.expires > Instant::now())
            .map(|v| v.user.clone())
    }

    pub fn logout(&self, token: &str) {
        self.sessions.lock().unwrap().remove(token);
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
    fn sessions_round_trip() {
        let a = auth(9);
        let t = a.login(IP, "noor", "s3cret").unwrap();
        assert_eq!(a.session_user(&t).as_deref(), Some("noor"));
        a.logout(&t);
        assert_eq!(a.session_user(&t), None);
    }
}
