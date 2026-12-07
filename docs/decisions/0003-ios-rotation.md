# 0003 — iOS rotation, shell and Apple Events

- **Status:** proposed (M0-07 human gate; recommends cut)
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

The agent ran the spike after the human granted OpenCode Accessibility. Raw captures are in `spikes/ios-rotate/results/`.

## Findings

| Check | Result |
|---|---|
| `simctl` orientation command | **none** |
| DeviceHub window | `iPhone 17 Pro – iOS 26.2`, 1100×800 |
| Device / Controls / View / Window menus | **no Rotate items** |
| DeviceHub toolbar | Hide Sidebar / compact only — **no Rotate** |
| Device > Start | disabled |
| Cmd+Right | `elapsed_ms=357`; screenshot **1206×2622 unchanged** |
| Cmd+Left | `elapsed_ms=185`; screenshot **1206×2622 unchanged** |
| Focus the title bar, then Cmd+arrows | screenshot **unchanged** |
| Focus | Brave Browser → DeviceHub (**focus theft**) |
| Window UI scan for rotate/orientation | no hits |
| Accessibility | true after the grant |
| iOS shell `sh` / `/bin/sh` | **not present** |
| `simctl spawn <udid> launchctl print system` | **works** (device `$PATH`) |
| Apple Events | not exercised; identity available |

The screenshot stayed portrait after both shortcuts. Human visual confirmation is still useful; if the window visibly rotated, the keys path exists but still steals focus.

## Decision (proposed)

1. **Cut iOS rotation from v1.** DeviceHub 27.2 exposes no Rotate menu or toolbar control, `simctl` has no orientation command, Cmd+←/→ produced no observable rotation, and the attempt stole focus. The Rotate capability is absent for iOS and the key is hidden. No private frameworks. If a future DeviceHub exposes a Rotate command, revisit.
2. **No interactive iOS shell.** Mark the iOS shell capability absent. The one-shot path works: `simctl spawn <udid> <device-PATH binary>`; absolute host paths do not. The UI must not present a fake shell.
3. **No Apple Events dependency in v1.** The only remaining candidate is open-shell; use a temporary `.command` file opened with `open`, which avoids Apple Events and the hardened-runtime entitlement. If a later feature uses `osascript`, add `com.apple.security.automation.apple-events`, `NSAppleEventsUsageDescription`, and a signed-build TCC test.
4. **Human confirmation required.** Confirm whether the DeviceHub window visually rotated. If it did not, cut. If it did, the keys path exists but fails the plan's no-focus-theft criterion; choose P1-with-focus-theft explicitly or keep the cut.

## Why cut

- No public rotation command is discoverable in DeviceHub’s menus, toolbar, or window UI.
- The runtime has no `simctl` orientation command.
- The keyboard route did not change the framebuffer and stole focus.
- UI automation would remain fragile and permission-heavy even if a hidden gesture existed.

## Consequences

- M4-03: Rotate is hidden for iOS; the capability table reflects it.
- M4-05: no interactive iOS shell; one-shot `simctl spawn` or the capability absent. Android shell is unaffected.
- M9-03: no Apple Events entitlement in v1 unless a later feature needs it.
- M9-05: acceptance steps for iOS rotate/shell become “confirm the control is absent with a reason”.
- Design: no iOS Rotate key; no fake shell.
- iOS still supports listing, boot, screenshot, recording, location and media; only rotation and interactive shell are cut.

## Human gate

Reply with what you saw in the DeviceHub window during the Cmd+←/→ run:

- **stayed portrait** → approve the cut;
- **visibly rotated** → say so; the keys path exists but steals focus, so choose P1-with-focus-theft or keep the cut.
