# Feature map — copyparty → rs-copyparty

Goal: **full parity with copyparty**, built in phases, with a better UI.
copyparty is MIT and public, so we study how each part works and write it again in Rust.
Rows marked *verify* get checked against the source when we study it (P1.5).

Legend: **v1** = first usable release · **v2** = after v1 is solid · **v3** = parity tail

## Core server
| Feature | Phase | Rust approach |
|---|---|---|
| HTTP/1.1 + HTTP/2, range requests | v1 (P0 ✓) | axum, tower-http |
| HTTPS with own cert or self-signed | v1 | rustls |
| Volumes: URL path → disk folder | v1 | config |
| Permissions per volume (read, write, move, delete, admin, get-only, upload-only) | v1 | config |
| Users + passwords, sessions | v1 | argon2, cookie |
| Login via reverse-proxy headers (IdP) | v2 | trusted header |
| Config file + CLI flags, hot reload | v1 / v2 | TOML, notify |
| Zeroconf (mDNS/SSDP) so the server shows up on the LAN | v2 | mdns-sd |
| QR code of the address on start | v2 | qrcode |
| Rate limits, max upload size, min free disk | v2 | tower |

## Uploads (copyparty's "up2k")
| Feature | Phase | Rust approach |
|---|---|---|
| Chunked, parallel, resumable uploads | v1 | own protocol, blake3 |
| Browser hashes first; server skips files it already has (dedup) | v1 | blake3 WASM in browser |
| Dedup on disk via hardlink/symlink | v2 | std::fs |
| Folder drag-and-drop keeps structure | v1 | webkitGetAsEntry |
| Simple fallback uploader (plain form POST) | v1 | multipart |
| "Unpost": undo your own upload for a short time | v2 | index |
| Upload-only drop-box volumes | v2 | permission |
| Files expire after N days on a volume | v2 | background task |
| Event hooks: run a script on upload/delete | v2 | tokio::process |

## Browsing + media
| Feature | Phase | Rust approach |
|---|---|---|
| List/grid, sort, filter, keyboard | v1 | Svelte UI |
| Image thumbnails | v1 | image crate |
| Video thumbnails | v1 | ffmpeg if present |
| Full-window viewer: images, video, PDF, Word, CSV, fonts | v1 | Video.js, PDF.js, docx-preview |
| Look inside a zip, read-only | v1 | own, range requests |
| Audio player with queue | v1 | browser |
| Audio transcoding (e.g. FLAC → Opus for phones) | v2 | ffmpeg |
| Text/code/markdown viewer | v1 | highlight.js, markdown-it |
| Markdown + text editor | done | browser |
| Zip/tar download of folders, streamed | v1 | async-zip |
| File ops: rename, move, copy, delete to trash, trash page | done | std::fs |
| Batch rename with patterns/tags | v3 | own |
| Playlists (m3u) | v3 | own |
| Themes, multiple languages | v2 | UI |

## Search + index
| Feature | Phase | Rust approach |
|---|---|---|
| Filename search across volumes | v1 | SQLite FTS |
| Search by type/size/date | done | in memory |
| Media tags (artist, album, duration) indexed + searchable | v2 | lofty / ffprobe |
| File watcher keeps index fresh | v1 | notify |

## Sharing
| Feature | Phase | Rust approach |
|---|---|---|
| Share links with expiry + password | v1 | index |
| Per-file / per-folder access keys in URL | v2 | HMAC |
| RSS / OPDS feeds of folders *(verify)* | v3 | own |

## Other protocols
| Feature | Phase | Rust approach | Risk |
|---|---|---|---|
| WebDAV (mount as a drive) | v1 | dav-server crate | low |
| FTP / FTPS | v2 | libunftp | low |
| SFTP | v2 | russh | medium |
| TFTP | v3 | small own code | low |
| SMB | v3 | no mature Rust server exists; copyparty's is also marked experimental | **high** |

## Ideas (owner, 2026-12-25)
| Idea | State |
|---|---|
| Zip and unzip on the server | Done |
| Numbers for dashboards (Yavka card) | Done |
| Warn when a disk is nearly full | Done |
| Shrink and convert pictures (HEIC to JPG, smaller size) | Done. Always a new file beside the original |
| Find duplicates | Done. The person picks what goes to the trash |
| Phone photo backup | Done. A button that skips what is already there: web apps can't upload in the background |
| Quiet films: louder sound in the player | Done. One switch, `B` |
| Small player in the corner, with a list and "play next" | Done. One player for music and video, never two at once |
| Split screen: two folders side by side | Last, not now: the app holds one open folder today |
| Convert documents (Word to PDF) | No (owner): LibreOffice makes the image from 65 MB to about 450 MB |
| Shrink video, shrink PDF | No: too heavy for a NAS |

## What "better" means here
Same power, but: calm UI, every state designed, every option findable, keyboard-first,
one Rust binary, low memory. See `docs/design/mockup.html` → Design notes.
