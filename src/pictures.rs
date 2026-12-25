//! POST /api/pictures {dir, names, size, place}: smaller copies of pictures, or the same picture as a JPG.
//!
//! - Needs `read` and `write` on the folder. The original always stays; the copy goes beside it under a free name.
//! - JPG, or PNG when something in the picture is see-through. Moving pictures are left alone.
//! - Keeps the date taken, the camera and the colour profile. The place only if `place` is set.
//! - A copy that would save next to nothing is not made. HEIC and AVIF need ffmpeg on the server.
//! - One picture at a time, sharing the thumbnails' limit on work, so a small NAS stays usable.

use std::{
    io::{self, Cursor, Read},
    path::{Path, PathBuf},
    sync::atomic::Ordering::Relaxed,
    time::Duration,
};

use axum::{
    extract::{Request, State},
    response::Response,
};
use image::{
    DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader,
    codecs::{jpeg::JpegEncoder, png::PngDecoder, png::PngEncoder, webp::WebPDecoder},
    imageops::FilterType,
};
use serde::Deserialize;

use super::{
    AppState,
    archive::full,
    identify, json_body,
    ops::{item, move_reply, short_id},
    writable_dir,
};
use crate::{
    across::{Made, Outcome, Progress},
    error::ApiError,
    thumb::{ext, limits},
    upload::free_name,
    vfs::normalize,
};

const MAX_BYTES: u64 = 300 * 1024 * 1024;
const PLAIN: &[&str] = &["jpg", "jpeg", "jfif", "png", "webp", "bmp", "tif", "tiff"];
const BY_FFMPEG: &[&str] = &["heic", "heif", "avif"];

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    Medium,
    Large,
    /// Only a new format.
    Same,
}

impl Size {
    /// The longest side, and what is added to the name.
    fn of(self) -> (u32, &'static str) {
        match self {
            Size::Small => (1280, " small"),
            Size::Medium => (2048, " medium"),
            Size::Large => (4096, " large"),
            Size::Same => (u32::MAX, ""),
        }
    }
}

#[derive(Deserialize)]
pub struct Body {
    dir: String,
    names: Vec<String>,
    size: Size,
    /// Keep where the photo was taken.
    #[serde(default)]
    place: bool,
}

pub async fn pictures(State(s): State<AppState>, req: Request) -> Result<Response, ApiError> {
    let (parts, body) = req.into_parts();
    let user = identify(&s, &parts)?;
    let b: Body = json_body(body, 1024 * 1024).await?;
    let url = normalize(&b.dir).ok_or(ApiError::BadPath)?;
    let dest = writable_dir(&s, &user, &b.dir)?;
    let mut files = Vec::new();
    for n in &b.names {
        if n.contains(['/', '\\']) {
            return Err(ApiError::BadPath);
        }
        let it = item(&s, &user, &format!("{url}/{n}"), |p| p.read)?;
        let e = ext(n);
        if !it.abs.is_file() || !(PLAIN.contains(&e.as_str()) || BY_FFMPEG.contains(&e.as_str())) {
            return Err(ApiError::BadRequest(format!(
                "“{n}” isn’t a picture that can be changed here."
            )));
        }
        if BY_FFMPEG.contains(&e.as_str()) && s.thumbs.ffmpeg.is_none() {
            return Err(ApiError::BadRequest(format!(
                "“{n}” can only be opened when ffmpeg is installed on the server."
            )));
        }
        files.push(it.abs);
    }
    if files.is_empty() {
        return Err(ApiError::BadRequest("Pick a picture.".into()));
    }
    let app = s.clone();
    s.moves
        .run(user.clone(), Duration::from_secs(1), move |p| {
            let made = all(&app, &files, &dest, b.size, b.place, p)?;
            tracing::info!(folder = %format!("/{url}"), made = made.names.len(), user = crate::log::who(&user), "smaller pictures");
            Ok(made)
        })
        .await
        .map(move_reply)
}

enum Done {
    New(String, u64),
    /// Would save next to nothing.
    Small,
}

fn all(
    s: &AppState,
    files: &[PathBuf],
    dest: &Path,
    size: Size,
    place: bool,
    p: &Progress,
) -> Outcome {
    let len = |f: &Path| f.metadata().map_or(0, |m| m.len());
    p.total.store(files.iter().map(|f| len(f)).sum(), Relaxed);
    let mut made = Made::from(vec![]);
    let (mut before, mut after) = (0, 0);
    let rt = tokio::runtime::Handle::current();
    for f in files {
        let _slot = rt
            .block_on(s.thumbs.gate.clone().acquire_owned())
            .map_err(|_| ApiError::BadRequest("Shutting down.".into()))?;
        match one(s.thumbs.ffmpeg.as_deref(), f, dest, size, place) {
            Ok(Done::New(name, now)) => {
                made.names.push(name);
                before += len(f);
                after += now;
            }
            Ok(Done::Small) => made.skipped += 1,
            Err(e) => {
                // A full disk stops everything; one damaged picture doesn't.
                if let Some(ApiError::NoSpace) =
                    e.downcast_ref::<io::Error>().map(|e| full(e.kind().into()))
                {
                    return Err(ApiError::NoSpace);
                }
                tracing::debug!(file = %crate::log::path(f), error = %e, "picture not changed");
                made.failed += 1;
            }
        }
        p.done.fetch_add(len(f), Relaxed);
    }
    if made.names.is_empty() {
        return Err(ApiError::BadRequest(
            match (files.len(), made.failed) {
                (1, 0) => "It is already small: a copy would save next to nothing.",
                (_, 0) => "They are already small: copies would save next to nothing.",
                (1, _) => {
                    "The picture can’t be read. It may be damaged, or too large to open here."
                }
                _ => "None of them could be read or made smaller.",
            }
            .into(),
        ));
    }
    made.sizes = Some((before, after));
    Ok(made)
}

fn one(
    ff: Option<&Path>,
    from: &Path,
    dest: &Path,
    size: Size,
    place: bool,
) -> anyhow::Result<Done> {
    let meta = from.metadata()?;
    anyhow::ensure!(meta.len() <= MAX_BYTES, "too big");
    let name = from.file_name().unwrap_or_default().to_string_lossy();
    let e = ext(&name);
    let (max, word) = size.of();

    let raw = std::fs::read(from)?;
    let mut exif = None;
    let raw = if BY_FFMPEG.contains(&e.as_str()) {
        exif = crate::exif::find(&raw).and_then(|x| crate::exif::keep(x, place));
        by_ffmpeg(ff.ok_or_else(|| anyhow::anyhow!("no ffmpeg"))?, from)?
    } else {
        raw
    };
    let mut r = ImageReader::new(Cursor::new(&raw[..])).with_guessed_format()?;
    let moves = match r.format() {
        Some(ImageFormat::WebP) => WebPDecoder::new(Cursor::new(&raw[..]))?.has_animation(),
        Some(ImageFormat::Png) => PngDecoder::new(Cursor::new(&raw[..]))?.is_apng()?,
        Some(ImageFormat::Gif) => true,
        _ => false,
    };
    anyhow::ensure!(!moves, "a moving picture");
    r.limits(limits());
    let mut dec = r.into_decoder()?;
    let turn = dec.orientation()?;
    let icc = dec.icc_profile().ok().flatten();
    if exif.is_none() {
        exif = dec
            .exif_metadata()
            .ok()
            .flatten()
            .and_then(|x| crate::exif::keep(&x, place));
    }
    let mut img = DynamicImage::from_decoder(dec)?;
    drop(raw);
    img.apply_orientation(turn);
    let (w, h) = (img.width(), img.height());
    if w.max(h) > max {
        // Averaging down to twice the size first is several times faster and looks the same.
        if w.max(h) / 2 > max {
            img = img.thumbnail(max * 2, max * 2);
        }
        let side = |x: u32| {
            let long = u64::from(w.max(h));
            ((u64::from(x) * u64::from(max) + long / 2) / long).max(1) as u32
        };
        img = img.resize_exact(side(w), side(h), FilterType::CatmullRom);
    }

    let mut out = Vec::new();
    // Many screenshots could be see-through but aren't: those are fine as JPG.
    let clear = img.color().has_alpha() && img.to_rgba8().pixels().any(|p| p[3] < 255);
    let to = if clear {
        let mut enc = PngEncoder::new(&mut out);
        icc.and_then(|x| enc.set_icc_profile(x).ok());
        exif.and_then(|x| enc.set_exif_metadata(x).ok());
        DynamicImage::ImageRgba8(img.to_rgba8()).write_with_encoder(enc)?;
        "png"
    } else {
        let mut enc = JpegEncoder::new_with_quality(&mut out, 85);
        icc.and_then(|x| enc.set_icc_profile(x).ok());
        exif.and_then(|x| enc.set_exif_metadata(x).ok());
        DynamicImage::ImageRgb8(img.to_rgb8()).write_with_encoder(enc)?;
        "jpg"
    };
    // These are changed so that every device can open them, or because only the format was asked for.
    let jpg = matches!(e.as_str(), "jpg" | "jpeg" | "jfif");
    let convert = !jpg && (size == Size::Same || !matches!(e.as_str(), "png" | "webp"));
    if !convert && out.len() as u64 * 10 > meta.len() * 9 {
        return Ok(Done::Small);
    }
    let tmp = dest.join(format!(".picture.{}.part", short_id()));
    let write = || -> io::Result<String> {
        std::fs::write(&tmp, &out)?;
        // Sorted by date, the copy stays next to its original.
        if let Ok(t) = meta.modified() {
            let _ = std::fs::OpenOptions::new()
                .write(true)
                .open(&tmp)
                .and_then(|f| f.set_modified(t));
        }
        let stem = name.rsplit_once('.').map_or(&*name, |x| x.0);
        let name = free_name(dest, &format!("{stem}{word}.{to}"), &[]);
        std::fs::rename(&tmp, dest.join(&name))?;
        Ok(name)
    };
    match write() {
        Ok(name) => Ok(Done::New(name, out.len() as u64)),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e.into())
        }
    }
}

/// The whole picture, upright, as a PNG.
fn by_ffmpeg(ff: &Path, abs: &Path) -> anyhow::Result<Vec<u8>> {
    let mut run = std::process::Command::new(ff)
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(format!("file:{}", abs.display()))
        .args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "png"])
        .args(["-compression_level", "1", "-"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let mut pipe = run.stdout.take().expect("piped");
    let read = std::thread::spawn(move || {
        let mut out = Vec::new();
        pipe.read_to_end(&mut out).map(|_| out)
    });
    let end = std::time::Instant::now() + Duration::from_secs(60);
    let ok = loop {
        if let Some(st) = run.try_wait()? {
            break st.success();
        }
        if std::time::Instant::now() > end {
            let _ = run.kill();
            let _ = run.wait();
            break false;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let out = read
        .join()
        .map_err(|_| anyhow::anyhow!("reader stopped"))??;
    anyhow::ensure!(ok && out.starts_with(b"\x89PNG"), "ffmpeg gave no picture");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    fn noisy(w: u32, h: u32) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| {
            let n = (x * 31 + y * 17 + (x * y) % 97) as u8;
            Rgb([n, n.wrapping_mul(3), (x / 8) as u8])
        })
    }

    #[test]
    fn a_phone_photo_gets_smaller_and_stays_upright_dated_and_private() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("IMG_1.jpg");
        let mut out = Vec::new();
        let mut enc = JpegEncoder::new_with_quality(&mut out, 97);
        // Lying on its side: orientation 6.
        enc.set_exif_metadata(crate::exif::tests::sample(true))
            .unwrap();
        enc.set_icc_profile(b"a colour profile".to_vec()).unwrap();
        DynamicImage::ImageRgb8(noisy(2000, 1000))
            .write_with_encoder(enc)
            .unwrap();
        std::fs::write(&src, &out).unwrap();
        let old = std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        std::fs::File::options()
            .write(true)
            .open(&src)
            .unwrap()
            .set_modified(old)
            .unwrap();

        for (place, want) in [(false, "IMG_1 small.jpg"), (true, "IMG_1 small (1).jpg")] {
            let Done::New(name, len) = one(None, &src, d.path(), Size::Small, place).unwrap()
            else {
                panic!("not made")
            };
            assert_eq!(name, want);
            let new = d.path().join(&name);
            assert_eq!(std::fs::metadata(&new).unwrap().modified().unwrap(), old);
            let b = std::fs::read(&new).unwrap();
            assert!(b.len() as u64 == len && b.len() < out.len());
            let mut dec = ImageReader::new(Cursor::new(&b[..]))
                .with_guessed_format()
                .unwrap()
                .into_decoder()
                .unwrap();
            assert_eq!(dec.dimensions(), (640, 1280));
            assert_eq!(dec.icc_profile().unwrap().unwrap(), b"a colour profile");
            assert_eq!(
                dec.orientation().unwrap(),
                image::metadata::Orientation::NoTransforms
            );
            let has = |s: &[u8]| b.windows(s.len()).any(|w| w == s);
            assert!(has(b"2026:07:14 18:30:05"));
            assert_eq!(has(b"LATITUDE"), place);
        }
        assert_eq!(
            std::fs::read(&src).unwrap(),
            out,
            "the original is untouched"
        );
        // Again on the small one: nothing to win.
        assert!(matches!(
            one(
                None,
                &d.path().join("IMG_1 small.jpg"),
                d.path(),
                Size::Large,
                false
            )
            .unwrap(),
            Done::Small
        ));
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 3);
    }

    /// A HEIC in tiles, as phones store them. Only where ffmpeg is installed.
    #[test]
    fn heic_becomes_a_whole_jpg() {
        let ff = std::env::var_os("RCP_FFMPEG").map_or("ffmpeg".into(), PathBuf::from);
        if std::process::Command::new(&ff)
            .arg("-version")
            .output()
            .is_err()
        {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("photo.heic");
        std::fs::copy(
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/photo.heic"),
            &src,
        )
        .unwrap();
        let Done::New(name, _) = one(Some(&ff), &src, d.path(), Size::Same, false).unwrap() else {
            panic!("not made")
        };
        assert_eq!(name, "photo.jpg");
        assert_eq!(
            image::image_dimensions(d.path().join(name)).unwrap(),
            (1200, 900)
        );
    }

    #[test]
    fn formats() {
        let d = tempfile::tempdir().unwrap();
        let at = |n: &str| d.path().join(n);
        noisy(300, 200).save(at("scan.tif")).unwrap();
        noisy(300, 200).save(at("shot.png")).unwrap();
        let mut logo = RgbaImage::from_pixel(1500, 1500, Rgba([200, 30, 40, 255]));
        logo.save(at("opaque.png")).unwrap();
        logo.put_pixel(0, 0, Rgba([0, 0, 0, 0]));
        logo.save(at("logo.png")).unwrap();
        std::fs::write(at("broken.jpg"), "nope").unwrap();
        let go = |n: &str, s| match one(None, &at(n), d.path(), s, false).unwrap() {
            Done::New(n, _) => n,
            Done::Small => "small".into(),
        };
        assert_eq!(go("scan.tif", Size::Same), "scan.jpg");
        assert_eq!(go("shot.png", Size::Same), "shot.jpg");
        assert_eq!(go("opaque.png", Size::Same), "opaque.jpg");
        assert!(matches!(
            go("logo.png", Size::Same).as_str(),
            "logo (1).png"
        ));
        assert!(one(None, &at("broken.jpg"), d.path(), Size::Small, false).is_err());
    }
}
