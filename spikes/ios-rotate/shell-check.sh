#!/usr/bin/env bash
set -u

udid="${1:-}"
if [ -z "$udid" ]; then
  udid="$(xcrun simctl list devices 2>/dev/null | sed -nE 's/.*\(([0-9A-Fa-f-]+)\) \(Booted\).*/\1/p' | head -1)"
fi

case "$udid" in
  *[!0-9A-Fa-f-]*|"")
    echo "usage: $0 <booted-udid>" >&2
    exit 2
    ;;
esac

echo "device: $udid"
echo "--- simctl rotate support ---"
if xcrun simctl help 2>&1 | grep -qi rotate; then
  xcrun simctl help 2>&1 | grep -i rotate
else
  echo "none"
fi

echo "--- sh ---"
xcrun simctl spawn "$udid" sh -c 'echo ok' 2>&1 || true
echo "--- /bin/sh ---"
xcrun simctl spawn "$udid" /bin/sh -c 'echo ok' 2>&1 || true

echo "--- device PATH: launchctl ---"
xcrun simctl spawn "$udid" launchctl print system 2>&1 | head -8 || true

echo "--- standalone host path is not a simulator shell ---"
xcrun simctl spawn -s "$udid" /bin/ls / 2>&1 | head -8 || true
