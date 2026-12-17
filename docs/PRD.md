# rs-copyparty — PRD

Status: draft v0.1 (2026-12-17). Local only. GitHub repo later.

## 1. What it is

A file server written in Rust. It ships as one program file with the web UI built in.
Point it at a folder, open the browser, and you can share files on your network.

Inspired by [copyparty](https://github.com/9001/copyparty) (Python, MIT).
We learn from its features and protocols. We do not fork it, and we do not copy its UI, names or wording.
If we ever port code or exact protocol details, we keep its MIT notice.

## 2. Why

- copyparty is powerful but its UI is dense and its options are hard to find.
- We want the same "one file, zero setup" power with a calm, modern UI.
- Rust gives one static binary, low memory, and fast hashing and streaming.

## 3. Principles

1. **One binary, zero setup.** `rs-copyparty ./folder` works. Config is optional.
2. **Lean.** Every button, hover, popup and tooltip must earn its place (intent audit in DESIGN.md).
3. **Never lose work.** Uploads resume. No destructive action happens without undo or a confirm.
4. **Safe by default.** Read-only unless the config says otherwise. No path escapes the volume.
5. **Fast.** Instant browsing, streamed downloads, no full-file buffering.
6. **Readable.** Follows the user's design rules (≥12.5 px text, 5:1 contrast, status = icon + word + colour, Lucide icons, motion < 250 ms, reduced motion respected).

## 4. Users and journeys

| # | Who | Journey |
|---|-----|---------|
| J1 | Owner | Runs `rs-copyparty D:\share`, opens the URL, and sees the files. |
| J2 | Guest | Opens a link, browses folders, previews an image, downloads a file. |
| J3 | Guest | Downloads a whole folder as a zip, streamed, with no waiting. |
| J4 | Uploader | Drops 5 GB of folders, Wi-Fi drops, upload resumes from the last chunk. |
| J5 | Uploader | Uploads a file that already exists, and the server skips it instantly (dedup). |
| J6 | Owner | Sets users and per-volume permissions in `rs-copyparty.toml`. |
| J7 | User | Renames, moves and deletes, with undo where possible. |
| J8 | Owner | Makes a share link that expires in 24 h. |
| J9 | User | Mounts the server as a drive (WebDAV) on Windows or macOS. |
| J10 | User | Plays audio in the browser and keeps browsing while it plays. |
| J11 | Anyone | Uses the whole app with the keyboard only. |

Each journey becomes an end-to-end test.

## 5. Scope

Long-term goal: full copyparty parity. The full map, phase by phase, is in [FEATURES.md](FEATURES.md).

### v1 (MVP)
- **Server:** axum + tokio. HTTP/1.1 + HTTP/2. Range requests. Optional TLS.
- **Volumes:** map URL paths to disk folders. Permissions per volume: `read`, `write`, `move`, `delete`, `admin`.
- **Auth:** none (anonymous) by default. Users with argon2 password hashes in TOML. Session cookie.
- **Browse:** list and grid views, sort, filter-as-you-type, breadcrumbs, keyboard navigation.
- **Preview:** images, video, audio, text/code, markdown (read-only), PDF via the browser.
- **Thumbnails:** images in Rust; video only if `ffmpeg` is on PATH. Cached on disk.
- **Upload engine:** chunked, resumable and parallel. The client hashes chunks (blake3 in WASM, or a JS fallback). The server checks which chunks it has and dedups whole files by hash. Folder drag-and-drop is supported.
- **Download:** single file, or a folder as streamed zip/tar.
- **File ops:** new folder, rename, move, delete (to a `.trash` per volume).
- **Share links:** read-only link to a file or folder, with optional expiry and password.
- **Search:** filename search across volumes (in-memory index, kept fresh by a file watcher + 15 min rescan).
- **WebDAV:** read/write, enough for the Windows, macOS and Linux clients.
- **Audio player:** a small queue that persists while you navigate.

### Later (v2+)
FTP/FTPS, SFTP, SMB (read-only), markdown editor, media tag index (artist/album, EXIF), zeroconf/mDNS, QR code for the URL, upload-only "drop box" volumes, rate limits, Docker image, landing site.

### Not doing
Copying copyparty's UI or wording. Supporting old browsers (we target evergreen browsers). Plugins.

## 6. Tech choices

| Area | Pick | Why |
|------|------|-----|
| Server | axum 0.8, tokio, tower-http | Same stack as Fennoly; mature |
| Hashing | blake3 | Fast; also used in the browser via WASM |
| Index | SQLite (rusqlite, bundled) | One file; no server |
| Config | TOML (serde) | Readable |
| Auth | argon2 | Standard |
| Thumbs | `image` crate + optional ffmpeg | No hard deps |
| Zip | streamed (async-zip) | No temp files |
| Web UI | Svelte 5 + Vite, embedded with rust-embed | Small output, real components |
| Icons | Lucide | Design rules |
| Tests | Rust integration tests + Playwright journeys | Journey bar |

## 7. Milestones

| Phase | Content | Done when |
|-------|---------|-----------|
| P0 ✓ | Skeleton: CLI, serve folder, JSON listing, raw download, traversal-safe paths | Tests pass |
| P1 ✓ | Design: UI concepts as a mockup (`docs/design/mockup.html`) → **user picks** | User picks a concept |
| P1.5 ✓ | Study copyparty source (local read-only clone, outside the repo): up2k protocol, permissions, index | Notes in docs/study/ |
| P2 ✓ | Web UI shell: browse, list/grid, breadcrumbs, keyboard, preview | J1, J2, J11 green |
| P3 ✓ | Config: volumes, users, permissions, sessions | J6 green |
| P4 ✓ | Upload engine: chunked, resumable, dedup | J4, J5 green |
| P5 ✓ | File ops + trash + undo | J7 green |
| P6 ✓ | Zip/tar streaming, thumbnails | J3 green |
| P7 ✓ | Share links | J8 green |
| P8 ✓ | Search index + watcher | Search journey green |
| P9 ✓ | WebDAV | J9 green (Windows Explorer mount) |
| P10 ✓ | Audio player, polish pass, intent audit, README | J10 green, audit clean |
| P11 ✓ | Settings page + themes: theme picker, a minimal black-metal theme (pure black, bone white, one blood-red accent; inspired by the genre, no band names or logos), per-theme logo colours (pick the icon gradient per theme), and user themes: drop a small `.toml` of colour tokens into a themes folder and it appears in the picker | User makes a theme without touching code |

## 8. Quality bar
- Every feature is tested from the user's side, every way it can be reached (button, key, menu, right-click).
- Every state is designed: loading, empty with a next step, error pointing at the cause, offline, recovery.
- Each UI screen is checked with a screenshot before it counts as done.
- Security: path traversal, symlink escape, zip-slip, auth bypass and upload abuse all get tests.
