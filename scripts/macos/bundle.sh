#!/usr/bin/env bash
# Build a minimal macOS .app bundle around the debug binary so the Dock shows
# "SimRack" and the app icon. M9 replaces this with the signed release bundle.
set -euo pipefail

profile="${1:-debug}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

target="${CARGO_TARGET_DIR:-target}/$profile"
exe="$target/simrack-desktop"
if [[ ! -x "$exe" ]]; then
    echo "missing $exe; run cargo build -p simrack-desktop first" >&2
    exit 1
fi

app="$target/SimRack.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$exe" "$app/Contents/MacOS/simrack-desktop"
cp "$root/apps/desktop/resources/AppIcon.icns" "$app/Contents/Resources/AppIcon.icns"
cp "$root/apps/desktop/resources/Info.plist" "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"

echo "$app"
