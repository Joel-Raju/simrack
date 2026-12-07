#!/usr/bin/env bash
set -euo pipefail

# Read-only fixture capture for the iOS adapter. Never boots or changes a device.
root="$(cd "$(dirname "$0")/.." && pwd)"
out="$root/crates/simrack-ios/tests/fixtures/simctl"
mkdir -p "$out"

{
  echo "date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "xcode: $(xcodebuild -version | tr '\n' ' ')"
  echo "simctl: $(xcrun simctl help 2>&1 | head -1)"
  echo "macOS: $(sw_vers -productVersion)"
  echo "arch: $(uname -m)"
} > "$out/VERSIONS.md"

for sub in devices runtimes devicetypes; do
  xcrun simctl list -j "$sub" \
    | perl -pe 'my $h = $ENV{HOME}; $h =~ s!/!\\/!g; s/\Q$h\E/<HOME>/g' \
    > "$out/$sub-typical.json"
done

echo "wrote fixtures to $out"
