<div align="center">

<img src="site/assets/icon.svg" width="88" height="88" alt="rs-copyparty logo">

# rs-copyparty

**Your folders, open in any browser.**<br>
One small program turns a folder on your own machine into a fast, quiet file server.<br>
Everyone can put things in, and each person sees only their part.

[![Image](https://github.com/noorshikalgar/rs-copyparty/actions/workflows/docker.yml/badge.svg)](https://github.com/noorshikalgar/rs-copyparty/actions/workflows/docker.yml)
[![Site](https://github.com/noorshikalgar/rs-copyparty/actions/workflows/pages.yml/badge.svg)](https://noorshikalgar.github.io/rs-copyparty/)
[![License: MIT](https://img.shields.io/badge/license-MIT-8f918f)](LICENSE)
![Rust](https://img.shields.io/badge/rust-stable-8f918f?logo=rust&logoColor=white)

[**Website**](https://noorshikalgar.github.io/rs-copyparty/) ·
[**Docs**](https://noorshikalgar.github.io/rs-copyparty/docs/) ·
[**Config**](https://noorshikalgar.github.io/rs-copyparty/docs/config.html) ·
[**Docker**](https://noorshikalgar.github.io/rs-copyparty/docs/docker.html)

<br>

<img src="site/assets/shots/hero.webp" width="900" alt="rs-copyparty in the graphite theme: a household folder with holidays, house, music, recipes and school.">

</div>

## Quick start

**Docker**

```sh
docker run -d -p 3923:3923 -v /srv/share:/data ghcr.io/noorshikalgar/rs-copyparty:latest
```

**From source** (Rust + Node with pnpm)

```sh
pnpm -C web install && pnpm -C web build
cargo run --release -- ./my-folder            # one folder, read-only for everyone
cargo run --release -- -c rs-copyparty.toml   # users, groups and volumes
```

Then open <http://localhost:3923>. Compose and Portainer: [deploy/README.md](deploy/README.md).

## Features

| | |
|---|---|
| 🗂️ **Browse** | List or photo grid, thumbnails (images, video, HEIC), details panel |
| 👁️ **Open files** | Full-window viewer: photos with zoom, video with subtitles, PDF with search, code, Markdown, CSV, Word, and what's inside a zip |
| 📝 **Edit text** | Fix a note or a config in the browser; the version before stays in the trash |
| 🔐 **Accounts & volumes** | Users, groups and per-folder rights (read, write, move, delete, get-only, admin) in one TOML file |
| ⬆️ **Uploads that resume** | Files and whole folders by drag and drop; they carry on after a dropped connection or a restart; same bytes are skipped |
| ✂️ **Organise** | New folder, rename, move, copy, drag and drop, and a trash you can open, restore from and empty |
| 📦 **Download** | A file, or a folder or selection as one streamed zip |
| 🗜️ **Zip and unzip** | On the server itself, with progress; originals stay and nothing is overwritten |
| 🖼️ **Smaller pictures** | A smaller copy for chat or mail, and iPhone photos (HEIC) to JPG; the location is left out unless you keep it |
| 👯 **Find duplicates** | Files with the same content, the biggest first; you pick what goes to the trash and one copy always stays |
| 🔗 **Share links** | For a file or folder, with an optional password and expiry; visitors see only that |
| 🔎 **Search** | Every file you can read, by name, type, size and date, from one box (<kbd>Ctrl</kbd> <kbd>K</kbd>) that also runs every action |
| 🎵 **Music and series** | Keeps playing in a corner while you browse, with a playing list and the next episode by itself; media keys and lock screen work |
| 🔊 **Quiet films** | One switch lifts the speech and leaves loud scenes as they are |
| 💽 **Network drive** | WebDAV at `/dav/` for Explorer, Finder and Linux file managers |
| 📊 **Dashboard numbers** | Free space, files, added today and links for [Yavka](https://github.com/noorshikalgar/yavka) or your own, with a key that opens no files; a warning when a disk is nearly full |
| 🎨 **Themes** | Black metal, graphite, dark, light, or your own from a small `.toml` file |
| ⌨️ **Keyboard first** | Most actions have a key |
| 📸 **Phone photo backup** | Pick all your photos; only the ones the server doesn't have are sent |
| 📱 **On the phone** | One tap opens, a long press picks several, and it installs like an app |

No database, no cloud, nothing phones home. Dotfiles (`.env`, `.git`, `.trash`, …) are never served or listed.
Deleted items stay in each volume's `.trash` for 30 days.

## Options

| Flag | Env | Default | Meaning |
|------|-----|---------|---------|
| `PATH` | `RCP_PATH` | `.` | Folder to serve (when no config) |
| `-c, --config` | `RCP_CONFIG` | – | Config file: users, groups, volumes |
| `-p, --port` | `RCP_PORT` | `3923` | Port |
| `-b, --bind` | – | `0.0.0.0` | Address |
| `--hash-password` | – | – | Read a password, print its hash for `[users]` |
| – | `RCP_STATE` | config folder | Where sessions and share links are kept |
| – | `RCP_CACHE` | system temp | Thumbnail cache |

Full reference: [configuration docs](https://noorshikalgar.github.io/rs-copyparty/docs/config.html).

## Develop

| Task | Command |
|------|---------|
| Rust tests | `cargo test` |
| Lint | `cargo clippy --all-targets` |
| UI type check | `pnpm -C web check` |
| Journey tests (Edge) | `pnpm -C web test` |
| Demo data + config (needs ffmpeg) | `bash scripts/make-demo.sh` then `cargo run -- -c data/demo.toml` |

In debug builds the server reads `web/dist` from disk, so `pnpm -C web build` is enough after UI changes.
Design decisions and their reasons: [docs/NOTES.md](docs/NOTES.md).

## Credits

Inspired by [copyparty](https://github.com/9001/copyparty) by 9001: its ideas (the `rwmd` permission letters,
resumable uploads), none of its code. Not a fork and not affiliated. If you need every feature today, use copyparty.

Built with [Rust](https://www.rust-lang.org), [axum](https://github.com/tokio-rs/axum), [tokio](https://tokio.rs),
[dav-server](https://github.com/messense/dav-server-rs), [image](https://github.com/image-rs/image),
[Svelte](https://svelte.dev), [Vite](https://vite.dev) and [Lucide](https://lucide.dev) icons.
The file viewer uses [Video.js](https://videojs.org), [PDF.js](https://mozilla.github.io/pdf.js/),
[highlight.js](https://highlightjs.org), [markdown-it](https://github.com/markdown-it/markdown-it) and
[docx-preview](https://github.com/VolodymyrBaydalka/docxjs).

Developed with [Claude Code](https://claude.com/claude-code).

## License

[MIT](LICENSE)
