//! The dashboard numbers, the key they need, and the disk warning.

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use base64::Engine;
use http_body_util::BodyExt;
use rs_copyparty::{Info, stats::Stats};
use serde_json::{Value, json};
use tower::ServiceExt;

/// alex owns everything, sam sees the shared volume only.
fn config(d: &std::path::Path) -> std::path::PathBuf {
    for p in ["home/Photos", "private"] {
        std::fs::create_dir_all(d.join(p)).unwrap();
    }
    for f in [
        "home/a.txt",
        "home/Photos/b.jpg",
        "home/.hidden",
        "private/c.txt",
    ] {
        std::fs::write(d.join(f), "x").unwrap();
    }
    // An old photo uploaded today keeps its old date, and still arrived today.
    std::fs::OpenOptions::new()
        .write(true)
        .open(d.join("home/Photos/b.jpg"))
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_500_000_000))
        .unwrap();
    let c = d.join("rcp.toml");
    std::fs::write(
        &c,
        r#"
        [users]
        alex = "alex-pw"
        sam = "sam-pw"
        [[volume]]
        url = "/"
        path = "home"
        name = "Home"
        access = { read = ["*"], all = ["alex"] }
        [[volume]]
        url = "/private"
        path = "private"
        access = { all = ["alex"] }
        "#,
    )
    .unwrap();
    c
}

fn app(cfg: &std::path::Path) -> axum::Router {
    rs_copyparty::app_with(rs_copyparty::config::load(cfg).unwrap())
}

async fn call(
    app: &axum::Router,
    who: &str,
    method: &str,
    uri: &str,
    body: Value,
) -> (StatusCode, Value) {
    let mut r = Request::builder().method(method).uri(uri);
    if !who.is_empty() {
        let b = base64::engine::general_purpose::STANDARD.encode(format!("{who}:{who}-pw"));
        r = r.header(header::AUTHORIZATION, format!("Basic {b}"));
    }
    done(app, r.body(Body::from(body.to_string())).unwrap()).await
}

async fn done(app: &axum::Router, r: Request<Body>) -> (StatusCode, Value) {
    let res = app.clone().oneshot(r).await.unwrap();
    let s = res.status();
    let b = res.into_body().collect().await.unwrap().to_bytes();
    (s, serde_json::from_slice(&b).unwrap_or(Value::Null))
}

async fn stats(app: &axum::Router, name: &str, value: &str) -> (StatusCode, Value) {
    let r = Request::get("/api/stats")
        .header(name, value)
        .body(Body::empty())
        .unwrap();
    done(app, r).await
}

async fn counted(app: &axum::Router, key: &str) -> Stats {
    for _ in 0..200 {
        let (s, v) = stats(app, "x-api-key", key).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let st: Stats = serde_json::from_value(v).unwrap();
        if st.files.is_some() {
            return st;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("still counting");
}

async fn key(app: &axum::Router, who: &str) -> String {
    let (s, v) = call(app, who, "POST", "/api/stats/key", Value::Null).await;
    assert_eq!(s, StatusCode::OK);
    v["key"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_key_gives_numbers_of_what_its_owner_can_read_and_nothing_else() {
    let d = tempfile::tempdir().unwrap();
    let cfg = config(d.path());
    let a = app(&cfg);
    // Nobody gets numbers without a key: not visitors, not a signed-in person.
    for (h, v) in [
        ("x-nothing", "x"),
        ("x-api-key", ""),
        ("x-api-key", "rcp_wrong"),
        ("authorization", "Bearer rcp_wrong"),
        ("authorization", "Basic YWxleDphbGV4LXB3"),
    ] {
        assert_eq!(stats(&a, h, v).await.0, StatusCode::UNAUTHORIZED, "{h} {v}");
    }
    let (s, _) = call(&a, "", "POST", "/api/stats/key", Value::Null).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (_, v) = call(&a, "alex", "GET", "/api/stats/key", Value::Null).await;
    assert_eq!(v, json!({"created": null}));

    let (alex, sam) = (key(&a, "alex").await, key(&a, "sam").await);
    let (_, v) = call(&a, "alex", "GET", "/api/stats/key", Value::Null).await;
    assert!(
        v["created"].is_u64() && v.get("key").is_none(),
        "never shown again: {v}"
    );
    for p in ["/", "/private"] {
        let (s, _) = call(
            &a,
            "alex",
            "POST",
            "/api/shares",
            json!({"path": p, "hours": 1}),
        )
        .await;
        assert_eq!(s, StatusCode::CREATED);
    }
    let n = counted(&a, &alex).await;
    assert_eq!((n.files, n.added_today, n.links), (Some(3), Some(3), 2));
    assert_eq!(n.disks.len(), 1, "two volumes, one disk: {:?}", n.disks);
    assert_eq!(n.disks[0].name, "Home");
    let n = counted(&a, &sam).await;
    assert_eq!((n.files, n.added_today, n.links), (Some(2), Some(2), 0));
    assert_eq!(
        stats(&a, "authorization", &format!("Bearer {sam}")).await.0,
        StatusCode::OK
    );

    // The key opens nothing else, and only its hash is on disk.
    let r = Request::get("/api/ls?path=private")
        .header("x-api-key", &alex)
        .body(Body::empty())
        .unwrap();
    assert!(!done(&a, r).await.0.is_success());
    let saved = std::fs::read_to_string(d.path().join("stats.json")).unwrap();
    assert!(!saved.contains(&alex) && !saved.contains(&sam));

    // Still good after a restart; a new key ends the old one; removing ends it too.
    let a = app(&cfg);
    counted(&a, &alex).await;
    let newer = key(&a, "alex").await;
    assert_eq!(
        stats(&a, "x-api-key", &alex).await.0,
        StatusCode::UNAUTHORIZED
    );
    counted(&a, &newer).await;
    let (s, _) = call(&a, "alex", "DELETE", "/api/stats/key", Value::Null).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert_eq!(
        stats(&a, "x-api-key", &newer).await.0,
        StatusCode::UNAUTHORIZED
    );
    counted(&a, &sam).await;

    // Someone who was removed from the config has no numbers either.
    let t = std::fs::read_to_string(&cfg)
        .unwrap()
        .replace("sam = \"sam-pw\"", "");
    std::fs::write(&cfg, t).unwrap();
    assert_eq!(
        stats(&app(&cfg), "x-api-key", &sam).await.0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn admins_set_when_a_disk_counts_as_nearly_full() {
    let d = tempfile::tempdir().unwrap();
    let cfg = config(d.path());
    let a = app(&cfg);
    let info = async |a: &axum::Router, who: &str| {
        let (_, v) = call(a, who, "GET", "/api/info", Value::Null).await;
        serde_json::from_value::<Info>(v).unwrap()
    };
    let i = info(&a, "alex").await;
    assert_eq!((i.disk_warn, i.can_set), (Some(10_000_000_000), true));
    assert!(!info(&a, "sam").await.can_set && !info(&a, "").await.can_set);
    let set = async |a: &axum::Router, who: &str, n: Value| {
        call(a, who, "POST", "/api/settings", json!({"disk_warn": n}))
            .await
            .0
    };
    assert_eq!(set(&a, "", json!(null)).await, StatusCode::UNAUTHORIZED);
    assert_eq!(set(&a, "sam", json!(null)).await, StatusCode::FORBIDDEN);
    assert_eq!(set(&a, "alex", json!(5)).await, StatusCode::BAD_REQUEST);

    // More than any test disk has: always low.
    let k = key(&a, "alex").await;
    assert_eq!(
        set(&a, "alex", json!(1_000_000_000_000_000u64)).await,
        StatusCode::NO_CONTENT
    );
    assert!(info(&a, "").await.volumes.iter().all(|v| v.low));
    assert!(counted(&a, &k).await.disks[0].low);
    let a = app(&cfg);
    assert_eq!(
        info(&a, "alex").await.disk_warn,
        Some(1_000_000_000_000_000),
        "kept after a restart"
    );
    assert_eq!(set(&a, "alex", json!(null)).await, StatusCode::NO_CONTENT);
    assert!(info(&a, "alex").await.volumes.iter().all(|v| !v.low));
}
