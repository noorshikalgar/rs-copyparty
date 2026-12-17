"""Dummy library for the website screenshots: procedural night landscapes (no real photos), varied dates.

python scripts/make-site-demo.py data/site   ->  data/site/files/..., data/site/site.toml
Needs Pillow. Music/video come from the normal demo (scripts/make-demo.sh) if it exists.
"""

import math
import os
import random
import shutil
import sys
import time

from PIL import Image, ImageDraw, ImageFilter

OUT = sys.argv[1] if len(sys.argv) > 1 else "data/site"
FILES = os.path.join(OUT, "files")
DAY = 86400


def ridge(rng, w, base, amp, rough):
    """A mountain silhouette: midpoint displacement."""
    pts = [base + rng.uniform(-amp, amp), base + rng.uniform(-amp, amp)]
    span = amp
    for _ in range(8):
        nxt = []
        for a, b in zip(pts, pts[1:]):
            nxt += [a, (a + b) / 2 + rng.uniform(-span, span)]
        nxt.append(pts[-1])
        pts = nxt
        span *= rough
    step = w / (len(pts) - 1)
    return [(i * step, y) for i, y in enumerate(pts)]


def landscape(seed, w=1600, h=1067, moon=True, tint=(150, 20, 24), snow=False, trees=False):
    rng = random.Random(seed)
    img = Image.new("RGB", (w, h))
    d = ImageDraw.Draw(img)
    for y in range(h):  # sky
        t = y / h
        glow = t ** 2
        c = (int(6 + (60 + tint[0] // 5) * glow), int(6 + 34 * glow), int(10 + 40 * glow))
        d.line([(0, y), (w, y)], fill=c)
    for _ in range(260):  # stars
        x, y = rng.uniform(0, w), rng.uniform(0, h * 0.55)
        v = rng.randint(120, 235)
        d.point((x, y), fill=(v, v, v - 10))
    if moon:
        mx, my, r = rng.uniform(w * 0.2, w * 0.8), rng.uniform(h * 0.12, h * 0.3), rng.uniform(40, 70)
        glow = Image.new("L", (w, h), 0)
        ImageDraw.Draw(glow).ellipse([mx - r * 3, my - r * 3, mx + r * 3, my + r * 3], fill=60)
        img.paste(Image.new("RGB", (w, h), (90, 70, 60)), mask=glow.filter(ImageFilter.GaussianBlur(60)))
        d.ellipse([mx - r, my - r, mx + r, my + r], fill=(232, 224, 205))
    layers = 5
    for i in range(layers):  # far → near
        t = i / (layers - 1)
        base = h * (0.45 + 0.12 * i)
        pts = ridge(rng, w, base, h * (0.16 - 0.02 * i), 0.55)
        fog = 1 - t
        far = (92 + tint[0] // 6, 84, 92)
        col = tuple(int(f * fog + 9 * t) for f in far)
        if snow and i < 2:
            col = tuple(min(255, c + 70) for c in col)
        d.polygon(pts + [(w, h), (0, h)], fill=col)
        if trees and i >= 2:
            for x in range(0, w, rng.randint(9, 16)):
                y0 = min(p[1] for p in pts if abs(p[0] - x) < w / (len(pts) - 1) + 1)
                th = rng.uniform(30, 90) * (0.6 + t)
                d.polygon([(x, y0 - th), (x - th * 0.22, y0 + 4), (x + th * 0.22, y0 + 4)], fill=tuple(max(0, c - 4) for c in col))
        if i < layers - 1:  # mist between layers
            mist = Image.new("L", (w, h), 0)
            ImageDraw.Draw(mist).rectangle([0, base - 40, w, base + 90], fill=int(70 * fog))
            img.paste(Image.new("RGB", (w, h), (70, 62, 66)), mask=mist.filter(ImageFilter.GaussianBlur(40)))
    grain = Image.effect_noise((w, h), 18).convert("RGB")
    return Image.blend(img, grain, 0.06)


def write(rel, img, days_ago):
    p = os.path.join(FILES, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    img.save(p, quality=86)
    t = time.time() - days_ago * DAY
    os.utime(p, (t, t))


def touch(rel, text, days_ago):
    p = os.path.join(FILES, rel)
    os.makedirs(os.path.dirname(p), exist_ok=True)
    with open(p, "w", encoding="utf-8") as f:
        f.write(text)
    t = time.time() - days_ago * DAY
    os.utime(p, (t, t))


def main():
    shutil.rmtree(OUT, ignore_errors=True)
    shots = [
        ("Photos/Winter 2026/frozen-ridge-dawn.jpg", dict(seed=1, snow=True), 3),
        ("Photos/Winter 2026/moon-over-the-pass.jpg", dict(seed=2, snow=True), 3),
        ("Photos/Winter 2026/pines-in-the-fog.jpg", dict(seed=3, trees=True), 5),
        ("Photos/Winter 2026/last-light.jpg", dict(seed=4, moon=False, tint=(200, 30, 20)), 6),
        ("Photos/Winter 2026/north-face.jpg", dict(seed=5, snow=True, trees=True), 8),
        ("Photos/Winter 2026/IMG_4021.jpg", dict(seed=6, trees=True), 9),
        ("Photos/Winter 2026/IMG_4022.jpg", dict(seed=7), 9),
        ("Photos/Winter 2026/campfire-valley.jpg", dict(seed=8, moon=False, tint=(220, 50, 10), trees=True), 12),
        ("Photos/Autumn 2026/black-lake.jpg", dict(seed=11, trees=True), 60),
        ("Photos/Autumn 2026/ravens-hill.jpg", dict(seed=12), 64),
        ("Photos/Autumn 2026/old-road.jpg", dict(seed=13, trees=True), 70),
        ("Photos/cover.jpg", dict(seed=20, snow=True), 1),
    ]
    for rel, kw, days in shots:
        write(rel, landscape(**kw), days)
    touch("Notes/packing-list.md", "# Trip\n- boots\n- headlamp\n", 2)
    touch("Notes/ideas.md", "# Ideas\n", 15)
    touch("Projects/rs-copyparty/README.md", "# rs-copyparty\n", 1)
    touch("Projects/rs-copyparty/notes.txt", "todo\n", 4)
    touch("Backups/README.txt", "nightly\n", 30)
    big = os.path.join(FILES, "Backups/home-2026-12.tar.zst")
    with open(big, "wb") as f:
        f.truncate(48 * 1024 * 1024)
    t = time.time() - 2 * DAY
    os.utime(big, (t, t))
    demo = "data/e2e/demo"
    for sub in ("Music", "Videos"):
        if os.path.isdir(os.path.join(demo, sub)):
            shutil.copytree(os.path.join(demo, sub), os.path.join(FILES, sub))
    os.makedirs(os.path.join(OUT, "family"), exist_ok=True)
    touch("../family/recipes.md", "# Recipes\n", 7)
    with open(os.path.join(OUT, "site.toml"), "w", encoding="utf-8") as f:
        f.write(
            '[users]\nnoor = "noor-demo"\nsara = "sara-demo"\n[groups]\nfamily = ["noor", "sara"]\n'
            '[[volume]]\nurl = "/"\npath = "files"\nname = "Home"\naccess = { read = ["*"], all = ["noor"] }\n'
            '[[volume]]\nurl = "/family"\npath = "family"\nname = "Family"\nsection = "Family"\n'
            'access = { rwmd = ["@family"] }\n'
        )
    print("site demo ready in", OUT)


main()
