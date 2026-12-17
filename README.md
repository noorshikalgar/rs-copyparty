# rs-copyparty

A file server written in Rust: one program file, web UI built in, calm modern design.
Inspired by [copyparty](https://github.com/9001/copyparty). Not a fork.

## What it does

- **Browse** folders in a list or a photo grid, with thumbnails, a details panel and full-screen preview.
- **Accounts and volumes**: users, groups and per-folder permissions (read, write, move, delete, get-only, admin) from one config file.
- **Upload** files and whole folders by drag and drop, that pick up where they stopped if the connection drops.
- **Organise**: new folder, rename, move, delete to a trash with Undo.
- **Download** a file, or a folder or a selection as one zip, streamed.
- **Share links** for a file or folder, with an optional password and expiry. Visitors see only what you shared.
- **Search** every file you can read, from one box (<kbd>Ctrl K</kbd>), which also runs every action.
- **Music** plays while you keep browsing; media keys and the lock screen work.
- **Network drive** (WebDAV) at `/dav/` for Explorer, Finder and Linux file managers.
- **Sidebar** with pinned folders and sections from the config.
- Themes: black metal, dark, light, and your own from a small `.toml` file. Keyboard first, works on phones.

Status: P0–P11 done (see [docs/PRD.md](docs/PRD.md)).
Website and user docs: [`site/`](site/) (GitHub Pages, deployed by `.github/workflows/pages.yml`).

## Run

```
pnpm -C web install
pnpm -C web build
cargo run -- ./some-folder          # one folder, read-only for everyone
cargo run -- -c rs-copyparty.toml   # users, groups, volumes: see docs/config.md
```

Then open http://localhost:3923. With Docker or Portainer: see [deploy/README.md](deploy/README.md).

| Flag | Env | Default | Meaning |
|------|-----|---------|---------|
| `PATH` | `RCP_PATH` | `.` | Folder to serve (when no config) |
| `-c, --config` | `RCP_CONFIG` | – | Config file: users, groups, volumes |
| `-p, --port` | `RCP_PORT` | `3923` | Port |
| `-b, --bind` | – | `0.0.0.0` | Address |
| `--hash-password` | – | – | Read a password, print its hash for `[users]` |
| – | `RCP_STATE` | config folder | Where sessions and share links are kept |
| – | `RCP_CACHE` | system temp | Thumbnail cache |

Never served or listed: dotfiles (`.env`, `.git`, `.trash`, …). Deleted items stay in each volume's `.trash` for 30 days.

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
