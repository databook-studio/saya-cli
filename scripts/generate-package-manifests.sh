#!/usr/bin/env bash
#
# Generate the winget and scoop manifests for a published saya-cli release.
#
# The Windows archive's checksum is read from the release's SHA256SUMS, so the
# manifests always match the exact published bytes. Nothing is submitted: the
# output is yours to review and send to the winget-pkgs repository and a scoop
# bucket (see RELEASING.md).
#
#   scripts/generate-package-manifests.sh 0.5.3 [OUT_DIR]     # default OUT_DIR: dist/package-manifests
#
# Output:
#   OUT_DIR/winget/manifests/d/DatabookStudio/Saya/<version>/*.yaml
#   OUT_DIR/scoop/saya.json
#
# SAYA_SUMS_FILE=<file> reads a local SHA256SUMS instead of downloading it.
set -euo pipefail

VERSION="${1:-}"
OUT="${2:-dist/package-manifests}"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] || {
  echo "usage: generate-package-manifests.sh <version> [out-dir]   (version like 0.5.3, no leading v)" >&2
  exit 1
}

REPO="databook-studio/saya-cli"
REL="https://github.com/${REPO}/releases/download/v${VERSION}"
TRIPLE="x86_64-pc-windows-msvc"
STAGE="saya-${VERSION}-${TRIPLE}"
ASSET="${STAGE}.zip"

SUMS="${SAYA_SUMS_FILE:-}"
FETCHED=""
trap '[ -z "$FETCHED" ] || rm -f -- "$FETCHED"' EXIT
if [ -z "$SUMS" ]; then
  FETCHED=$(mktemp)
  SUMS="$FETCHED"
  curl -fsSL "${REL}/SHA256SUMS" -o "$SUMS"
fi

HASH=$(awk -v f="$ASSET" '{ n = $2; sub(/^\*/, "", n) } n == f { print tolower($1); exit }' "$SUMS")
[ -n "$HASH" ] || { echo "no checksum for ${ASSET} in SHA256SUMS" >&2; exit 1; }
[[ "$HASH" =~ ^[0-9a-f]{64}$ ]] || { echo "checksum for ${ASSET} is not a SHA-256 digest: ${HASH}" >&2; exit 1; }
UPPER=$(printf '%s' "$HASH" | tr 'a-f' 'A-F')

# --- winget: a version, an installer and a default-locale manifest ---------
ID="DatabookStudio.Saya"
W="${OUT}/winget/manifests/d/DatabookStudio/Saya/${VERSION}"
mkdir -p "$W"

cat > "$W/${ID}.yaml" <<YAML
PackageIdentifier: ${ID}
PackageVersion: ${VERSION}
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.6.0
YAML

cat > "$W/${ID}.installer.yaml" <<YAML
PackageIdentifier: ${ID}
PackageVersion: ${VERSION}
InstallerLocale: en-US
MinimumOSVersion: 10.0.0.0
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
  - RelativeFilePath: ${STAGE}\\saya.exe
    PortableCommandAlias: saya
Installers:
  - Architecture: x64
    InstallerUrl: ${REL}/${ASSET}
    InstallerSha256: ${UPPER}
ManifestType: installer
ManifestVersion: 1.6.0
YAML

cat > "$W/${ID}.locale.en-US.yaml" <<YAML
PackageIdentifier: ${ID}
PackageVersion: ${VERSION}
PackageLocale: en-US
Publisher: Databook Studio
PublisherUrl: https://github.com/databook-studio
PublisherSupportUrl: https://github.com/${REPO}/issues
PackageName: SAYA CLI
PackageUrl: https://github.com/${REPO}
License: Apache-2.0
LicenseUrl: https://github.com/${REPO}/blob/v${VERSION}/LICENSE
ShortDescription: Database-aware terminal AI agent with schema discovery and read-only SQL.
Moniker: saya
Tags:
  - cli
  - database
  - sql
  - terminal
ReleaseNotesUrl: https://github.com/${REPO}/releases/tag/v${VERSION}
ManifestType: defaultLocale
ManifestVersion: 1.6.0
YAML

# --- scoop: one manifest for a bucket, with autoupdate from the sidecar ----
mkdir -p "${OUT}/scoop"
cat > "${OUT}/scoop/saya.json" <<JSON
{
    "version": "${VERSION}",
    "description": "Database-aware terminal AI agent with schema discovery and read-only SQL.",
    "homepage": "https://github.com/${REPO}",
    "license": "Apache-2.0",
    "architecture": {
        "64bit": {
            "url": "${REL}/${ASSET}",
            "hash": "${HASH}",
            "extract_dir": "${STAGE}"
        }
    },
    "bin": "saya.exe",
    "checkver": {
        "github": "https://github.com/${REPO}"
    },
    "autoupdate": {
        "architecture": {
            "64bit": {
                "url": "https://github.com/${REPO}/releases/download/v\$version/saya-\$version-${TRIPLE}.zip",
                "hash": {
                    "url": "\$url.sha256"
                },
                "extract_dir": "saya-\$version-${TRIPLE}"
            }
        }
    }
}
JSON

echo "winget manifests: $W"
echo "scoop manifest:   ${OUT}/scoop/saya.json"
echo "Review them, then submit them yourself (RELEASING.md); nothing was sent."
