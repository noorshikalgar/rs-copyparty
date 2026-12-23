//! What the server prints: a short intro (logo, version, what is served where), then one line per event:
//!
//! ```text
//! 2026-12-23 14:30:05  INFO  uploaded  user=alex file="/data/Holiday photo.jpg"
//! ```
//!
//! Colours only on a terminal, so log files and `docker logs` stay plain text. Times are local (set `TZ` in Docker).

use std::{
    fmt::{self, Write as _},
    io::IsTerminal,
    net::{IpAddr, SocketAddr, UdpSocket},
    path::Path,
};

use tracing::{Event, Level, Subscriber, field::Field};
use tracing_subscriber::{
    EnvFilter,
    field::Visit,
    fmt::{FmtContext, FormatEvent, FormatFields, format::Writer},
    registry::LookupSpan,
};

use crate::config::Settings;

const DIM: &str = "\x1b[2m";
const BOLD: &str = "\x1b[1m";
const YELLOW: &str = "\x1b[33m";
const RED: &str = "\x1b[31m";
const OFF: &str = "\x1b[0m";

// ---------- values in log lines ----------

/// A path as people write it: without Windows' `\\?\` prefix.
pub fn path(p: &Path) -> String {
    let s = p.display().to_string();
    match s.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_string(),
    }
}

/// Who did it: the user's name, or "visitor" when nobody is signed in.
pub fn who(user: &Option<String>) -> &str {
    user.as_deref().unwrap_or("visitor")
}

/// Enough of a share's id to tell links apart. The whole id opens the share, so it stays out of the log.
pub fn short(id: &str) -> String {
    format!("{}…", id.chars().take(4).collect::<String>())
}

/// When a share ends (milliseconds since 1970), in local time.
pub fn until(ms: Option<u64>) -> String {
    let Some(ms) = ms else { return "never".into() };
    chrono::DateTime::from_timestamp_millis(ms as i64).map_or_else(
        || "far away".into(),
        |t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}

/// File names come from people. A line break or colour code in one must not be able to fake a log line.
fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

// ---------- lines ----------

struct Lines {
    color: bool,
}

#[derive(Default)]
struct Parts {
    message: String,
    fields: String,
}

impl Parts {
    fn add(&mut self, f: &Field, v: String) {
        if f.name() == "message" {
            self.message = clean(&v);
            return;
        }
        let v = clean(&v);
        let quote = v.is_empty() || v.contains([' ', '"', '=']);
        let _ = if quote {
            write!(self.fields, " {}=\"{}\"", f.name(), v.replace('"', "\\\""))
        } else {
            write!(self.fields, " {}={v}", f.name())
        };
    }
}

impl Visit for Parts {
    fn record_str(&mut self, f: &Field, v: &str) {
        self.add(f, v.to_string());
    }
    // `%value` and plain messages arrive here too, already as display text.
    fn record_debug(&mut self, f: &Field, v: &dyn fmt::Debug) {
        self.add(f, format!("{v:?}"));
    }
}

impl Lines {
    fn line(&self, time: &str, level: &Level, p: &Parts) -> String {
        let (tint, dim, off) = match (self.color, *level) {
            (false, _) => ("", "", ""),
            (true, Level::ERROR) => (RED, DIM, OFF),
            (true, Level::WARN) => (YELLOW, DIM, OFF),
            (true, _) => (DIM, DIM, OFF),
        };
        let mut s = format!("{dim}{time}{off}  {tint}{level:<5}{off} {}", p.message);
        if !p.fields.is_empty() {
            let _ = write!(s, " {dim}{}{off}", p.fields);
        }
        s
    }
}

impl<S, N> FormatEvent<S, N> for Lines
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        _: &FmtContext<'_, S, N>,
        mut w: Writer<'_>,
        e: &Event<'_>,
    ) -> fmt::Result {
        let mut p = Parts::default();
        e.record(&mut p);
        let time = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        writeln!(w, "{}", self.line(&time, e.metadata().level(), &p))
    }
}

/// True when the output may be coloured: a terminal, unless `NO_COLOR` is set. `CLICOLOR_FORCE=1` always colours.
pub fn color() -> bool {
    // Also switches colour codes on in older Windows consoles.
    let out = anstream::AutoStream::auto(std::io::stdout());
    out.current_choice() != anstream::ColorChoice::Never
}

pub fn init(color: bool) {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_ansi(color)
        .event_format(Lines { color })
        .init();
}

// ---------- intro ----------

/// The app's logo, made from its SVG with `chafa -f symbols -c none --symbols braille --stretch --size 14x6`.
const LOGO: [&str; 6] = [
    "⠀⠀⣴⡿⠿⠿⠿⠿⠿⠿⢿⣦⠀⠀",
    "⠀⣼⡿⠁⠀⠀⠀⠀⠀⠀⠈⢿⣧⠀",
    "⣼⣿⣁⣀⣀⣀⣀⣀⣀⣀⣀⣈⣿⣧",
    "⣿⡟⠛⠛⠛⠛⠛⠛⠛⠛⠛⠛⢻⣿",
    "⣿⡇⠸⠿⠀⠿⠇⠀⠀⠀⠀⠀⢸⣿",
    "⢿⣷⣶⣶⣶⣶⣶⣶⣶⣶⣶⣶⣾⡿",
];

/// The same logo from half blocks, for `docker logs` and files. Those are often read in a browser (Portainer), where a font
/// without braille borrows it from another font, with another width, and everything beside the logo goes crooked.
const LOGO_BLOCKS: [&str; 6] = [
    "  ▄█▀▀▀▀▀▀█▄  ",
    " ▐█        █▌ ",
    "▐█▄▄▄▄▄▄▄▄▄▄█▌",
    "█▀▀▀▀▀▀▀▀▀▀▀▀█",
    "█▌ ▀ ▀      ▐█",
    "▀█▄▄▄▄▄▄▄▄▄▄█▀",
];

/// Made with `figlet -f slant rs-copyparty`.
const TITLE: [&str; 6] = [
    r"                                                            __",
    r"   __________      _________  ____  __  ______  ____ ______/ /___  __",
    r"  / ___/ ___/_____/ ___/ __ \/ __ \/ / / / __ \/ __ `/ ___/ __/ / / /",
    r" / /  (__  )_____/ /__/ /_/ / /_/ / /_/ / /_/ / /_/ / /  / /_/ /_/ /",
    r"/_/  /____/      \___/\____/ .___/\__, / .___/\__,_/_/   \__/\__, /",
    r"                          /_/    /____/_/                   /____/",
];

/// "0.1.1", or "0.1.1 (12a1ed3)" when the build was told its commit (`RCP_BUILD`, set for the published image).
pub fn version() -> String {
    let v = env!("CARGO_PKG_VERSION");
    match option_env!("RCP_BUILD").map(str::trim) {
        Some(b) if !b.is_empty() => {
            format!("{v} ({})", b.chars().take(7).collect::<String>())
        }
        _ => v.to_string(),
    }
}

/// The address of this computer on its own network. Nothing is sent: it only asks the system which one it would use.
fn lan_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("10.255.255.255:1").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

fn in_container() -> bool {
    Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists()
}

/// Where to open it: (address, note).
fn addresses(at: SocketAddr, lan: Option<IpAddr>, container: bool) -> Vec<(String, &'static str)> {
    let port = at.port();
    if container {
        // From in here the outside address is unknown: Docker may publish another port.
        return vec![(
            format!("port {port} in the container"),
            "outside: the port you published",
        )];
    }
    if !at.ip().is_unspecified() {
        let note = if at.ip().is_loopback() {
            "only on this computer"
        } else {
            ""
        };
        return vec![(format!("http://{at}"), note)];
    }
    let mut v = vec![(format!("http://localhost:{port}"), "on this computer")];
    if let Some(ip) = lan {
        let a = SocketAddr::new(ip, port);
        v.push((format!("http://{a}"), "on your network"));
    }
    v
}

fn count(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

pub struct Intro<'a> {
    pub settings: &'a Settings,
    pub config: Option<&'a Path>,
    pub at: SocketAddr,
}

/// Logo, name, version, and what is served where.
pub fn intro(i: &Intro, color: bool) -> String {
    render(
        i,
        color,
        lan_ip(),
        in_container(),
        std::io::stdout().is_terminal(),
        terminal_size::terminal_size().map(|(w, _)| w.0),
    )
}

fn render(
    i: &Intro,
    color: bool,
    lan: Option<IpAddr>,
    container: bool,
    terminal: bool,
    columns: Option<u16>,
) -> String {
    let (bold, dim, off) = if color {
        (BOLD, DIM, OFF)
    } else {
        ("", "", "")
    };
    let s = i.settings;
    let mut rows: Vec<(&str, String, String)> = vec![("Version", version(), String::new())];
    for (n, (a, note)) in addresses(i.at, lan, container).into_iter().enumerate() {
        rows.push((if n == 0 { "Open" } else { "" }, a, note.into()));
    }
    let mut vols: Vec<_> = s.vfs.volumes().collect();
    vols.sort_by(|a, b| a.url.cmp(&b.url));
    for (n, v) in vols.iter().enumerate() {
        let public = v.access.perms_for(None, &s.groups).any();
        let note = if public {
            format!("{}  (no sign-in needed)", path(&v.root))
        } else {
            path(&v.root)
        };
        let label = if n == 0 { "Volumes" } else { "" };
        rows.push((label, format!("/{}", v.url), note));
    }
    match i.config {
        Some(c) => rows.push(("Config", path(c), count(s.users.len(), "user"))),
        None => rows.push((
            "Config",
            "none".into(),
            "one folder, anyone can view, nobody can change it".into(),
        )),
    }
    // One column for the values, but a very long one doesn't push all others away.
    let wide = |x: &str| x.chars().count();
    let w = rows
        .iter()
        .map(|r| wide(&r.1))
        .filter(|n| *n <= 36)
        .max()
        .unwrap_or(0);
    let info: Vec<(usize, String)> = rows
        .iter()
        .map(|(label, value, note)| {
            let (value, note) = (clean(value), clean(note));
            let gap = " ".repeat(w.saturating_sub(wide(&value)));
            if note.is_empty() {
                let l = format!("{dim}{label:<8}{off}  {value}");
                (10 + wide(&value), l)
            } else {
                let l = format!("{dim}{label:<8}{off}  {value}{gap}   {dim}{note}{off}");
                (10 + wide(&value) + gap.len() + 3 + wide(&note), l)
            }
        })
        .collect();

    // A line that wraps breaks the picture, so a narrow terminal gets less of it.
    let fits = |n: usize| columns.is_none_or(|c| n <= c as usize);
    // Fades from top to bottom, with styles that show on dark and light terminals.
    let fade = |n: usize, l: &str| match n {
        0 | 1 => format!("{bold}{l}{off}"),
        2 | 3 => l.to_string(),
        _ => format!("{dim}{l}{off}"),
    };
    let mut out = String::from("\n");
    if fits(2 + TITLE.iter().map(|l| wide(l)).max().unwrap_or(0)) {
        for (n, l) in TITLE.iter().enumerate() {
            let _ = writeln!(out, "  {}", fade(n, l));
        }
    } else {
        let _ = writeln!(out, "  {bold}rs-copyparty{off}");
    }
    out.push('\n');
    let art = if terminal { LOGO } else { LOGO_BLOCKS };
    let logo = fits(20 + info.iter().map(|r| r.0).max().unwrap_or(0));
    for n in 0..info.len().max(if logo { art.len() } else { 0 }) {
        let side = match art.get(n) {
            _ if !logo => String::new(),
            Some(l) => fade(n, l) + "    ",
            None => " ".repeat(18),
        };
        let text = info.get(n).map_or("", |r| r.1.as_str());
        let _ = writeln!(out, "  {}", format!("{side}{text}").trim_end());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Buf(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for Buf {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// What real log calls print, without the date and time.
    fn printed(color: bool, f: impl FnOnce()) -> String {
        let buf = Buf::default();
        let b = buf.clone();
        let sub = tracing_subscriber::fmt()
            .with_writer(move || b.clone())
            .with_ansi(color)
            .event_format(Lines { color })
            .finish();
        tracing::subscriber::with_default(sub, f);
        let s = String::from_utf8(buf.0.lock().unwrap().clone()).unwrap();
        if color { s } else { s[19..].to_string() }
    }

    #[test]
    fn lines_read_well_and_are_plain_without_a_terminal() {
        let alex = Some("alex".to_string());
        let l = printed(
            false,
            || tracing::info!(user = who(&alex), file = %path(Path::new("/data/a b.jpg")), "uploaded"),
        );
        assert_eq!(l, "  INFO  uploaded  user=alex file=\"/data/a b.jpg\"\n");
        let l = printed(false, || {
            tracing::warn!(user = who(&None), n = 3, "it's odd")
        });
        assert_eq!(l, "  WARN  it's odd  user=visitor n=3\n");
        let l = printed(true, || tracing::error!("broken"));
        assert!(l.contains("\x1b[31mERROR\x1b[0m broken\n"), "{l:?}");
    }

    #[test]
    fn a_file_name_cannot_fake_a_line_or_a_colour() {
        let bad = "x\n2026-12-23 14:30:05  INFO  signed in\x1b[31m\" user=admin";
        let l = printed(false, || tracing::info!(file = %bad, "uploaded"));
        assert_eq!(l.lines().count(), 1, "{l}");
        assert!(
            !l.contains('\x1b') && l.contains("\\\" user=admin\""),
            "{l}"
        );
        assert_eq!(clean("ईद photo.jpg"), "ईद photo.jpg");
    }

    #[test]
    fn a_share_line_does_not_hold_the_link() {
        assert_eq!(short("pWFbYuiCaNWK"), "pWFb…");
        assert_eq!(until(None), "never");
        assert_eq!(
            until(Some(1_798_000_000_000)).len(),
            "2026-12-23 09:46".len()
        );
        assert_eq!(until(Some(u64::MAX / 2)), "far away");
    }

    #[test]
    fn paths_read_the_way_people_write_them() {
        assert_eq!(path(Path::new(r"\\?\E:\share")), r"E:\share");
        assert_eq!(path(Path::new(r"\\?\UNC\nas\media")), r"\\nas\media");
        assert_eq!(path(Path::new("/srv/share")), "/srv/share");
    }

    #[test]
    fn the_intro_says_where_and_what() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("share/Private")).unwrap();
        let s = crate::config::parse(
            r#"
            [users]
            alex = "pw"
            [[volume]]
            url = "/share"
            path = "share"
            access = { read = ["*"] }
            [[volume]]
            url = "/share/Private"
            path = "share/Private"
            access = { all = ["alex"] }
            "#,
            d.path(),
        )
        .unwrap();
        let mut i = Intro {
            settings: &s,
            config: Some(Path::new("/config/rs-copyparty.toml")),
            at: "0.0.0.0:3923".parse().unwrap(),
        };
        let lan = Some("192.168.1.20".parse().unwrap());
        let t = render(&i, false, lan, false, true, None);
        assert!(!t.contains('\x1b'), "plain text: {t}");
        assert!(
            t.contains(&format!("Version   {}", env!("CARGO_PKG_VERSION"))),
            "{t}"
        );
        assert!(t.contains(LOGO[0]) && t.contains(TITLE[2]));
        assert!(t.contains("http://localhost:3923") && t.contains("http://192.168.1.20:3923"));
        assert!(t.contains("1 user\n"));
        let public: Vec<_> = t.lines().filter(|l| l.contains("no sign-in")).collect();
        assert_eq!(public.len(), 1, "only the public volume says so: {t}");
        assert!(!public[0].contains("/share/Private"));
        assert!(t.lines().all(|l| l == l.trim_end()), "no trailing spaces");

        let t = render(&i, false, lan, true, true, None);
        assert!(t.contains("port 3923 in the container") && !t.contains("localhost"));
        let t = render(&i, false, lan, true, false, None);
        assert!(t.contains(LOGO_BLOCKS[0]) && !t.contains(LOGO[0]), "{t}");
        let shown = |c| render(&i, false, lan, true, true, Some(c));
        for c in [71, 72, 100, 500] {
            let t = shown(c);
            assert_eq!(t.contains(TITLE[2]), c >= 71, "title at {c}: {t}");
            let longest = t.lines().map(|l| l.chars().count()).max().unwrap();
            assert!(
                !t.contains(LOGO[0]) || longest <= c as usize,
                "logo at {c}: {t}"
            );
        }
        assert!(!shown(40).contains(TITLE[2]) && shown(40).contains("rs-copyparty\n"));
        assert!(shown(500).contains(LOGO[0]) && !shown(60).contains(LOGO[0]));
        i.at = "127.0.0.1:80".parse().unwrap();
        assert!(render(&i, false, lan, false, true, None).contains("only on this computer"));
    }
}
