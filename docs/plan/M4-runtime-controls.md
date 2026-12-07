# M4 — Runtime controls
Outcome: the daily actions work on both platforms, each with a CLI command, honest capability gating and tests. Skills: `simctl-adapter`, `android-tools-adapter`.
Add each provider method to the trait, implement for both providers (unsupported → `SimError::Unsupported`), add the CLI subcommand, and wire the UI key.

### M4-01 Screenshot (P0)
**Details:** save to `~/Pictures/SimRack/<device>-<YYYYMMDD-HHMMSS>.png` (sanitize name), copy image to clipboard (`arboard`), toast with "Reveal in Finder". iOS: `simctl io <udid> screenshot <file>`; Android: capture `adb exec-out screencap -p` stdout bytes in Rust and write the file (no shell redirect). CLI: `simrack screenshot <device> [-o path] [--clipboard]`. Reject when the device is not booted.
**Tests:** file name sanitizer and timestamp format; arg arrays; PNG magic bytes check on Android bytes; not-booted error.
**Gate (AUTO):** `cargo test screenshot` · `just verify`. **[HUMAN]** one real screenshot per platform opens correctly.
**Commit:** `feat: screenshot on ios and android`

### M4-02 Screen recording (P0)
**Details:** state machine per device `Idle → Recording → Finalizing → Idle`. iOS: `spawn_stream(simctl io <udid> recordVideo --codec h264 <file>)`, stop = SIGINT, wait for exit. Android: `adb shell screenrecord /sdcard/simrack-<ts>.mp4`; stop by sending SIGINT to the **device-side** process (`adb shell pidof screenrecord` + `kill -INT`), wait, then `adb pull` and `adb shell rm`. Host `adb` SIGINT did not stop it (M0-08); `--time-limit` is the fallback. Handle the ~3 min limit by notifying (not silently restarting). Record key shows a running timer; stopping always finalizes the file; quitting the app stops active recordings. CLI: `simrack record start <device>` (prints the output path and PID file) / `record stop <device>`.
**Tests:** state machine (start twice rejected, stop without start errors, quit finalizes); Android pull/cleanup sequence with FakeRunner; timer formatting.
**Gate (AUTO):** `cargo test record` · `just verify`. **[HUMAN]** record 10 s on each platform; videos play.
**Commit:** `feat: screen recording on ios and android`

### M4-03 Rotate (P0) — depends on ADR 0003
**Details:** Android: `adb -s <serial> emu rotate`. It only applies to a **windowed** emulator; with `-no-window` the command returns `OK` but orientation stays 0 (M0-08). Gate Rotate on a windowed boot; for a headless device, hide it or disable it with a reason. Verify with `dumpsys display | mCurrentOrientation`; screenshot dimensions are not an orientation oracle. iOS: ADR 0003 says **P1 opt-in**. DeviceHub (Xcode 27) has no Rotate menu item and `simctl` has no orientation command; send **Cmd+←/→** to DeviceHub. Select the target device inside DeviceHub first — window titles are not unique when several devices are booted. Prefer a CGEvent keystroke from Rust (Accessibility only) over `osascript`; if `osascript`/System Events is used, a hardened build needs `com.apple.security.automation.apple-events` plus `NSAppleEventsUsageDescription` and an Automation consent. Check Accessibility first; if not trusted, show a dialog explaining why and a button that opens System Settings ▸ Privacy ▸ Accessibility; do not prompt until the user clicks Rotate. Rotation brings DeviceHub to the front: show a focus-theft warning in the opt-in. Measure the real latency; the spike measured 295–357 ms including osascript startup. CLI: `simrack rotate <device> [left|right]`.
**Tests:** capability gating follows the ADR decision flags (headless Android = unavailable); keycode/device-selection builder tests (hostile names); AppleScript escaping if osascript is used; Android arg arrays; focus-warning string.
**Gate (AUTO):** `cargo test rotate` · `just verify`. **[HUMAN]** rotate a real iPhone and Pixel; with several booted, the right one rotates.
**Commit:** `feat: rotate on android and ios`

### M4-04 Location (P0)
**Details:** validation (lat −90..90, lon −180..180, finite). iOS `simctl location <udid> set <lat>,<lon>` and `location <udid> clear`; Android `adb emu geo fix <lon> <lat>` (**longitude first** — add an explicit test). Location card (no map in v1): latitude/longitude InsetFields, "Set location", and a saved-spots list (defaults: Golden Gate Bridge, Times Square, Tokyo Station with real coordinates you verify; user can add/remove; stored in `config.toml`). CLI: `simrack location <device> set <lat> <lon>` / `clear`.
**Tests:** validation table; Android arg order test; saved spots persist roundtrip.
**Gate (AUTO):** `cargo test location` · `just verify`. **[HUMAN]** set a spot on each platform and see it in Maps.
**Commit:** `feat: location on ios and android`

### M4-05 Open shell (P0)
**Details:** open the user's terminal at `adb -s <serial> shell` (Android) or, if M0-07 confirmed it, `xcrun simctl spawn <udid> sh` (iOS). M0-07 confirmed the iOS 26.2 runtime has **no `sh`/`/bin/sh`**; `simctl spawn <udid> launchctl` works via the device `$PATH`. Mark the interactive iOS shell capability absent; offer one-shot `simctl spawn <udid> <device-PATH binary>` only if there is a concrete command, and do not show a fake shell. `simrack shell <device>` on iOS returns `Unsupported` with a fix hint. Setting `terminal = "terminal" | "iterm"` (default Terminal.app). Launch with `osascript` (`tell application "Terminal" to do script "<cmd>"`), where `<cmd>` is built by properly quoting each argument (AppleScript `quoted form` or single-quote escaping), not by restricting characters to an allowlist — real SDK paths can contain spaces. Still validate the device id/name. A hardened-runtime build needs the Apple Events entitlement and `NSAppleEventsUsageDescription` for the Terminal path. CLI: `simrack shell <device>` just execs the underlying command.
**Tests:** command builder with hostile device names/paths (quotes, `;`, backticks, spaces, unicode) → safely escaped; paths with spaces survive; table of expected strings.
**Gate (AUTO):** `cargo test shell` · `just verify`. **[HUMAN]** shell opens for both platforms.
**Commit:** `feat: open device shell in terminal`

### M4-06 Open URL and push (P0)
**Details:** open URL: iOS `simctl openurl`, Android `am start -a android.intent.action.VIEW -d <url>` (validate scheme://). Push (iOS only): sheet with bundle id + JSON payload editor (validates JSON), writes a temp file, runs `simctl push`, deletes the file. CLI: `simrack open-url <device> <url>`, `simrack push <device> <bundle-id> <payload.json>`. Android has no push → capability absent.
**Tests:** URL validation table; payload JSON validation; temp file cleaned on success and failure.
**Gate (AUTO):** `cargo test openurl push` · `just verify`.
**Commit:** `feat: open url and push notifications`

### M4-07 Appearance and status bar (P0)
**Details:** Appearance card per design: Dark mode switch (iOS `simctl ui <udid> appearance dark|light`; Android `adb shell cmd uimode night yes|no`), Airplane mode (Android only: `adb shell cmd connectivity airplane-mode enable|disable`; absent on iOS), Clean status bar (iOS only: `simctl status_bar <udid> override --time 9:41 --batteryState charged --batteryLevel 100 --cellularBars 4 --wifiBars 3` / `clear`; absent on Android in v1). Switch states reflect the device when readable; otherwise show last-set value.
**Tests:** arg arrays per platform/state; capability gating (airplane absent on iOS, status bar absent on Android).
**Gate (AUTO):** `cargo test appearance` · `just verify`. **[HUMAN]** toggle each on a real device.
**Commit:** `feat: appearance, airplane mode and clean status bar`

### M4-08 Media, install, camera config (STRETCH)
**Details:** drag-and-drop or file picker: images/videos → iOS `simctl addmedia`, Android `adb push` to `/sdcard/Pictures/` + media scan broadcast; `.app` → `simctl install`, `.apk` → `adb install -r`. Android camera mode selector (none/emulated/virtualscene/webcam0) via `ConfigIni`, applied on next cold boot with the "Cold boot with changes" key; iOS shows only media.
**Tests:** file-type routing table; install arg arrays; camera config roundtrip.
**Gate (AUTO):** `cargo test media install camera` · `just verify`.
**Commit:** `feat: media, app install and android camera mode`
