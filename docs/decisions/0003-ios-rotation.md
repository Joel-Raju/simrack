# 0003 — iOS rotation, shell and Apple Events

- **Status:** accepted (P1 opt-in; human confirmed visual rotation on 2026-12-06)
- **Date:** 2026-12-06
- **Task:** M0-07
- **Deciders:** human, agent

## Context

The plan requires iOS rotation through public automation only (no private frameworks), with the right device when several are booted. It also asked for adjacent facts: whether the simulator has a shell, and what Apple Events need in a hardened-runtime signed build.

Xcode 27 renamed **Simulator.app to DeviceHub**:

```text
/Applications/Xcode.app/Contents/Applications/DeviceHub.app
process: DeviceHub
bundle:  com.apple.dt.Devices
```

The agent ran the spike after the human granted OpenCode Accessibility; the human visually confirmed that the DeviceHub window rotated. Raw captures are in `spikes/ios-rotate/results/`.

## Findings

| Check | Result |
|---|---|
| `simctl` orientation command | **none** |
| DeviceHub window | `iPhone 17 Pro – iOS 26.2`, 1100×800 |
| Device / Controls / View / Window menus | **no Rotate items** |
| DeviceHub toolbar | Hide Sidebar / compact only — **no Rotate** |
| Device > Start | disabled |
| Cmd+Right / Cmd+Left | **visually rotates** (human confirmed) |
| Measured script latency | 185 ms once; 295–357 ms in repeats (includes osascript startup) |
| `simctl io screenshot` after rotation | 1206×2622 unchanged — not a reliable orientation oracle |
| Focus | Brave Browser → DeviceHub (**focus theft**) |
| Multi-device window titles | both windows reported `iPhone 17 Pro – iOS 26.2`; iPad window not addressable by title |
| Accessibility | true after the grant |
| Automation / Apple Events | no second prompt observed for OpenCode; a signed app may differ |
| iOS shell `sh` / `/bin/sh` | **not present** |
| `simctl spawn <udid> launchctl print system` | **works** (device `$PATH`) |

## Decision

1. **iOS rotation is P1 opt-in, not P0.** It ships behind an explicit opt-in and never prompts until the user chooses Rotate.
   - Route: activate DeviceHub, select the target device, send Cmd+←/→.
   - There is no Rotate menu item and no `simctl` command.
   - Private frameworks remain ruled out.
2. **Focus theft is accepted for P1.** The UI must warn that SimRack brings DeviceHub to the front for the rotation. This deviates from the design's “no focus theft” goal; the human accepted it.
3. **Latency needs optimization and re-measurement in M4-03.** The osascript path measured 295–357 ms including process startup; one run was 185 ms. Prefer a CGEvent keystroke from Rust (Accessibility only) so there is no Apple Events dependency and less process overhead. M4-03 must measure the real path.
4. **Multi-device targeting is not solved by window title.** DeviceHub reused the same title for two windows, and the iPad was not exposed in the Window menu. M4-03 must select the device in DeviceHub (sidebar/window/tab) before sending keys and verify with two booted devices. Until that works, do not claim “right device”.
5. **No interactive iOS shell.** Mark the iOS shell capability absent. The one-shot path works: `simctl spawn <udid> <device-PATH binary>`; absolute host paths do not. The UI must not present a fake shell.
6. **Apple Events:** if M4-03 uses System Events/osascript, a hardened build needs `com.apple.security.automation.apple-events`, `NSAppleEventsUsageDescription`, and an Automation TCC prompt — likely a second permission. Prefer CGEvent to keep Accessibility as the only permission. If a second permission is unavoidable, surface it in the opt-in explainer.

## Why P1 rather than P0

- The only public route is UI keystrokes; there is no supported `simctl` or DeviceHub menu command.
- It steals focus, and the measured host overhead is near or above 200 ms.
- Multi-device targeting is unresolved.
- The human explicitly chose P1 opt-in after seeing the window rotate.

## Consequences

- M4-03: P1 opt-in, Accessibility explainer, focus warning, device-selection step; test with two booted devices. The Rotate key is not part of the default console flow.
- M4-05: no interactive iOS shell; one-shot `simctl spawn` or the capability absent. Android shell is unaffected.
- M9-03: add the Apple Events entitlement + usage description only if osascript is used; prefer CGEvent.
- M9-05: iOS rotate is P1/conditional; iOS shell is absent with a reason.
- Design: iOS Rotate is step-up/opt-in; no fake shell.
- iOS still supports listing, boot, screenshot, recording, location and media.

## M4-03 implementation note

- Route: `osascript` + System Events selects the DeviceHub sidebar row by exact
  device name, then sends Cmd+←/→. The device name and keycode are passed as
  `osascript` arguments, never interpolated into the script, so hostile names
  cannot inject AppleScript.
- Multi-device: the matching `AXRow` is selected, which switches the DeviceHub
  window before the keystroke. Duplicate names are rejected with a clear error.
- Measured latency (M4-03): 382–946 ms from the app; the cold/sidebar-switch path
  measured ~4.2 s. Android `adb emu rotate` measured ~40 ms and only cycles
  clockwise (the emulator console has no direction argument).
- Accessibility: `AXIsProcessTrusted()` is checked without prompting. When it is
  false the app shows an explainer and a System Settings button; it never asks at
  launch.
- osascript is used instead of CGEvent because selecting the device in DeviceHub
  already needs the System Events route; one path is simpler than mixing AX and
  CGEvents. A hardened build needs
  `com.apple.security.automation.apple-events` and `NSAppleEventsUsageDescription`
  (tracked by M9-03).

## Human gate

Approved: the DeviceHub window visibly rotated on 2026-12-06; P1 opt-in accepted with the focus-theft warning. Multi-device targeting and the final latency are M4-03 acceptance items.
