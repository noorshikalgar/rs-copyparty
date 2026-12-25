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
    root: std::path::PathBuf,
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
    Env {
        root: dir.path().to_path_buf(),
        _dir: dir,
        app: rs_copyparty::app_with(settings),
    }
}

struct Res {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}
impl Res {
    fn json<T: serde::de::DeserializeOwned>(&self) -> T {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&self.body)))
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    fn names(&self) -> Vec<String> {
        self.json::<Listing>()
            .entries
            .into_iter()
            .map(|e| e.name)
            .collect()
    }
}

async fn send(app: &axum::Router, req: Request<Body>) -> Res {
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    Res {
        status,
        headers,
        body,
    }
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
    send(
        app,
        Request::get(uri)
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await
}

async fn login(app: &axum::Router, user: &str, pw: &str) -> Res {
    let body = serde_json::json!({ "username": user, "password": pw }).to_string();
    send(
        app,
        Request::post("/api/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap(),
    )
    .await
}

#[tokio::test]
async fn signed_out_sees_public_volumes_only() {
    let e = setup("");
    let info: Info = get(&e.app, "/api/info", None).await.json();
    assert!(info.accounts && info.user.is_none());
    let urls: Vec<_> = info.volumes.iter().map(|v| v.url.as_str()).collect();
    assert_eq!(
        urls,
        ["", "drop"],
        "music and private are invisible when signed out"
    );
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
    assert_eq!(
        get(&e.app, "/music/song.mp3", None).await.status,
        StatusCode::UNAUTHORIZED
    );
    // A shared link while signed out asks to sign in; the content never leaks.
    let r = get(&e.app, "/private/noor/diary.txt", None).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert!(!r.text().contains("dear diary"));
    // Folders that don't exist anywhere are still plain 404s.
    assert_eq!(
        get(&e.app, "/api/ls?path=nope/deeper", None).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn get_only_volume_downloads_but_never_lists() {
    let e = setup("");
    let r = get(&e.app, "/api/ls?path=drop", None).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert!(r.text().contains("get_only"));
    let r = get(&e.app, "/drop/ticket.pdf", None).await;
    assert_eq!(
        (r.status, r.body.as_slice()),
        (StatusCode::OK, b"pdf".as_slice())
    );
}

#[tokio::test]
async fn family_member_signs_in_with_a_cookie() {
    let e = setup("");
    let r = login(&e.app, "sara", "sara-pw").await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let set = r.headers[header::SET_COOKIE].to_str().unwrap().to_string();
    assert!(
        set.contains("HttpOnly") && set.contains("SameSite=Lax"),
        "{set}"
    );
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
    let out = send(
        &e.app,
        Request::post("/api/logout")
            .header(header::COOKIE, &cookie)
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert!(
        out.headers[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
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
    assert!(
        !private.json::<Listing>().perms.read,
        "virtual folder: nothing to do here but open"
    );
    assert_eq!(
        get(&e.app, "/api/ls?path=private/noor", me).await.names(),
        ["diary.txt"]
    );
    assert_eq!(
        get(&e.app, "/private/noor/diary.txt", me).await.body,
        b"dear diary"
    );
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
    assert!(
        get(&e.app, "/api/info", Some(("noor", "nope")))
            .await
            .text()
            .contains("bad_login")
    );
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
        assert_eq!(
            login(&e.app, "noor", "x").await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    let r = login(&e.app, "noor", "x").await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(r.text().contains("\"retry_minutes\":30"), "{}", r.text());
    assert_eq!(
        login(&e.app, "noor", "noor-pw").await.status,
        StatusCode::TOO_MANY_REQUESTS,
        "even the right password waits"
    );
}

// ---------- P4: uploads ----------

fn hashes(data: &[u8]) -> Vec<String> {
    let c = rs_copyparty::upload::chunk_size(data.len() as u64) as usize;
    data.chunks(c)
        .map(|x| blake3::hash(x).to_hex().to_string())
        .collect()
}

async fn post_json(
    app: &axum::Router,
    uri: &str,
    auth: Option<(&str, &str)>,
    body: serde_json::Value,
) -> Res {
    let mut req = Request::post(uri).header(header::CONTENT_TYPE, "application/json");
    if let Some((u, p)) = auth {
        let b = base64::engine::general_purpose::STANDARD.encode(format!("{u}:{p}"));
        req = req.header(header::AUTHORIZATION, format!("Basic {b}"));
    }
    send(app, req.body(Body::from(body.to_string())).unwrap()).await
}

async fn put_chunk(
    app: &axum::Router,
    id: &str,
    i: usize,
    auth: (&str, &str),
    data: Vec<u8>,
) -> Res {
    let b = base64::engine::general_purpose::STANDARD.encode(format!("{}:{}", auth.0, auth.1));
    let req = Request::put(format!("/api/up/{id}/{i}"))
        .header(header::AUTHORIZATION, format!("Basic {b}"));
    send(app, req.body(Body::from(data)).unwrap()).await
}

#[tokio::test]
async fn family_uploads_in_chunks_resumes_and_never_overwrites() {
    let e = setup("");
    let me = ("sara", "sara-pw");
    // 2.5 MiB → 3 chunks of 1 MiB.
    let data: Vec<u8> = (0..2_621_440u32).map(|i| (i % 251) as u8).collect();
    let hs = hashes(&data);
    assert_eq!(hs.len(), 3);
    let body = serde_json::json!({ "dir": "Photos", "name": "big.bin", "size": data.len(), "lmod": 1_700_000_000_000u64, "hashes": hs });
    let r: rs_copyparty::upload::HandshakeReply =
        post_json(&e.app, "/api/up", Some(me), body.clone())
            .await
            .json();
    assert_eq!(
        (r.name.as_str(), r.need.clone()),
        ("big.bin", vec![0, 1, 2])
    );
    let mib = 1024 * 1024;

    // A damaged chunk is refused.
    let mut bad = data[..mib].to_vec();
    bad[7] ^= 1;
    assert_eq!(
        put_chunk(&e.app, &r.id, 0, me, bad).await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        put_chunk(&e.app, &r.id, 0, me, data[..mib].to_vec())
            .await
            .status,
        StatusCode::OK
    );

    // Connection drops; asking again lists only what is missing.
    let again: rs_copyparty::upload::HandshakeReply =
        post_json(&e.app, "/api/up", Some(me), body.clone())
            .await
            .json();
    assert_eq!(
        (again.id.as_str(), again.need.clone()),
        (r.id.as_str(), vec![1, 2])
    );
    // Someone else can't write into sara's upload.
    assert_eq!(
        put_chunk(
            &e.app,
            &r.id,
            1,
            ("noor", "noor-pw"),
            data[mib..2 * mib].to_vec()
        )
        .await
        .status,
        StatusCode::GONE
    );

    put_chunk(&e.app, &r.id, 2, me, data[2 * mib..].to_vec()).await;
    let last: rs_copyparty::upload::ChunkReply =
        put_chunk(&e.app, &r.id, 1, me, data[mib..2 * mib].to_vec())
            .await
            .json();
    assert!(last.done);
    let got = get(&e.app, "/Photos/big.bin", None).await;
    assert_eq!(got.body, data);
    let ls = get(&e.app, "/api/ls?path=Photos", None).await;
    assert_eq!(
        ls.names(),
        ["big.bin"],
        "no .part file left, and dot files stay hidden"
    );

    // Same name again: a new name, never an overwrite.
    let small = b"hello".to_vec();
    let r2: rs_copyparty::upload::HandshakeReply = post_json(
        &e.app,
        "/api/up",
        Some(me),
        serde_json::json!({ "dir": "Photos", "name": "big.bin", "size": 5, "hashes": hashes(&small) }),
    )
    .await
    .json();
    assert_eq!(r2.name, "big (1).bin");
}

#[tokio::test]
async fn uploads_and_folders_need_write_access_and_clean_names() {
    let e = setup("");
    let body = serde_json::json!({ "dir": "", "name": "x.txt", "size": 1, "hashes": [blake3::hash(b"x").to_hex().to_string()] });
    assert_eq!(
        post_json(&e.app, "/api/up", None, body.clone())
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        post_json(&e.app, "/api/up", Some(("guest", "guest-pw")), body)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let mk = |name: &str| serde_json::json!({ "dir": "", "name": name });
    assert_eq!(
        post_json(
            &e.app,
            "/api/mkdir",
            Some(("sara", "sara-pw")),
            mk("Eid 2027")
        )
        .await
        .status,
        StatusCode::CREATED
    );
    assert_eq!(
        post_json(
            &e.app,
            "/api/mkdir",
            Some(("sara", "sara-pw")),
            mk("Eid 2027")
        )
        .await
        .status,
        StatusCode::CONFLICT
    );
    for bad in [".git", "a/b", "..", "x:y"] {
        assert_eq!(
            post_json(&e.app, "/api/mkdir", Some(("sara", "sara-pw")), mk(bad))
                .await
                .status,
            StatusCode::BAD_REQUEST,
            "{bad}"
        );
    }
    assert_eq!(
        post_json(
            &e.app,
            "/api/mkdir",
            Some(("sara", "sara-pw")),
            serde_json::json!({ "dir": "../..", "name": "x" })
        )
        .await
        .status,
        StatusCode::BAD_REQUEST
    );
    assert!(
        get(&e.app, "/api/ls", None)
            .await
            .names()
            .contains(&"Eid 2027".to_string())
    );
}

// ---------- P5: rename, move, trash ----------

#[tokio::test]
async fn owner_renames_moves_trashes_and_restores() {
    let e = setup("");
    let me = Some(("noor", "noor-pw"));
    let r = post_json(
        &e.app,
        "/api/rename",
        me,
        serde_json::json!({ "path": "private/noor/diary.txt", "name": "journal.txt" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    assert_eq!(
        post_json(
            &e.app,
            "/api/mkdir",
            me,
            serde_json::json!({ "dir": "private/noor", "name": "Old" })
        )
        .await
        .status,
        StatusCode::CREATED
    );
    let r = post_json(
        &e.app,
        "/api/move",
        me,
        serde_json::json!({ "paths": ["private/noor/journal.txt"], "to": "private/noor/Old" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    assert_eq!(
        get(&e.app, "/api/ls?path=private/noor/Old", me)
            .await
            .names(),
        ["journal.txt"]
    );
    // A folder can't go inside itself.
    let r = post_json(
        &e.app,
        "/api/move",
        me,
        serde_json::json!({ "paths": ["private/noor/Old"], "to": "private/noor/Old" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);

    let t: rs_copyparty::Trashed = post_json(
        &e.app,
        "/api/delete",
        me,
        serde_json::json!({ "paths": ["private/noor/Old/journal.txt"] }),
    )
    .await
    .json();
    assert!(
        get(&e.app, "/api/ls?path=private/noor/Old", me)
            .await
            .names()
            .is_empty(),
        "gone, and .trash stays hidden"
    );
    assert_eq!(
        get(&e.app, "/api/ls?path=private/noor", me).await.names(),
        ["Old"]
    );
    let r = post_json(
        &e.app,
        "/api/restore",
        me,
        serde_json::json!({ "dir": "private/noor/Old", "ids": t.ids }),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{}", r.text());
    assert_eq!(
        get(&e.app, "/private/noor/Old/journal.txt", me).await.body,
        b"dear diary"
    );
}

#[tokio::test]
async fn file_ops_respect_permissions_and_protect_volumes() {
    let e = setup("");
    let sara = Some(("sara", "sara-pw")); // rw on "/", no move/delete
    let r = post_json(
        &e.app,
        "/api/rename",
        sara,
        serde_json::json!({ "path": "readme.txt", "name": "x.txt" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = post_json(
        &e.app,
        "/api/delete",
        sara,
        serde_json::json!({ "paths": ["readme.txt"] }),
    )
    .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let noor = Some(("noor", "noor-pw"));
    for p in ["private/noor", "private", "music"] {
        let r = post_json(
            &e.app,
            "/api/delete",
            noor,
            serde_json::json!({ "paths": [p] }),
        )
        .await;
        assert_ne!(r.status, StatusCode::OK, "{p}");
    }
    let r = post_json(
        &e.app,
        "/api/rename",
        noor,
        serde_json::json!({ "path": "private/noor/diary.txt", "name": "../x" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        get(&e.app, "/private/noor/diary.txt", noor).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn copying_needs_read_there_and_write_here_and_keeps_the_original() {
    let e = setup("");
    let copy = |who: &'static str, from: &'static str, to: &'static str| {
        let app = e.app.clone();
        let pw = format!("{who}-pw");
        async move {
            post_json(
                &app,
                "/api/copy",
                Some((who, &pw)),
                serde_json::json!({ "paths": [from], "to": to }),
            )
            .await
        }
    };
    // Read-only music into the shared folder: fine, and twice gives a second name.
    let r = copy("sara", "music/song.mp3", "Photos").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    let r: rs_copyparty::Moved = copy("sara", "music/song.mp3", "Photos").await.json();
    assert_eq!(r.names, ["song (1).mp3"]);
    assert_eq!(
        get(&e.app, "/music/song.mp3", Some(("sara", "sara-pw")))
            .await
            .body,
        b"la"
    );
    // Into a read-only folder, from a place that can't be read, or a folder that holds volumes.
    assert_eq!(
        copy("sara", "readme.txt", "music").await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        copy("sara", "private/noor/diary.txt", "Photos")
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        copy("guest", "music/song.mp3", "Photos").await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        copy("sara", "drop/ticket.pdf", "Photos").await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        copy("noor", "private", "Photos").await.status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        copy("noor", "music", "Photos").await.status,
        StatusCode::BAD_REQUEST
    );
    // A folder can't go inside itself.
    assert_eq!(
        copy("sara", "Photos", "Photos").await.status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        get(&e.app, "/api/ls?path=Photos", None).await.names(),
        ["song (1).mp3", "song.mp3"]
    );
}

#[tokio::test]
async fn the_trash_lists_restores_and_empties_only_where_you_may_delete() {
    let e = setup("");
    let noor = Some(("noor", "noor-pw"));
    let sara = Some(("sara", "sara-pw"));
    let vol = e.root.join("noor");
    std::fs::create_dir_all(vol.join("Trips/Goa")).unwrap();
    std::fs::write(vol.join("Trips/Goa/plan.txt"), "beach").unwrap();
    for p in ["Trips/Goa/plan.txt", "Trips", "diary.txt"] {
        let p = format!("private/noor/{p}");
        let r = post_json(
            &e.app,
            "/api/delete",
            noor,
            serde_json::json!({ "paths": [p] }),
        )
        .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    }
    let list =
        async |who| -> rs_copyparty::TrashList { get(&e.app, "/api/trash", who).await.json() };
    let act = async |url: &str, who, ids: &[&str]| {
        post_json(
            &e.app,
            url,
            who,
            serde_json::json!({ "dir": "private/noor", "ids": ids }),
        )
        .await
        .status
    };
    let t = list(noor).await;
    let at = |n: &str| t.items.iter().find(|i| i.name == n).unwrap();
    assert_eq!((t.items.len(), t.days), (3, 30));
    assert_eq!(at("plan.txt").from, "private/noor/Trips/Goa");
    assert_eq!((at("plan.txt").size, at("plan.txt").replaced), (5, false));
    assert_eq!(at("diary.txt").from, "private/noor");

    // Others see nothing of it and can't touch it, not even with the right id.
    assert!(list(sara).await.items.is_empty() && list(None).await.items.is_empty());
    for url in ["/api/restore", "/api/purge"] {
        assert_ne!(
            act(url, sara, &[&at("diary.txt").id]).await,
            StatusCode::NO_CONTENT
        );
        for bad in ["", "..", "../..", ".origin", "a/b"] {
            assert_eq!(
                act(url, noor, &[bad]).await,
                StatusCode::BAD_REQUEST,
                "{bad}"
            );
        }
    }
    assert_eq!(list(noor).await.items.len(), 3);

    // The folder it was in is in the trash too: it is made again.
    assert_eq!(
        act("/api/restore", noor, &[&at("plan.txt").id]).await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        std::fs::read_to_string(vol.join("Trips/Goa/plan.txt")).unwrap(),
        "beach"
    );
    // A new diary was started: the old one comes back beside it.
    std::fs::write(vol.join("diary.txt"), "new").unwrap();
    assert!(
        list(noor)
            .await
            .items
            .iter()
            .any(|i| i.name == "diary.txt" && i.replaced)
    );
    act("/api/restore", noor, &[&at("diary.txt").id]).await;
    assert_eq!(
        std::fs::read_to_string(vol.join("diary.txt")).unwrap(),
        "new"
    );
    assert_eq!(
        std::fs::read_to_string(vol.join("diary (1).txt")).unwrap(),
        "dear diary"
    );

    // Gone for good, and asking twice is no error. What is not in the trash stays.
    let id = &at("Trips").id;
    assert_eq!(act("/api/purge", noor, &[id]).await, StatusCode::NO_CONTENT);
    assert_eq!(act("/api/purge", noor, &[id]).await, StatusCode::NO_CONTENT);
    assert!(list(noor).await.items.is_empty());
    assert!(!vol.join(".trash").join(id).exists() && vol.join("Trips/Goa/plan.txt").exists());
}

#[tokio::test]
async fn editing_text_keeps_the_old_version_and_never_overwrites_someone_elses_work() {
    let e = setup("");
    let noor = Some(("noor", "noor-pw"));
    let doc = e.root.join("noor/diary.txt");
    let save = async |who, path: &str, text: &str, base: Option<&str>| {
        post_json(
            &e.app,
            "/api/save",
            who,
            serde_json::json!({ "path": path, "text": text, "base": base }),
        )
        .await
    };
    let hash = |s: &str| blake3::hash(s.as_bytes()).to_hex().to_string();
    let p = "private/noor/diary.txt";

    let r = save(noor, p, "day 2\r\n", Some(&hash("dear diary"))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    let r: rs_copyparty::save::Saved = r.json();
    assert_eq!(r.hash, hash("day 2\r\n"));
    assert_eq!(std::fs::read(&doc).unwrap(), b"day 2\r\n");
    let old = vec![("diary.txt".to_string(), "dear diary".to_string())];
    assert_eq!(trashed(&e.root.join("noor")), old);

    // Saving the same again makes no new version.
    assert_eq!(
        save(noor, p, "day 2\r\n", Some(&r.hash)).await.status,
        StatusCode::OK
    );
    assert_eq!(trashed(&e.root.join("noor")), old);

    // Changed on disk meanwhile: refused, until the person says so. Then that version is kept too.
    std::fs::write(&doc, "from the phone").unwrap();
    let no = save(noor, p, "day 3", Some(&r.hash)).await;
    assert_eq!(no.status, StatusCode::CONFLICT);
    assert!(no.text().contains("\"changed\""));
    assert_eq!(std::fs::read(&doc).unwrap(), b"from the phone");
    assert_eq!(save(noor, p, "day 3", None).await.status, StatusCode::OK);
    assert_eq!(std::fs::read(&doc).unwrap(), b"day 3");
    assert_eq!(trashed(&e.root.join("noor")).len(), 2);

    // Who may not replace files may not edit them; hidden, missing and folder paths are no way in.
    let sara = Some(("sara", "sara-pw")); // rw on "/", no delete
    assert_eq!(
        save(sara, "readme.txt", "x", None).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        save(None, "readme.txt", "x", None).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(save(sara, p, "x", None).await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        save(noor, "private/noor/new.txt", "x", None).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        save(noor, "private/noor", "x", None).await.status,
        StatusCode::BAD_REQUEST
    );
    for bad in ["private/noor/.trash/x", "private/noor/../../x"] {
        assert!(save(noor, bad, "x", None).await.status.is_client_error());
    }
    assert_eq!(
        std::fs::read(e.root.join("share/readme.txt")).unwrap(),
        b"hi"
    );
}

// ---------- zip ----------

#[tokio::test]
async fn zipping_and_unzipping_on_the_server_needs_read_and_write() {
    let e = setup("");
    let noor = Some(("noor", "noor-pw"));
    let sara = Some(("sara", "sara-pw"));
    let text = "the same line again and again\n".repeat(20_000);
    std::fs::write(e.root.join("share/Photos/log.txt"), &text).unwrap();
    std::fs::write(e.root.join("share/Photos/.secret"), "no").unwrap();
    let pack = async |dir: &str, names: &[&str], who| {
        post_json(
            &e.app,
            "/api/pack",
            who,
            serde_json::json!({"dir": dir, "names": names}),
        )
        .await
    };
    let unzip = async |path: &str, who| {
        post_json(&e.app, "/api/unzip", who, serde_json::json!({"path": path})).await
    };

    // One item is named after itself, several after their folder. Sizes say whether it was worth it.
    let r = pack("", &["Photos"], sara).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    let m: rs_copyparty::Moved = r.json();
    assert_eq!(m.names, ["Photos.zip"]);
    let (before, after) = m.sizes.unwrap();
    assert!(
        before == text.len() as u64 && after < before / 50,
        "{after}"
    );
    let m: rs_copyparty::Moved = pack("", &["Photos", "readme.txt"], sara).await.json();
    assert_eq!(m.names, ["share.zip"]);
    let m: rs_copyparty::Moved = pack("", &["Photos"], sara).await.json();
    assert_eq!(m.names, ["Photos (1).zip"], "never overwritten");

    // Back again, beside the original, without the dot file.
    let m: rs_copyparty::Moved = unzip("Photos.zip", sara).await.json();
    assert_eq!((m.names[0].as_str(), m.skipped), ("Photos (1)", 0));
    let back = e.root.join("share/Photos (1)");
    assert_eq!(std::fs::read_to_string(back.join("log.txt")).unwrap(), text);
    assert!(!back.join(".secret").exists());

    // A volume nobody may see from here is not in the zip; the name of one that can't be read is no way in.
    let m: rs_copyparty::Moved = pack("", &["music"], sara).await.json();
    let f = std::fs::File::open(e.root.join("share").join(&m.names[0])).unwrap();
    let z = zip::ZipArchive::new(f).unwrap();
    assert!(z.file_names().any(|n| n == "music/song.mp3"));
    assert!(!z.file_names().any(|n| n.contains("shadowed")));

    // Visitors may look but not write; music is read-only for sara; the private volume does not exist for her.
    for (dir, name, who) in [
        ("", "readme.txt", None),
        ("music", "song.mp3", sara),
        ("private/noor", "diary.txt", sara),
        ("", "..", noor),
        ("", ".secret", noor),
        ("", "missing", noor),
    ] {
        let r = pack(dir, &[name], who).await;
        assert!(r.status.is_client_error(), "{dir}/{name}: {}", r.status);
    }
    assert!(pack("", &[], noor).await.status.is_client_error());
    assert_eq!(
        unzip("Photos.zip", None).await.status,
        StatusCode::UNAUTHORIZED
    );
    for p in ["readme.txt", "Photos", "private/noor", "missing.zip"] {
        assert!(unzip(p, sara).await.status.is_client_error(), "{p}");
    }
    let left: Vec<_> = std::fs::read_dir(e.root.join("share"))
        .unwrap()
        .map(|x| x.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".part"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[tokio::test]
async fn smaller_pictures_need_read_and_write() {
    let e = setup("");
    let sara = Some(("sara", "sara-pw"));
    // Real picture bytes come from the unit tests; here it is about who may do what.
    for p in ["share/Photos/a.jpg", "music/cover.jpg", "noor/me.jpg"] {
        std::fs::write(e.root.join(p), "no picture").unwrap();
    }
    let go = async |dir: &str, name: &str, who| {
        let b = serde_json::json!({"dir": dir, "names": [name], "size": "small"});
        post_json(&e.app, "/api/pictures", who, b).await
    };
    let r = go("Photos", "a.jpg", sara).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert!(r.text().contains("can’t be read"), "{}", r.text());
    assert_eq!(
        go("Photos", "a.jpg", None).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        go("music", "cover.jpg", sara).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        go("private/noor", "me.jpg", sara).await.status,
        StatusCode::NOT_FOUND
    );
    for n in [
        "../readme.txt",
        "..",
        ".secret.jpg",
        "log.txt",
        "missing.jpg",
        "",
    ] {
        assert!(go("Photos", n, sara).await.status.is_client_error(), "{n}");
    }
    assert_eq!(
        std::fs::read_dir(e.root.join("share/Photos"))
            .unwrap()
            .filter(|x| x
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".part"))
            .count(),
        0
    );
}

#[tokio::test]
async fn duplicates_are_only_what_you_can_read() {
    let e = setup("");
    let sara = Some(("sara", "sara-pw"));
    let noor = Some(("noor", "noor-pw"));
    for p in [
        "share/Photos/film.mkv",
        "share/readme2.txt",
        "noor/film.mkv",
        "music/film.mkv",
    ] {
        std::fs::write(e.root.join(p), "the very same bytes").unwrap();
    }
    // The watcher needs a moment to see them.
    for _ in 0..100 {
        let n = search(&e.app, "film", noor).await.hits.len()
            + search(&e.app, "readme2", noor).await.hits.len();
        if n == 4 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let go = async |dir: &str, who| {
        post_json(
            &e.app,
            "/api/duplicates",
            who,
            serde_json::json!({"dir": dir}),
        )
        .await
    };
    let paths = |r: Res| -> Vec<(String, bool)> {
        let m: rs_copyparty::Moved = r.json();
        let mut v: Vec<_> = m
            .found
            .unwrap()
            .groups
            .into_iter()
            .flat_map(|g| g.files)
            .map(|f| (f.path, f.can_delete))
            .collect();
        v.sort();
        v
    };
    let own = |v: &[(String, bool)]| v.iter().any(|x| x.0 == "private/noor/film.mkv");
    let a = paths(go("", sara).await);
    assert_eq!(a.len(), 3, "{a:?}");
    assert!(!own(&a));
    assert!(a.contains(&("music/film.mkv".into(), false)));
    let b = paths(go("", noor).await);
    assert!(b.len() == 4 && own(&b), "{b:?}");
    // One folder: nothing beside it counts.
    assert!(paths(go("Photos", noor).await).is_empty());
    assert!(paths(go("private/noor", sara).await).is_empty());
}

#[tokio::test]
async fn have_tells_what_is_there_only_to_those_who_may_look() {
    let e = setup("");
    let sara = Some(("sara", "sara-pw"));
    let long: Vec<u8> = (0..300_000u32).map(|i| (i % 253) as u8).collect();
    std::fs::write(e.root.join("share/Photos/sorted.jpg"), &long).unwrap();
    for _ in 0..100 {
        if search(&e.app, "sorted", sara).await.hits.len() == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let edge = |b: &[u8]| {
        let mut x = b[..b.len().min(65_536)].to_vec();
        if b.len() > 65_536 {
            x.extend(&b[(b.len() - 65_536).max(65_536)..]);
        }
        blake3::hash(&x).to_hex().to_string()
    };
    let file = |b: &[u8]| serde_json::json!({"size": b.len(), "edges": edge(b)});
    let mut other = long.clone();
    other[0] ^= 1;
    let ask = async |dir: &str, files: Vec<serde_json::Value>, who| {
        post_json(
            &e.app,
            "/api/have",
            who,
            serde_json::json!({"dir": dir, "files": files}),
        )
        .await
    };
    // Another folder of the same volume counts; the same size with other bytes doesn't.
    let r = ask("", vec![file(&other), file(&long), file(&long)], sara).await;
    assert_eq!(
        r.json::<rs_copyparty::have::Have>().have,
        [1, 2],
        "{}",
        r.text()
    );
    // Not for visitors, not where sara can only read or knows nothing; noor's diary stays unknown to her.
    assert_eq!(
        ask("", vec![file(&long)], None).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        ask("music", vec![file(b"la")], sara).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        ask("private/noor", vec![file(b"dear diary")], sara)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    let r = ask("", vec![file(b"dear diary"), file(b"la")], sara).await;
    assert!(
        r.json::<rs_copyparty::have::Have>().have.is_empty(),
        "other volumes are not looked at"
    );
}

#[tokio::test]
async fn zip_streams_a_folder_without_dotfiles_or_other_volumes() {
    let e = setup("");
    let noor = Some(("noor", "noor-pw"));
    let r = get(&e.app, "/api/zip?dir=", noor).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(r.body)).unwrap();
    let names: Vec<String> = (0..z.len())
        .map(|i| z.by_index(i).unwrap().name().to_string())
        .collect();
    assert!(names.iter().any(|n| n == "readme.txt"), "{names:?}");
    assert!(
        names
            .iter()
            .all(|n| !n.split('/').any(|p| p.starts_with('.'))),
        "no dotfiles: {names:?}"
    );
    assert!(
        names
            .iter()
            .all(|n| !n.starts_with("music") && !n.starts_with("private")),
        "mounts stay out: {names:?}"
    );
    let mut s = String::new();
    std::io::Read::read_to_string(&mut z.by_name("readme.txt").unwrap(), &mut s).unwrap();
    assert!(!s.is_empty());
    // Picked items only; and a visitor can't zip a private volume.
    let r = get(&e.app, "/api/zip?dir=private/noor&n=diary.txt", noor).await;
    assert_eq!(
        zip::ZipArchive::new(std::io::Cursor::new(r.body))
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        get(&e.app, "/api/zip?dir=private/noor", None).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        get(&e.app, "/api/zip?dir=&n=..", noor).await.status,
        StatusCode::BAD_REQUEST
    );
}

// ---------- P7: share links ----------

#[tokio::test]
async fn share_links_give_read_only_access_and_nothing_more() {
    let e = setup("");
    let noor = Some(("noor", "noor-pw"));
    // Visitors can't make links.
    let r = post_json(
        &e.app,
        "/api/shares",
        None,
        serde_json::json!({ "path": "private/noor" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let sh: rs_copyparty::share::ShareOut = post_json(
        &e.app,
        "/api/shares",
        noor,
        serde_json::json!({ "path": "private/noor", "hours": 24 }),
    )
    .await
    .json();
    assert!(sh.dir && sh.expires.is_some());
    let base = format!("/api/s/{}", sh.id);

    // A visitor lists it: the path is relative, the access read-only.
    let r = get(&e.app, &format!("{base}/ls"), None).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    let l: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
    assert_eq!(l["path"], "");
    assert_eq!(l["perms"]["write"], false);
    assert_eq!(r.names(), ["diary.txt"]);
    assert_eq!(
        get(&e.app, &format!("/s/{}/diary.txt", sh.id), None)
            .await
            .body,
        b"dear diary"
    );
    // Climbing out is refused.
    assert_ne!(
        get(&e.app, &format!("{base}/ls?path=.."), None)
            .await
            .status,
        StatusCode::OK
    );
    assert_ne!(
        get(&e.app, &format!("/s/{}/../readme.txt", sh.id), None)
            .await
            .status,
        StatusCode::OK
    );
    // Writes don't exist through a share.
    assert_eq!(
        get(&e.app, &format!("{base}/delete"), None).await.status,
        StatusCode::NOT_FOUND
    );

    // A file share shows only that file, and its zip holds only that file.
    let f: rs_copyparty::share::ShareOut = post_json(
        &e.app,
        "/api/shares",
        noor,
        serde_json::json!({ "path": "readme.txt" }),
    )
    .await
    .json();
    let r = get(&e.app, &format!("/api/s/{}/ls", f.id), None).await;
    assert_eq!(r.names(), ["readme.txt"]);
    assert_eq!(
        get(&e.app, &format!("/s/{}/music", f.id), None)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    let z = get(&e.app, &format!("/api/s/{}/zip", f.id), None).await;
    assert_eq!(
        zip::ZipArchive::new(std::io::Cursor::new(z.body))
            .unwrap()
            .len(),
        1
    );

    // The owner lists and removes links; the link then stops working.
    let mine: Vec<rs_copyparty::share::ShareOut> = get(&e.app, "/api/shares", noor).await.json();
    assert_eq!(mine.len(), 2);
    let sara = Some(("sara", "sara-pw"));
    let del = |who| {
        Request::delete(format!("/api/shares/{}", sh.id))
            .header(
                header::AUTHORIZATION,
                format!(
                    "Basic {}",
                    base64::engine::general_purpose::STANDARD.encode(who)
                ),
            )
            .body(Body::empty())
            .unwrap()
    };
    assert_eq!(
        send(&e.app, del("sara:sara-pw")).await.status,
        StatusCode::NOT_FOUND,
        "only the owner"
    );
    let _ = sara;
    assert_eq!(
        send(&e.app, del("noor:noor-pw")).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        get(&e.app, &format!("{base}/ls"), None).await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn password_shares_unlock_with_a_cookie() {
    let e = setup("");
    let noor = Some(("noor", "noor-pw"));
    let r = post_json(
        &e.app,
        "/api/shares",
        noor,
        serde_json::json!({ "path": "private/noor", "password": "ab" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "too short");
    let sh: rs_copyparty::share::ShareOut = post_json(
        &e.app,
        "/api/shares",
        noor,
        serde_json::json!({ "path": "private/noor", "password": "open-sesame" }),
    )
    .await
    .json();
    let info: rs_copyparty::share::ShareInfo =
        get(&e.app, &format!("/api/s/{}", sh.id), None).await.json();
    assert!(info.locked && info.name == "noor" && info.owner == "noor");
    assert_eq!(
        get(&e.app, &format!("/api/s/{}/ls", sh.id), None)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    let r = post_json(
        &e.app,
        &format!("/api/s/{}/unlock", sh.id),
        None,
        serde_json::json!({ "password": "nope" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = post_json(
        &e.app,
        &format!("/api/s/{}/unlock", sh.id),
        None,
        serde_json::json!({ "password": "open-sesame" }),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let c = r
        .headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    assert_eq!(
        get_with_cookie(&e.app, &format!("/api/s/{}/ls", sh.id), &c)
            .await
            .names(),
        ["diary.txt"]
    );
}

// ---------- P8: search ----------

async fn search(
    app: &axum::Router,
    q: &str,
    who: Option<(&str, &str)>,
) -> rs_copyparty::search::Results {
    for _ in 0..200 {
        let r: rs_copyparty::search::Results =
            get(app, &format!("/api/search?q={}", q.replace(' ', "+")), who)
                .await
                .json();
        if !r.indexing {
            return r;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("index never got ready");
}

#[tokio::test]
async fn search_finds_names_across_volumes_only_where_you_can_read() {
    let e = setup("");
    let paths =
        |r: rs_copyparty::search::Results| r.hits.into_iter().map(|h| h.path).collect::<Vec<_>>();
    // Visitors: public root only. The disk folder hidden under the /music mount stays hidden.
    assert_eq!(paths(search(&e.app, "readme", None).await), ["readme.txt"]);
    assert!(paths(search(&e.app, "diary", None).await).is_empty());
    assert!(paths(search(&e.app, "shadowed", None).await).is_empty());
    // noor reads /private/noor.
    let noor = Some(("noor", "noor-pw"));
    assert_eq!(
        paths(search(&e.app, "DIARY", noor).await),
        ["private/noor/diary.txt"]
    );
    // Words match anywhere in the path; all must match.
    assert_eq!(
        paths(search(&e.app, "noor txt", noor).await),
        ["private/noor/diary.txt"]
    );
    assert!(paths(search(&e.app, "noor mp3", noor).await).is_empty());

    // Filters, with and without words. The dates and sizes are those on disk.
    std::fs::write(e.root.join("noor/big.mp3"), vec![0; 5000]).unwrap();
    for _ in 0..100 {
        if !paths(search(&e.app, "big", noor).await).is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let f = async |q: &str, who| paths(search(&e.app, q, who).await);
    assert_eq!(
        f("&ext=mp3&sort=size", noor).await,
        ["private/noor/big.mp3", "music/song.mp3"]
    );
    assert_eq!(f("song&ext=mp3", noor).await, ["music/song.mp3"]);
    assert_eq!(f("&ext=dir", None).await, ["Photos"]);
    assert_eq!(f("&min=3000", noor).await, ["private/noor/big.mp3"]);
    assert_eq!(f("&max=2&ext=-mp3", None).await, ["readme.txt"]);
    assert!(f("&min=3000", None).await.is_empty(), "not your volume");
    assert!(f("&after=99999999999999", noor).await.is_empty());
    assert_eq!(f("&sort=size", noor).await[0], "private/noor/big.mp3");
    assert!(f("", noor).await.is_empty(), "nothing asked, nothing sent");

    // The watcher picks up a new file and a removed one.
    std::fs::write(e.root.join("share/Photos/eid-moon.jpg"), "x").unwrap();
    let mut found = false;
    for _ in 0..100 {
        if paths(search(&e.app, "eid-moon", None).await) == ["Photos/eid-moon.jpg"] {
            found = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    assert!(found, "watcher added the new file");
    std::fs::remove_file(e.root.join("share/Photos/eid-moon.jpg")).unwrap();
    let mut gone = false;
    for _ in 0..100 {
        if paths(search(&e.app, "eid-moon", None).await).is_empty() {
            gone = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }
    assert!(gone, "watcher removed it");
}

// ---------- P9: WebDAV ----------

async fn dav(
    app: &axum::Router,
    method: &str,
    uri: &str,
    who: Option<&str>,
    body: &str,
    extra: &[(&str, &str)],
) -> Res {
    let mut req = Request::builder().method(method).uri(uri);
    if let Some(w) = who {
        req = req.header(
            header::AUTHORIZATION,
            format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(w)
            ),
        );
    }
    for (k, v) in extra {
        req = req.header(*k, *v);
    }
    send(app, req.body(Body::from(body.to_string())).unwrap()).await
}

#[tokio::test]
async fn webdav_follows_volumes_and_permissions() {
    let e = setup("");
    std::fs::write(e.root.join("share/.secret"), "no").unwrap();
    let noor = Some("noor:noor-pw");
    let sara = Some("sara:sara-pw");
    let d1 = [("depth", "1")];

    // A server with accounts asks for a sign-in.
    let r = dav(&e.app, "PROPFIND", "/dav/", None, "", &d1).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert!(
        r.headers
            .get(header::WWW_AUTHENTICATE)
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("Basic")
    );

    // Listing: files, mounts as folders, no dotfiles, no shadowed disk folder.
    let r = dav(&e.app, "PROPFIND", "/dav/", noor, "", &d1).await;
    assert_eq!(r.status.as_u16(), 207, "{}", r.text());
    let t = r.text();
    assert!(
        t.contains("readme.txt") && t.contains("/dav/private/") && t.contains("/dav/music/"),
        "{t}"
    );
    assert!(!t.contains(".secret") && !t.contains(".trash"), "{t}");
    let t = dav(&e.app, "PROPFIND", "/dav/music/", noor, "", &d1)
        .await
        .text();
    assert!(t.contains("song.mp3") && !t.contains("shadowed"), "{t}");
    assert_eq!(
        dav(&e.app, "GET", "/dav/.secret", noor, "", &[])
            .await
            .status,
        StatusCode::NOT_FOUND
    );

    // Write, overwrite (needs delete too), folders, move, delete to trash.
    assert_eq!(
        dav(&e.app, "PUT", "/dav/private/noor/new.txt", noor, "hi", &[])
            .await
            .status,
        StatusCode::CREATED
    );
    assert_eq!(
        dav(
            &e.app,
            "PUT",
            "/dav/private/noor/new.txt",
            noor,
            "hi 2",
            &[]
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        dav(&e.app, "GET", "/dav/private/noor/new.txt", noor, "", &[])
            .await
            .body,
        b"hi 2"
    );
    assert_eq!(
        dav(&e.app, "PUT", "/dav/sara.txt", sara, "s", &[])
            .await
            .status,
        StatusCode::CREATED
    );
    assert_eq!(
        dav(&e.app, "PUT", "/dav/sara.txt", sara, "s2", &[])
            .await
            .status,
        StatusCode::FORBIDDEN,
        "no delete, no overwrite"
    );
    assert!(
        !dav(&e.app, "PUT", "/dav/private/noor/x.txt", sara, "s", &[])
            .await
            .status
            .is_success()
    );
    assert_eq!(
        dav(&e.app, "MKCOL", "/dav/private/noor/Sub", noor, "", &[])
            .await
            .status,
        StatusCode::CREATED
    );
    let r = dav(
        &e.app,
        "MOVE",
        "/dav/private/noor/new.txt",
        noor,
        "",
        &[(
            "destination",
            "http://localhost/dav/private/noor/Sub/new.txt",
        )],
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text());
    // Across volumes: refused.
    let r = dav(
        &e.app,
        "MOVE",
        "/dav/private/noor/Sub/new.txt",
        noor,
        "",
        &[("destination", "http://localhost/dav/new.txt")],
    )
    .await;
    assert!(!r.status.is_success());
    assert_eq!(
        dav(&e.app, "DELETE", "/dav/private/noor/Sub", noor, "", &[])
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert!(!e.root.join("noor/Sub").exists());
    assert_eq!(
        std::fs::read_dir(e.root.join("noor/.trash"))
            .unwrap()
            .count(),
        2,
        "the version that was saved over, and the folder as a whole"
    );
    // Volumes themselves can't be deleted.
    assert_eq!(
        dav(&e.app, "DELETE", "/dav/private/noor", noor, "", &[])
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    // Bad password: same answer as no password.
    assert_eq!(
        dav(&e.app, "PROPFIND", "/dav/", Some("noor:wrong"), "", &d1)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

// ---------- P11: user themes, admin view of share links ----------

#[tokio::test]
async fn admins_see_and_remove_links_on_their_volumes_and_themes_load_from_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    std::fs::create_dir_all(r.join("files")).unwrap();
    std::fs::create_dir_all(r.join("state/themes")).unwrap();
    std::fs::write(r.join("files/a.txt"), "a").unwrap();
    std::fs::write(
        r.join("state/themes/forest.toml"),
        "name = \"Forest\"\n[colors]\naccent = \"#4ade80\"\n",
    )
    .unwrap();
    std::fs::write(r.join("state/themes/broken.toml"), "name = ").unwrap();
    let cfg = r#"
        [users]
        noor = "noor-pw"
        sara = "sara-pw"
        [[volume]]
        url = "/"
        path = "files"
        access = { rw = ["noor", "sara"], admin = ["noor"] }
    "#;
    let mut settings = rs_copyparty::config::parse(cfg, r).unwrap();
    settings.state = Some(r.join("state"));
    let app = rs_copyparty::app_with(settings);
    let (noor, sara) = (Some(("noor", "noor-pw")), Some(("sara", "sara-pw")));

    let sh: rs_copyparty::share::ShareOut = post_json(
        &app,
        "/api/shares",
        sara,
        serde_json::json!({ "path": "a.txt" }),
    )
    .await
    .json();
    let all: Vec<rs_copyparty::share::ShareOut> =
        get(&app, "/api/shares?all=true", noor).await.json();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].owner, "sara");
    let none: Vec<rs_copyparty::share::ShareOut> =
        get(&app, "/api/shares?all=true", sara).await.json();
    assert!(none.is_empty(), "not an admin: sees nobody's links");
    let req = Request::builder()
        .method("DELETE")
        .uri(format!("/api/shares/{}", sh.id))
        .header(
            header::AUTHORIZATION,
            format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode("noor:noor-pw")
            ),
        )
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, req).await.status, StatusCode::NO_CONTENT);

    let t: serde_json::Value = get(&app, "/api/themes", None).await.json();
    let t = t.as_array().unwrap();
    assert_eq!(t.len(), 2);
    assert_eq!(t[0]["id"], "broken");
    assert!(
        t[0]["warnings"][0]
            .as_str()
            .unwrap()
            .starts_with("not loaded")
    );
    assert_eq!(t[1]["name"], "Forest");
    assert_eq!(t[1]["colors"]["accent"], "#4ade80");
}

#[tokio::test]
async fn an_unfinished_upload_carries_on_after_a_server_restart() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    std::fs::create_dir_all(r.join("files")).unwrap();
    let cfg = "[users]\nnoor = \"noor-pw\"\n[[volume]]\nurl = \"/\"\npath = \"files\"\naccess = { rw = [\"noor\"] }\n";
    let start = || {
        let mut s = rs_copyparty::config::parse(cfg, r).unwrap();
        s.state = Some(r.join("state"));
        rs_copyparty::app_with(s)
    };
    let data: Vec<u8> = (0..(3 * 1024 * 1024 / 2))
        .map(|i| (i % 251) as u8)
        .collect();
    let c = rs_copyparty::upload::chunk_size(data.len() as u64) as usize;
    let shake = serde_json::json!({ "dir": "", "name": "big.bin", "size": data.len(), "hashes": hashes(&data) });
    let auth = ("noor", "noor-pw");

    let app = start();
    let h: serde_json::Value = post_json(&app, "/api/up", Some(auth), shake.clone())
        .await
        .json();
    let id = h["id"].as_str().unwrap().to_string();
    assert_eq!(
        put_chunk(&app, &id, 0, auth, data[..c].to_vec())
            .await
            .status,
        StatusCode::OK
    );
    drop(app);

    // "Restart": a new app on the same state folder. The same id still works; only chunk 1 is missing.
    let app = start();
    let h: serde_json::Value = post_json(&app, "/api/up", Some(auth), shake).await.json();
    assert_eq!(h["id"], id.as_str());
    assert_eq!(h["need"], serde_json::json!([1]));
    let r2 = put_chunk(&app, &id, 1, auth, data[c..].to_vec()).await;
    assert_eq!(r2.status, StatusCode::OK);
    assert_eq!(std::fs::read(r.join("files/big.bin")).unwrap(), data);
    let left = std::fs::read_to_string(r.join("state/uploads.json")).unwrap();
    assert_eq!(left.trim(), "{}", "finished uploads leave the list");
}

#[tokio::test]
async fn uploading_the_same_bytes_again_is_skipped() {
    let e = setup("");
    let auth = ("noor", "noor-pw");
    let data = b"same bytes".to_vec();
    let shake = |name: &str| serde_json::json!({ "dir": "", "name": name, "size": data.len(), "hashes": hashes(&data) });
    let h: serde_json::Value = post_json(&e.app, "/api/up", Some(auth), shake("a.txt"))
        .await
        .json();
    assert_eq!(
        put_chunk(&e.app, h["id"].as_str().unwrap(), 0, auth, data.clone())
            .await
            .status,
        StatusCode::OK
    );
    // Same bytes, any name: skipped, the reply names the file that is there.
    let h: serde_json::Value = post_json(&e.app, "/api/up", Some(auth), shake("copy of a.txt"))
        .await
        .json();
    assert_eq!(h["dup"], true);
    assert_eq!(h["name"], "a.txt");
    assert!(!e.root.join("share/copy of a.txt").exists());
    // Same name, other bytes: a new file as before.
    let other = b"other bytes".to_vec();
    let h: serde_json::Value = post_json(&e.app, "/api/up", Some(auth), serde_json::json!({ "dir": "", "name": "a.txt", "size": other.len(), "hashes": hashes(&other) })).await.json();
    assert!(h.get("dup").is_none());
    assert_eq!(h["name"], "a (1).txt");
}

#[tokio::test]
async fn search_answers_at_once_from_the_saved_index_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    std::fs::create_dir_all(r.join("files/Trips")).unwrap();
    std::fs::write(r.join("files/Trips/goa-beach.jpg"), "x").unwrap();
    let cfg = "[[volume]]\nurl = \"/\"\npath = \"files\"\naccess = { read = [\"*\"] }\n";
    let start = || {
        let mut s = rs_copyparty::config::parse(cfg, r).unwrap();
        s.state = Some(r.join("state"));
        rs_copyparty::app_with(s)
    };
    let app = start();
    assert!(
        search(&app, "goa", None)
            .await
            .hits
            .iter()
            .any(|h| h.path.ends_with("goa-beach.jpg"))
    );
    for _ in 0..100 {
        if r.join("state/search.json").exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(
        std::fs::read_to_string(r.join("state/search.json"))
            .unwrap()
            .contains("goa-beach.jpg")
    );
    drop(app);
    let app = start();
    let first = get(&app, "/api/search?q=goa", None).await.text();
    assert!(
        first.contains("goa-beach.jpg") && first.contains("\"indexing\":false"),
        "{first}"
    );
}

/// Every kept copy in a volume's trash: (where it came from, what is in it).
fn trashed(root: &std::path::Path) -> Vec<(String, String)> {
    let Ok(rd) = std::fs::read_dir(root.join(".trash")) else {
        return vec![];
    };
    let mut v: Vec<_> = rd
        .map(|e| {
            let slot = e.unwrap().path();
            let from = std::fs::read_to_string(slot.join(".origin")).unwrap();
            let file = std::fs::read_dir(&slot)
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| !p.ends_with(".origin"))
                .unwrap();
            (from, std::fs::read_to_string(file).unwrap())
        })
        .collect();
    v.sort();
    v
}

#[tokio::test]
async fn saving_over_a_file_on_the_drive_keeps_the_old_version_in_the_trash() {
    let e = setup("");
    let noor = Some("noor:noor-pw");
    let sara = Some("sara:sara-pw");
    let (vol, doc) = (e.root.join("noor"), "/dav/private/noor/Work/plan.txt");
    std::fs::create_dir(vol.join("Work")).unwrap();
    let put = |body: &'static str| dav(&e.app, "PUT", doc, noor, body, &[]);

    // New, then an empty placeholder: nothing to keep.
    assert_eq!(put("").await.status, StatusCode::CREATED);
    assert_eq!(put("one").await.status, StatusCode::NO_CONTENT);
    assert_eq!(trashed(&vol), vec![]);
    // Every version that is written over is kept.
    assert_eq!(put("two").await.status, StatusCode::NO_CONTENT);
    assert_eq!(put("three").await.status, StatusCode::NO_CONTENT);
    let old = |s: &str| ("Work/plan.txt".to_string(), s.to_string());
    assert_eq!(trashed(&vol), vec![old("one"), old("two")]);
    assert_eq!(
        std::fs::read_to_string(vol.join("Work/plan.txt")).unwrap(),
        "three"
    );
    // Refused saves leave the file and the trash alone.
    let r = dav(&e.app, "PUT", doc, noor, "four", &[("if-none-match", "*")]).await;
    assert_eq!(r.status, StatusCode::PRECONDITION_FAILED);
    assert_eq!(trashed(&vol).len(), 2);
    // The small files macOS writes are not kept.
    for _ in 0..2 {
        dav(
            &e.app,
            "PUT",
            "/dav/private/noor/._plan.txt",
            noor,
            "mac",
            &[],
        )
        .await;
    }
    assert_eq!(trashed(&vol).len(), 2);
    // Copying or moving onto a file keeps it too.
    std::fs::write(vol.join("new.txt"), "copy").unwrap();
    let r = dav(
        &e.app,
        "COPY",
        "/dav/private/noor/new.txt",
        noor,
        "",
        &[(
            "destination",
            "http://localhost/dav/private/noor/Work/plan.txt",
        )],
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(trashed(&vol), vec![old("one"), old("three"), old("two")]);

    // Without delete: no saving over, and nothing in the trash.
    std::fs::write(e.root.join("share/s.txt"), "keep").unwrap();
    let r = dav(&e.app, "PUT", "/dav/s.txt", sara, "x", &[]).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(
        std::fs::read_to_string(e.root.join("share/s.txt")).unwrap(),
        "keep"
    );
    assert_eq!(trashed(&e.root.join("share")), vec![]);

    // The trash can't be used: the save is refused rather than losing the old version.
    std::fs::remove_dir_all(vol.join(".trash")).unwrap();
    std::fs::write(vol.join(".trash"), "in the way").unwrap();
    assert!(!put("lost?").await.status.is_success());
    assert_eq!(
        std::fs::read_to_string(vol.join("Work/plan.txt")).unwrap(),
        "copy"
    );
}

#[tokio::test]
async fn behind_a_trusted_proxy_each_visitor_has_their_own_lockout() {
    async fn try_as(app: &axum::Router, from: &str, pw: &str) -> StatusCode {
        let mut req = Request::builder()
            .uri("/api/ls?path=")
            .header(
                "authorization",
                format!(
                    "Basic {}",
                    base64::engine::general_purpose::STANDARD.encode(format!("noor:{pw}"))
                ),
            )
            .header("x-forwarded-for", from)
            .body(Body::empty())
            .unwrap();
        let peer: std::net::SocketAddr = "172.18.0.2:5000".parse().unwrap();
        req.extensions_mut()
            .insert(axum::extract::ConnectInfo(peer));
        send(app, req).await.status
    }
    let e = setup("login_attempts = 3\ntrusted_proxies = [\"172.18.0.0/16\"]");
    for want in [401, 401, 429, 429] {
        assert_eq!(try_as(&e.app, "9.9.9.9", "no").await, want);
    }
    assert_eq!(try_as(&e.app, "9.9.9.9", "noor-pw").await, 429);
    // Writing another address in front doesn't get the locked-out visitor back in.
    assert_eq!(try_as(&e.app, "7.7.7.7, 9.9.9.9", "noor-pw").await, 429);
    assert_eq!(
        try_as(&e.app, "8.8.8.8", "noor-pw").await,
        200,
        "others can still sign in"
    );

    // Not configured: the header is ignored, so changing it doesn't dodge the lockout.
    let e = setup("login_attempts = 3");
    for (from, want) in [
        ("1.1.1.1", 401),
        ("2.2.2.2", 401),
        ("3.3.3.3", 429),
        ("4.4.4.4", 429),
    ] {
        assert_eq!(try_as(&e.app, from, "no").await, want);
    }
}

#[tokio::test]
async fn an_upload_only_folder_opens_but_shows_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    std::fs::create_dir_all(r.join("inbox/Sub")).unwrap();
    std::fs::create_dir_all(r.join("inner")).unwrap();
    std::fs::write(r.join("inbox/secret.txt"), "secret").unwrap();
    let cfg = r#"
        [users]
        kim = "kim-pw"
        lee = "lee-pw"
        [[volume]]
        url = "/inbox"
        path = "inbox"
        access = { w = ["kim"], wg = ["lee"] }
        [[volume]]
        url = "/inbox/deep/inner"
        path = "inner"
        access = { read = ["kim"] }
    "#;
    let app = rs_copyparty::app_with(rs_copyparty::config::parse(cfg, r).unwrap());
    let kim = Some(("kim", "kim-pw"));
    let l = get(&app, "/api/ls?path=inbox", kim).await;
    assert_eq!(l.status, StatusCode::OK);
    assert!(!l.text().contains("secret") && !l.text().contains("Sub"));
    assert_eq!(l.names(), ["deep"], "only the volume kim can read");
    let p = l.json::<Listing>().perms;
    assert!(p.write && !p.read);
    let l = get(&app, "/api/ls?path=inbox/Sub", kim).await;
    assert_eq!((l.status, l.names()), (StatusCode::OK, vec![]));
    // A folder that only leads to a volume isn't on disk, so nothing can be uploaded there.
    let l = get(&app, "/api/ls?path=inbox/deep", kim).await;
    assert!(!l.json::<Listing>().perms.write);
    assert_eq!(
        get(&app, "/api/ls?path=inbox/none", kim).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        get(&app, "/api/ls?path=inbox", Some(("lee", "lee-pw")))
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        get(&app, "/api/ls?path=inbox", None).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        get(&app, "/inbox/secret.txt", kim).await.status,
        StatusCode::FORBIDDEN
    );
    let z = get(&app, "/api/zip?dir=inbox", kim).await;
    assert!(!z.status.is_success() && !z.text().contains("secret"));

    // "Already here" would give away what is inside: the same bytes are simply asked for.
    let body = serde_json::json!({ "dir": "inbox", "name": "secret.txt", "size": 6, "lmod": 0, "hashes": hashes(b"secret") });
    let up = post_json(&app, "/api/up", kim, body).await;
    assert_eq!(up.status, StatusCode::OK, "{}", up.text());
    let up: rs_copyparty::upload::HandshakeReply = up.json();
    assert!(!up.dup && up.need == [0]);
}

/// On the build PC the two folders are on different disks (temp on C:, target on E:), so this really copies.
#[tokio::test]
async fn moving_to_a_volume_on_another_disk_works_and_needs_the_same_rights() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    std::fs::create_dir_all(a.path().join("Trip/Day 1")).unwrap();
    std::fs::write(a.path().join("Trip/Day 1/a.txt"), "aaa").unwrap();
    std::fs::write(a.path().join("one.txt"), "1").unwrap();
    std::fs::write(b.path().join("one.txt"), "taken").unwrap();
    let cfg = format!(
        "[users]\nkim = \"kim-pw\"\nlee = \"lee-pw\"\n[[volume]]\nurl = \"/a\"\npath = '{}'\naccess = {{ rwm = [\"kim\"], rw = [\"lee\"] }}\n[[volume]]\nurl = \"/b\"\npath = '{}'\naccess = {{ rw = [\"kim\", \"lee\"] }}\n",
        a.path().display(),
        b.path().display()
    );
    let app = rs_copyparty::app_with(rs_copyparty::config::parse(&cfg, a.path()).unwrap());
    let body = serde_json::json!({ "paths": ["a/Trip", "a/one.txt"], "to": "b" });
    let r = post_json(&app, "/api/move", Some(("lee", "lee-pw")), body.clone()).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = post_json(&app, "/api/move", Some(("kim", "kim-pw")), body).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    let mut got = r.json::<rs_copyparty::Moved>().names;
    got.sort();
    assert_eq!(got, ["Trip", "one (1).txt"]);
    let read = |p: &str| std::fs::read_to_string(b.path().join(p)).unwrap();
    assert_eq!(
        (read("Trip/Day 1/a.txt").as_str(), read("one.txt").as_str()),
        ("aaa", "taken")
    );
    assert_eq!(
        std::fs::read_dir(a.path()).unwrap().count(),
        0,
        "nothing left, not even hidden"
    );
    assert_eq!(std::fs::read_dir(b.path()).unwrap().count(), 3);
    let r = get(&app, "/api/move/nope", Some(("kim", "kim-pw"))).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_start_page_asks_to_sign_in_when_nothing_is_public() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("x")).unwrap();
    let cfg = "[users]\nkim = \"kim-pw\"\nlee = \"lee-pw\"\n[[volume]]\nurl = \"/x\"\npath = \"x\"\naccess = { rw = [\"kim\"] }\n";
    let app = rs_copyparty::app_with(rs_copyparty::config::parse(cfg, dir.path()).unwrap());
    let ls = |who| get(&app, "/api/ls?path=", who);
    assert_eq!(ls(None).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        ls(Some(("lee", "lee-pw"))).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(ls(Some(("kim", "kim-pw"))).await.names(), ["x"]);
    assert_eq!(get(&app, "/", None).await.status, StatusCode::OK);
    // A folder nobody has set up is still "not found", and a private volume's name isn't given away in the list.
    assert_eq!(
        get(&app, "/api/ls?path=nope", None).await.status,
        StatusCode::NOT_FOUND
    );
    assert!(!get(&app, "/api/info", None).await.text().contains("\"x\""));
}
