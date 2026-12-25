#!/usr/bin/env bash
# Builds data/demo (or the folder given as $1): a folder with real images, audio, video, text and nesting, for UI checks and journey tests.
# Also writes $1.toml: a config with demo accounts (test-only passwords), a family-only volume and a private one.
# Needs ffmpeg on PATH. Safe to re-run (it rebuilds the folder).
set -euo pipefail
cd "$(dirname "$0")/.."
D=${1:-data/demo}
rm -rf "$D" "$D-family" "$D-private" "$(dirname "$D")"/{shares,stats,settings}.json; mkdir -p "$D-family" "$D-private/noor"; mkdir -p "$D"/{Photos/2025,Photos/2026,Music,Videos,Projects/rs-copyparty,Empty,"Deep/one/two/three/four/five"}
ff() { ffmpeg -loglevel error -y "$@"; }
i=0
for n in cat-on-sofa sunset-goa eid-family-portrait-with-everyone-in-the-garden IMG_2041 IMG_2042; do
  i=$((i+1)); ff -f lavfi -i "gradients=s=1600x1067:c0=0x$(printf '%02x' $((40*i)))6688:c1=0x22$(printf '%02x' $((30*i)))55:seed=$i,format=rgb24" -frames:v 1 "$D/Photos/$n.jpg"
done
ff -f lavfi -i "testsrc2=s=800x600" -frames:v 1 "$D/Photos/receipt-scan.png"
ff -f lavfi -i "gradients=s=1200x800:seed=9" -frames:v 1 "$D/Photos/2026/eid-dinner-01.jpg"
for t in "01 - Morning Raga:220" "02 - Rain on Tin:330" "03 - Night Train:440"; do
  name=${t%%:*}; hz=${t##*:}; ff -f lavfi -i "sine=frequency=$hz:duration=20" -c:a libmp3lame -b:a 96k "$D/Music/$name.mp3"
done
ff -f lavfi -i "testsrc2=s=640x360:d=6" -f lavfi -i "sine=frequency=330:duration=6" -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest "$D/Videos/eid-2026.mp4"
# A season the way it is downloaded: many subtitles and leftovers around a few episodes.
S="$D/Videos/Night Train S01"; mkdir -p "$S/Extras"; printf 'Trailer notes\n' > "$S/Extras/trailer.txt"
for e in 01 02 03 04 05 06 07 08 09 10 11 12; do
  b="$S/Night.Train.S01E$e.1080p.WEB"; cp "$D/Videos/eid-2026.mp4" "$b.mp4"; printf 'Night Train, episode %s\n' "$e" > "$b.nfo"
  for l in en hi ar; do printf '1\n00:00:00,500 --> 00:00:05,000\nEpisode %s (%s)\n' "$e" "$l" > "$b.$l.srt"; done
done
cp "$D/Photos/sunset-goa.jpg" "$S/poster.jpg"
printf '# Notes\n\n- Back up the photo drive on Sunday\n- Share the Eid album with family\n- Try the WebDAV mount on the laptop\n' > "$D/notes.md"
printf '#!/bin/sh\nset -eu\nrs-copyparty /srv/share --port 3923\n' > "$D/setup.sh"
python -c "import sys; sys.stdout.reconfigure(newline='\n'); sys.stdout.write(''.join(f'line {i}: the quick brown fox jumps over the lazy dog\n' for i in range(12000)))" > "$D/big-log.txt"
cp docs/PRD.md "$D/Projects/rs-copyparty/PRD.md"; cp docs/NOTES.md "$D/Projects/rs-copyparty/NOTES.md"
# One file of every kind the viewer knows, good and broken ones, plus video and pictures that need ffmpeg.
python scripts/make-samples.py "$D/Deep/samples"
ff -i "$D/Videos/eid-2026.mp4" -c copy "$D/Deep/samples/walk.mp4"
printf '1\n00:00:00,500 --> 00:00:05,000\nWalking to the market\n' > "$D/Deep/samples/walk.en.srt"
# Quiet like the speech in a film.
ff -i "$D/Videos/eid-2026.mp4" -c:v copy -af volume=-10dB -c:a aac "$D/Deep/samples/quiet.mp4"
ff -i "$D/Videos/eid-2026.mp4" -t 1 -c:v mpeg4 -c:a mp3 "$D/Deep/samples/old-camera.avi"
ff -i "$D/Photos/cat-on-sofa.jpg" "$D/Deep/samples/scan.tif"
ff -f lavfi -i "mandelbrot=s=6000x4000" -frames:v 1 -q:v 3 "$D/Deep/samples/huge.jpg"
printf 'deep file\n' > "$D/Deep/one/two/three/four/five/here.txt"
printf 'SECRET=should-never-show\n' > "$D/.env"
head -c 300000 /dev/urandom > "$D/backup-2026-12.tar.zst"
printf '%%PDF-1.1\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj 2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj 3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 144]/Contents 4 0 R/Resources<</Font<</F1<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>>>>>endobj 4 0 obj<</Length 44>>stream\nBT /F1 18 Tf 40 70 Td (Invoice December) Tj ET\nendstream endobj\ntrailer<</Root 1 0 R>>\n%%%%EOF\n' > "$D/invoice-dec.pdf"
printf '# Eid lunch\n\n- Biryani (Ammi)\n- Sheer khurma (Sara)\n' > "$D-family/eid-menu.md"
printf 'month,rent,food\n2027-01,1200,400\n' > "$D-family/budget-2027.csv"
printf 'Private notes. Only noor can open this.\n' > "$D-private/noor/diary.md"
rm -rf "$D-inbox"; mkdir -p "$D-inbox"; printf 'x\n' > "$D-inbox/secret-plan.txt"
N=$(basename "$D")
cat > "$D.toml" <<TOML
# Demo config written by scripts/make-demo.sh. Passwords are demo-only test values.
[users]
noor = "noor-demo"
sara = "sara-demo"
guest = "guest-demo"
kim = "kim-demo"

[groups]
family = ["noor", "sara"]

[[volume]]
url = "/"
path = "$N"
access = { read = ["*"], rw = ["@family"] }

[[volume]]
url = "/Family"
path = "$N-family"
section = "Family"
access = { rw = ["@family"] }

# Upload only: kim can add files but not look inside.
[[volume]]
url = "/Inbox"
path = "$N-inbox"
access = { w = ["kim"] }

[[volume]]
url = "/private/noor"
path = "$N-private/noor"
name = "Noor's files"
section = "Family"
access = { all = ["noor"] }
TOML
echo "demo ready: $D (config: $D.toml)"

# Two user themes: one good, one with a too-dim text colour (Settings shows why it was replaced).
T="$(dirname "$D")/themes"; rm -rf "$T"; mkdir -p "$T"
cat > "$T/forest.toml" <<'TOML'
name = "Forest"
base = "dark"
logo = ["#14532d", "#22c55e", "#bef264"]
[colors]
bg = "#07110b"
surface = "#0c1a11"
raise = "#11231a"
hover = "#132a1c"
sel = "#12301d"
line = "#1a2e21"
line2 = "#24402e"
text = "#e6f2e9"
text2 = "#b5cdbb"
text3 = "#8fb39a"
accent = "#4ade80"
on-accent = "#04140a"
folder-fill = "#143020"
folder-line = "#8fd6a5"
logo-tile = "#06100a"
logo-edge = "#1f3a28"
TOML
cat > "$T/dusk.toml" <<'TOML'
name = "Dusk"
base = "light"
[colors]
accent = "#9333ea"
text3 = "#c4c4c4"
TOML
