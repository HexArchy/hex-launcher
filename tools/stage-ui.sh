#!/usr/bin/env bash
# Hex Launcher: copy the UI into target/ui-dist for bundling, WITHOUT the design-time files that hold personal data
# (mock-real.json is a dump of a real library, mock-local.js points at art on the developer's disk). Same rule as stage-ui.ps1.
# Portable (macOS BSD tools and GNU): no `install -D`, which BSD install lacks; an empty stage would ship an app whose
# window says "asset not found: index.html".
# Usage: tools/stage-ui.sh [extra tauri config json]   (writes target/ci-config.json pointing frontendDist at the stage)
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
src="$root/crates/hex-app/ui"
dst="$root/target/ui-dist"
rm -rf "$dst"
mkdir -p "$dst"
cp -R "$src/." "$dst/"
find "$dst" -type f \( -name mock-real.json -o -name mock-local.js \) -delete
[ -f "$dst/index.html" ] || { echo "stage-ui: $dst/index.html missing" >&2; exit 1; }
extra=${1:-}
if [ -n "$extra" ]; then
  printf '%s\n' "$extra" > "$root/target/ci-config.json"
else
  printf '%s\n' '{"build":{"frontendDist":"../../target/ui-dist"}}' > "$root/target/ci-config.json"
fi
echo "staged $(find "$dst" -type f | wc -l | tr -d ' ') files into $dst"
