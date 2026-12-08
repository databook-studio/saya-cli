#!/usr/bin/env bash
# Record the README/docs media from scratch and print the sizes.
#   scripts/media/record.sh <clip|all> [--take N]
# Needs: a Saya binary (MEDIA_SAYA_BIN, default: saya on PATH), asciinema, agg,
# ffmpeg, expect, python3, and an OpenRouter key in ~/.saya-orchestration/openrouter-env.sh
# (override with MEDIA_ENV_FILE). The key is read only inside the recording
# command and never written anywhere.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
base="${MEDIA_BASE:-/tmp/m}"
out="${MEDIA_OUT:-$repo/docs/media}"
work="${MEDIA_WORK:-$repo/target/tmp-media}"
export MEDIA_SAYA_BIN="${MEDIA_SAYA_BIN:-saya}"
export MEDIA_MODEL="${MEDIA_MODEL:-openai/gpt-4.1-mini}"
env_file="${MEDIA_ENV_FILE:-$HOME/.saya-orchestration/openrouter-env.sh}"

# clip -> "script|retime-factor|agg-speed|gif-name|max-bytes"
clip_spec() {
  case "$1" in
    hero)            echo "hero|6|1|hero.gif|3000000" ;;
    clip-coding)     echo "clip-coding|6|1|clip-coding.gif|1500000" ;;
    clip-shell)      echo "clip-shell|6|1|clip-shell.gif|1500000" ;;
    clip-database)   echo "clip-database|6|1|clip-database.gif|1500000" ;;
    clip-models)     echo "clip-models|6|1|clip-models.gif|1500000" ;;
    clip-jobs)       echo "clip-jobs|25|1|clip-jobs.gif|1500000" ;;
    clip-sessions)   echo "clip-sessions|6|1|clip-sessions.gif|1500000" ;;
    *) return 1 ;;
  esac
}
all_clips="hero clip-coding clip-shell clip-database clip-models clip-jobs clip-sessions"

record_clip() {
  local clip="$1" spec script factor speed gif cap
  spec="$(clip_spec "$clip")" || { echo "unknown clip: $clip" >&2; exit 2; }
  IFS='|' read -r script factor speed gif cap <<<"$spec"
  mkdir -p "$work/$clip" "$out"
  local root="$base/$clip"   # one root per clip, so clips can record in parallel
  "$here/build-env.sh" "$root" >/dev/null
  export MEDIA_HOME="$root/home" MEDIA_PROJECT="$root/weather-cli" MEDIA_CONNECTIONS="$root/connections-demo.toml"
  export MEDIA_BIN="$root/bin" MEDIA_TMP="$root/tmp"
  export MEDIA_MARKS="$work/$clip/marks.txt"
  : > "$MEDIA_MARKS"
  # The key is sourced in a subshell for the recording command only.
  ( set +x; unset SAYA_API_KEY; [ -f "$env_file" ] && . "$env_file"
    asciinema rec --headless --overwrite --window-size 120x34 \
      -c "expect -f $here/$script.exp" "$work/$clip/raw.cast" >/dev/null 2>&1 )
  "$here/retime.py" "$work/$clip/raw.cast" "$MEDIA_MARKS" "$work/$clip/clip.cast" "$factor"
  if grep -q 'sk-' "$work/$clip/clip.cast"; then
    echo "refusing: key-like text in $clip cast" >&2; exit 3
  fi
  agg --font-size 15 --idle-time-limit 2 --speed "$speed" \
      "$work/$clip/clip.cast" "$out/$gif" >/dev/null 2>&1
  local size dur
  size=$(stat -f %z "$out/$gif" 2>/dev/null || stat -c %s "$out/$gif")
  dur=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$out/$gif")
  printf '%-14s %8s bytes  %6.1fs  (cap %s)\n' "$gif" "$size" "$dur" "$cap"
  "$here/frames.sh" "$out/$gif" "$work/frames/$clip" 6
}

target="${1:-all}"
if [ "$target" = all ]; then
  for c in $all_clips; do record_clip "$c"; done
else
  record_clip "$target"
fi
