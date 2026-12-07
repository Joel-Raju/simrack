# iOS rotation, shell and Apple Events spike (M0-07)

Throwaway spike. Not shipped. It answers three questions:

1. Does iOS rotation work through public automation?
2. Is there an interactive shell in the simulator?
3. What do Apple Events require for a signed build?

## Current environment findings (2026-12-06)

- Xcode 27.2 (27B52), iOS 26.2 runtime.
- `simctl` has **no orientation/rotate command**.
- **DeviceHub** is the Xcode 27 replacement for Simulator.app:
  `/Applications/Xcode.app/Contents/Applications/DeviceHub.app`, process
  `DeviceHub`, bundle `com.apple.dt.Devices`. `open -a DeviceHub` works.
- `System Events` Accessibility is **true** after the human granted OpenCode
  permission. Before the grant, UI scripting failed with `-1728` / `-1719`.
  The responsible app is `/Applications/OpenCode.app`.
- The iOS runtime has **no `/bin/sh` or `sh`**. `simctl spawn <udid> launchctl
  print system` works via the device `$PATH`; absolute host paths such as
  `/bin/echo` fail with launchd error 111.
- A valid signing identity exists: `Apple Development: joelraju@ymail.com`.

## Run results (2026-12-06)

- DeviceHub window: `iPhone 17 Pro – iOS 26.2`.
- Device, Controls, View and Window menus contain **no Rotate** items.
- Toolbar has only Hide Sidebar / compact; no Rotate.
- `Device > Start` is disabled.
- Cmd+Right (`357 ms`) and Cmd+Left (`185 ms`) left the screenshot at
  `1206 × 2622`; the window did not visibly rotate in the scripted check.
- Focus changed from Brave Browser to DeviceHub (focus theft).
- UI scan for rotate/orientation strings found nothing.

The ADR recommends cutting iOS rotation. See `results/rotation.txt`.

Raw captures are in `results/`. The recommended decision is in
`docs/decisions/0003-ios-rotation.md` (proposed; human gate).

## Run

```sh
# 1. Boot one simulator and open DeviceHub (Xcode 27; older Xcode: Simulator)
xcrun simctl boot <udid>
open -a DeviceHub
xcrun simctl bootstatus <udid> -b

# 2. Rotation (menu or Cmd+Left/Right)
./rotate.sh right menu "iPhone 17 Pro"
./rotate.sh left menu "iPhone 17 Pro"
./rotate.sh right keys "iPhone 17 Pro"

# 3. Shell
./shell-check.sh <udid>
```

The optional third argument targets the Simulator window whose title contains
that device name, so multiple booted devices can be tested. The script prints
`elapsed_ms` and normally raises the target window, which may steal focus;
record that.

`rotate.sh` detects DeviceHub first, falls back to Simulator (older Xcode), and
fails clearly if neither is running or Accessibility is not granted. Do not
grant Accessibility just to run this script without understanding the
permission; it is opt-in.

## Apple Events

If rotation is cut, no Apple Events feature is required for v1 rotation. For
the M4-05 open-shell fallback, prefer writing a temporary `.command` file and
opening it with `open` instead of `osascript`; that avoids Apple Events and the
hardened-runtime entitlement.

If a later feature uses `osascript`, build a signed app with:

- `com.apple.security.automation.apple-events` entitlement;
- `NSAppleEventsUsageDescription` in Info.plist;
- `codesign --options runtime --entitlements ...`;
- a user-granted Automation TCC prompt.

The signing identity above can be used for that test; it was not exercised here
because the only candidate feature is being cut.

## Notes

- Private frameworks are ruled out.
- The spike is throwaway shell code; it is not part of the app and does not use
  `ToolRunner`.
- The simulator UI is required for osascript rotation. A headless Xcode
  installation cannot satisfy that test.
