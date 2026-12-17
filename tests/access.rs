//! Journeys with a config: users, groups, nested volumes, sign-in, lockout.

use axum::{
    body::Body,
    http::{HeaderMap, Request, StatusCode, header},
};
use base64::Engine;
use http_body_util::BodyExt;
use rs_copyparty::{Info, Listing};
use tower::ServiceExt;

struct Env {
    _dir: tempfile::TempDir,
    app: axum::Router,
}

/// / = public read, family can write
/// /music = family read, guests can't see it
/// /drop = get-only: download with a link, no listing
/// /private/noor = only noor ("private" itself is virtual)
fn setup(extra_server: &str) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    for d in ["share/Photos", "music", "drop", "noor"] {
        std::fs::create_dir_all(r.join(d)).unwrap();
    }
    std::fs::write(r.join("share/readme.txt"), "hi").unwrap();
    std::fs::write(r.join("music/song.mp3"), "la").unwrap();
    std::fs::write(r.join("drop/ticket.pdf"), "pdf").unwrap();
    std::fs::write(r.join("noor/diary.txt"), "dear diary").unwrap();
    // A real folder on disk with the same name as a mount: the mount wins.
    std::fs::create_dir_all(r.join("share/music")).unwrap();
    std::fs::write(r.join("share/music/shadowed.txt"), "x").unwrap();

    let cfg = format!(
        r#"
        [server]
        {extra_server}
        [users]
        noor = "{noor}"
        sara = "sara-pw"
        guest = "guest-pw"
        [groups]
        family = ["noor", "sara"]
        [[volume]]
        url = "/"
        path = "share"
        name = "Home"
        access = {{ read = ["*"], rw = ["@family"] }}
        [[volume]]
        url = "/music"
        path = "music"
        access = {{ read = ["@family"] }}
        [[volume]]
        url = "/drop"
        path = "drop"
        access = {{ get = ["*"] }}
        [[volume]]
        url = "/private/noor"
        path = "noor"
        access = {{ A = ["noor"] }}
        "#,
        noor = rs_copyparty::auth::hash_password("noor-pw")
    );
    let settings = rs_copyparty::config::parse(&cfg, r).unwrap();
    Env { _dir: dir, app: rs_copyparty::app_with(settings) }
}

struct Res {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}
impl Res {
    fn json<T: serde::de::DeserializeOwned>(&self) -> T {
        serde_json::from_slice(&self.body).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&self.body)))
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    fn names(&self) -> Vec<String> {
        self.json::<Listing>().entries.into_iter().map(|e| e.name).collect()
    }
}

async fn send(app: &axum::Router, req: Request<Body>) -> Res {
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    Res { status, headers, body }
}

async fn get(app: &axum::Router, uri: &str, auth: Option<(&str, &str)>) -> Res {
    let mut req = Request::get(uri);
    if let Some((u, p)) = auth {
        let b = base64::engine::general_purpose::STANDARD.encode(format!("{u}:{p}"));
        req = req.header(header::AUTHORIZATION, format!("Basic {b}"));
    }
    send(app, req.body(Body::empty()).unwrap()).await
}

async fn get_with_cookie(app: &axum::Router, uri: &str, cookie: &str) -> Res {
    send(app, Request::get(uri).header(header::COOKIE, cookie).body(Body::empty()).unwrap()).await
}

async fn login(app: &axum::Router, user: &str, pw: &str) -> Res {
    let body = serde_json::json!({ "username": user, "password": pw }).to_string();
    send(
        app,
        Request::post("/api/login").header(header::CONTENT_TYPE, "application/json").body(Body::from(body)).unwrap(),
    )
    .await
}

#[tokio::test]
async fn signed_out_sees_public_volumes_only() {
    let e = setup("");
    let info: Info = get(&e.app, "/api/info", None).await.json();
    assert!(info.accounts && info.user.is_none());
    let urls: Vec<_> = info.volumes.iter().map(|v| v.url.as_str()).collect();
    assert_eq!(urls, ["", "drop"], "music and private are invisible when signed out");
    assert_eq!(info.volumes[0].name, "Home");

    // Root lists its files plus visible mounts; the "music" folder on disk is shadowed by the
    // music volume, which this user can't see, so it is gone entirely.
    let root = get(&e.app, "/api/ls", None).await;
    assert_eq!(root.names(), ["drop", "Photos", "readme.txt"]);
    let ls: Listing = root.json();
    assert!(ls.perms.read && !ls.perms.write);

    let r = get(&e.app, "/api/ls?path=music", None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert!(r.text().contains("login_required"));
    assert_eq!(get(&e.app, "/music/song.mp3", None).await.status, StatusCode::UNAUTHORIZED);
    // A shared link while signed out asks to sign in; the content never leaks.
    let r = get(&e.app, "/private/noor/diary.txt", None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert!(!r.text().contains("dear diary"));
    // Folders that don't exist anywhere are still plain 404s.
    assert_eq!(get(&e.app, "/api/ls?path=nope/deeper", None).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn get_only_volume_downloads_but_never_lists() {
    let e = setup("");
    let r = get(&e.app, "/api/ls?path=drop", None).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert!(r.text().contains("get_only"));
    let r = get(&e.app, "/drop/ticket.pdf", None).await;
    assert_eq!((r.status, r.body.as_slice()), (StatusCode::OK, b"pdf".as_slice()));
}

#[tokio::test]
async fn family_member_signs_in_with_a_cookie() {
    let e = setup("");
    let r = login(&e.app, "sara", "sara-pw").await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let set = r.headers[header::SET_COOKIE].to_str().unwrap().to_string();
    assert!(set.contains("HttpOnly") && set.contains("SameSite=Lax"), "{set}");
    let cookie = set.split(';').next().unwrap().to_string();

    let info: Info = get_with_cookie(&e.app, "/api/info", &cookie).await.json();
    assert_eq!(info.user.as_deref(), Some("sara"));
    let root = info.volumes.iter().find(|v| v.url.is_empty()).unwrap();
    assert!(root.perms.read && root.perms.write && !root.perms.delete);
    assert!(info.volumes.iter().any(|v| v.url == "music"));

    let r = get_with_cookie(&e.app, "/api/ls?path=music", &cookie).await;
    assert_eq!(r.names(), ["song.mp3"]);
    // sara is signed in but not noor: the private volume stays invisible, and "private" too.
    let r = get_with_cookie(&e.app, "/api/ls", &cookie).await;
    assert_eq!(r.names(), ["drop", "music", "Photos", "readme.txt"]);

    // Sign out: the same cookie no longer works.
    let out = send(&e.app, Request::post("/api/logout").header(header::COOKIE, &cookie).body(Body::empty()).unwrap()).await;
    assert!(out.headers[header::SET_COOKIE].to_str().unwrap().contains("Max-Age=0"));
    let info: Info = get_with_cookie(&e.app, "/api/info", &cookie).await.json();
    assert!(info.user.is_none());
}

#[tokio::test]
async fn owner_reaches_a_volume_through_a_virtual_folder() {
    let e = setup("");
    let me = Some(("noor", "noor-pw"));
    let root = get(&e.app, "/api/ls", me).await;
    assert!(root.names().contains(&"private".to_string()));
    let private = get(&e.app, "/api/ls?path=private", me).await;
    assert_eq!(private.status, StatusCode::OK);
    assert_eq!(private.names(), ["noor"]);
    assert!(!private.json::<Listing>().perms.read, "virtual folder: nothing to do here but open");
    assert_eq!(get(&e.app, "/api/ls?path=private/noor", me).await.names(), ["diary.txt"]);
    assert_eq!(get(&e.app, "/private/noor/diary.txt", me).await.body, b"dear diary");
}

#[tokio::test]
async fn signed_in_without_access_is_forbidden_not_asked_to_sign_in() {
    let e = setup("");
    let r = get(&e.app, "/api/ls?path=music", Some(("guest", "guest-pw"))).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert!(r.text().contains("forbidden"));
}

#[tokio::test]
async fn wrong_password_and_unknown_user_get_the_same_answer() {
    let e = setup("");
    let a = login(&e.app, "noor", "nope").await;
    let b = login(&e.app, "nobody", "nope").await;
    assert_eq!(a.status, StatusCode::UNAUTHORIZED);
    assert_eq!(a.text(), b.text());
    assert!(get(&e.app, "/api/info", Some(("noor", "nope"))).await.text().contains("bad_login"));
}

#[tokio::test]
async fn login_refuses_form_posts() {
    let e = setup("");
    let r = send(
        &e.app,
        Request::post("/api/login")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("username=noor&password=noor-pw"))
            .unwrap(),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn repeated_failures_lock_the_address_out() {
    let e = setup("login_attempts = 3\nlockout_minutes = 30");
    for _ in 0..2 {
        assert_eq!(login(&e.app, "noor", "x").await.status, StatusCode::UNAUTHORIZED);
    }
    let r = login(&e.app, "noor", "x").await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(r.text().contains("\"retry_minutes\":30"), "{}", r.text());
    assert_eq!(login(&e.app, "noor", "noor-pw").await.status, StatusCode::TOO_MANY_REQUESTS, "even the right password waits");
}
