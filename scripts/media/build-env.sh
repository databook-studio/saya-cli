#!/usr/bin/env bash
# Build the isolated recording environment under <root> (default /tmp/saya-media):
#   <root>/home          fresh HOME with a config that points at OpenRouter
#   <root>/weather-cli   the throwaway project (one failing test)
#   demo database        the synthetic SQLite fixture; <root>/connections-demo.toml names it
# Usage: build-env.sh [root]   (env: MEDIA_SAYA_BIN, MEDIA_MODEL)
set -euo pipefail
root="${1:-/tmp/saya-media}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
bin="${MEDIA_SAYA_BIN:-saya}"
model="${MEDIA_MODEL:-openai/gpt-4.1-mini}"

rm -rf "$root/home"
mkdir -p "$root/home/.config/saya"
"$here/make-project.sh" "$root/weather-cli"

cat > "$root/home/.config/saya/config.toml" <<TOML
[ai]
provider = "openrouter"
model = "$model"

[ui]
theme = "dark"
TOML

# Build the demo database offline, then reuse its connections file.
env -i HOME="$root/home" PATH="$PATH" "$bin" demo --non-interactive >/dev/null
demo_dir="$(find "$root/home" -type d -name demo -path '*saya*' | head -1)"
cp "$demo_dir/connections.toml" "$root/connections-demo.toml"
# `open` shim: /chart writes its HTML file and asks the OS to open it; the
# recording must not launch a browser.
rm -rf "$root/analytics" "$root/tmp" "$root/bin"
mkdir -p "$root/bin" "$root/analytics" "$root/tmp"
printf '#!/bin/sh\nexit 0\n' > "$root/bin/open"
chmod +x "$root/bin/open"
echo "environment ready: $root"
