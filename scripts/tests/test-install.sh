#!/usr/bin/env bash
# Runs scripts/install.sh against a local fake release (file:// URLs under
# ./target/tmp-install-*). No network, no real release.
set -u
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
INSTALL="$ROOT/scripts/install.sh"
WORK="$ROOT/target/tmp-install-$$"
FAILED=0
PASSED=0
mkdir -p "$WORK"
trap 'rm -rf "$WORK"' EXIT

ok() { PASSED=$((PASSED + 1)); }
bad() { FAILED=$((FAILED + 1)); echo "FAIL: $*" >&2; }
check() { # check <description> <command...>
    local desc="$1"; shift
    if "$@" >/dev/null 2>&1; then ok; else bad "$desc"; fi
}
not() { ! "$@"; }
contains() { grep -qF -- "$2" "$1"; }

make_release() { # make_release <name> [builder flags...]
    local name="$1"; shift
    python3 "$ROOT/scripts/tests/install_fake_release.py" "$WORK/$name" "$@"
}

# run_install <case> <os> <arch> [args...] : sets RC, OUT, HOME_DIR, DEST
run_install() {
    local case="$1" os="$2" arch="$3"; shift 3
    HOME_DIR="$WORK/$case-home"
    DEST="$HOME_DIR/.local/bin"
    mkdir -p "$HOME_DIR"
    OUT="$WORK/$case.out"
    env -u SAYA_INSTALL_DIR HOME="$HOME_DIR" PATH="${RUN_PATH:-$PATH}" \
        SAYA_INSTALL_OS="$os" SAYA_INSTALL_ARCH="$arch" \
        SAYA_RELEASE_BASE_URL="file://$WORK/${RELEASE:-good}" \
        sh "$INSTALL" "$@" >"$OUT" 2>&1
    RC=$?
}
no_profiles() { ! find "$1" -mindepth 1 -maxdepth 1 \( -name '.*profile' -o -name '.*rc' \) | grep -q .; }
empty_home() { [ -z "$(find "$1" -mindepth 1 -maxdepth 1 ! -name '*.out' 2>/dev/null)" ]; }

make_release good
make_release bad --tamper
make_release nosums --no-sums-entries
make_release slip --traversal
make_release link --symlink

# Good installs on every unix platform.
for spec in "Linux x86_64" "Linux aarch64" "Darwin arm64" "Darwin x86_64"; do
    read -r os arch <<<"$spec"
    c="good-$os-$arch"
    RELEASE=good run_install "$c" "$os" "$arch"
    check "$c exits 0" [ "$RC" -eq 0 ]
    check "$c installs executable saya" [ -x "$DEST/saya" ]
    check "$c binary runs" sh -c "[ \"\$('$DEST/saya')\" = 'saya fake 0.9.9' ]"
    check "$c prints installed path" contains "$OUT" "$DEST/saya"
    check "$c prints PATH line" contains "$OUT" "export PATH=\"$DEST:\$PATH\""
    check "$c leaves no profile edits" no_profiles "$HOME_DIR"
    check "$c leaves no temp files in dest" sh -c "[ \"\$(ls -A '$DEST')\" = saya ]"
done

# libc choice on Linux: glibc builds by default, musl when asked (SAYA_LIBC) or
# when this machine's glibc is older than the one the glibc build needs.
installed_triple() { sed -n 's/^Installed .* (\(.*\)), checksum verified\.$/\1/p' "$OUT"; }
libc_case() { # libc_case <case> <arch> <expected triple> [VAR=value...]
    local c="$1" arch="$2" want="$3"; shift 3
    HOME_DIR="$WORK/$c-home"; DEST="$HOME_DIR/.local/bin"; mkdir -p "$HOME_DIR"
    OUT="$WORK/$c.out"
    env -u SAYA_INSTALL_DIR -u SAYA_LIBC -u SAYA_INSTALL_GLIBC HOME="$HOME_DIR" \
        SAYA_INSTALL_OS=Linux SAYA_INSTALL_ARCH="$arch" \
        SAYA_RELEASE_BASE_URL="file://$WORK/good" "$@" sh "$INSTALL" >"$OUT" 2>&1
    RC=$?
    check "$c exits 0" [ "$RC" -eq 0 ]
    check "$c installs $want" [ "$(installed_triple)" = "$want" ]
}
libc_case libc-default x86_64 x86_64-unknown-linux-gnu
libc_case libc-musl-x86 x86_64 x86_64-unknown-linux-musl SAYA_LIBC=musl
libc_case libc-musl-arm aarch64 aarch64-unknown-linux-musl SAYA_LIBC=musl
libc_case libc-old x86_64 x86_64-unknown-linux-musl SAYA_INSTALL_GLIBC=2.31
libc_case libc-old-arm aarch64 aarch64-unknown-linux-musl SAYA_INSTALL_GLIBC=2.35
libc_case libc-minor-numeric x86_64 x86_64-unknown-linux-musl SAYA_INSTALL_GLIBC=2.9
libc_case libc-none x86_64 x86_64-unknown-linux-musl SAYA_INSTALL_GLIBC=none
libc_case libc-exact x86_64 x86_64-unknown-linux-gnu SAYA_INSTALL_GLIBC=2.39
libc_case libc-newer x86_64 x86_64-unknown-linux-gnu SAYA_INSTALL_GLIBC=2.41
libc_case libc-major x86_64 x86_64-unknown-linux-gnu SAYA_INSTALL_GLIBC=3.0
libc_case libc-gnu-wins x86_64 x86_64-unknown-linux-gnu SAYA_INSTALL_GLIBC=2.31 SAYA_LIBC=gnu
libc_case libc-musl-wins x86_64 x86_64-unknown-linux-musl SAYA_INSTALL_GLIBC=2.41 SAYA_LIBC=musl
libc_case libc-junk-glibc x86_64 x86_64-unknown-linux-gnu SAYA_INSTALL_GLIBC=weird
RELEASE=good SAYA_LIBC=bogus run_install libc-bogus Linux x86_64
check "unknown SAYA_LIBC refuses" [ "$RC" -ne 0 ]
check "unknown SAYA_LIBC names the choices" contains "$OUT" "SAYA_LIBC must be gnu or musl"
check "unknown SAYA_LIBC writes nothing" empty_home "$HOME_DIR"
RELEASE=good SAYA_LIBC=musl run_install libc-mac Darwin arm64
check "SAYA_LIBC is ignored on macOS" [ "$(installed_triple)" = aarch64-apple-darwin ]

# Pinned version, install dir override, PATH already holding the dir.
RELEASE=good run_install pinned Linux x86_64 --version 0.9.9
check "pinned version installs" [ "$RC" -eq 0 ]
RELEASE=good run_install wrongver Linux x86_64 --version 1.2.3
check "unlisted version refuses" [ "$RC" -ne 0 ]
check "unlisted version names the version" contains "$OUT" "1.2.3"
check "unlisted version writes nothing" empty_home "$HOME_DIR"
CUSTOM="$WORK/custom-dir"
SAYA_INSTALL_DIR="$CUSTOM" HOME="$WORK/custom-home" SAYA_INSTALL_OS=Linux SAYA_INSTALL_ARCH=x86_64 \
    SAYA_RELEASE_BASE_URL="file://$WORK/good" PATH="$CUSTOM:$PATH" sh "$INSTALL" >"$WORK/custom.out" 2>&1
check "SAYA_INSTALL_DIR is honoured" [ -x "$CUSTOM/saya" ]
check "no PATH hint when dir is on PATH" sh -c "! grep -q 'export PATH' '$WORK/custom.out'"

# Reinstall replaces the binary.
RELEASE=good run_install again Linux x86_64
RELEASE=good run_install again Linux x86_64
check "reinstall succeeds" [ "$RC" -eq 0 ]

# Bad checksum: refuse, write nothing, keep an existing install.
RELEASE=bad run_install badsum Linux x86_64
check "bad checksum exits non-zero" [ "$RC" -ne 0 ]
check "bad checksum says so" contains "$OUT" "checksum"
check "bad checksum writes nothing" empty_home "$HOME_DIR"
mkdir -p "$WORK/keep-home/.local/bin"; echo old > "$WORK/keep-home/.local/bin/saya"
env HOME="$WORK/keep-home" SAYA_INSTALL_OS=Linux SAYA_INSTALL_ARCH=x86_64 \
    SAYA_RELEASE_BASE_URL="file://$WORK/bad" sh "$INSTALL" >/dev/null 2>&1
check "bad checksum keeps the old binary" sh -c "[ \"\$(cat '$WORK/keep-home/.local/bin/saya')\" = old ]"

# Missing manifest entry fails closed.
RELEASE=nosums run_install nosums Linux x86_64
check "no manifest entry refuses" [ "$RC" -ne 0 ]
check "no manifest entry writes nothing" empty_home "$HOME_DIR"

# Archive that escapes the extraction directory is refused.
RELEASE=slip run_install slip Linux x86_64
check "path traversal refuses" [ "$RC" -ne 0 ]
check "path traversal is named as unsafe" contains "$OUT" "unsafe paths"
check "path traversal writes nothing" empty_home "$HOME_DIR"
check "path traversal escapes nowhere" sh -c "[ ! -e '$WORK/escaped-by-archive' ]"

# A symlinked saya entry would make cp copy whatever it points at: refused.
RELEASE=link run_install link Linux x86_64
check "symlinked binary refuses" [ "$RC" -ne 0 ]
check "symlinked binary is named" contains "$OUT" "not a regular file"
check "symlinked binary writes nothing" empty_home "$HOME_DIR"

# Unknown platforms.
RELEASE=good run_install freebsd FreeBSD amd64
check "unknown os refuses" [ "$RC" -ne 0 ]
check "unknown os lists support" contains "$OUT" "x86_64-unknown-linux-gnu"
check "unknown os lists musl support" contains "$OUT" "aarch64-unknown-linux-musl"
check "unknown os writes nothing" empty_home "$HOME_DIR"
RELEASE=good run_install riscv Linux riscv64
check "unknown arch refuses" [ "$RC" -ne 0 ]
check "unknown arch writes nothing" empty_home "$HOME_DIR"
RELEASE=good run_install win MINGW64_NT x86_64
check "windows shell points at install.ps1" contains "$OUT" "install.ps1"
check "windows shell writes nothing" empty_home "$HOME_DIR"

# Downloader selection.
# gzip is listed because GNU tar execs it for -z; a PATH without it cannot
# unpack the fake release, which would mask what the wget case is testing.
TOOLS="$WORK/tools"; mkdir -p "$TOOLS"
for t in sh uname tar mktemp mkdir cp mv chmod rm cat sed awk grep tr head cut dirname basename sort find wc ls sha256sum shasum openssl od gzip; do
    p="$(command -v "$t" 2>/dev/null)" && [ -n "$p" ] && ln -sf "$p" "$TOOLS/$t"
done
RUN_PATH="$TOOLS" RELEASE=good run_install nodl Linux x86_64
check "no curl or wget refuses" [ "$RC" -ne 0 ]
check "no curl or wget names both" sh -c "grep -q curl '$OUT' && grep -q wget '$OUT'"
check "no curl or wget writes nothing" empty_home "$HOME_DIR"
cat > "$TOOLS/wget" <<'SH'
#!/bin/sh
# Fake wget: -q -O <out> <url>, copying from the file:// URL.
out=""; url=""
while [ $# -gt 0 ]; do case "$1" in -O) out="$2"; shift 2;; -*) shift;; *) url="$1"; shift;; esac; done
cp "${url#file://}" "$out"
SH
chmod +x "$TOOLS/wget"
RUN_PATH="$TOOLS" RELEASE=good run_install wgetonly Linux x86_64
check "wget fallback installs" [ -x "$DEST/saya" ]

# Static policy: never sudo, never touch shell profiles.
code_has() { grep -v '^ *#' "$INSTALL" | grep -Eq "$1"; }
check "script never calls sudo" not code_has '(^|[^a-z])sudo( |$)'
check "script never names a shell profile" not code_has '\.(bashrc|zshrc|profile|zprofile|bash_profile)'

echo "install.sh tests: $PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
