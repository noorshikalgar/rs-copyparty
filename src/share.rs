//! Share links: a read-only link to a file or folder, with optional expiry and password.
//!
//! - Made by signed-in users for things they can read. The link stops working if the owner loses that access.
//! - Saved in `<state>/shares.json` (state = RCP_STATE, else the config file's folder), so links survive restarts.
//! - Visitors use `/s/<id>/…` for pages and files and `/api/s/<id>/{ls,zip,thumb}` for data. Those requests are
//!   rewritten to the normal routes with a `Grant` attached; handlers then use the grant instead of the user's access.
//!   Only read routes are reachable this way.
//! - A file share is its folder with only that file visible. Nested volumes are never reachable through a share.
//! - The visitor never sees the owner's real path: listings come back relative to the share.

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::{HeaderValue, StatusCode, Uri, header, request::Parts},
    response::{IntoResponse, Redirect, Response},
};
use base64::Engine;
use serde::{Deserialize, Serialize};
use tower::ServiceExt;

use super::{AppState, client_ip, cookie, identify, json_body};
use crate::{
    access::Perms,
    auth::{self, Secret},
    error::ApiError,
    ui,
    vfs::normalize,
};

#[derive(Clone, Serialize, Deserialize)]
pub struct Share {
    pub id: String,
    pub owner: String,
    /// Where it points, as a URL path ("" = root).
    pub path: String,
    pub dir: bool,
    /// Unix ms.
    pub created: u64,
    pub expires: Option<u64>,
    /// Argon2 hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass: Option<String>,
}

#[derive(Default)]
pub struct Shares {
    file: Option<PathBuf>,
    list: Mutex<Vec<Share>>,
    /// Unlock cookie token → (share id, valid until).
    open: Mutex<HashMap<String, (String, Instant)>>,
}

const UNLOCK_TTL: Duration = Duration::from_secs(24 * 3600);

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn random_id(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    getrandom::getrandom(&mut b).expect("OS random source");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

impl Shares {
    /// Load `<dir>/shares.json`; with no dir, shares live in memory only.
    pub fn load(dir: Option<PathBuf>) -> Shares {
        let file = dir.map(|d| d.join("shares.json"));
        let list = match file.as_ref().map(std::fs::read_to_string) {
            Some(Ok(text)) => serde_json::from_str(&text).unwrap_or_else(|e| {
                let bad = file.as_ref().expect("file").with_extension("json.bad");
                tracing::error!(error = %e, kept = %crate::log::path(&bad), "shares.json is broken; starting with no shares");
                let _ = std::fs::rename(file.as_ref().expect("file"), bad);
                Vec::new()
            }),
            _ => Vec::new(),
        };
        Shares {
            file,
            list: Mutex::new(list),
            open: Mutex::default(),
        }
    }

    fn save(&self, list: &[Share]) -> Result<(), ApiError> {
        let Some(f) = &self.file else { return Ok(()) };
        let tmp = f.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(list).expect("serializable"))?;
        std::fs::rename(&tmp, f)?;
        Ok(())
    }

    fn get(&self, id: &str) -> Option<Share> {
        self.list
            .lock()
            .expect("lock")
            .iter()
            .find(|s| s.id == id)
            .cloned()
    }

    fn unlocked(&self, id: &str, token: Option<&str>) -> bool {
        let Some(t) = token else { return false };
        let mut open = self.open.lock().expect("lock");
        open.retain(|_, (_, until)| *until > Instant::now());
        open.get(t).is_some_and(|(sid, _)| sid == id)
    }
}

/// What a share lets its visitor see. Attached to rewritten requests.
#[derive(Clone)]
pub struct Grant {
    /// Folder the share starts at (URL path).
    pub base: String,
    /// For a file share: the one visible name in `base`.
    pub only: Option<String>,
    /// URL of the volume holding `base`; other volumes stay out of reach.
    pub vol: String,
}

const READ: Perms = Perms {
    read: true,
    get: true,
    write: false,
    mv: false,
    delete: false,
    admin: false,
    dots: false,
};

impl Grant {
    pub fn perms(&self, vol: &str, path: &str) -> Perms {
        if vol != self.vol {
            return Perms::default();
        }
        let inside = match &self.only {
            Some(n) => path == self.base || path == join(&self.base, n),
            None => {
                self.base.is_empty()
                    || path == self.base
                    || path.starts_with(&format!("{}/", self.base))
            }
        };
        if inside { READ } else { Perms::default() }
    }

    /// `path` as the visitor sees it.
    pub fn relative(&self, path: &str) -> String {
        path.strip_prefix(&self.base)
            .unwrap_or(path)
            .trim_start_matches('/')
            .to_string()
    }
}

fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else if b.is_empty() {
        a.to_string()
    } else {
        format!("{a}/{b}")
    }
}

fn cookie_name(id: &str) -> String {
    format!("rcp_s_{id}")
}

// ---------- checks ----------

/// The share, if it exists, hasn't expired, and its owner can still read what it points at.
fn live(s: &AppState, id: &str) -> Result<(Share, Grant), ApiError> {
    let sh = s.shares.get(id).ok_or(ApiError::NotFound)?;
    if sh.expires.is_some_and(|e| e <= now_ms()) {
        return Err(ApiError::ShareExpired);
    }
    let (vol, _) = s.vfs.locate(&sh.path).ok_or(ApiError::NotFound)?;
    let p = vol.access.perms_for(Some(&sh.owner), &s.auth.groups);
    if !(if sh.dir { p.read } else { p.can_download() }) {
        return Err(ApiError::NotFound);
    }
    let grant = if sh.dir {
        Grant {
            base: sh.path.clone(),
            only: None,
            vol: vol.url.clone(),
        }
    } else {
        let (dir, name) = sh.path.rsplit_once('/').unwrap_or(("", &sh.path));
        Grant {
            base: dir.to_string(),
            only: Some(name.to_string()),
            vol: vol.url.clone(),
        }
    };
    Ok((sh, grant))
}

fn open(s: &AppState, parts: &Parts, id: &str) -> Result<Grant, ApiError> {
    let (sh, grant) = live(s, id)?;
    if sh.pass.is_some()
        && !s
            .shares
            .unlocked(id, cookie(&parts.headers, &cookie_name(id)))
    {
        return Err(ApiError::ShareLocked);
    }
    Ok(grant)
}

// ---------- owner endpoints ----------

#[derive(Deserialize)]
pub struct NewShare {
    path: String,
    /// None = never expires.
    hours: Option<u64>,
    password: Option<String>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ShareOut {
    pub id: String,
    pub url: String,
    pub name: String,
    pub path: String,
    pub dir: bool,
    pub created: u64,
    pub expires: Option<u64>,
    pub password: bool,
    pub expired: bool,
    /// Who made it: shown in the admin list.
    #[serde(default)]
    pub owner: String,
}

fn out(sh: &Share, root_name: &str) -> ShareOut {
    ShareOut {
        id: sh.id.clone(),
        url: format!("/s/{}/", sh.id),
        name: sh
            .path
            .rsplit('/')
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or(root_name)
            .to_string(),
        path: sh.path.clone(),
        dir: sh.dir,
        created: sh.created,
        expires: sh.expires,
        password: sh.pass.is_some(),
        expired: sh.expires.is_some_and(|e| e <= now_ms()),
        owner: sh.owner.clone(),
    }
}

fn root_name(s: &AppState, path: &str) -> String {
    s.vfs
        .locate(path)
        .map(|(v, _)| v.name.clone())
        .unwrap_or_else(|| "Files".into())
}

pub async fn create(
    State(s): State<AppState>,
    req: Request,
) -> Result<(StatusCode, Json<ShareOut>), ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?.ok_or(ApiError::LoginRequired)?;
    let b: NewShare = json_body(body, 16 * 1024).await?;
    let path = normalize(&b.path).ok_or(ApiError::BadPath)?;
    let (vol, rel) = s.vfs.locate(&path).ok_or(ApiError::NotFound)?;
    let p = vol.access.perms_for(Some(&user), &s.auth.groups);
    if !p.any() {
        return Err(ApiError::NotFound);
    }
    let abs = s.vfs.resolve(vol, &rel)?;
    let dir = abs.is_dir();
    if !(if dir { p.read } else { p.can_download() }) {
        return Err(ApiError::Forbidden);
    }
    if b.hours.is_some_and(|h| h == 0 || h > 24 * 366) {
        return Err(ApiError::BadRequest(
            "Pick an expiry between 1 hour and a year, or none.".into(),
        ));
    }
    let pass = match b.password.as_deref().map(str::trim) {
        Some(pw) if !pw.is_empty() => {
            if pw.chars().count() < 4 {
                return Err(ApiError::BadRequest(
                    "Use a password of at least 4 characters.".into(),
                ));
            }
            let pw = pw.to_string();
            Some(
                tokio::task::spawn_blocking(move || auth::hash_password(&pw))
                    .await
                    .map_err(|e| ApiError::Io(std::io::Error::other(e)))?,
            )
        }
        _ => None,
    };
    let created = now_ms();
    let sh = Share {
        id: random_id(9),
        owner: user.clone(),
        path: path.clone(),
        dir,
        created,
        expires: b.hours.map(|h| created + h * 3_600_000),
        pass,
    };
    {
        let mut list = s.shares.list.lock().expect("lock");
        // Drop links that expired over a week ago while we're here.
        let cutoff = created.saturating_sub(7 * 86_400_000);
        list.retain(|x| x.expires.is_none_or(|e| e > cutoff));
        list.push(sh.clone());
        s.shares.save(&list)?;
    }
    tracing::info!(id = %crate::log::short(&sh.id), path = %path, user = %user, expires = %crate::log::until(sh.expires), password = if sh.pass.is_some() { "yes" } else { "no" }, "share created");
    Ok((StatusCode::CREATED, Json(out(&sh, &root_name(&s, &path)))))
}

/// True when `user` is an admin of the volume holding a share: they may see and remove anyone's links there.
fn admin_of(s: &AppState, user: &str, path: &str) -> bool {
    s.vfs
        .locate(path)
        .is_some_and(|(v, _)| v.access.perms_for(Some(user), &s.auth.groups).admin)
}

/// Links that work now: `user`'s own, and everyone's on volumes they are an admin of.
pub(crate) fn count_live(s: &AppState, user: &str) -> u64 {
    let ids: Vec<String> = s
        .shares
        .list
        .lock()
        .expect("lock")
        .iter()
        .filter(|x| x.owner == user || admin_of(s, user, &x.path))
        .map(|x| x.id.clone())
        .collect();
    ids.iter().filter(|id| live(s, id).is_ok()).count() as u64
}

#[derive(Deserialize)]
pub struct MineQ {
    #[serde(default)]
    all: bool,
}

/// Your links; with `?all=true`, every link on the volumes you are an admin of.
pub async fn mine(
    State(s): State<AppState>,
    Query(q): Query<MineQ>,
    req: Request,
) -> Result<Json<Vec<ShareOut>>, ApiError> {
    let (parts, _) = req.into_parts();
    let user = identify(&s, &parts)?.ok_or(ApiError::LoginRequired)?;
    let list = s
        .shares
        .list
        .lock()
        .expect("lock")
        .iter()
        .filter(|x| {
            if q.all {
                admin_of(&s, &user, &x.path)
            } else {
                x.owner == user
            }
        })
        .cloned()
        .collect::<Vec<_>>();
    let mut v: Vec<ShareOut> = list
        .iter()
        .map(|x| out(x, &root_name(&s, &x.path)))
        .collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.created));
    Ok(Json(v))
}

pub async fn revoke(
    State(s): State<AppState>,
    Path(id): Path<String>,
    req: Request,
) -> Result<StatusCode, ApiError> {
    let (parts, _) = req.into_parts();
    let user = identify(&s, &parts)?.ok_or(ApiError::LoginRequired)?;
    let mut list = s.shares.list.lock().expect("lock");
    let before = list.len();
    let may = |x: &Share| x.owner == user || admin_of(&s, &user, &x.path);
    list.retain(|x| !(x.id == id && may(x)));
    if list.len() == before {
        return Err(ApiError::NotFound);
    }
    s.shares.save(&list)?;
    s.shares
        .open
        .lock()
        .expect("lock")
        .retain(|_, (sid, _)| *sid != id);
    tracing::info!(id = %crate::log::short(&id), user = %user, "share removed");
    Ok(StatusCode::NO_CONTENT)
}

// ---------- visitor endpoints ----------

#[derive(Serialize, Deserialize, Debug)]
pub struct ShareInfo {
    pub name: String,
    pub dir: bool,
    pub owner: String,
    pub expires: Option<u64>,
    /// Needs a password before anything else works.
    pub locked: bool,
}

pub async fn info(
    State(s): State<AppState>,
    Path(id): Path<String>,
    req: Request,
) -> Result<Json<ShareInfo>, ApiError> {
    let (parts, _) = req.into_parts();
    let (sh, _) = live(&s, &id)?;
    let locked = sh.pass.is_some()
        && !s
            .shares
            .unlocked(&id, cookie(&parts.headers, &cookie_name(&id)));
    Ok(Json(ShareInfo {
        name: out(&sh, &root_name(&s, &sh.path)).name,
        dir: sh.dir,
        owner: sh.owner,
        expires: sh.expires,
        locked,
    }))
}

#[derive(Deserialize)]
pub struct Unlock {
    password: String,
}

/// POST /api/s/{id}/unlock (the only POST under /api/s/).
pub async fn unlock(
    State(c): State<Ctx>,
    Path((id, op)): Path<(String, String)>,
    req: Request,
) -> Result<Response, ApiError> {
    if op != "unlock" {
        return Err(ApiError::NotFound);
    }
    let s = c.s;
    let (parts, body) = req.into_parts();
    if !parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"))
    {
        return Err(ApiError::BadRequest("Send JSON.".into()));
    }
    let b: Unlock = json_body(body, 4096).await?;
    let ip = client_ip(&s, &parts);
    if let Some(m) = s.auth.banned_minutes(ip) {
        return Err(ApiError::Banned(m));
    }
    let (sh, _) = live(&s, &id)?;
    let Some(hash) = sh.pass else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let ok = tokio::task::spawn_blocking(move || auth::check(&Secret::Hash(hash), &b.password))
        .await
        .map_err(|e| ApiError::Io(std::io::Error::other(e)))?;
    if !ok {
        s.auth.record_fail(ip);
        return Err(ApiError::BadPassword);
    }
    let token = random_id(24);
    s.shares
        .open
        .lock()
        .expect("lock")
        .insert(token.clone(), (id.clone(), Instant::now() + UNLOCK_TTL));
    let c = format!(
        "{}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}",
        cookie_name(&id),
        UNLOCK_TTL.as_secs()
    );
    let mut res = StatusCode::NO_CONTENT.into_response();
    res.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&c).expect("ascii cookie"),
    );
    Ok(res)
}

/// The app's normal routes, which shared requests are rewritten to.
#[derive(Clone)]
pub struct Ctx {
    pub s: AppState,
    pub inner: Router,
}

async fn forward(
    c: &Ctx,
    mut parts: Parts,
    body: axum::body::Body,
    uri: String,
    grant: Grant,
) -> Response {
    let Ok(u) = uri.parse::<Uri>() else {
        return ApiError::BadPath.into_response();
    };
    parts.uri = u;
    // The visitor acts only through the grant, never as a signed-in user.
    parts.headers.remove(header::AUTHORIZATION);
    parts.extensions.insert(grant);
    match c
        .inner
        .clone()
        .oneshot(Request::from_parts(parts, body))
        .await
    {
        Ok(r) => r,
        Err(never) => match never {},
    }
}

/// GET /api/s/{id}/{ls|zip|thumb}?…: the read API, inside the share.
pub async fn api(
    State(c): State<Ctx>,
    Path((id, op)): Path<(String, String)>,
    req: Request,
) -> Response {
    let (parts, body) = req.into_parts();
    let grant = match open(&c.s, &parts, &id) {
        Ok(g) => g,
        Err(e) => return e.into_response(),
    };
    if !matches!(op.as_str(), "ls" | "zip" | "thumb") {
        return ApiError::NotFound.into_response();
    }
    // Paths in the query are relative to the share: put the share's folder in front.
    // (The serializer isn't Send: build the URI before any await.)
    let uri = {
        let q = parts.uri.query().unwrap_or("");
        let mut ser = form_urlencoded::Serializer::new(String::new());
        let mut saw = false;
        for (k, v) in form_urlencoded::parse(q.as_bytes()) {
            if k == "path" || k == "dir" {
                saw = true;
                ser.append_pair(&k, &join(&grant.base, v.trim_matches('/')));
            } else {
                ser.append_pair(&k, &v);
            }
        }
        if !saw && op != "thumb" {
            ser.append_pair(if op == "zip" { "dir" } else { "path" }, &grant.base);
        }
        format!("/api/{op}?{}", ser.finish())
    };
    forward(&c, parts, body, uri, grant).await
}

/// GET /s/{id}/…: the app page for folders, the bytes for files.
pub async fn files(State(c): State<Ctx>, req: Request) -> Response {
    let (parts, body) = req.into_parts();
    let raw = parts.uri.path().to_string();
    let rest = raw.strip_prefix("/s/").unwrap_or("");
    let (id, tail) = rest
        .split_once('/')
        .map(|(a, b)| (a, Some(b)))
        .unwrap_or((rest, None));
    let Some(tail) = tail else {
        return Redirect::permanent(&format!("/s/{id}/")).into_response();
    };
    let wants_html = parts
        .headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("text/html"));
    let grant = match open(&c.s, &parts, id) {
        Ok(g) => g,
        // The page explains (missing, expired, password) after asking /api/s/{id}.
        Err(e) if wants_html => {
            return ui::index(if matches!(e, ApiError::ShareLocked) {
                StatusCode::OK
            } else {
                e.status()
            });
        }
        Err(e) => return e.into_response(),
    };
    let base: String = grant
        .base
        .split('/')
        .filter(|x| !x.is_empty())
        .map(|seg| format!("/{}", crate::zip::pct(seg)))
        .collect();
    let mut uri = format!("{base}/{tail}");
    if let Some(q) = parts.uri.query() {
        uri = format!("{uri}?{q}");
    }
    forward(&c, parts, body, uri, grant).await
}
