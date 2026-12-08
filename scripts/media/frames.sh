#!/usr/bin/env bash
# Extract N evenly spaced, fully composed frames from a GIF for review.
# (Single-frame seeking mis-composes partial GIF frames, so every frame is
# decoded in order and the nearest one is kept.)
# Usage: frames.sh <file.gif> <out-dir> [n=6]
set -euo pipefail
gif="$1"; out="$2"; n="${3:-6}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out"
rm -f "$out"/frame-*.png
ffmpeg -loglevel error -i "$gif" -vsync 0 "$tmp/f_%05d.png"
ffprobe -v error -select_streams v -show_entries frame=pts_time -of csv=p=0 "$gif" > "$tmp/pts.txt"
python3 - "$tmp" "$out" "$n" <<'PY'
import shutil, sys
tmp, out, n = sys.argv[1], sys.argv[2], int(sys.argv[3])
pts = [float(x) for x in open(f"{tmp}/pts.txt").read().split() if x]
end = pts[-1] if pts else 0.0
for i in range(1, n + 1):
    t = end * i / n
    idx = max(j for j, p in enumerate(pts) if p <= t) + 1
    shutil.copy(f"{tmp}/f_{idx:05d}.png", f"{out}/frame-{i:02d}.png")
PY
