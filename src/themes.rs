//! User themes: small TOML files in `<state>/themes/`, read on each request, so a new file shows up on reload.
//!
//! ```toml
//! name = "Forest"
//! base = "dark"            # dark or light: the theme every missing colour comes from
//! logo = ["#14532d", "#22c55e", "#bef264"]   # optional: the brand icon's gradient, dark to light
//! [colors]
//! bg = "#07130c"
//! accent = "#4ade80"
//! ```
//!
//! Only known colour names and `#rgb` / `#rrggbb` values are kept. Text colours under 5:1 on the surface or the
//! selection, and an accent under 3:1, are dropped (the base colour is used) and reported, so a theme can't make
//! the app unreadable.

use std::{collections::BTreeMap, path::Path};

use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};

use super::AppState;

pub const TOKENS: &[&str] = &[
    "bg",
    "surface",
    "raise",
    "hover",
    "sel",
    "line",
    "line2",
    "text",
    "text2",
    "text3",
    "accent",
    "on-accent",
    "ok",
    "warn",
    "danger",
    "folder-fill",
    "folder-line",
    "logo-tile",
    "logo-edge",
];
const MAX_FILES: usize = 50;
const MAX_BYTES: u64 = 16 * 1024;

#[derive(Deserialize)]
struct ThemeFile {
    name: Option<String>,
    base: Option<String>,
    logo: Option<Vec<String>>,
    #[serde(default)]
    colors: BTreeMap<String, String>,
}

#[derive(Serialize, Debug, Clone)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub base: &'static str,
    pub colors: BTreeMap<String, String>,
    pub logo: Vec<String>,
    pub warnings: Vec<String>,
}

/// The base themes' colours the contrast checks need (same values as web/src/app.css).
fn base(name: &str, token: &str) -> &'static str {
    match (name, token) {
        ("light", "surface") => "#ffffff",
        ("light", "sel") => "#e3ecfd",
        ("light", "text") => "#18191c",
        ("light", "text2") => "#44474e",
        ("light", "text3") => "#5f626a",
        ("light", "accent") => "#2563d9",
        (_, "surface") => "#141518",
        (_, "sel") => "#1b2840",
        (_, "text") => "#ececee",
        (_, "text2") => "#b3b6bd",
        (_, "text3") => "#979aa2",
        (_, "accent") => "#5d9bff",
        _ => "#000000",
    }
}

/// `#rgb` or `#rrggbb` → (r, g, b).
pub fn hex(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.strip_prefix('#')?;
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let p = |i: usize, n: usize| u8::from_str_radix(&h[i..i + n], 16).ok();
    match h.len() {
        3 => Some((p(0, 1)? * 17, p(1, 1)? * 17, p(2, 1)? * 17)),
        6 => Some((p(0, 2)?, p(2, 2)?, p(4, 2)?)),
        _ => None,
    }
}

fn luminance((r, g, b): (u8, u8, u8)) -> f64 {
    let c = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * c(r) + 0.7152 * c(g) + 0.0722 * c(b)
}

/// WCAG contrast ratio between two colours.
pub fn contrast(a: (u8, u8, u8), b: (u8, u8, u8)) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

pub fn parse(id: &str, text: &str) -> Result<Theme, String> {
    let f: ThemeFile = toml::from_str(text).map_err(|e| e.message().to_string())?;
    let base_name: &'static str = match f.base.as_deref() {
        None | Some("dark") => "dark",
        Some("light") => "light",
        Some(o) => return Err(format!("base must be \"dark\" or \"light\", not \"{o}\"")),
    };
    let mut warnings = Vec::new();
    let mut colors = BTreeMap::new();
    for (k, v) in f.colors {
        if !TOKENS.contains(&k.as_str()) {
            warnings.push(format!("unknown colour name \"{k}\", skipped"));
        } else if hex(&v).is_none() {
            warnings.push(format!(
                "{k} = \"{v}\" is not a #rgb or #rrggbb colour, skipped"
            ));
        } else {
            colors.insert(k, v.to_ascii_lowercase());
        }
    }
    let get = |c: &BTreeMap<String, String>, k: &str| {
        hex(c.get(k).map(String::as_str).unwrap_or(base(base_name, k))).unwrap_or((0, 0, 0))
    };
    for (k, need) in [
        ("text", 5.0),
        ("text2", 5.0),
        ("text3", 5.0),
        ("accent", 3.0),
    ] {
        if !colors.contains_key(k) {
            continue;
        }
        for on in ["surface", "sel"] {
            let r = contrast(get(&colors, k), get(&colors, on));
            if r < need {
                warnings.push(format!(
                    "{k} on {on} is {r:.1}:1, needs {need}:1, so the {base_name} colour is used"
                ));
                colors.remove(k);
                break;
            }
        }
    }
    let logo: Vec<String> = f
        .logo
        .unwrap_or_default()
        .into_iter()
        .filter(|c| hex(c).is_some())
        .take(3)
        .collect();
    let name = f
        .name
        .map(|n| n.trim().chars().take(40).collect::<String>())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| id.to_string());
    Ok(Theme {
        id: id.to_string(),
        name,
        base: base_name,
        colors,
        logo,
        warnings,
    })
}

/// Every theme in the folder, by file name. A file that doesn't parse is listed with its error, so its author sees why.
pub fn load(dir: &Path) -> Vec<Theme> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "toml"))
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .collect();
    files.sort_by_key(|e| e.file_name());
    files
        .into_iter()
        .take(MAX_FILES)
        .filter_map(|e| {
            let id: String = e
                .path()
                .file_stem()?
                .to_string_lossy()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if id.is_empty() {
                return None;
            }
            let too_big = e.metadata().map(|m| m.len() > MAX_BYTES).unwrap_or(true);
            let res = if too_big {
                Err("file is over 16 KB".into())
            } else {
                std::fs::read_to_string(e.path())
                    .map_err(|x| x.to_string())
                    .and_then(|t| parse(&id, &t))
            };
            Some(res.unwrap_or_else(|err| Theme {
                id: id.clone(),
                name: id,
                base: "dark",
                colors: BTreeMap::new(),
                logo: Vec::new(),
                warnings: vec![format!("not loaded: {err}")],
            }))
        })
        .collect()
}

pub async fn list(State(s): State<AppState>) -> Json<Vec<Theme>> {
    let Some(dir) = s.state.as_ref().map(|d| d.join("themes")) else {
        return Json(Vec::new());
    };
    Json(
        tokio::task::spawn_blocking(move || load(&dir))
            .await
            .unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_keep_good_colours_and_drop_unreadable_ones() {
        let t = parse(
            "forest",
            r##"name = "Forest"
            logo = ["#14532d", "#22c55e", "nope"]
            [colors]
            bg = "#07130C"
            text3 = "#333333"
            accent = "#4ade80"
            shadow = "#000"
            folder-fill = "red""##,
        )
        .unwrap();
        assert_eq!(t.name, "Forest");
        assert_eq!(t.base, "dark");
        assert_eq!(t.colors.get("bg").unwrap(), "#07130c");
        assert!(t.colors.contains_key("accent"));
        assert!(!t.colors.contains_key("text3"), "too dim on a dark surface");
        assert_eq!(t.logo.len(), 2);
        assert_eq!(t.warnings.len(), 3, "{:?}", t.warnings);
        assert!(parse("x", "base = \"pink\"").is_err());
        assert!((contrast((0, 0, 0), (255, 255, 255)) - 21.0).abs() < 0.01);
    }
}
