#!/usr/bin/env bash
set -euo pipefail

direction="${1:-right}"
mode="${2:-menu}"
device="${3:-}"

case "$direction" in
  left) label="Rotate Left"; keycode=123 ;;
  right) label="Rotate Right"; keycode=124 ;;
  *)
    echo "usage: $0 [left|right] [menu|keys] [device-name]" >&2
    exit 2
    ;;
esac

case "$mode" in
  menu|keys) ;;
  *)
    echo "usage: $0 [left|right] [menu|keys] [device-name]" >&2
    exit 2
    ;;
esac

if [ -n "$device" ]; then
  case "$device" in
    *[\"\\]*|*$'\n'*)
      echo "device name contains characters that are unsafe for AppleScript" >&2
      exit 2
      ;;
  esac
fi

if pgrep -x DeviceHub >/dev/null 2>&1; then
  process="DeviceHub"
  app="DeviceHub"
elif pgrep -x Simulator >/dev/null 2>&1; then
  process="Simulator"
  app="Simulator"
else
  echo "DeviceHub (or older Simulator) is not running. Open it first:" >&2
  echo "  open -a DeviceHub" >&2
  exit 3
fi

enabled="$(osascript -e 'tell application "System Events" to get UI elements enabled' 2>/dev/null || echo error)"
if [ "$enabled" != "true" ]; then
  echo "Accessibility is not granted (System Events reports: $enabled)." >&2
  echo "Grant it in System Settings > Privacy & Security > Accessibility, then retry." >&2
  exit 4
fi

now_ms() {
  perl -MTime::HiRes=time -e 'printf "%.0f", time*1000'
}

start="$(now_ms)"

if [ "$mode" = "menu" ]; then
  osascript <<EOF
tell application "System Events"
  tell process "$process"
    if "$device" is not "" then
      set targetWindow to first window whose name contains "$device"
      perform action "AXRaise" of targetWindow
    end if
    try
      click menu item "$label" of menu "Device" of menu bar item "Device" of menu bar 1
    on error firstError
      try
        click menu item "$label" of menu "Device" of menu bar item "$process" of menu bar 1
      on error
        error "DeviceHub Device menu not found. Try keys mode or inspect the menus. " & firstError
      end try
    end try
  end tell
end tell
EOF
else
  osascript <<EOF
tell application "$app" to activate
tell application "System Events"
  tell process "$process"
    if "$device" is not "" then
      set targetWindow to first window whose name contains "$device"
      perform action "AXRaise" of targetWindow
    end if
    key code $keycode using command down
  end tell
end tell
EOF
fi

end="$(now_ms)"
echo "elapsed_ms=$((end - start))"
