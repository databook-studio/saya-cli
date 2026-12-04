#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="${SAYA_VERSION:-$(sed -n '/^\[package\]/,/^\[/ s/^version = "\(.*\)"/\1/p' crates/saya-cli/Cargo.toml | head -n 1)}"
# SAYA_TARGET builds for another target triple (for example
# x86_64-unknown-linux-musl, the static Linux build; it needs that rustup target
# and its C toolchain installed). The archive is then named for that triple.
TARGET="${SAYA_TARGET:-}"
HOST="${TARGET:-$(rustc -vV | sed -n 's/^host: //p')}"
TARGET_DIR="${CARGO_TARGET_DIR:-target}"
BIN_DIR="$TARGET_DIR${TARGET:+/$TARGET}/release"
OUTPUT_DIR="${SAYA_PACKAGE_DIR:-$ROOT_DIR/dist}"
ARCHIVE="${OUTPUT_DIR}/saya-${VERSION}-${HOST}.tar.gz"
WORK_DIR="$(mktemp -d "${TMPDIR:-/tmp}/saya-package.XXXXXX")"
trap 'rm -rf "$WORK_DIR"' EXIT

source scripts/release-build-env.sh
configure_saya_release_build_env "$ROOT_DIR"
cargo build --release --locked -p saya-cli ${TARGET:+--target "$TARGET"}
python3 scripts/check-artifact-content.py binary "$BIN_DIR/saya"

mkdir -p "$OUTPUT_DIR" "$WORK_DIR/saya-${VERSION}-${HOST}"
cp "$BIN_DIR/saya" "$WORK_DIR/saya-${VERSION}-${HOST}/saya"
cp README.md LICENSE SECURITY.md "$WORK_DIR/saya-${VERSION}-${HOST}/"
COPYFILE_DISABLE=1 tar -czf "$ARCHIVE" -C "$WORK_DIR" "saya-${VERSION}-${HOST}"
python3 scripts/check-artifact-content.py archive "$ARCHIVE"
if command -v shasum >/dev/null 2>&1; then
    (cd "$OUTPUT_DIR" && shasum -a 256 "$(basename "$ARCHIVE")" > "$(basename "$ARCHIVE").sha256")
else
    (cd "$OUTPUT_DIR" && sha256sum "$(basename "$ARCHIVE")" > "$(basename "$ARCHIVE").sha256")
fi

if command -v shasum >/dev/null 2>&1; then
    (cd "$OUTPUT_DIR" && shasum -a 256 -c "$(basename "$ARCHIVE").sha256")
else
    (cd "$OUTPUT_DIR" && sha256sum -c "$(basename "$ARCHIVE").sha256")
fi

SMOKE_DIR="$WORK_DIR/smoke"
mkdir "$SMOKE_DIR"
tar -xzf "$ARCHIVE" -C "$SMOKE_DIR"
EXTRACTED="$SMOKE_DIR/saya-${VERSION}-${HOST}/saya"
"$EXTRACTED" --version >/dev/null
(
    cd "$SMOKE_DIR"
    set +e
    "$EXTRACTED" --non-interactive config doctor >/dev/null
    doctor_status=$?
    set -e
    if [ "$doctor_status" -ne 0 ] && [ "$doctor_status" -ne 3 ]; then
        echo "config doctor exited $doctor_status; expected 0 (configured) or 3 (nothing configured)" >&2
        exit 1
    fi
)

echo "archive: $ARCHIVE"
echo "checksum: ${ARCHIVE}.sha256"
echo "signing: external credential and release-plan gate; no signing performed"
