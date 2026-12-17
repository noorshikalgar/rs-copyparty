# Notes

Decisions and findings, newest first. Keep it short.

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
