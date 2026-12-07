# 0003 — iOS rotation, shell and Apple Events

- **Status:** proposed (human gate; recommends cutting iOS rotation)
- **Date:** 2026-12-06
- **Task:** M0-07
- **Deciders:** human, agent

## Context

The plan requires iOS rotation to work through public automation only (no private frameworks), with the right device when several are booted. It also asked for adjacent facts: whether the simulator has a shell, and what Apple Events need in a hardened-runtime signed build.

The spike ran on Xcode 27.2 (27B52) with the iOS 26.2 runtime. Raw captures are in `spikes/ios-rotate/results/`.

## Findings

| Check | Result |
|---|---|
| `simctl` orientation command | **none** |
| Simulator.app | **not installed**; `open -a Simulator` fails; `/Applications/Xcode.app/Contents/Developer/Applications` is missing |
| System Events Accessibility | **false** for the agent's terminal |
| iOS shell `sh` / `/bin/sh` | **not present** |
| `simctl spawn <udid> launchctl print system` | **works** (device `$PATH`) |
| `simctl spawn <udid> /bin/echo` | fails: launchd error 111 (absolute host path) |
| `simctl spawn -s <udid> /bin/ls /` | lists the host root; not a simulator shell |
| Apple Events | not exercised; a valid Apple Development identity exists |
| Rotation latency / focus theft | not measurable without Simulator.app and Accessibility |

`xcrun simctl spawn <udid> sh -c 'echo ok'` → “No such file or directory”. `simctl spawn <udid> /bin/sh ...` → launchd 111. The runtime has no interactive shell.

## Decision (proposed)

1. **Cut iOS rotation from v1.** The Rotate capability is absent for iOS and the key is hidden. Revisit as a P1 opt-in only on a Mac with Simulator.app and Accessibility granted, after measuring <200 ms and no focus theft. No private frameworks.
2. **No interactive iOS shell.** Mark the iOS shell capability absent. If the one-shot path is useful, `simctl spawn <udid> <device-PATH binary>` works; absolute host paths do not. The UI must not present a fake shell.
3. **No Apple Events dependency in v1.** With rotation cut, the only remaining candidate is open-shell. Prefer a temporary `.command` file opened with `open`; that avoids Apple Events and the hardened-runtime entitlement. If a later feature uses `osascript`, add `com.apple.security.automation.apple-events`, `NSAppleEventsUsageDescription`, and a signed-build TCC test.
4. **Human confirmation required.** If your GUI Mac has Simulator.app and you grant Accessibility, run `spikes/ios-rotate/rotate.sh` and upgrade this ADR to P1 if it passes. Otherwise keep the cut.

## Why cut rather than guess

- Rotation needs the Simulator menu or keyboard shortcuts; this Xcode install has no Simulator.app to target.
- Accessibility is off; menu clicks/keystrokes cannot fire.
- `simctl` has no orientation command, so there is no supported non-UI route.
- The shell result is independent: `sh` is absent, so the plan's interactive-shell premise is false.

## Consequences

- M4-03: Rotate is hidden for iOS; the capability table reflects it.
- M4-05: no interactive iOS shell; one-shot `simctl spawn` or the capability absent. Android shell is unaffected.
- M9-03: no Apple Events entitlement in v1 unless a later feature needs it.
- M9-05: acceptance steps for iOS rotate/shell become “confirm the control is absent with a reason”.
- Design: no iOS Rotate key; no fake shell.
- The iOS Simulator can still be listed, booted, screenshotted, recorded, located and have media installed; this ADR only cuts rotation and interactive shell.

## Human gate

Run the spike on a GUI Mac if available:

```sh
xcrun simctl boot <udid>
open -a Simulator --args -CurrentDeviceUDID <udid>
xcrun simctl bootstatus <udid> -b
spikes/ios-rotate/rotate.sh right menu "iPhone 17 Pro"
spikes/ios-rotate/rotate.sh left menu "iPhone 17 Pro"
spikes/ios-rotate/rotate.sh right keys "iPhone 17 Pro"
spikes/ios-rotate/shell-check.sh <udid>
```

Reply “approved” to cut iOS rotation and the interactive shell, or provide the rotation results so the ADR can move to P1.
