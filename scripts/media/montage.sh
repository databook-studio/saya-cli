#!/usr/bin/env bash
# Tile a clip's review frames into one image: montage.sh <frames-dir> <out.png>
set -euo pipefail
d="$1"; n=$(ls "$d"/frame-*.png | wc -l | tr -d ' ')
ffmpeg -loglevel error -y -i "$d/frame-%02d.png" -vf "scale=600:-1,tile=2x$(( (n+1)/2 ))" -frames:v 1 "$2"
