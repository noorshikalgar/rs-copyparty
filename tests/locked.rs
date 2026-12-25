//! A folder locked for one person inside a volume others share: every way someone could try to get in.
//! `alex` may view and upload (rw), `mel` may also rename and delete (rwmd). Only `admin` may open the locked folders.

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use base64::Engine;
use http_body_util::BodyExt;
use rs_copyparty::Listing;
use tower::ServiceExt;

const SECRET: &str = "TOPSECRET";

struct Env {
    _dir: tempfile::TempDir,
    media: std::path::PathBuf,
    app: axum::Router,
}

fn setup() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let media = dir.path().join("media");
    for d in ["Private/deep", "Family/Wills", "Movies"] {
        std::fs::create_dir_all(media.join(d)).unwrap();
    }
    std::fs::write(media.join("Private/salary.txt"), SECRET).unwrap();
    std::fs::write(media.join("Private/deep/more.txt"), SECRET).unwrap();
    std::fs::write(media.join("Private/photo.jpg"), SECRET).unwrap();
    std::fs::write(media.join("Family/Wills/will.txt"), SECRET).unwrap();
    std::fs::write(media.join("Family/menu.txt"), "soup").unwrap();
    std::fs::write(media.join("Movies/film.txt"), "film").unwrap();
    let cfg = r#"
        [users]
        admin = "pw-admin"
        alex = "pw-alex"
        mel = "pw-mel"
        [[volume]]
        url = "/media"
        path = "media"
        access = { all = ["admin"], rw = ["alex"], rwmd = ["mel"] }
        [[volume]]
        url = "/media/Private"
        path = "media/Private"
        access = { all = ["admin"] }
        [[volume]]
        url = "/media/Family/Wills"
        path = "media/Family/Wills"
        access = { all = ["admin"] }
    "#;
    let settings = rs_copyparty::config::parse(cfg, dir.path()).unwrap();
    Env {
        media,
        _dir: dir,
        app: rs_copyparty::app_with(settings),
    }
}

async fn call(
    app: &axum::Router,
    who: &str,
    method: &str,
    uri: &str,
    extra: &[(&str, &str)],
    body: &str,
) -> (StatusCode, String) {
    let mut req = Request::builder().method(method).uri(uri);
    if !who.is_empty() {
        let b = base64::engine::general_purpose::STANDARD.encode(format!("{who}:pw-{who}"));
        req = req.header(header::AUTHORIZATION, format!("Basic {b}"));
    }
    if body.starts_with('{') {
        req = req.header(header::CONTENT_TYPE, "application/json");
    }
    for (k, v) in extra {
        req = req.header(*k, *v);
    }
    let res = app
        .clone()
        .oneshot(req.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let s = res.status();
    let b = res.into_body().collect().await.unwrap().to_bytes();
    (s, String::from_utf8_lossy(&b).into_owned())
}

async fn get(app: &axum::Router, who: &str, uri: &str) -> (StatusCode, String) {
    call(app, who, "GET", uri, &[], "").await
}

async fn names(app: &axum::Router, who: &str, path: &str) -> Vec<String> {
    let (s, b) = get(app, who, &format!("/api/ls?path={path}")).await;
    assert_eq!(s, StatusCode::OK, "{who} {path}: {b}");
    let l: Listing = serde_json::from_str(&b).unwrap();
    l.entries.into_iter().map(|e| e.name).collect()
}

/// Nothing of the locked folders: not the text in the files, not their names.
fn clean(what: &str, body: &str) {
    for bad in [SECRET, "salary", "more.txt", "will.txt", "photo.jpg"] {
        assert!(!body.contains(bad), "{what} shows {bad}: {body}");
    }
}

#[tokio::test]
async fn the_owner_gets_in_and_others_see_everything_else() {
    let e = setup();
    assert_eq!(
        names(&e.app, "admin", "media").await,
        ["Family", "Movies", "Private"]
    );
    assert_eq!(
        names(&e.app, "admin", "media/Family").await,
        ["Wills", "menu.txt"]
    );
    assert_eq!(
        get(&e.app, "admin", "/media/Private/salary.txt").await.1,
        SECRET
    );
    assert_eq!(
        get(&e.app, "admin", "/media/Family/Wills/will.txt").await.1,
        SECRET
    );
    let (s, z) = get(&e.app, "admin", "/api/zip?dir=media&n=Private").await;
    assert_eq!(s, StatusCode::OK);
    assert!(z.contains("Private/salary.txt"), "the owner can zip it");

    // "Family" only holds a locked folder: it stays in the list, without it.
    for who in ["alex", "mel"] {
        assert_eq!(
            names(&e.app, who, "media").await,
            ["Family", "Movies"],
            "{who}"
        );
        assert_eq!(
            names(&e.app, who, "media/Family").await,
            ["menu.txt"],
            "{who}"
        );
        let (s, z) = get(&e.app, who, "/api/zip?dir=media").await;
        assert_eq!(s, StatusCode::OK);
        assert!(z.contains("Family/menu.txt") && z.contains("Movies/film.txt"));
        clean("zip of everything", &z);
        let (_, d) = call(
            &e.app,
            who,
            "PROPFIND",
            "/dav/media/",
            &[("depth", "1")],
            "",
        )
        .await;
        assert_eq!(d.matches("/dav/media/Family/").count(), 1, "{d}");
        assert!(!d.contains("Private"), "{d}");
        clean("drive", &d);
    }
    let (_, d) = call(
        &e.app,
        "admin",
        "PROPFIND",
        "/dav/media/",
        &[("depth", "1")],
        "",
    )
    .await;
    assert_eq!(
        d.matches("/dav/media/Family/").count(),
        1,
        "once, not twice: {d}"
    );
    assert!(d.contains("/dav/media/Private/"));
}

#[tokio::test]
async fn no_address_opens_a_locked_folder_for_others() {
    let e = setup();
    for who in ["", "alex", "mel"] {
        for p in [
            "media/Private",
            "media/private",
            "media/PRIVATE",
            "MEDIA/Private",
            "media/Private.",
            "media/Private%20",
            "media/PRIVAT~1",
            "media/Private::$DATA",
            "media//Private",
            "media/Movies/../Private",
            "media/Movies%5C..%5CPrivate",
        ] {
            for uri in [
                format!("/{p}/salary.txt"),
                format!("/api/ls?path={p}"),
                format!("/api/zip?dir={p}"),
                format!("/api/zip?dir={p}&n=salary.txt"),
                format!("/api/thumb?path={p}/photo.jpg&s=320"),
                format!("/dav/{p}/salary.txt"),
            ] {
                clean(&format!("{who} {uri}"), &get(&e.app, who, &uri).await.1);
            }
            let d = format!("/dav/{p}/");
            clean(
                &d,
                &call(&e.app, who, "PROPFIND", &d, &[("depth", "1")], "")
                    .await
                    .1,
            );
        }
        for uri in [
            "/media/Family/Wills/will.txt",
            "/media/family/wills/will.txt",
            "/media/Family/wills/will.txt",
            // The zip takes names next to the folder.
            "/api/zip?dir=media&n=Private",
            "/api/zip?dir=media&n=private",
            "/api/zip?dir=media&n=PRIVAT~1",
            "/api/zip?dir=media&n=Movies&n=Private",
            "/api/zip?dir=media/Family&n=Wills",
            "/api/zip?dir=media&n=Family",
            "/api/search?q=salary",
            "/api/search?q=will.txt",
            "/api/search?q=&ext=txt",
            "/api/search?q=&sort=size",
            "/api/search?q=&ext=dir&sort=new",
            "/api/trash",
        ] {
            clean(&format!("{who} {uri}"), &get(&e.app, who, uri).await.1);
        }
    }
}

#[tokio::test]
async fn others_cant_move_the_lock_away_or_change_what_is_inside() {
    let e = setup();
    let j = |b: serde_json::Value| b.to_string();
    // Folders that hold a locked one stay where they are, or its address would change and the lock with it.
    for (from, to) in [
        ("media/Family", "media/Fam"),
        ("media/family", "media/Fam"),
        ("media/Private", "media/Mine"),
        ("media/private", "media/Mine"),
        ("media/Movies", "media/Family"),
    ] {
        for m in ["MOVE", "COPY"] {
            let (s, b) = call(
                &e.app,
                "mel",
                m,
                &format!("/dav/{from}"),
                &[("destination", &format!("/dav/{to}")), ("overwrite", "T")],
                "",
            )
            .await;
            clean(&format!("{m} {from}"), &b);
            if m == "MOVE" {
                assert!(!s.is_success(), "{m} {from} to {to}: {s}");
            }
        }
        let name = to.rsplit('/').next().unwrap();
        let (s, _) = call(
            &e.app,
            "mel",
            "POST",
            "/api/rename",
            &[],
            &j(serde_json::json!({"path": from, "name": name})),
        )
        .await;
        assert!(!s.is_success(), "rename {from}: {s}");
    }
    for p in [
        "media/Family",
        "media/family",
        "media/Private",
        "media/private",
    ] {
        let (s, _) = call(&e.app, "mel", "DELETE", &format!("/dav/{p}"), &[], "").await;
        assert!(!s.is_success(), "drive delete {p}: {s}");
        let (s, _) = call(
            &e.app,
            "mel",
            "POST",
            "/api/delete",
            &[],
            &j(serde_json::json!({"paths": [p]})),
        )
        .await;
        assert!(!s.is_success(), "delete {p}: {s}");
        let (s, _) = call(
            &e.app,
            "mel",
            "POST",
            "/api/move",
            &[],
            &j(serde_json::json!({"paths": [p], "to": "media/Movies"})),
        )
        .await;
        assert!(!s.is_success(), "move {p}: {s}");
        // Copying the folder around it would hand out what is inside.
        let (s, b) = call(
            &e.app,
            "mel",
            "POST",
            "/api/copy",
            &[],
            &j(serde_json::json!({"paths": [p], "to": "media/Movies"})),
        )
        .await;
        assert!(!s.is_success(), "copy {p}: {s}");
        clean("copy", &b);
    }
    // Looking for duplicates: the locked file has a twin that mel can read, and still isn't named.
    let twin = std::fs::read(e.media.join("Private/salary.txt")).unwrap();
    std::fs::write(e.media.join("twin1.txt"), &twin).unwrap();
    std::fs::write(e.media.join("twin2.txt"), &twin).unwrap();
    for dir in ["", "media", "media/Private"] {
        let (_, b) = call(
            &e.app,
            "mel",
            "POST",
            "/api/duplicates",
            &[],
            &j(serde_json::json!({"dir": dir})),
        )
        .await;
        clean("duplicates", &b);
    }
    for t in ["twin1.txt", "twin2.txt"] {
        std::fs::remove_file(e.media.join(t)).unwrap();
    }
    // Zipping on the server: the locked folder can't be picked, and is missing from what holds it.
    for (dir, name) in [
        ("media", "Private"),
        ("media", "private"),
        ("media/Private", "salary.txt"),
        ("media/Family", "wills"),
    ] {
        let (s, b) = call(
            &e.app,
            "mel",
            "POST",
            "/api/pack",
            &[],
            &j(serde_json::json!({"dir": dir, "names": [name]})),
        )
        .await;
        assert!(!s.is_success(), "pack {dir}/{name}: {s}");
        clean("pack", &b);
    }
    let (s, _) = call(
        &e.app,
        "mel",
        "POST",
        "/api/pack",
        &[],
        &j(serde_json::json!({"dir": "media", "names": ["Family"]})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let z = std::fs::read(e.media.join("Family.zip")).unwrap();
    clean("the zip", &String::from_utf8_lossy(&z));
    std::fs::remove_file(e.media.join("Family.zip")).unwrap();
    for p in [
        "media/Private/salary.txt",
        "media/private/salary.txt",
        "media/Family/wills/will.txt",
    ] {
        for (uri, b) in [
            ("/api/save", serde_json::json!({"path": p, "text": "x"})),
            ("/api/unzip", serde_json::json!({"path": p})),
            (
                "/api/pictures",
                serde_json::json!({"dir": p.rsplit_once('/').unwrap().0, "names": [p.rsplit_once('/').unwrap().1], "size": "small"}),
            ),
            (
                "/api/copy",
                serde_json::json!({"paths": [p], "to": "media/Movies"}),
            ),
        ] {
            let (s, b) = call(&e.app, "mel", "POST", uri, &[], &j(b)).await;
            assert!(!s.is_success(), "{uri} {p}: {s}");
            clean(uri, &b);
        }
    }
    for p in ["media/Private", "media/private", "media/Family/wills"] {
        for (uri, b) in [
            ("/api/mkdir", serde_json::json!({"dir": p, "name": "x"})),
            ("/api/shares", serde_json::json!({"path": p})),
            (
                "/api/move",
                serde_json::json!({"paths": ["media/Movies/film.txt"], "to": p}),
            ),
            (
                "/api/copy",
                serde_json::json!({"paths": ["media/Movies/film.txt"], "to": p}),
            ),
            ("/api/restore", serde_json::json!({"dir": p, "ids": []})),
            ("/api/purge", serde_json::json!({"dir": p, "ids": []})),
        ] {
            let (s, _) = call(&e.app, "mel", "POST", uri, &[], &j(b)).await;
            assert!(!s.is_success(), "{uri} {p}: {s}");
        }
        let (s, _) = call(
            &e.app,
            "mel",
            "PUT",
            &format!("/dav/{p}/new.txt"),
            &[],
            "hi",
        )
        .await;
        assert!(!s.is_success(), "drive save {p}: {s}");
    }
    assert!(
        e.media.join("Family/menu.txt").exists(),
        "nothing was cleared out before the refusal"
    );
    assert!(e.media.join("Movies/film.txt").exists());
    // All still there, and nothing was added.
    for f in [
        "Private/salary.txt",
        "Private/deep/more.txt",
        "Family/Wills/will.txt",
    ] {
        assert_eq!(std::fs::read_to_string(e.media.join(f)).unwrap(), SECRET);
    }
    assert_eq!(
        std::fs::read_dir(e.media.join("Private")).unwrap().count(),
        3
    );
    for d in ["Fam", "Mine"] {
        for f in ["Wills", "salary.txt"] {
            assert!(!e.media.join(d).join(f).exists(), "{d}/{f}");
        }
    }
    // Other things in the same places still work.
    let (s, _) = call(
        &e.app,
        "mel",
        "MOVE",
        "/dav/media/Family/menu.txt",
        &[("destination", "/dav/media/Family/food.txt")],
        "",
    )
    .await;
    assert!(s.is_success(), "{s}");
    let (s, _) = call(
        &e.app,
        "mel",
        "POST",
        "/api/rename",
        &[],
        &j(serde_json::json!({"path": "media/Movies", "name": "Films"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
}

#[tokio::test]
async fn a_link_to_the_shared_folder_never_opens_the_locked_one() {
    let e = setup();
    for who in ["admin", "mel"] {
        let (s, b) = call(
            &e.app,
            who,
            "POST",
            "/api/shares",
            &[],
            r#"{"path":"media"}"#,
        )
        .await;
        assert_eq!(s, StatusCode::CREATED);
        let id = serde_json::from_str::<serde_json::Value>(&b).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let (s, b) = get(&e.app, "", &format!("/api/s/{id}/ls?path=")).await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("Family") && !b.contains("Private"), "{b}");
        for uri in [
            format!("/s/{id}/Private/salary.txt"),
            format!("/s/{id}/private/salary.txt"),
            format!("/s/{id}/Family/Wills/will.txt"),
            format!("/api/s/{id}/ls?path=Private"),
            format!("/api/s/{id}/ls?path=private"),
            format!("/api/s/{id}/ls?path=Family"),
            format!("/api/s/{id}/zip?dir="),
            format!("/api/s/{id}/zip?dir=&n=Private"),
            format!("/api/s/{id}/zip?dir=&n=private"),
            format!("/api/s/{id}/zip?dir=Family&n=Wills"),
            format!("/api/s/{id}/thumb?path=Private/photo.jpg&s=320"),
        ] {
            clean(&uri, &get(&e.app, "", &uri).await.1);
        }
    }
}

/// A link on disk that points into the locked folder is not a way in either.
#[cfg(unix)]
#[tokio::test]
async fn a_symlink_into_a_locked_folder_stays_shut() {
    let e = setup();
    std::os::unix::fs::symlink(e.media.join("Private"), e.media.join("door")).unwrap();
    std::os::unix::fs::symlink(e.media.join("Family"), e.media.join("fam")).unwrap();
    for uri in [
        "/media/door/salary.txt",
        "/api/ls?path=media/door",
        "/api/zip?dir=media&n=door",
        "/api/zip?dir=media/door",
        "/api/zip?dir=media&n=fam",
        "/dav/media/door/salary.txt",
        "/media/fam/Wills/will.txt",
        "/dav/media/fam/Wills/will.txt",
    ] {
        clean(uri, &get(&e.app, "mel", uri).await.1);
    }
    let (s, _) = call(
        &e.app,
        "mel",
        "POST",
        "/api/rename",
        &[],
        r#"{"path":"media/fam","name":"x"}"#,
    )
    .await;
    assert!(!s.is_success());
    let (s, _) = call(&e.app, "mel", "DELETE", "/dav/media/fam", &[], "").await;
    assert!(!s.is_success());
    assert!(e.media.join("Family/Wills/will.txt").exists());
}
