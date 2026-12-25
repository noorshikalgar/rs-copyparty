# Notes

Decisions and findings, newest first. Keep it short.

## 2026-12-25 (playing list beside the video)
- The user, about the viewer's "2 of 3": "why is there no list? selectable, proper visible, drag to arrange the order". The list was only in the small player.
- `PlayList.svelte` for both places. Beside the big video it is open from the start (`L`, the List button or the counter hide it, remembered); under the video on an upright phone; closed at first on a phone on its side.
- In a video, ‹ › and the counter follow the list, not the files between the episodes. Only when it was reached by flipping through photos do they go on through the photos.
- Drag: the mouse takes the whole row, a finger the handle (the rest scrolls). Alt + up/down does the same. Rows are only shifted while dragging, not moved in the page: a finger would lose the row.
- An order lasts until the video or the small player is closed. Not saved.
- "Play next automatically" moved from the bar into the list.
- A paused video stays paused when it goes small or big (`player.still`).
- The button at the seek line (the browser's picture-in-picture) now opens our small player: the user saw no use in the browser's. The button in the bar stays, because Firefox has none at the seek line.

## 2026-12-25 (small player and playing list)
- The user's idea, checked against the code first and kept: a video made small in the corner, a list from its folder, "play next automatically", "Add to playing list" from any folder.
- One player for music and video (`Player.svelte`, `lib/playing.svelte.ts`). The viewer and the small player hand a video over at its second; two sounds never play together.
- Video to video waits 5 s ("Next in 5 s", cancel with Esc). Song to song goes at once. A list with a video stops at its end; songs go round as before.
- The viewer keeps its player from one video to the next, so full screen stays. Only a next video in another folder leaves full screen.
- Right corner by default, music too: on the left the open list covered the names of the files one wants to add. One button moves it, remembered (`rcp.player-right`), play next too (`rcp.play-next`). On phones a slim bar.
- Not built: saved playlists, going on after a reload.
- Fixed on the way: going full screen with `F` dropped the focus, so no key worked there.
- Svelte: while a component is destroyed, state reads as it was *before* the change. Use a plain variable for "why am I closing".

## 2026-12-25 (louder)
- "Sound in videos is very low, even on full": the player changes nothing, films are mixed that low (speech about -27 LUFS, YouTube -14).
- One switch, **Louder** (`B`), off by default, remembered: compressor, +9 dB, limiter (`web/src/lib/sound.svelte.ts`). Measured on a made-up film: speech -27.3 to -16 LUFS, a bang -13.6 to -11.7, talk right after the bang as loud as before it.
- An element's volume is applied before Web Audio sees it, so it is undone in front and put on at the end.
- While it is off nothing is wired, so nothing can break. Also for music in the small player.

## 2026-12-25 (phone photo backup)
- `POST /api/have {dir, files: [{size, edges}]}`: which of these are in this volume already. The phone hashes only the first and last 64 KB of each photo (`edges.worker.ts`, same rule as `dupes::edges`), so thousands take seconds. Names and dates are no use: phones rename photos and change dates when they hand them to a page.
- Any folder of the volume counts, so photos sorted into albums are not sent again. The rest goes through the normal upload.
- Needs `read` and `write`. Shown in the phone menu, and in Ctrl K on touch devices.
- The folder is remembered per person in the browser.
- While anything uploads, the screen is kept on (Wake Lock, needs https).
- Upload list: at most 100 rows; with many files the folder is read again every 5 s, not after each.

## 2026-12-25 (find duplicates)
- `POST /api/duplicates {dir}`, a job like a long move. Files come from the search index (so no dot files, only what the person can read). Same size, then the first and last 64 KB, then the whole file. Never a guess.
- Hard links are one file: removing one frees nothing.
- One search at a time for the server; the next waits (total 0 = waiting). `DELETE /api/move/{id}` stops it, and so does 10 minutes without anyone asking (closed tab).
- The page never lets the last copy be ticked. Deleting is the normal `/api/delete`, so rights and trash are the same as everywhere.

## 2026-12-25 (smaller pictures)
- `POST /api/pictures {dir, names, size, place}`, in the same jobs as a long move, one picture at a time under the thumbnails' limit. New file beside the original, same date, so it sorts next to it.
- EXIF is not copied but written new (`exif.rs`): date, camera, exposure; the place only if asked. No orientation: pixels are turned. The colour profile is kept, iPhone photos look dull without it.
- HEIC and AVIF: ffmpeg gives a PNG, the rest is the same path. Phones store HEIC as tiles; ffmpeg 8+ joins them (checked with 48 tiles, also in the Docker image). `tests/fixtures/photo.heic` was made with Windows' own encoder.
- A copy less than a tenth smaller is not made, unless only the format was asked for.
- 24 MP takes 2 s in a debug build. `image`, `zune-jpeg`, `png` are always optimised (`Cargo.toml`).
- Tests must not count on `private/noor/diary.md`: an older journey renames it.

## 2026-12-25 (zip and unzip, dashboard numbers, disk warning)
- **Zip** (`POST /api/pack`, key Z): takes what a downloaded zip takes (one `pick` + `add` for both). Needs `read` and `write`. Already compressed types are stored, not squeezed again. Progress runs through the same jobs as a long move.
- **Unzip** (`POST /api/unzip`): own folder; a zip with one folder inside becomes that folder. Every name must pass `valid_name`, so nothing leaves the folder; dot files, links and bad names are left out and counted. Password zips, claims of 500x growth above 10 GB, and too little space are refused before writing. A broken checksum removes everything it wrote.
- Built as `.zip.<id>.part` / `.unzip.<id>.part`, renamed when complete. Zip dates are local time now, also in downloads (were UTC).
- **Dashboard key** (`/api/stats`): one per user, only its hash is kept in `<state>/stats.json`. It counts what its owner can read and opens nothing.
- Two volumes on one disk are one disk: told apart by equal free space, because mount names differ inside a container.
- **Disk warning:** default 10 GB, `<state>/settings.json`. Any volume admin may set it. Sizes are decimal everywhere (1 GB = 1000 MB).
- Word to PDF: no (image 65 MB to about 450 MB).

## 2026-12-25 (seven features at once)
- **Phone:** one tap opens. A long press picks, then taps add and remove, and a bar at the bottom acts on them. The sidebar's things (volumes, pins, trash, settings) are in a menu, because phones have no sidebar.
- **Install as an app:** manifest and icons only, no service worker: without the server there is nothing to show. Browsers need https for it (iPhone: Share, Add to Home Screen). Share pages have no manifest.
- **Copy** (C, or drag with Ctrl): needs `read` there and `write` here. Takes what can be seen: no dot files, no links. A folder that holds a volume can't be copied. Built hidden, then renamed, so a half copy never shows. Runs like a long move, with progress.
- **Drag:** onto a folder or the path. Same volume moves, another volume copies (Shift: move). Undo with Ctrl Z after a move.
- **Trash page:** needs `delete`. `purge` takes ids, never "everything", so only what the person saw is removed. Restoring makes a missing folder again and never overwrites.
- **Search filters:** `ext`, `min`, `max`, `after`, `sort` on `/api/search`, from the index in memory. The page sends the extensions, so types mean the same as in the Type column.
- **Long folders:** above 400 items only the rows near the window are on the page. 12,000 real files: open in 0.14 s, scrolling at full speed (this PC, debug build).
- **Text editor:** plain text box, whole UTF-8 files up to 1 MB. Needs `write` and `delete`, like saving over a file on the drive. The page sends the hash of what it opened; a different file by now is refused until the person says so. The old version goes to the trash. Line ends and the hidden mark at the start stay.
- `bar.view.hold` / `busy` in the viewer: anything that could lose work must go through it (close, next file, Back, folder refresh).
- Browser tests: `SLOT=1..n` gives a run its own port and demo data, so parts can run side by side with `--shard`.

## 2026-12-25 (Type column and filter)
- Why: a season folder with 12 episodes among subtitles and leftovers; the owner had to hunt for the MP4s.
- `fileType()` names a file by its extension only (nothing is read). `kind()` still decides how a file opens; subtitles and office files have their own type.
- Wide list: Type column with a filter menu (tick several). Phone, narrow list (720 px or less) and grid: chips, one tap = only that type, from 10 files up. Key T. Esc clears the selection first, then the filter.
- `app.all` = everything, `app.items` = what is shown. Use `all` for lookups that must not depend on the filter: a video's subtitles, Ctrl K.
- Folders always stay. Hidden files leave the selection; Ctrl A with a filter takes files only, so Delete never touches something unseen.
- The filter ends when you open another folder, or when its last file is gone.
- Known: `.ts` counts as Code (TypeScript), also when it is a TV recording.

## 2026-12-23 (website fits every screen)
- Checked at 18 widths, 280 to 2560 px: nothing runs off the screen, only the page chips scroll sideways (and the terminal picture below 300 px).
- Docs: sidebar becomes chips below 1000 px (was 860: the text was squeezed on tablets), with a folding "On this page" above the text.
- Code wraps instead of scrolling, indented under its own line; a comment that doesn't fit moves below. Lines are split in `docs.js`; copying gives the original text.
- Tables with 3+ text columns are cards up to 640 px; tick tables stay tables.
- Landing: phone screenshots only up to 600 px, tablets get the desktop ones. The install command wraps.

## 2026-12-23 (log: intro and clean lines)
- `src/log.rs`: intro, then `date time  LEVEL  message  key=value`. Printed only once the port is ours, so a failed start shows just the error.
- Intro: the name in big letters (figlet, font Slant, stored as text), then version, addresses, volumes, config. A narrow terminal gets the name in plain text.
- No logo in the log: tried in dots and in blocks, the owner found it ugly. Keep it simple.
- Own formatter: local time, no module names, no `Some(…)`, no Windows path prefix. Use `log::path`, `log::who`, `log::short`, `log::until` in log calls.
- Control characters in values are escaped: a file name with a line break or colour code can't fake a line.
- A share's id is its link, so only the first 4 characters are logged. Before this the whole link was in the log.
- Colours only on a terminal. The intro ignores `RUST_LOG`; config warnings are collected in `Settings::warnings` and shown after it.
- The server ignored Docker's stop signal and was killed. Now it stops at once, or after 2 s when downloads are open.
- Image: `tzdata` for `TZ`, build arg `RCP_BUILD` = commit.

## 2026-12-23 (locked folders: security fix)
- Lock one folder = give it its own `[[volume]]` at the place where it already is. Asked by the owner; testing it found four ways around it, all in 0.1.0:
  a zip of the parent naming the folder (`/api/zip?dir=media&n=Private`, enough with `read`); renaming a parent folder over WebDAV (needs `move`);
  other letter case in the address (Windows or a case-blind disk); a link on disk or a Windows short name leading into it.
- Fix in one place: `Vfs::locate` ignores letter case, `Vfs::resolve` refuses a real place that belongs to another volume. Never call `paths::resolve` with a volume root directly.
- `Vfs::holds_mount`: a volume, or a folder on the way to one, can't be renamed, moved, deleted or written over (app and WebDAV).
- A folder that only holds a volume used to vanish for people who can't open that volume. Now only the volume itself is hidden.
- Start-up warning when a volume's folder is also reachable under another address (`also_reached`).
- `tests/locked.rs` attacks a locked folder through every endpoint. A new endpoint that takes a path must be added there.

## 2026-12-23 (new website, graphite theme)
- Owner chose mockup A (Graphite) of three; pictures of all three in `docs/design/landing/`. B and C are not blended in. Replaces the black/red site.
- Pitch = access and sharing from your own machine: your folder, any device, everyone can add, each person sees only their part. Not the photo viewer (one line in the short list).
- `site/`: `site.css` = shared + docs, `landing.css`/`landing.js` = landing only, `docs.js` = docs only. One grey scale, no accent. No carousel, no menu button: phones show Install, Docs, GitHub.
- The scrolling story runs only on screens from 1000 x 620 without reduced motion; everywhere else each step is words, then picture.
- Pictures are real app shots in the graphite theme with a household folder (alex, sam, a link visitor).
- App: Graphite is now a built-in theme (Settings shows three per row). Default stays black metal, and so does the app's own tab icon.
- Shared-link page on phones: "Download all" no longer spills out of its button, and the folder's name shows.
- Not tested: a real phone, Safari, Firefox.

## 2026-12-22 (full-window file viewer)
- `web/src/viewer/`: `Viewer` = frame, `FileView` picks the view, one lazy component per kind. A view hangs its buttons/keys into the frame via `bar.svelte.ts`.
- Libraries: Video.js 10 (neutral skin), PDF.js (legacy build for older phones), highlight.js, markdown-it, docx-preview. Image zoom, CSV and zip are ours.
  All lazy; the first page load did not grow. PDF.js fonts/cmaps/wasm go to `assets/pdfjs-<version>/` (Vite plugin). Dist is 6.3 MB.
- Zip: the browser reads the list at the end of the zip with range requests (zip64 too). No server code, so the normal access rules apply. Read-only. Unpacking stops at the size the list promised.
- Never run uploaded content: HTML is shown as code, SVG only as `<img>`, Markdown has HTML off and remote pictures become links, Word is cleaned and sits in a shadow root, PDF scripts off.
- Opening adds a history entry (`{viewer: true}`), so Back closes the viewer. `preview.name`, not an index: the list may be re-sorted under it.
- `/api/thumb` got `s=2048` and TIFF: that is how HEIC/TIFF are shown. `thumbUrl` used to send video/HEIC thumbnails the whole file: fixed.
- Status bar no longer pushes a phone page wider than the screen when something is selected.
- Not tested: a real iPhone photo at 2048, real iOS Safari, very complex Word files.

## 2026-12-22 (small fixes: tab, disks, sign-in prompt, phone docs, CI)
- Tab: logo as favicon (`web/public/icon.svg`, same file as the site's), title is "Folder | rs-copyparty".
- Move across disks/mounts (`src/across.rs`): copy to hidden `.move.<id>.part`, real name, hide the original, compare, remove it.
  Changed meanwhile = original put back, copy dropped. Over 1 s: 202 + job id, UI polls `/api/move/{id}` and shows percent.
  The move finishes even if the tab closes. Owner on disk becomes the server's user (a copy can't keep it).
  Still refused: WebDAV moves between volumes; delete/restore when a second disk is mounted *inside* a volume.
- Start page with nothing public: 401 (sign in) / 403 (account without access) instead of 404.
- Docs tables: cards on phones for 3+ text columns, tick tables stay tables.
- `test.yml`: fmt, clippy, cargo test, Playwright journeys on every push. Releases = tag `vX.Y.Z` (image gets that number).

## 2026-12-22 (the four issues the docs work found, fixed)
- WebDAV save over a file: the old version is COPIED to the trash first (copy, not move: the file keeps owner and mode).
  Empty files (client placeholders) and `._*` are not kept. Copy fails = save refused. Costs disk per save; janitor clears at 30 days.
- `[server] trusted_proxies` (addresses/ranges, default none): X-Forwarded-For read from the right, only when the peer is trusted.
  Untrusted peer sending the header = one log hint with the address to add. Checked behind a real Caddy.
- `w` without `r`: `/api/ls` answers 200 with write perms and no entries (only volumes you can see). The "already here" upload
  check is off there, because it would reveal contents. UI: "You can add files here".
- Access label names what is allowed (View & upload, Upload & rename, Upload & delete, Read & write, Upload only).

## 2026-12-22 (docs rewrite: config + Docker)
- Why: owner set up the image from our docs and got lost. Sample config gave the group `rw`, which can't rename or delete.
- `site/docs/config.html` is the one full reference; `docs/config.md` is a short version that links to it.
- Facts checked on a running server and in containers, not from memory. Every TOML block starts and gives the stated rights.
- Rule of thumb in the docs: dimmed or "Your account can't" = config; "Disk error" = file rights on disk.
- App issues found, not fixed (docs-only job): the "Read & write" tooltip promises rename and delete even with `rw`;
  saving over a file by WebDAV PUT does not keep the old copy in the trash; `write` without `read` can't open the folder in the UI;
  behind a reverse proxy everyone shares one address for the lockout.

## 2026-12-18 (website + docs, phone list)
- `site/`: plain HTML/CSS, no build step. Landing + 7 doc pages (getting started, using it, config, docker, webdav,
  themes, keyboard). Black metal look: black, bone white, one blood red, ember gradient, film grain, Inter.
  Inspired by the genre only: no band names, logos or symbols (runes dropped: some are hate symbols).
- copyparty credited in a "standing on the shoulders" section: ideas (perm letters, up2k), not a fork, no code shared.
- Screenshots from `scripts/make-site-demo.py`: generated night landscapes + made-up files, varied dates (no real photos).
- Pages deploy: `.github/workflows/pages.yml` (Settings → Pages → Source: GitHub Actions). GitHub URL in the site
  is github.com/noorshikalgar/rs-copyparty: change it if the repo lands elsewhere.
- Found while shooting: list view on phones squeezed names to one letter. ≤560 px: name + size + ⋯ only.

## 2026-12-18 (skip duplicates, saved search index)
- Handshake: a visible file in the target folder with the same size AND same chunk hashes → reply `dup` with its
  name, nothing written. Same-size files only are read (asked name first, max 8), stopping at the first different
  chunk. Tray says "Already here, skipped". Not cross-folder (no hardlinks): keeps it simple and predictable.
- Search index saved to `<state>/search.json` after each full walk; on start it is loaded and search is ready at
  once, then the disk is walked again in the background and replaces it.

## 2026-12-18 (video + HEIC thumbnails)
- ffmpeg found at start (or RCP_FFMPEG). Video: frame at 3 s, else first frame; HEIC/HEIF via ffmpeg too.
  Input passed as `file:<abs path>` (no protocol tricks), 20 s timeout, kill_on_drop. Same disk cache + CPU gate.
- /api/info features gets "thumbs-video" so the UI only asks when it will work; grid shows a play badge.
- Docker image now ships ffmpeg: 24 MB → 220 MB. `--build-arg FFMPEG=0` keeps the small one.
- Checked: mp4 in Rust test (skips without ffmpeg); HEIC 1600×1200 → 320×240 in the container (ffmpeg 9.1).

## 2026-12-18 (uploads survive a restart)
- Unfinished uploads saved to `<state>/uploads.json` (tmp+rename, under the map lock so writes don't reorder).
  On start, entries whose .part is gone are dropped. Same id after restart → open tabs just carry on.
- Client: server away (offline, 502/503/504) → retry ~2 min (backoff capped 10 s) instead of 7.5 s.
- Not done: resuming after the *browser* closes needs the File again; re-dropping the same file resumes (handshake
  matches name+size+hashes). An IndexedDB list of "unfinished, drop again" is left out on purpose: low value.

## 2026-12-18 (drag to pin)
- Folder rows are draggable: drop on the sidebar = pin (into the section under the pointer; volumes area = Pinned).
  Drop on a pin = insert line above/below by pointer half. Pins drag to reorder / change section.
- Drag data lives in `dragged` (dataTransfer can't be read during dragover); rows also carry text/uri-list = folder link.
- Keyboard way: pin menu Move up / Move down (P still pins the folder under the cursor).

## 2026-12-18 (P11 settings + themes, admin links)
- Settings dialog (`,` key, rail "Settings", palette): theme cards with live mini previews, view (list/grid, flat/islands,
  sidebar, details), links + drive. No Save button: each choice applies and is remembered in the browser.
- Rail theme-cycle button replaced by Settings (one place for appearance). Palette lists "Theme: X" for each theme.
- Logo colours per theme: --logo-a/b/c + --logo-tile/--logo-edge tokens; the SVG gradient reads them.
- User themes: `<state>/themes/*.toml` (Docker /config/themes), read per request (no restart). Base dark|light,
  only known tokens + #rgb/#rrggbb. Server checks contrast: text* < 5:1 or accent < 3:1 on surface/sel → dropped,
  base used, warning shown in Settings. A broken file is listed with its error. Max 50 files, 16 KB each.
- Admin view of share links: `GET /api/shares?all=true` = links on volumes where you have admin; admins can remove them.

## 2026-12-17 (P10 player + intent audit)
- Player: Previous (restarts past 3 s, like every player), "2 of 3", position bar is a real slider
  (← → 5 s, PgUp/PgDn 30 s, Home/End), Media Session so media keys / lock screen / headphones work.
  Sits right of the rail in mini mode, at the edge on share pages.
- Audit of every control's label and tip:
  - Breadcrumb "…": said "hidden folders", which reads like dotfiles → "the N folders in between".
  - Search tip said "this folder" but it searches everything → tip depends on the search feature.
  - Details toggle showed below 1000 px where the panel can't open → hidden there.
  - Rest kept: each button has one job, a tip naming it, and a keyboard way.
- README rewritten: what it does, flags + env, dotfile/trash rules.

## 2026-12-17 (P9 WebDAV)
- /dav/ via dav-server 0.12 (LocalFs per volume) behind our own DavFileSystem adapter, built per request for the user:
  volumes, virtual folders, mount shadowing, per-volume perms. FakeLs for LOCK (Windows/macOS need it).
- Accounts on → no credentials = 401 Basic challenge (DAV clients don't send cookies). Lockout shared with sign-in.
- Dotfiles hidden/unreachable except macOS sidecars (`._x`, `.DS_Store`) so Finder copies work. .trash never.
- DELETE handled by us: whole item to trash in one go (dav-server deletes folders file by file). Overwrite-PUT and
  MOVE/COPY onto an existing item need `delete`; overwritten items also go to trash. Moves/copies stay in one volume.
- OPTIONS / answers with DAV headers (Windows probes the root first). Body limit off for /dav (50 MB PUT checked).
- Windows over plain http won't send Basic auth (BasicAuthLevel); the help dialog says to use https.
- Not tested with real Explorer/Finder here (WebClient service stopped; not changing the system). curl-checked:
  OPTIONS, PROPFIND, PUT 50 MB byte-exact, LOCK/UNLOCK, ranges.

## 2026-12-17 (polish 1)
- Sign-ins survive restarts: <state>/sessions.json keyed by blake3(token), so the file holds no usable cookie.
  A user removed from the config is signed out everywhere (checked on every request and at load).
- Janitor thread (1 min after start, then every 6 h): trash older than 30 days deleted for good; `.name.<id8>.part`
  untouched for 48 h deleted. Never follows symlinks; skips .trash when hunting parts.
- Folder drop: entries read at drop time (DataTransfer dies after the handler), folders made first via /api/mkdir
  (existing one reused; 409 = fine), then files queued per folder. Dotfiles skipped. Empty folders are made too.
  Journey fakes FileSystemEntry objects (Playwright can't drop real folders).

## 2026-12-17 (P8 search)
- In-memory name index instead of SQLite (PRD changed): no DB to manage, ~1M names searched in tens of ms.
  Cost: a walk after each restart (background; results say "Still indexing"). Revisit if big libraries start slow.
- notify watcher (recursive) + full rescan every 15 min for what watchers miss (network drives, Docker Desktop
  bind mounts from Windows, inotify watch limits). Watch errors only log a warning.
- Skips dotfiles (.trash), symlinks, folders shadowed by mounts. Results filtered to volumes the user can read.
- Match: all words in the full path (volume URL included), case-insensitive; name hits rank first, then shallow, then short.
- Ctrl K: "Everywhere" group from /api/search (150 ms debounce, older answers aborted); picks a file → its folder
  with the cursor on it. Share pages keep the old folder-only search (no /api/search through shares).

## 2026-12-17 (P7 share links)
- Signed-in users share what they can read (S, menus "Share…" / "Share this folder…"). Expiry 1 h / 1 day (default) / 7 / 30 days / never;
  optional password (≥ 4 chars, argon2, per-IP lockout shared with sign-in). Unlock = 24 h HttpOnly cookie, in memory.
- Saved in <state>/shares.json (RCP_STATE, else config folder; Docker /config); survives restarts. Expired > 7 days pruned.
- Visitor: /s/<id>/… same app, no sidebar, read-only, "Shared by X · Expires in …", Download all (zip).
  Requests rewritten onto ls/zip/thumb/files with a Grant; only read routes reachable. Owner loses access → link dies.
  File share = its folder with only that file. Nested volumes never reachable. Visitor never sees the real path.
- "Your shared links" (rail account row, palette): copy, remove (click twice). Removed → "This link doesn't work".
- Test gotcha: demo data is shared across journeys in one run; J8 uses /Family so earlier renames don't matter.

## 2026-12-17 (P6 thumbnails)
- /api/thumb?path&s=320|640&m=mtime: jpg/png/gif/webp/bmp; EXIF upright; JPEG q82, PNG if alpha; only shrinks.
  Disk cache RCP_CACHE/thumbs (Docker: /config/cache), key = path+size+mtime+len; cache failure never breaks serving.
  One decode per CPU; > 80 MB or > 24k px refused. Reply cached a year (URL changes with mtime).
- Grid uses 320, details 640, Preview stays full size. Failed thumb → icon.
- Tar skipped: zip covers it. Video / HEIC thumbs need ffmpeg: later.

## 2026-12-17 (zip)
- GET /api/zip?dir=&n=: folder or picked items as one zip, streamed while written (no temp file).
  Own writer (src/zipout.rs): stored, data descriptors, zip64 when needed; zip 2.x can't stream (needs Seek).
  Skips dotfiles, symlinks, mounted-over folders. Same 401/403/get_only answers as the listing. Dates in UTC.
- D: one file downloads as itself; folder / several items → zip. Menus: "Download as zip", "Download folder as zip".

## 2026-12-17 (pins + sections)
- Sections: from the config (`section = "Family"` on a volume). Admin decides, everyone sees the same; not editable in the UI.
- Pins: personal, per user, in this browser (localStorage `rcp.pins.<user>`); move server-side with P8 (stored sessions).
  Folders only. P, right-click "Pin to sidebar", or background menu "Pin this folder".
- A pin can sit under Pinned, under a config section, or under a new section the user names (theirs only).
- Order: Pinned, Volumes (no section), then sections in config order, then the user's own. Headers collapse; remembered per user.
- Rejected: drag-to-pin and reordering (later), sections stored on the server for everyone (needs admin UI, P11).

## 2026-12-17 (P5 file ops, details, Docker)
- Rename (F2, selects name without extension), Move (M: type-to-filter picker of folders seen this session), Delete (Del).
- Delete never erases: `<volume>/.trash/<id>/<name>` + `.origin`; toast Undo (Ctrl Z) restores, renaming if the name got taken.
  Volume roots, mount points and folders holding mounts can't be renamed/moved/deleted. Move across disks: refused for now.
- Details panel (right, `i`, header button, menu "Details"): follows selection, image preview, exact size/date; hidden < 1000 px.
- Islands (owner): sidebar flat in the background, only the files view floats as the island.
- Test caught: 201 with empty body broke the shared API helper (mkdir looked like it failed).
- Preview and e2e servers build into target/preview and target/e2e: a running server no longer locks target/debug.
  Playwright's webServer runs through cmd on Windows: wrap env-var commands in `bash -c`.
- Docker: Dockerfile (node → rust musl → alpine, uid 1000), env RCP_PATH / RCP_CONFIG / RCP_PORT, deploy/ for Portainer.

## 2026-12-17 (P4 uploads)
- up2k-style: browser BLAKE3s each chunk in a Worker (hash-wasm), POST /api/up handshake → {id, name, chunk, need}, PUT /api/up/{id}/{i}.
  Server checks each chunk's hash, writes at offset into hidden `.name.<id>.part`, renames when complete, keeps the file's date.
- Resume = ask again with the same file: server lists only missing chunks (in memory; survives page reload, not server restart → P8).
- Never overwrite: taken names become "x (1).ext", checked again at finish. Upload belongs to its uploader (others get 410).
- Chunk rule shared by both sides: 1 MiB, doubled until ≤256 chunks, cap 32 MiB.
- New folder (N): dialog explains bad names while typing; server refuses dot names, / \ : * ? " < > |, existing names (409).
- Every not-built action names its own reason: "Your account can’t delete in demo" vs "Deleting arrives in a later version".
- Test caught: after making a folder the cursor stayed on the old row (quiet refresh ignored the focus name).
- Later: folder drop (skipped with a toast), dedup by content, stale .part cleanup, IndexedDB resume list.

## 2026-12-17 (rail polish, theme preview)
- Rail collapses to icons (`[`), storage ring + hover card. Icon-only rail sets `data-tip-side="right"`: tooltips open beside the icon.
  Test lesson: wait for the 160 ms slide before hovering, or the pointer lands where the icon used to be.
- Black-metal theme (owner preview ask, early slice of P11): pure black, bone text, blood-red accent; theme row cycles dark → black metal → light.
- Brand mark (owner, revised): plain dark tile with a quiet border; only the drive icon's strokes carry the sun gradient
  (#ff5f1f → #ff9f1c → #ffd84d) with a faint glow. Blue/violet was rejected as childish.
  Tile stays plain grey in every theme (owner: only the icon strokes get colour). Option B "black metal" icon
  gradient (#7a0a0a → #c4161c → #ff5a1f) rendered side by side in docs/design/shots/logo-compare.png, owner picked B (dark red) for all themes; black metal is the default theme. Per-theme logo colours → P11.
- Islands layout (owner preview ask): sidebar and files float as rounded cards with 8 px gaps; palette "Layout: islands / flat", remembered.
- Screenshots: docs/design/shots/.

## 2026-12-17 (P3 access)
- Config: TOML (`-c file`), reference in docs/config.md. Zero-config `rs-copyparty <folder>` stays: read-only for everyone.
  `deny_unknown_fields` everywhere and every user/group name checked: a typo in a permission list is a security bug, so startup fails and names the place.
- Permissions: copyparty's model (r w m d g a, `*`, `@acct`, `@group`, `-user`), but the config also takes words (`read`, `upload`, `all`).
- Users: per-user argon2 hash (`--hash-password`), plain text allowed with a warning. No password-only login and no static salt (see study).
- Sessions: random 32-byte token, HttpOnly + SameSite=Lax cookie, in memory (DB in P8). Basic auth for tools.
  Login takes JSON only, so a plain HTML form on another site can't post it (login CSRF).
- Lockout: per address, copyparty defaults (9 fails / 1 h → 24 h). Unknown user is checked against a dummy hash, so timing doesn't reveal names.
- Decision: a signed-out visitor following a link to a protected volume gets **Sign in** (401), not 404.
  A family link must lead to the sign-in, and only the volume's existence is revealed, never content. Signed in without access → 403.
- Volumes the user can't use are invisible in listings and the sidebar. A mount hides a same-named disk folder from EVERYONE
  (test caught: it stayed visible to people who couldn't open the volume, leading to a folder that then refused them).
- Virtual folders: "/private" for a mount at "/private/noor" lists just the mounts (test caught: under a root volume it 404'd).
- UI: one `writeWhy` sentence for every write action (signed out / no access / not built yet). Toast offers **Sign in** only when that could help.
  The status bar shows Read-only / Read & write only for a folder that is really open (screenshot caught a green "Read & write" on a locked folder).
- Theme toggle is now its own row above the disk meter (owner request); account row above it.
- `pnpm test` now runs `vite build` first: a test passed against a stale build once (debug server reads web/dist from disk).
- Demo: `scripts/make-demo.sh` also writes `data/demo.toml` with demo-only accounts noor / sara / guest.

## 2026-12-17 (owner, before P3)
- Theme toggle: its own row in the rail, above the disk-space meter (done in P3).
- Settings page + theme system = last phase (P11). Owner wants a minimal "black metal" look and easy user-made themes.
  Name it after the style, not a band (no "Bathory" name or logo in the product).

## 2026-12-17 (P2 UI shell)
- Stack: plain Svelte 5 + Vite (no SvelteKit: one page, smaller), TypeScript, Lucide, Inter (embedded, works offline on LAN).
  Built to web/dist, embedded with rust-embed under `/.rcp/` (dot prefix: can never clash with a user folder; dot paths are never served from disk).
- Clean URLs: `/Photos/` = UI for that folder, `/Photos/cat.jpg` = the file, `?dl` = force download. `/api/*` for JSON.
- Dotfiles: hidden from listings AND refused by URL (404, not 403, so their existence isn't revealed).
- Volume is read-only until P3/P5. UI shows real reasons: disabled buttons stay hoverable (aria-disabled) so the tooltip can say why;
  U / N / Del / F2 / drop give a toast instead of doing nothing.
- Found by journey tests, fixed:
  - Keys pressed while a folder loads acted on the PREVIOUS folder's rows (Enter Enter opened the wrong thing). Now `app.stale` blocks item actions until the new list is in.
  - A key pressed during the palette's 90 ms exit went into the dying input. Focus now returns to the list the moment it closes.
  - Svelte 5 `<svelte:body class:…>` is not supported → body class set in an $effect.
  - Closed tooltip is aria-hidden: tests must find it by `.tip`, not role.
- Tests: `pnpm -C web test` (Playwright, drives installed Edge via channel msedge, no browser download; builds data/e2e/demo with ffmpeg).
- Preview server for checks: `rcp-demo` in E:\projects\.claude\launch.json (port 3931, data/demo from scripts/make-demo.sh).
- Later (tracked): list virtualization for 10k+ items; gzip/br for UI assets; grid uses full images until P6 thumbnails;
  palette only searches seen folders until the P8 index.

## 2026-12-17 (pick)
- Owner picked **concept A · Rail**. The mockup's Design notes are the interaction spec for P2.

## 2026-12-17 (later)
- Owner wants FULL copyparty parity over time, not a subset. Plan in docs/FEATURES.md (v1/v2/v3).
- Hardest piece: SMB (no mature Rust SMB server crate). Last in line.
- Mockup: docs/design/mockup.html — concept A (Rail) vs B (Sheet), dark + light, real interactions,
  16 design notes in-page. Owner picked A.
- Gotcha: the app's browser pane runs local files as data: URLs, where localStorage throws.
  Wrap storage in try/catch everywhere (real app too, e.g. private mode).
- Grid mode hides the column header → sheet grid rows need their own template, or the status bar floats.

## 2026-12-17
- Project started. Local only; GitHub repo later (owner's call).
- Name: `rs-copyparty`. Not a fork. We learn from copyparty (MIT) and write our own code and UI.
- Licence: MIT, same as copyparty, so ported ideas stay compatible.
- Default port 3923, same as copyparty, so it is familiar.
- Safe default: volumes are read-only unless config grants write.
- Git: feature branches, `--no-ff` merge into main, commits authored by owner only, no co-author lines.
- UI is NOT built until the owner picks one of the P1 concepts.
