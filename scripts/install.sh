#!/bin/sh
# Install a prebuilt Saya release for macOS or Linux (x86_64, arm64).
#
#   curl -fsSL https://raw.githubusercontent.com/databook-studio/saya-cli/<tag>/scripts/install.sh | sh
#   sh install.sh [--version X.Y.Z] [--dir DIR]
#
# The archive is checked against the release's SHA256SUMS before it is
# unpacked; any mismatch stops the install with nothing written. The binary goes
# to $SAYA_INSTALL_DIR (default ~/.local/bin). The script never uses sudo and
# never edits a shell profile: it prints the PATH line to add instead.
#
# Linux gets the glibc build by default. SAYA_LIBC=musl picks the static musl
# build instead (SAYA_LIBC=gnu forces glibc); with neither set, musl is chosen
# when the machine has no glibc (Alpine) or one older than GLIBC_MIN.
#
# Test seams: SAYA_RELEASE_BASE_URL (directory holding the release files),
# SAYA_INSTALL_OS and SAYA_INSTALL_ARCH (replace `uname -s` / `uname -m`),
# SAYA_INSTALL_GLIBC (a glibc version, or "none", instead of asking `ldd`).
set -eu

REPO="databook-studio/saya-cli"
SUPPORTED="aarch64-apple-darwin x86_64-apple-darwin x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-unknown-linux-musl aarch64-unknown-linux-musl"
# The oldest glibc the glibc release build runs on (it is built on Ubuntu 24.04).
GLIBC_MIN="2.39"

# True when glibc version $1 is older than $2 (both MAJOR.MINOR).
glibc_older() {
    a_major="${1%%.*}"; a_minor="${1#*.}"; a_minor="${a_minor%%.*}"
    b_major="${2%%.*}"; b_minor="${2#*.}"
    [ "$a_major" -lt "$b_major" ] || { [ "$a_major" -eq "$b_major" ] && [ "$a_minor" -lt "$b_minor" ]; }
}

# Prints the glibc version, "none" for a musl system, or nothing when unknown.
detect_glibc() {
    if [ -n "${SAYA_INSTALL_GLIBC:-}" ]; then
        printf '%s\n' "$SAYA_INSTALL_GLIBC"
        return
    fi
    command -v ldd >/dev/null 2>&1 || return 0
    ldd_out="$(ldd --version 2>&1 | head -n 1)" || true
    case "$ldd_out" in
        *musl*) echo none ;;
        *[Gg][Nn][Uu]*|*[Gg][Ll][Ii][Bb][Cc]*) printf '%s\n' "${ldd_out##* }" ;;
    esac
}

# Prints "gnu" or "musl" for this Linux machine.
choose_libc() {
    if [ -n "${SAYA_LIBC:-}" ]; then
        echo "$SAYA_LIBC"
        return
    fi
    glibc="$(detect_glibc)"
    case "$glibc" in
        none) echo musl ;;
        *[!0-9.]*) echo gnu ;;
        [0-9]*.[0-9]*) if glibc_older "$glibc" "$GLIBC_MIN"; then echo musl; else echo gnu; fi ;;
        *) echo gnu ;;
    esac
}

die() {
    echo "install.sh: $*" >&2
    exit 1
}

usage() {
    echo "usage: install.sh [--version X.Y.Z] [--dir DIR]"
    echo "  --version  release to install (default: the latest release)"
    echo "  --dir      install directory (default: \$SAYA_INSTALL_DIR or ~/.local/bin)"
}

VERSION="${SAYA_VERSION:-}"
DEST="${SAYA_INSTALL_DIR:-}"
while [ "$#" -gt 0 ]; do
    case "$1" in
        --version) [ "$#" -ge 2 ] || die "--version needs a value"; VERSION="$2"; shift 2 ;;
        --dir) [ "$#" -ge 2 ] || die "--dir needs a value"; DEST="$2"; shift 2 ;;
        -h | --help) usage; exit 0 ;;
        *) usage >&2; die "unknown argument: $1" ;;
    esac
done
VERSION="${VERSION#v}"

case "${SAYA_LIBC:-}" in
    "" | gnu | musl) ;;
    *) die "SAYA_LIBC must be gnu or musl (got: $SAYA_LIBC)" ;;
esac

OS="${SAYA_INSTALL_OS:-$(uname -s)}"
ARCH="${SAYA_INSTALL_ARCH:-$(uname -m)}"
case "$OS" in
    Darwin) os_part="apple-darwin" ;;
    Linux) os_part="unknown-linux-$(choose_libc)" ;;
    MINGW* | MSYS* | CYGWIN*) die "on Windows use scripts/install.ps1 (PowerShell) instead" ;;
    *) die "unsupported operating system: $OS (supported targets: $SUPPORTED)" ;;
esac
case "$ARCH" in
    x86_64 | amd64) arch_part="x86_64" ;;
    arm64 | aarch64) arch_part="aarch64" ;;
    *) die "unsupported architecture: $ARCH (supported targets: $SUPPORTED)" ;;
esac
TRIPLE="$arch_part-$os_part"
case " $SUPPORTED " in
    *" $TRIPLE "*) ;;
    *) die "no prebuilt release for $TRIPLE (supported targets: $SUPPORTED)" ;;
esac

if [ -z "$DEST" ]; then
    [ -n "${HOME:-}" ] || die "HOME is not set; pass --dir or set SAYA_INSTALL_DIR"
    DEST="$HOME/.local/bin"
fi

if [ -n "${SAYA_RELEASE_BASE_URL:-}" ]; then
    BASE="${SAYA_RELEASE_BASE_URL%/}"
elif [ -n "$VERSION" ]; then
    BASE="https://github.com/$REPO/releases/download/v$VERSION"
else
    BASE="https://github.com/$REPO/releases/latest/download"
fi

if command -v curl >/dev/null 2>&1; then
    fetch() { curl -fsSL --proto '=https,file' -o "$2" "$1"; }
elif command -v wget >/dev/null 2>&1; then
    fetch() { wget -q -O "$2" "$1"; }
else
    die "neither curl nor wget is installed; install one of them and retry"
fi

if command -v sha256sum >/dev/null 2>&1; then
    hash_of() { sha256sum "$1" | cut -d ' ' -f 1; }
elif command -v shasum >/dev/null 2>&1; then
    hash_of() { shasum -a 256 "$1" | cut -d ' ' -f 1; }
elif command -v openssl >/dev/null 2>&1; then
    hash_of() { openssl dgst -sha256 "$1" | sed 's/^.*= *//'; }
else
    die "no SHA-256 tool found (sha256sum, shasum or openssl)"
fi

TMP="$(mktemp -d "${TMPDIR:-/tmp}/saya-install.XXXXXX")" || die "cannot create a temporary directory"
trap 'rm -rf "$TMP"' EXIT INT TERM

fetch "$BASE/SHA256SUMS" "$TMP/SHA256SUMS" || die "could not download $BASE/SHA256SUMS"

# One manifest line names the asset; a pinned version is matched exactly, the
# latest release by its target triple.
if [ -n "$VERSION" ]; then
    ASSET="saya-$VERSION-$TRIPLE.tar.gz"
else
    ASSET="$(awk -v suffix="-$TRIPLE.tar.gz" '
        { name = $2; sub(/^\*/, "", name) }
        name ~ /^saya-[0-9][^\/]*$/ && substr(name, length(name) - length(suffix) + 1) == suffix { print name; exit }
    ' "$TMP/SHA256SUMS")"
    [ -n "$ASSET" ] || die "release has no archive for $TRIPLE"
fi
EXPECTED="$(awk -v name="$ASSET" '{ n = $2; sub(/^\*/, "", n) } n == name { print $1; exit }' "$TMP/SHA256SUMS")"
[ -n "$EXPECTED" ] || die "SHA256SUMS has no entry for $ASSET (is version ${VERSION:-latest} published for $TRIPLE?)"

fetch "$BASE/$ASSET" "$TMP/$ASSET" || die "could not download $BASE/$ASSET"
ACTUAL="$(hash_of "$TMP/$ASSET")"
[ "$ACTUAL" = "$EXPECTED" ] || die "checksum mismatch for $ASSET (expected $EXPECTED, got $ACTUAL); nothing was installed"

# Refuse archives whose entries could land outside the extraction directory.
tar -tzf "$TMP/$ASSET" >"$TMP/entries" || die "$ASSET is not a readable archive"
if grep -qE '^/|(^|/)\.\.(/|$)' "$TMP/entries"; then
    die "$ASSET contains unsafe paths; nothing was installed"
fi
mkdir "$TMP/unpack"
tar -xzf "$TMP/$ASSET" -C "$TMP/unpack" || die "could not unpack $ASSET"
STAGE="${ASSET%.tar.gz}"
# cp follows links, so a symlinked stage directory or binary could copy a file
# from anywhere: only a regular file is installed.
[ -e "$TMP/unpack/$STAGE/saya" ] || [ -L "$TMP/unpack/$STAGE/saya" ] || die "$ASSET does not contain $STAGE/saya"
if [ -L "$TMP/unpack/$STAGE" ] || [ -L "$TMP/unpack/$STAGE/saya" ] || [ ! -f "$TMP/unpack/$STAGE/saya" ]; then
    die "$STAGE/saya in $ASSET is not a regular file; nothing was installed"
fi

mkdir -p "$DEST" || die "cannot create $DEST"
cp "$TMP/unpack/$STAGE/saya" "$DEST/.saya.new.$$" || die "cannot write to $DEST"
chmod 755 "$DEST/.saya.new.$$"
mv -f "$DEST/.saya.new.$$" "$DEST/saya"

echo "Installed ${ASSET%-"$TRIPLE".tar.gz} ($TRIPLE), checksum verified."
echo "  wrote: $DEST/saya"
case ":${PATH:-}:" in
    *":$DEST:"*) ;;
    *)
        echo "$DEST is not on your PATH. Add this line to your shell profile:"
        echo "  export PATH=\"$DEST:\$PATH\""
        ;;
esac
