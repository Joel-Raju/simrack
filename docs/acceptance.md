# Acceptance script

Run this on a clean Mac against a **signed and notarized** release. Record one
result per step. A failure becomes a new task in `PROGRESS.md`; do not mark
M9-05 done until every step is accounted for.

## Prerequisites

- macOS 13 or newer.
- Xcode with at least one iOS runtime.
- Android SDK, emulator, one AVD and a JDK.
- The release DMG, its SHA-256 file and the bundled `simrack` CLI.
- Nothing from a previous SimRack install:

```sh
rm -rf "$HOME/Applications/SimRack.app" /Applications/SimRack.app
rm -rf "$HOME/Library/Application Support/SimRack"
rm -rf "$HOME/Library/Logs/SimRack"
rm -f "$HOME/Library/LaunchAgents/dev.simrack.app.plist"
```

Use two booted iOS Simulators for the rotation step if available, so the
right-device selection is actually exercised.

## Steps

- [ ] **1. Verify the DMG**
  - `shasum -a 256 -c SimRack-<version>.dmg.sha256`
  - `spctl -a -vv -t open --context context:primary-signature SimRack-<version>.dmg`
  - Pass: checksum matches and Gatekeeper accepts the DMG.
- [ ] **2. Install the app**
  - Open the DMG, drag `SimRack.app` to Applications, eject the DMG.
  - `spctl -a -vv -t exec /Applications/SimRack.app`
  - Pass: accepted, source is Notarized Developer ID.
- [ ] **3. First launch**
  - Launch SimRack from Applications.
  - Pass: no Gatekeeper warning; the window appears; the native title bar matches the theme.
- [ ] **4. Onboarding**
  - Follow the first-run screen.
  - Pass: onboarding explains Xcode/Android tools, persists its flag and does not block a ready Mac.
- [ ] **5. Environment check**
  - Open Settings → Environment and run the checks.
  - Pass: Xcode, `simctl`, Android SDK, `adb`, emulator and JDK match the machine. Missing tools show a fix hint, not a false pass.
- [ ] **6. Create an iOS device**
  - Use New device → iOS, choose a runtime and device type, create it.
  - Pass: the device appears in the sidebar and `simrack list --json` contains its UDID.
- [ ] **7. Create an Android device**
  - Use New device → Android, choose an image and AVD name, create it.
  - Pass: the AVD appears in the sidebar and `emulator -list-avds`.
- [ ] **8. Boot both devices**
  - Boot the iOS Simulator and the Android emulator from the console.
  - Pass: both reach Booted; the LED/state updates without a manual refresh.
- [ ] **9. Screenshots**
  - Take a screenshot on iOS and Android.
  - Pass: files save under `~/Pictures/SimRack`, open correctly, and the image is copied to the clipboard.
- [ ] **10. Recording**
  - Record five seconds on iOS and Android, then stop.
  - Pass: both files finalize and play; quit during a recording also finalizes it.
- [ ] **11. iOS rotation opt-in**
  - Open the rotation control. Confirm the Accessibility explainer and the focus-theft warning appear before permission is requested.
  - Grant permission, select a device, rotate left and right.
  - With two booted simulators, confirm only the selected device rotates.
  - Pass: opt-in, warning, right-device selection and both directions work.
- [ ] **12. Android rotation**
  - Rotate the Android emulator left and right.
  - Pass: the emulator rotates; no Accessibility prompt is involved.
- [ ] **13. Location**
  - Set a known coordinate on iOS and Android and open Maps.
  - Clear it on iOS. Confirm the Android clear control is hidden: the emulator
    console cannot clear a simulated location, so the correct behavior is to
    report that limit instead of faking a clear.
  - Pass: both platforms reach the spot; iOS clears cleanly; Android exposes no
    fake clear action and the CLI error explains the limit.
- [ ] **14. Shell**
  - Open the Android shell.
  - Pass: Terminal/iTerm opens an `adb -s <serial> shell` session.
  - Confirm the iOS console has **no** shell key and no fake shell action.
- [ ] **15. Open URL and push**
  - Open `https://example.com` on iOS and Android.
  - Send an iOS push with a valid bundle id and payload.
  - Pass: Safari opens the URL on both and the iOS notification arrives.
- [ ] **16. Android resources**
  - Change RAM, wait for the cold boot, confirm the new value.
  - Check the storage control: it must warn that Wipe data erases app data.
  - Pass: RAM applies after cold boot; storage is not silently resized; iOS shows no RAM/storage controls.
- [ ] **17. Wipe Android**
  - Wipe the Android data.
  - Pass: the confirmation names the device, the data is erased and the device returns to a clean state.
- [ ] **18. Delete devices**
  - Delete the created iOS and Android devices.
  - Pass: both disappear from the app and the CLI; the confirmation is required.
- [ ] **19. CLI and URL scheme**
  - `simrack list --json`
  - `simrack boot "<device>" --wait --json`
  - `simrack screenshot "<device>"`
  - `open "simrack://boot?device=<percent-encoded-device>"`
  - `open "simrack://screenshot"`
  - Pass: JSON is valid, exit codes are 0, the link selects/boots the device, and the screenshot link uses the selected device.
- [ ] **20. Tray, theme, settings and quit**
  - Pin a device; boot/stop it and take a screenshot from the tray.
  - Switch light/dark; confirm the native title bar follows and reduced motion is respected.
  - Check Settings → General: terminal choice, SDK path, launch at login and confirm-destructive.
  - Quit while a device is booted and a recording is active.
  - Pass: tray actions target the pinned device; both themes are readable; settings persist; recordings finalize; no SimRack process or child tool is left running.

## Result table

| Step | Result | Evidence / notes |
|---|---|---|
| 1. DMG verification |  |  |
| 2. Install |  |  |
| 3. First launch |  |  |
| 4. Onboarding |  |  |
| 5. Environment |  |  |
| 6. iOS create |  |  |
| 7. Android create |  |  |
| 8. Boot |  |  |
| 9. Screenshots |  |  |
| 10. Recording |  |  |
| 11. iOS rotation |  |  |
| 12. Android rotation |  |  |
| 13. Location |  |  |
| 14. Shell |  |  |
| 15. URL and push |  |  |
| 16. Resources |  |  |
| 17. Wipe |  |  |
| 18. Delete |  |  |
| 19. CLI and URL scheme |  |  |
| 20. Tray, theme, quit |  |  |

## Dry run — 2026-12-09

Ran against the unsigned `dist/SimRack.app` with disposable
`SimRackDryRun` iOS and Android devices. Both were deleted afterward; no
dry-run processes or AVD directory remained.

Passed:

- `simrack list --json`, `boot --wait --json`
- iOS and Android screenshots (PNG files written)
- iOS and Android 4-second recordings (non-zero MP4 files; recording state
  directory emptied after stop)
- iOS and Android rotate left/right
- iOS and Android location set; iOS location clear
- iOS and Android open URL
- iOS push to `com.apple.Maps`
- Android wipe and delete
- iOS shutdown and delete

Not exercised in the dry run:

- Signed/notarized DMG and Gatekeeper checks
- Onboarding, environment UI and the device-creation wizard
- Android shell opening a terminal
- Resources UI and storage wipe warning
- `simrack://` links
- Tray, theme, settings and quit-while-recording
- Right-device rotation with two booted iOS simulators

The dry run found one script correction: Android cannot clear a simulated
location through the emulator console, so step 13 now treats the hidden clear
control as the correct behavior.

## Failure protocol

For each failed step:

1. Capture the app log at `~/Library/Logs/SimRack/` and the exact command.
2. Add a row to `PROGRESS.md` with the step, the observed behavior and the
   expected behavior.
3. Fix the issue, rerun the full script, and attach the new evidence.

The acceptance script is not complete until the signed DMG exists. Until then,
the packaging and integration evidence in `docs/traceability.md` is the best
available substitute.
