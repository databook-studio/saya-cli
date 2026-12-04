#!/usr/bin/env bash
# Run a static musl `saya` binary inside Alpine, which has no glibc, and check
# that it starts: `--version`, then `config doctor` (0 = configured, 3 = nothing
# configured; anything else is a crash or a usage error).
#
#   scripts/smoke-musl-alpine.sh target/x86_64-unknown-linux-musl/release/saya
#
# Needs docker (preinstalled on the Ubuntu release runners).
set -euo pipefail

BIN="${1:?usage: smoke-musl-alpine.sh <path to the musl saya binary>}"
IMAGE="${SAYA_ALPINE_IMAGE:-alpine:3.21}"
[ -f "$BIN" ] || { echo "no such binary: $BIN" >&2; exit 1; }
DIR="$(cd "$(dirname "$BIN")" && pwd)"
NAME="$(basename "$BIN")"

in_alpine() {
  docker run --rm --network none -v "$DIR/$NAME:/usr/local/bin/saya:ro" "$IMAGE" /usr/local/bin/saya "$@"
}

in_alpine --version
set +e
in_alpine --non-interactive config doctor
rc=$?
set -e
if [ "$rc" -ne 0 ] && [ "$rc" -ne 3 ]; then
  echo "config doctor exited $rc in Alpine; expected 0 (configured) or 3 (nothing configured)" >&2
  exit 1
fi
echo "musl binary runs in $IMAGE"
