//! Journey-style API tests for zero-config mode: browse a folder, download a file, stay inside the root.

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
    std::fs::write(r.join(".env"), "SECRET=1").unwrap();
    std::fs::write(r.join("ईद photo.txt"), "eid").unwrap();
    let app = rs_copyparty::app(r.canonicalize().unwrap());
    (dir, app)
}

async fn get(app: &axum::Router, uri: &str, range: Option<&str>) -> (StatusCode, Vec<u8>) {
    let (s, _, b) = get_full(app, uri, &[(header::RANGE.as_str(), range.unwrap_or(""))]).await;
    (s, b)
}

async fn get_full(
    app: &axum::Router,
    uri: &str,
    headers: &[(&str, &str)],
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut req = Request::get(uri);
    for (k, v) in headers {
        if !v.is_empty() {
            req = req.header(*k, *v);
        }
    }
    let res = app
        .clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let h = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, h, body)
}

#[tokio::test]
async fn guest_browses_root_then_subfolder() {
    let (_d, app) = setup();

    let (s, body) = get(&app, "/api/ls", None).await;
    assert_eq!(s, StatusCode::OK);
    let ls: Listing = serde_json::from_slice(&body).unwrap();
    let names: Vec<_> = ls.entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        ["Photos", "A.txt", "b.txt", "ईद photo.txt"],
        "folders first, then name; dotfiles hidden"
    );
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
    let (s, body) = get(&app, "/b.txt", None).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, b"hello world");

    let (s, body) = get(&app, "/b.txt", Some("bytes=6-")).await;
    assert_eq!(s, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body, b"world");
}

#[tokio::test]
async fn escapes_and_missing_paths_are_refused() {
    let (_d, app) = setup();
    for uri in [
        "/api/ls?path=..",
        "/api/ls?path=Photos/../..",
        "/..%2F..%2Fsecret",
        "/Photos/..%5C..%5Csecret",
    ] {
        let (s, body) = get(&app, uri, None).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{uri}");
        assert!(String::from_utf8_lossy(&body).contains("bad_path"), "{uri}");
    }
    let (s, _) = get(&app, "/api/ls?path=nope", None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    for uri in ["/.env", "/api/ls?path=.git", "/Photos/.hidden"] {
        let (s, body) = get(&app, uri, None).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{uri}");
        assert!(!String::from_utf8_lossy(&body).contains("SECRET"), "{uri}");
    }
    let (s, _) = get(&app, "/api/ls?path=b.txt", None).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "listing a file");
}

#[tokio::test]
async fn browser_opens_folder_urls_and_gets_the_app() {
    let (_d, app) = setup();
    for uri in ["/", "/Photos", "/Photos/"] {
        let (s, h, _) = get_full(&app, uri, &[("accept", "text/html")]).await;
        assert_eq!(s, StatusCode::OK, "{uri}");
        assert!(
            h[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/html"),
            "{uri}"
        );
    }
    // A missing path in a browser still gets the app (it shows its own "not found" state), with a 404 status.
    let (s, h, _) = get_full(&app, "/nope", &[("accept", "text/html")]).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert!(
        h[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/html")
    );
}

#[tokio::test]
async fn guest_downloads_with_unicode_name() {
    let (_d, app) = setup();
    let (s, h, body) = get_full(&app, "/%E0%A4%88%E0%A4%A6%20photo.txt?dl", &[]).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, b"eid");
    let cd = h[header::CONTENT_DISPOSITION].to_str().unwrap();
    assert!(
        cd.starts_with("attachment;")
            && cd.contains("filename*=UTF-8''%E0%A4%88%E0%A4%A6%20photo.txt"),
        "{cd}"
    );
    // Without ?dl the browser may show it inline.
    let (_, h, _) = get_full(&app, "/b.txt", &[]).await;
    assert!(h.get(header::CONTENT_DISPOSITION).is_none());
}

#[tokio::test]
async fn zero_config_is_read_only_for_everyone() {
    let (_d, app) = setup();
    let (s, body) = get(&app, "/api/info", None).await;
    assert_eq!(s, StatusCode::OK);
    let info: rs_copyparty::Info = serde_json::from_slice(&body).unwrap();
    assert_eq!(info.volumes.len(), 1);
    let p = info.volumes[0].perms;
    assert!(
        p.read && !p.write && !p.delete && !p.mv,
        "safe default: read only"
    );
    assert!(!info.accounts && info.user.is_none());
}

#[tokio::test]
async fn thumbnails_shrink_images_and_refuse_other_files() {
    let (dir, app) = setup();
    let img = image::RgbImage::from_fn(1200, 600, |x, _| image::Rgb([(x % 256) as u8, 80, 120]));
    img.save(dir.path().join("wide.jpg")).unwrap();
    image::RgbaImage::from_pixel(50, 40, image::Rgba([0, 0, 0, 0]))
        .save(dir.path().join("dot.png"))
        .unwrap();

    let (st, body) = get(&app, "/api/thumb?path=wide.jpg&s=320", None).await;
    assert_eq!(st, StatusCode::OK);
    let t = image::load_from_memory(&body).unwrap();
    assert_eq!((t.width(), t.height()), (320, 160));
    assert!(body.starts_with(&[0xFF, 0xD8]), "jpeg");
    // Again: served from the cache, same bytes.
    assert_eq!(
        get(&app, "/api/thumb?path=wide.jpg&s=320", None).await.1,
        body
    );
    // Small and transparent: kept at its size, as PNG.
    let (_, body) = get(&app, "/api/thumb?path=dot.png&s=320", None).await;
    assert!(body.starts_with(b"\x89PNG"));
    assert_eq!(image::load_from_memory(&body).unwrap().width(), 50);

    assert_eq!(
        get(&app, "/api/thumb?path=wide.jpg&s=999", None).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        get(&app, "/api/thumb?path=notes.md&s=320", None).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        get(&app, "/api/thumb?path=../x.jpg&s=320", None).await.0,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn video_thumbnails_come_from_ffmpeg_when_it_is_there() {
    let (dir, app) = setup();
    let made = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=1280x720:rate=10:duration=1",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(dir.path().join("clip.mp4"))
        .status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("ffmpeg not installed: skipped");
        return;
    }
    let (st, body) = get(&app, "/api/thumb?path=clip.mp4&s=320", None).await;
    assert_eq!(st, StatusCode::OK);
    let t = image::load_from_memory(&body).unwrap();
    assert_eq!(
        (t.width(), t.height()),
        (320, 180),
        "1 s clip: the 3 s try fails, the first frame is used"
    );
    let info: serde_json::Value =
        serde_json::from_slice(&get(&app, "/api/info", None).await.1).unwrap();
    assert!(
        info["features"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f == "thumbs-video")
    );
}
