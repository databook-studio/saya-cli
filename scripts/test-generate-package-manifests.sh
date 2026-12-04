#!/usr/bin/env bash
# Offline test for scripts/generate-package-manifests.sh: the checksums come
# from a local SHA256SUMS file, nothing is downloaded or submitted.
set -u
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SCRIPT="$ROOT/scripts/generate-package-manifests.sh"
WORK="$ROOT/target/tmp-manifests-$$"
PASSED=0
FAILED=0
mkdir -p "$WORK"
trap 'rm -rf "$WORK"' EXIT

ok() { PASSED=$((PASSED + 1)); }
bad() { FAILED=$((FAILED + 1)); echo "FAIL: $*" >&2; }
check() { local d="$1"; shift; if "$@" >/dev/null 2>&1; then ok; else bad "$d"; fi; }
has() { grep -qF -- "$2" "$1"; }

HASH="0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
UPPER="0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF"
cat > "$WORK/SHA256SUMS" <<SUMS
${HASH}  saya-0.7.1-x86_64-pc-windows-msvc.zip
aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  saya-0.7.1-x86_64-unknown-linux-gnu.tar.gz
SUMS
printf 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb  saya-0.7.2-x86_64-unknown-linux-gnu.tar.gz\n' > "$WORK/nowin"

gen() { # gen <out> <version> [sums]
    SAYA_SUMS_FILE="${3:-$WORK/SHA256SUMS}" bash "$SCRIPT" "$2" "$1" >"$WORK/last.out" 2>&1
}

OUT="$WORK/out"
gen "$OUT" 0.7.1
check "generation succeeds" [ "$?" -eq 0 ]
W="$OUT/winget/manifests/d/DatabookStudio/Saya/0.7.1"
for f in DatabookStudio.Saya.yaml DatabookStudio.Saya.installer.yaml DatabookStudio.Saya.locale.en-US.yaml; do
    check "winget writes $f" [ -s "$W/$f" ]
done
I="$W/DatabookStudio.Saya.installer.yaml"
check "winget installer names the version" has "$I" "PackageVersion: 0.7.1"
check "winget installer URL is the release zip" has "$I" "InstallerUrl: https://github.com/databook-studio/saya-cli/releases/download/v0.7.1/saya-0.7.1-x86_64-pc-windows-msvc.zip"
check "winget installer hash is upper-case SHA-256" has "$I" "InstallerSha256: $UPPER"
check "winget installer is a zip holding a portable exe" has "$I" "NestedInstallerType: portable"
check "winget nested path is inside the stage dir" has "$I" 'RelativeFilePath: saya-0.7.1-x86_64-pc-windows-msvc\saya.exe'
check "winget installs the saya command" has "$I" "PortableCommandAlias: saya"
check "winget is x64" has "$I" "Architecture: x64"
check "winget version file names the default locale" has "$W/DatabookStudio.Saya.yaml" "DefaultLocale: en-US"
check "winget locale carries the license" has "$W/DatabookStudio.Saya.locale.en-US.yaml" "License: Apache-2.0"
check "winget files agree on the identifier" sh -c "[ \"\$(grep -h '^PackageIdentifier:' '$W'/*.yaml | sort -u | wc -l)\" -eq 1 ]"
S="$OUT/scoop/saya.json"
check "scoop writes saya.json" [ -s "$S" ]
check "scoop manifest is valid JSON" python3 -m json.tool "$S"
pyget() { python3 -c "import json,sys; d=json.load(open('$S')); print(eval(sys.argv[1]))" "$1"; }
check "scoop version" [ "$(pyget "d['version']")" = 0.7.1 ]
check "scoop hash is the lower-case SHA-256" [ "$(pyget "d['architecture']['64bit']['hash']")" = "$HASH" ]
check "scoop url is the release zip" [ "$(pyget "d['architecture']['64bit']['url']")" = "https://github.com/databook-studio/saya-cli/releases/download/v0.7.1/saya-0.7.1-x86_64-pc-windows-msvc.zip" ]
check "scoop extracts the stage dir" [ "$(pyget "d['architecture']['64bit']['extract_dir']")" = saya-0.7.1-x86_64-pc-windows-msvc ]
check "scoop exposes saya.exe" [ "$(pyget "d['bin']")" = saya.exe ]
# shellcheck disable=SC2016 # literal scoop placeholders
check "scoop can autoupdate from the sidecar" [ "$(pyget "d['autoupdate']['architecture']['64bit']['hash']['url']")" = '$url.sha256' ]
# shellcheck disable=SC2016
check "scoop autoupdate extract_dir tracks the version" [ "$(pyget "d['autoupdate']['architecture']['64bit']['extract_dir']")" = 'saya-$version-x86_64-pc-windows-msvc' ]
check "no tool name leaks into the manifests" sh -c "! grep -rilE 'claude|codex|cursor|copilot' '$OUT'"

# Re-running replaces, not appends.
gen "$OUT" 0.7.1
check "regeneration succeeds" [ "$?" -eq 0 ]
check "regeneration keeps one version line" sh -c "[ \"\$(grep -c '^PackageVersion:' '$I')\" -eq 1 ]"

# Failure modes write nothing.
gen "$WORK/nowin-out" 0.7.2 "$WORK/nowin"
check "missing Windows checksum fails" [ "$?" -ne 0 ]
check "missing checksum is named" has "$WORK/last.out" "saya-0.7.2-x86_64-pc-windows-msvc.zip"
check "missing checksum writes nothing" [ ! -e "$WORK/nowin-out" ]
for v in "" 1.2 v1.2.3 1.2.3/../x "1.2.3 4"; do
    gen "$WORK/badver-out" "$v"
    check "version '$v' is refused" [ "$?" -ne 0 ]
done
check "bad version writes nothing" [ ! -e "$WORK/badver-out" ]
printf 'nothex  saya-0.7.3-x86_64-pc-windows-msvc.zip\n' > "$WORK/badhash"
gen "$WORK/badhash-out" 0.7.3 "$WORK/badhash"
check "malformed checksum fails" [ "$?" -ne 0 ]
check "malformed checksum writes nothing" [ ! -e "$WORK/badhash-out" ]

# Static policy: generating manifests never submits anything.
check "script never pushes or opens PRs" sh -c "! grep -v '^ *#' '$SCRIPT' | grep -Eq 'git push|gh pr|gh repo'"

echo "generate-package-manifests tests: $PASSED passed, $FAILED failed"
[ "$FAILED" -eq 0 ]
