# rs-copyparty

A file server written in Rust: one program file, web UI built in, calm modern design.
Inspired by [copyparty](https://github.com/9001/copyparty). Not a fork.

Status: early. P2 done: browse, preview, keyboard, read-only. See [docs/PRD.md](docs/PRD.md).

## Run

```
pnpm -C web install
pnpm -C web build
cargo run -- ./some-folder
```

Then open http://localhost:3923.

| Flag | Default | Meaning |
|------|---------|---------|
| `PATH` | `.` | Folder to serve |
| `-p, --port` | `3923` | Port |
| `-b, --bind` | `0.0.0.0` | Address |

## Develop

| Task | Command |
|------|---------|
| Rust tests | `cargo test` |
| UI type check | `pnpm -C web check` |
| Journey tests (Edge) | `pnpm -C web test` |
| Demo data (needs ffmpeg) | `bash scripts/make-demo.sh` |

In debug builds the server reads `web/dist` from disk, so `pnpm -C web build` is enough after UI changes.
