# 0003 — iOS rotation, shell and Apple Events

- **Status:** proposed (M0-07 human gate; DeviceHub P1 pending)
- **Date:** 2026-12-06
- **Task:** M0-07
- **Deciders:** human, agent

## Context

The plan requires iOS rotation to work through public automation only (no private frameworks), with the right device when several are booted. It also asked for adjacent facts: whether the simulator has a shell, and what Apple Events need in a hardened-runtime signed build.

Xcode 27 renamed **Simulator.app to DeviceHub**. It lives at:

```text
/Applications/Xcode.app/Contents/Applications/DeviceHub.app
process: DeviceHub
bundle:  com.apple.dt.Devices
```

The earlier “Simulator.app missing” result was a search for the old name. DeviceHub is present and `open -a DeviceHub` works.

## Findings

| Check | Result |
|---|---|
| `simctl` orientation command | **none** |
| DeviceHub app | **present**; process `DeviceHub`; `open -a DeviceHub` works |
| System Events Accessibility | **false**; `osascript` → `-1728` / `-1719`; responsible app is `/Applications/OpenCode.app` |
| iOS shell `sh` / `/bin/sh` | **not present** |
| `simctl spawn <udid> launchctl print system` | **works** (device `$PATH`) |
| `simctl spawn <udid> /bin/echo` | fails: launchd error 111 (absolute host path) |
| `simctl spawn -s <udid> /bin/ls /` | lists the host root; not a simulator shell |
| Apple Events | not exercised; a valid Apple Development identity exists |
| Rotation latency / focus theft | not measurable until Accessibility is granted |

## Decision (proposed)

1. **Rotation: P1 opt-in, not P0, conditional on the DeviceHub run.** If menu or Cmd+←/→ works on the right device in **< 200 ms** with **no focus theft** and **at most one permission (Accessibility)**, ship it as an opt-in with an Accessibility explainer. If it steals focus or needs a second Automation permission, **cut it** from v1. No private frameworks.
2. **No interactive iOS shell.** Mark the iOS shell capability absent. The one-shot path works: `simctl spawn <udid> <device-PATH binary>`; absolute host paths do not. The UI must not present a fake shell.
3. **No Apple Events dependency in v1.** If rotation is cut, the only remaining candidate is open-shell. Prefer a temporary `.command` file opened with `open`; that avoids Apple Events and the hardened-runtime entitlement. If a later feature uses `osascript`, add `com.apple.security.automation.apple-events`, `NSAppleEventsUsageDescription`, and a signed-build TCC test.
4. **Human confirmation required.** Grant Accessibility to OpenCode (or run
   the script from a Terminal you grant), then run the DeviceHub checks. The
   agent session cannot grant TCC itself.

## Why P1 rather than cut immediately

- DeviceHub exists; the earlier missing-app result was wrong.
- `simctl` still has no supported orientation command, so UI automation is the only public route.
- Accessibility is off in the agent session, but the human can grant it on the GUI Mac.
- The plan's bar is strict: <200 ms, no focus theft, one permission. The run may still fail; then this ADR moves to cut.

## Consequences

- If P1 passes: M4-03 ships an opt-in iOS Rotate with an Accessibility explainer; the key is hidden until enabled.
- If P1 fails (focus theft or a second permission): M4-03 hides Rotate for iOS.
- M4-05: no interactive iOS shell; one-shot `simctl spawn` or the capability absent. Android shell is unaffected.
- M9-03: no Apple Events entitlement in v1 unless a later feature needs it.
- M9-05: acceptance steps for iOS rotate/shell become conditional on this ADR's outcome.
- The iOS Simulator can still be listed, booted, screenshotted, recorded, located and have media installed; this ADR only concerns rotation and interactive shell.

## Human gate

On a GUI Mac with DeviceHub, grant Accessibility to OpenCode (or your terminal):

```sh
# The agent already attempted this and hit:
#   osascript is not allowed assistive access. (-1728) / (-1719)
# Responsible app: /Applications/OpenCode.app

xcrun simctl boot <udid>
open -a DeviceHub
xcrun simctl bootstatus <udid> -b

spikes/ios-rotate/rotate.sh right menu "iPhone 17 Pro"
spikes/ios-rotate/rotate.sh left menu "iPhone 17 Pro"
spikes/ios-rotate/rotate.sh right keys "iPhone 17 Pro"
spikes/ios-rotate/shell-check.sh <udid>
```

For multiple booted devices, boot a second one and run the script once per name. Report: menu/keys work, `elapsed_ms`, focus theft, correct device, Automation prompt, shell result. Then this ADR becomes P1 opt-in or cut.
