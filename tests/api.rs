//! Journey-style API tests for P0: browse a folder, download a file, stay inside the root.

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use rs_copyparty::{Kind, Listing};
use tower::ServiceExt;

fn setup() -> (tempfile::TempDir, axum::Router) {
    let dir = tempfile::tempdir().unwrap();
    let r = dir.path();
    std::fs::create_dir_all(r.join("Photos/2026")).unwrap();
    std::fs::write(r.join("b.txt"), "hello world").unwrap();
    std::fs::write(r.join("A.txt"), "a").unwrap();
    std::fs::write(r.join("Photos/cat.jpg"), [0xff, 0xd8, 0xff]).unwrap();
    let app = rs_copyparty::app(r.canonicalize().unwrap());
    (dir, app)
}

async fn get(app: &axum::Router, uri: &str, range: Option<&str>) -> (StatusCode, Vec<u8>) {
    let mut req = Request::get(uri);
    if let Some(r) = range {
        req = req.header(header::RANGE, r);
    }
    let res = app.clone().oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let status = res.status();
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, body)
}

#[tokio::test]
async fn guest_browses_root_then_subfolder() {
    let (_d, app) = setup();

    let (s, body) = get(&app, "/api/ls", None).await;
    assert_eq!(s, StatusCode::OK);
    let ls: Listing = serde_json::from_slice(&body).unwrap();
    let names: Vec<_> = ls.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["Photos", "A.txt", "b.txt"], "folders first, then case-insensitive name");
    assert_eq!(ls.entries[0].kind, Kind::Dir);
    assert_eq!(ls.entries[2].size, 11);

    let (s, body) = get(&app, "/api/ls?path=Photos", None).await;
    assert_eq!(s, StatusCode::OK);
    let ls: Listing = serde_json::from_slice(&body).unwrap();
    let names: Vec<_> = ls.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["2026", "cat.jpg"]);
}

#[tokio::test]
async fn guest_downloads_whole_file_and_a_range() {
    let (_d, app) = setup();
    let (s, body) = get(&app, "/f/b.txt", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, b"hello world");

    let (s, body) = get(&app, "/f/b.txt", Some("bytes=6-")).await;
    assert_eq!(s, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body, b"world");
}

#[tokio::test]
async fn escapes_and_missing_paths_are_refused() {
    let (_d, app) = setup();
    for uri in ["/api/ls?path=..", "/api/ls?path=Photos/../..", "/f/..%2F..%2Fsecret"] {
        let (s, body) = get(&app, uri, None).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{uri}");
        assert!(String::from_utf8_lossy(&body).contains("bad_path"), "{uri}");
    }
    let (s, _) = get(&app, "/api/ls?path=nope", None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = get(&app, "/f/Photos", None).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "a folder is not a downloadable file");
    let (s, _) = get(&app, "/api/ls?path=b.txt", None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "listing a file");
}
