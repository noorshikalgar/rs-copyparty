# rs-copyparty

A file server written in Rust: one program file, web UI built in, calm modern design.
Inspired by [copyparty](https://github.com/9001/copyparty). Not a fork.

Status: early (P0 skeleton). See [docs/PRD.md](docs/PRD.md).

## Run

```
cargo run -- ./some-folder
```

Then open http://localhost:3923.

| Flag | Default | Meaning |
|------|---------|---------|
| `PATH` | `.` | Folder to serve |
| `-p, --port` | `3923` | Port |
| `-b, --bind` | `0.0.0.0` | Address |
