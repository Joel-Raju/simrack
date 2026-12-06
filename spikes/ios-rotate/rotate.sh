#!/usr/bin/env bash
set -euo pipefail

direction="${1:-right}"
mode="${2:-menu}"

case "$direction" in
  left) label="Rotate Left"; keycode=123 ;;
  right) label="Rotate Right"; keycode=124 ;;
  *)
    echo "usage: $0 [left|right] [menu|keys]" >&2
    exit 2
    ;;
esac

case "$mode" in
  menu|keys) ;;
  *)
    echo "usage: $0 [left|right] [menu|keys]" >&2
    exit 2
    ;;
esac

if ! pgrep -x Simulator >/dev/null 2>&1; then
  echo "Simulator.app is not running. Install/open Simulator first." >&2
  exit 3
fi

enabled="$(osascript -e 'tell application "System Events" to get UI elements enabled' 2>/dev/null || echo error)"
if [ "$enabled" != "true" ]; then
  echo "Accessibility is not granted (System Events reports: $enabled)." >&2
  echo "Grant it in System Settings > Privacy & Security > Accessibility, then retry." >&2
  exit 4
fi

if [ "$mode" = "menu" ]; then
  osascript <<EOF
tell application "System Events"
  tell process "Simulator"
    click menu item "$label" of menu "Device" of menu bar item "Device" of menu bar 1
  end tell
end tell
EOF
else
  osascript <<EOF
tell application "Simulator" to activate
tell application "System Events" to key code $keycode using command down
EOF
fi
