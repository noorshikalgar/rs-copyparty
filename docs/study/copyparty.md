# Study: how copyparty works (and what we do)

Source: local read-only clone at `E:\projects\_ref\copyparty` (commit c619653, 6 Dec 2026), never run.
Size: ~43k lines Python. Biggest files: `httpcli.py` (8.1k, every HTTP request), `up2k.py` (5.9k, uploads + index),
`util.py` (4.9k), `authsrv.py` (4.4k, accounts/volumes/permissions), `th_srv.py` (1.6k, thumbnails).
We learn the ideas. We don't copy the code.

## 1. Upload protocol (up2k)

How it works in copyparty (`docs/devnotes.md`, `up2k.py`):
1. The client picks a chunk size from the file size: 1 MiB, growing (1.5, 2, 3, 4, 6, 8 …) until there are ≤ 256 chunks.
   Above 32 MiB chunks, up to 4096 chunks are allowed (`up2k_chunksize`).
2. The client hashes **each chunk** separately: SHA-512, cut to 33 bytes, base64url (44 chars).
   Per-chunk hashing lets it hash chunks in parallel, and works around WebCrypto having no streaming API.
3. Handshake: JSON POST `{name, size, lmod, hash:[…]}` to the target folder.
4. The server computes the file id, the **wark** = `sha512(salt \n size \n hash1 \n hash2 …)[:33]`.
   - The wark is known → duplicate: no upload; the server copies or links the existing file.
   - The wark is new → it makes a sparse file and replies `{wark, purl, name, hash: [chunks it still needs], sprs}`.
5. The client POSTs binary chunks with headers `X-Up2k-Hash: h1,h2` (one or more consecutive chunks) and `X-Up2k-Wark`.
   The server hashes what arrives and writes it **straight into place** in the final file. Parallel and out of order are fine.
6. The client repeats the handshake. The server replies with an empty `hash` list (done), or the chunks to resend.

Why not tus: tus merges parts at the end (slow on HDDs). up2k writes chunks in place, and the hash-first design catches duplicates and bit-flips.

**What we do:**
| Point | copyparty | rs-copyparty | Why |
|---|---|---|---|
| Hash | SHA-512 per chunk via WebCrypto, with a JS fallback on plain http | **BLAKE3 per chunk via WASM in Web Workers** | WebCrypto only works on HTTPS/localhost. Most LAN use is plain http, so we need our own hasher anyway, and BLAKE3 is several times faster than SHA-512 in WASM. |
| File id | salted hash of size + chunk hashes | same idea: `blake3(salt ‖ size ‖ chunk hashes)` | It is independent of name and place, so it gives dedup for free. |
| Chunk size | table above | **same table** | Battle-tested limits (≤ 256 requests for normal files). |
| Write | sparse file, chunks written in place | same, into `<name>.part` with a hidden name, renamed when complete | A half-finished file never looks finished. |
| Dedup | copy by default; symlink/hardlink/reflink by flag | v1: refuse the upload + copy server-side; v2: hardlink/reflink | Copy is safe; links have edit-one-edit-all traps (copyparty warns about this too). |
| Resume | re-handshake gives the missing chunks | same; plus the browser stores the job in IndexedDB so a page reload resumes | Survives a tab close, not only a network drop. |
| Protocol compat | — | maybe in v3: an adapter for copyparty's `u2c.py` client | Lets existing users keep their scripts. |

## 2. Accounts, volumes, permissions (`authsrv.py`)

copyparty permission letters per volume, per user/group:
`r` read+list+zip · `w` upload / move into · `m` move out · `d` delete · `.` see dotfiles ·
`g` get-only (download with the exact URL, no listing) · `G` get-only, but uploaders see their file keys · `h` get-only + serve index.html ·
`a` admin (see uploader IP, reload config) · `A` = all of `rwmda.`
Groups: `@name`, `@acct` (all logged-in users), `*` (everyone), subtract with `-user` / `-@group`.
Unauthorized users can see that a volume exists, but not open it.
Brute force: 9 bad passwords in 1 h → 24 h ban (per IP).
Passwords: one static salt (because the API accepts a password with no username).

**What we do:**
- The same permission set, with words in the UI (Read, Upload, Move, Delete, Admin, Get-only) and letters in the config for power users.
- TOML config: `[accounts]`, `[groups]`, `[[volume]] url=…, path=…, [volume.access] r=["*"], rw=["noor"]`.
- **Username + password always** (per-user argon2 salt). The password-only login was the reason for copyparty's static salt; we drop it.
- The brute-force ban stays (same defaults).
- Hidden volumes: by default a user only sees volumes they can open (calmer UI). Config flag to show locked ones.

## 3. Shares

copyparty: a share is a temporary URL under a virtual folder (`--shr /share`), for a folder or a selection of files,
with an optional password, an expiry, and "visitors may upload" (only if the creator has write access).
Expired shares stay for 1 day so the owner can revive them. There is no "delete after first view": link-preview scrapers would use it up.

**What we do:** the same model (this matches our mockup popover). Same reason for no single-use links; we explain it in the UI tooltip.

## 4. Index database

copyparty: one SQLite file per volume (`.hist/up2k.db`):
`up(w wark, mt mtime, sz size, rd dir, fn name, ip, at upload-time, un uploader)`, plus `mt` (media tags k/v), `kv`, `dh` (dir hashes), `iu`, `cv`.
Indexed by wark prefix, (rd, fn), fn, ip, at.

**What we do:** the same shape in one SQLite file per volume, in a state folder outside the shared folder (default `%LOCALAPPDATA%\rs-copyparty` / `~/.local/state/rs-copyparty`), so it never shows up in listings.
`files(id hash, dir, name, size, mtime, uploaded_at, uploader, ip)` + `tags(id, key, value)` + `shares` + `sessions`. FTS5 on names for search.

## 5. HTTP API shape

copyparty puts everything on the file's URL with query flags: `?ls`, `?zip`, `?tar=gz:9`, `?th`, `?move=/x`, `?delete`, `?share`, `PUT` upload, multipart upload.
Auth: `?pw=`, `PW:` header, basic auth, cookie.

**What we do:**
- Downloads stay on clean URLs (`/Photos/cat.jpg`), so links are shareable and `wget`/`curl` friendly.
- Machine API under `/api/…` (JSON), not query flags. It's easier to version, test and document.
- `PUT /path` and plain multipart POST stay supported for curl users (copyparty's best "it just works" trick).
- Auth: session cookie for browsers; `Authorization: Basic` + bearer tokens for tools. No password in the URL: it leaks into logs and history.

## 6. Things to copy in spirit
- One file to run, sane defaults, works on a 10-year-old phone browser *(we target evergreen browsers, but keep a plain-HTML fallback listing)*.
- `?ls` JSON on every folder → we have `/api/ls`.
- Upload hooks, rename on collision, per-volume flags.
- The README's honesty about trade-offs (dedup warnings). Our docs should explain trade-offs the same way.
