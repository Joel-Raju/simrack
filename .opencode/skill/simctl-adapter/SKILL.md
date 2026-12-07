---
name: simctl-adapter
description: Implement and test the iOS Simulator adapter in simrack-ios using simctl and xcodebuild through ToolRunner. Use for M1-03, M1-04, M4, M5 iOS work, and any simctl command shape.
---

# simctl adapter

All commands go through `ToolRunner`. Pass argument arrays, never a shell string.

## Before writing a command

1. Check the local Xcode: `xcrun simctl help` and `xcrun simctl <subcommand> help`.
2. Check the target: `xcrun simctl list -j devices`, `runtimes`, `devicetypes`.
3. If the flag is not in `--help`, it does not exist. Do not copy flags from blog posts.
4. Record a real fixture (see `fixture-recorder`) before writing the parser.

## Core command shapes

Treat these as the shapes to verify, not as guaranteed flags for every Xcode:

| Action | Shape |
|---|---|
| List all | `xcrun simctl list -j devices` |
| Runtimes | `xcrun simctl list -j runtimes` |
| Device types | `xcrun simctl list -j devicetypes` |
| Boot | `xcrun simctl boot <udid>` then `open -a Simulator --args -CurrentDeviceUDID <udid>` |
| Shut down | `xcrun simctl shutdown <udid>` |
| Erase | `xcrun simctl erase <udid>` (device must be shut down) |
| Delete | `xcrun simctl delete <udid>` |
| Create | `xcrun simctl create <name> <device-type> <runtime>` |
| Boot | `xcrun simctl boot <udid>` then `open -a DeviceHub --args -CurrentDeviceUDID <udid>` (Xcode 27; older Xcode: `Simulator`) |
| Shut down | `xcrun simctl shutdown <udid>`; already shut down counts as success |
| Erase | `xcrun simctl erase <udid>` (shut down first) |
| Delete | `xcrun simctl delete <udid>` (shut down first) |
| Create | `xcrun simctl create <name> <device-type> <runtime>` |
| Screenshot | `xcrun simctl io <udid> screenshot <file>` |
| Record | `xcrun simctl io <udid> recordVideo --codec h264 <file>` |
| Location | `xcrun simctl location <udid> set <lat>,<lon>` / `clear` |
| Appearance | `xcrun simctl ui <udid> appearance dark\|light` |
| Status bar | `xcrun simctl status_bar <udid> override ...` / `clear` |
| Open URL | `xcrun simctl openurl <udid> <url>` |
| Push | `xcrun simctl push <udid> <bundle-id> <payload.json>` |
| Media | `xcrun simctl addmedia <udid> <file>...` |
| Install | `xcrun simctl install <udid> <.app>` |
| Spawn | `xcrun simctl spawn <udid> <binary> [args...]` |

## Invariants

- **Device ID:** `ios:<udid>`. Validate UDIDs as UUIDs before using them.
- **Simulator UI:** Xcode 27 renamed Simulator.app to **DeviceHub**. `open -a Simulator` fails; use `open -a DeviceHub --args -CurrentDeviceUDID <udid>`. Older Xcode uses Simulator.
- **Names:** accept only `^[A-Za-z0-9._ -]{1,64}$` for create. Reject before running any command.
- **Already booted:** `simctl boot` can exit non-zero when the device is already booted. Treat the documented "current state: Booted" case as success, not as an error.
- **Already shut down:** `simctl shutdown` can exit non-zero; treat "current state: Shutdown" as success.
- **Erase/delete:** shut down first; `erase` is the wipe operation. The UI confirms before the provider runs.
- **Restart:** shutdown, poll `simctl list -j devices` until `Shutdown` (15 s timeout), boot.
- **Headless:** `BootOptions.headless` skips opening DeviceHub; the device has no UI window.
- **Unavailable devices:** drop `isAvailable == false` from listings.
- **State strings:** map `Booted`, `Booting`, `Shutdown`, `Shutting Down` explicitly; unknown strings become `Unknown`, never a panic.
- **JSON parsing:** `#[serde(default)]` everywhere; ignore unknown fields; never index maps without a default.
- **OS version:** derive from the runtime name/version (`iOS 18.2`), not from a guessed field.
- **Restart:** shutdown, poll until `Shutdown` (15 s timeout), boot. One command at a time, in order.
- **Wipe:** shut down first if booted; the UI confirms before the provider runs.
- **`dataPath`:** use it for disk usage; do not hardcode `~/Library/Developer/CoreSimulator/Devices`.

## Rotation (iOS)

Only implement the approach chosen in `docs/decisions/0003-ios-rotation.md`. Private frameworks are ruled out. `osascript` + System Events needs Accessibility **and**, for a hardened-runtime build, the Apple Events entitlement and `NSAppleEventsUsageDescription` — verify in a signed build, not only a dev build. If the ADR says P1 or cut, gate the capability accordingly; do not fake a rotate.

## Tests

- `FakeRunner` asserts the exact `(program, args)` array and order for every action.
- ≥ 3 fixtures: typical, empty, unavailable device + unknown fields.
- Malformed JSON → `SimError::Parse`, never a panic.
- Error mapping: already booted, invalid state, invalid input rejected before any command runs.
- Real-device tests are `#[ignore]` and run via `just it-ios`.

## Do not

- Do not embed the Simulator display. SimRack controls the native window.
- Do not offer RAM/storage/camera controls for iOS. They do not exist.
- Do not run mutating commands in fixture recording.
