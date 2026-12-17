# Notes

Decisions and findings, newest first. Keep it short.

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
