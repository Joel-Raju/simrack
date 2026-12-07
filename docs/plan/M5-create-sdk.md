# M5 — Create flow, SDK downloads, environment check
Outcome: a new user can go from nothing to a running device inside SimRack. Skills: `simctl-adapter`, `android-tools-adapter`, `fixture-recorder`.

### M5-01 Catalog of hardware and system images (P0)
**Details:** iOS: device types and runtimes via `simctl list -j devicetypes|runtimes`. Android: hardware profiles via `avdmanager list device -c` (ids) plus a small built-in table for display names (Pixel 9, Pixel 9 Pro, Pixel Tablet…); system images via `sdkmanager --list` parsed into `{package, api, variant, abi, installed, size?}`; keep `google_apis` and `google_apis_playstore`; choose ABI by host (`arm64-v8a` on Apple Silicon, `x86_64` on Intel); mark the highest API "Latest". Record `sdkmanager --list` fixtures (`fixture-recorder`).
**Tests:** parser on ≥ 2 fixtures; ABI selection table; latest marking; sizes absent → `None`.
**Gate (AUTO):** `cargo test -p simrack-android -p simrack-ios catalog` · `just verify`.
**Commit:** `feat: hardware and system image catalog`

### M5-02 Download manager (P0)
**Details:** `simrack-sdk`: `Download { id, kind, progress: Option<f32>, bytes, speed, state }`. Android: run `sdkmanager "<package>"` via `spawn_stream`, parse progress lines. **Licenses are never auto-accepted:** if the output demands license acceptance, stop, fetch the license text (`sdkmanager --licenses` output), show it in a `Dialog`, and only on an explicit user click pass the acceptance. iOS: `xcodebuild -downloadPlatform iOS` with progress parsing. Pre-check free disk space (needs size + 5 GB margin); cancel kills the process group; partial downloads leave no broken state (re-run works). CLI: `simrack sdk list|install <package>` (interactive license prompt).
**Tests:** progress parser against recorded outputs; cancel test; license flow never sends acceptance without an explicit confirm (assert FakeRunner stdin); disk-space precheck table.
**Gate (AUTO):** `cargo test -p simrack-sdk` · `just verify`. **[HUMAN]** download one small Android image end to end and cancel another halfway.
**Commit:** `feat(sdk): download manager with license flow`

### M5-03 New device wizard (P0)
**Details:** screen per the Wizard mockup: step rail (Platform, Hardware, System image, Review), hardware list, image list with Installed / size / Latest, inline download progress, name field (auto "Pixel 9 · API 36"), Android RAM and storage sliders (limits from `ConfigIni` validation; iOS shows neither), footer Back / Create. **Create stays disabled until the chosen image is installed** and says why. Creating applies resources (Android: write `config.ini` after `avdmanager create`) and refreshes the store; success selects the new device.
**Tests:** wizard state machine: step validity, Create disabled while downloading, platform switch resets incompatible selections, iOS has no resource fields, name validation.
**Gate (AUTO + HUMAN):** `cargo test -p simrack-ui wizard` · `just verify`. **[HUMAN]** create one Android and one iOS device through the UI.
**Commit:** `feat(ui): new device wizard`

### M5-04 Environment check screen and Accessibility check (P0)
**Details:** screen per mockup: header with "Re-check", dark display strip ("6 OF 8 READY"), card grid (Ready green, Warning amber, Optional grey) with fix text and keys (copy install command, open System Settings, Change path). Accessibility: `AXIsProcessTrusted` through `objc2`/`accessibility-sys` (macOS only, behind `cfg`); the "Enable" key opens the Accessibility pane; no prompt on launch. Reuses `env::check()` from M2-02 (replace the stub).
**Tests:** view-model from check results (counts, ordering: problems first); copy-command strings; Accessibility function behind a trait for testing.
**Gate (AUTO + HUMAN):** `cargo test -p simrack-ui env` · `just verify`. **[HUMAN]** screen matches reality on the dev Mac, including a deliberately missing JDK if possible.
**Commit:** `feat(ui): environment check screen`

### M5-05 First-run onboarding (P0)
**Details:** on first launch (no config), run the env check: required items Missing → show the Env screen; all required Ready → main window with a one-time hint pointing at "+ New device" if no devices exist. Target: first device visible or creatable within 60 s on a prepared Mac. Persist `onboarded = true`.
**Tests:** routing table (first run × env result); flag persisted.
**Gate (AUTO + HUMAN):** `cargo test -p simrack-desktop onboarding` · `just verify`. **[HUMAN]** delete the config and relaunch; flow behaves.
**Commit:** `feat(desktop): first-run onboarding`

### M5-06 Android resources in the console (P0)
**Details:** for Android devices only, a Resources card: RAM and storage sliders (and cores/heap in an "Advanced" disclosure) writing `config.ini` through `ConfigIni`; RAM applies on the next cold boot, but **disk size only changes after `-wipe-data`** (M0-08) — warn that it erases app data and require confirmation. Show `needs_cold_boot`/`needs_wipe`; the "Cold boot with changes" key restarts with `-no-snapshot`. Read back the effective RAM from `/proc/meminfo`; the emulator may enforce a higher minimum (2G became 2560 MB). Hidden entirely for iOS.
**Tests:** validation limits, writes only changed keys, needs-cold-boot vs needs-wipe flags, hidden for iOS (capability gating), disk-wipe warning.
**Gate (AUTO):** `cargo test resources` · `just verify`. **[HUMAN]** change RAM, cold boot, confirm in `adb shell cat /proc/meminfo`.
**Commit:** `feat: android resource editing in the console`
