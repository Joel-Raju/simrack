#!/usr/bin/env bash
# Build a universal macOS app bundle and a drag-to-Applications DMG.
#
# Env:
#   SIMRACK_VERSION                  default: workspace Cargo version
#   SIMRACK_ARCHS                    default: aarch64-apple-darwin x86_64-apple-darwin
#   APPLE_SIGNING_IDENTITY           optional Developer ID Application identity
#   APPLE_API_KEY, APPLE_API_KEY_ID,
#   APPLE_API_ISSUER                 optional App Store Connect API key for notarization
#   APPLE_ID, APPLE_TEAM_ID,
#   APPLE_APP_PASSWORD               legacy Apple ID notarization fallback
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

version="${SIMRACK_VERSION:-$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)}"
version="${version#v}"
build_number="${GITHUB_RUN_NUMBER:-1}"
if [[ -z "$version" ]]; then
  echo "could not read the workspace version from Cargo.toml" >&2
  exit 1
fi

if [[ -n "${SIMRACK_ARCHS:-}" ]]; then
  read -r -a archs <<< "$SIMRACK_ARCHS"
else
  archs=(aarch64-apple-darwin x86_64-apple-darwin)
fi

desktop_bins=()
cli_bins=()
for arch in "${archs[@]}"; do
  echo "building $arch"
  cargo build --release --target "$arch" -p simrack-desktop -p simrack-cli
  desktop_bins+=("target/$arch/release/simrack-desktop")
  cli_bins+=("target/$arch/release/simrack")
done

dist="$root/dist"
app="$dist/SimRack.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/licenses"

if [[ ${#desktop_bins[@]} -eq 1 ]]; then
  cp "${desktop_bins[0]}" "$app/Contents/MacOS/simrack-desktop"
  cp "${cli_bins[0]}" "$app/Contents/MacOS/simrack"
else
  lipo -create "${desktop_bins[@]}" -output "$app/Contents/MacOS/simrack-desktop"
  lipo -create "${cli_bins[@]}" -output "$app/Contents/MacOS/simrack"
fi
chmod +x "$app/Contents/MacOS/simrack-desktop" "$app/Contents/MacOS/simrack"

cp "$root/apps/desktop/resources/Info.plist" "$app/Contents/Info.plist"
cp "$root/apps/desktop/resources/AppIcon.icns" "$app/Contents/Resources/AppIcon.icns"
cp -R "$root/apps/desktop/resources/licenses/." "$app/Contents/Resources/licenses/"
plutil -replace CFBundleShortVersionString -string "$version" "$app/Contents/Info.plist"
plutil -replace CFBundleVersion -string "$build_number" "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"

if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  echo "signing with $APPLE_SIGNING_IDENTITY"
  codesign --force --options runtime --timestamp --sign "$APPLE_SIGNING_IDENTITY" \
    "$app/Contents/MacOS/simrack"
  codesign --force --options runtime --timestamp --sign "$APPLE_SIGNING_IDENTITY" \
    --entitlements "$root/apps/desktop/resources/SimRack.entitlements" \
    "$app"
  codesign --verify --deep --strict --verbose=2 "$app"
else
  echo "warning: building without a Developer ID signature" >&2
fi

staging="$dist/dmg"
dmg="$dist/SimRack-$version.dmg"
rm -rf "$staging" "$dmg" "$dmg.sha256"
mkdir -p "$staging"
cp -R "$app" "$staging/SimRack.app"
ln -s /Applications "$staging/Applications"

hdiutil create -volname "SimRack $version" -srcfolder "$staging" -ov -format UDZO "$dmg"
hdiutil verify "$dmg"

if [[ -n "${APPLE_API_KEY:-}" && -n "${APPLE_API_KEY_ID:-}" ]]; then
  if [[ -z "${APPLE_SIGNING_IDENTITY:-}" ]]; then
    echo "notarization requires APPLE_SIGNING_IDENTITY" >&2
    exit 1
  fi
  echo "submitting $dmg for notarization with App Store Connect API key"
  notary_args=(--key "$APPLE_API_KEY" --key-id "$APPLE_API_KEY_ID")
  if [[ -n "${APPLE_API_ISSUER:-}" ]]; then
    notary_args+=(--issuer "$APPLE_API_ISSUER")
  fi
  xcrun notarytool submit "$dmg" "${notary_args[@]}" --wait
  xcrun stapler staple "$dmg"
  xcrun stapler validate "$dmg"
  spctl -a -vv "$app"
elif [[ -n "${APPLE_ID:-}" && -n "${APPLE_TEAM_ID:-}" && -n "${APPLE_APP_PASSWORD:-}" ]]; then
  if [[ -z "${APPLE_SIGNING_IDENTITY:-}" ]]; then
    echo "notarization requires APPLE_SIGNING_IDENTITY" >&2
    exit 1
  fi
  echo "submitting $dmg for notarization with Apple ID"
  xcrun notarytool submit "$dmg" \
    --apple-id "$APPLE_ID" \
    --team-id "$APPLE_TEAM_ID" \
    --password "$APPLE_APP_PASSWORD" \
    --wait
  xcrun stapler staple "$dmg"
  xcrun stapler validate "$dmg"
  spctl -a -vv "$app"
else
  echo "warning: not notarized; add APPLE_API_KEY_P8_BASE64, APPLE_API_KEY_ID and APPLE_API_ISSUER" >&2
fi

(cd "$dist" && shasum -a 256 "SimRack-$version.dmg" > "SimRack-$version.dmg.sha256")
echo "$dmg"
