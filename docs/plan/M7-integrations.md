# M7 — Integrations
Outcome: SimRack plugs into React Native/Expo, Flutter and KMP workflows through the CLI. No daemon in v1.

### M7-01 Scriptable CLI additions (P0)
**Details:** add `simrack wait-booted <device> [--timeout 120]`, `simrack up` (reads optional `simrack.json` `{ "devices": [{ "name": "...", "boot": true }] }` and boots the listed devices; missing devices are reported, not created), `simrack run ios|android --latest` (boot the newest installed runtime's default device and print its id). All support `--json`. Document in `docs/cli-schema.md`.
**Tests:** `assert_cmd` with `SIMRACK_FAKE=1`; `simrack.json` parsing (valid, invalid, missing); timeout exit code.
**Gate (AUTO):** `cargo test -p simrack-cli` · `just verify`.
**Commit:** `feat(cli): wait-booted, up and run`

### M7-02 React Native and Expo (P0)
**Details:** (a) docs `docs/integrations/expo-rn.md` with copy-paste flows: `simrack boot "iPhone 16 Pro" --wait && npx expo run:ios --device <udid>`; Android `run:android --device <serial>`; `react-native run-ios --udid`, `run-android --deviceId`. (b) `simrack expo open <device>`: detect a running dev server (probe 127.0.0.1 ports 8081 and 8082 with a short timeout), then open the dev-client or `exp://127.0.0.1:<port>` URL through the existing open-url action. (c) `simrack rn dev-menu <device>` and `simrack rn reload <device>` for Android (`input keyevent 82`; reload via double `R` key events) — iOS dev menu only if rotation's Accessibility infrastructure is available (STRETCH). Print clear errors when no server is found.
**Tests:** port probe with a local test server; URL builder; Android keyevent arrays.
**Gate (AUTO):** `cargo test expo rn` · `just verify`. **[HUMAN]** with a real Expo app: `simrack expo open` loads it on a booted device.
**Commit:** `feat(integrations): expo and react native helpers`

### M7-03 Flutter (P0)
**Details:** docs `docs/integrations/flutter.md` (Flutter already discovers booted devices; flow: boot with SimRack, `flutter run -d <id>`). `simrack flutter run <device> [--project dir]` resolves the right id (iOS UDID; Android serial) and execs `flutter run -d <id>` with inherited stdio. Hot reload from the UI is STRETCH.
**Tests:** id resolution table; arg builder; missing `flutter` binary → clear error.
**Gate (AUTO):** `cargo test flutter` · `just verify`.
**Commit:** `feat(integrations): flutter run helper`

### M7-04 Kotlin Multiplatform (STRETCH)
**Details:** `packages/integrations/gradle-plugin` (Kotlin, `dev.simrack`): tasks `simrackBootAndroid`, `simrackBootIos` that call `simrack boot --wait --json` and fail with a readable message if the CLI is missing; sample project to verify. Docs `docs/integrations/kmp.md` including an Xcode-less iOS run recipe (`xcodebuild` + `simctl install/launch`).
**Gate (AUTO):** `./gradlew build` in the plugin and sample succeeds (needs JDK 17).
**Commit:** `feat(integrations): kmp gradle plugin`

### M7-05 URL scheme `simrack://` (STRETCH)
**Details:** register `simrack` in the bundle's Info.plist; handle `simrack://boot?device=…` and `simrack://screenshot` via the macOS open-URL Apple event (through `objc2`, or forward to the running instance). Validate and sanitize all parameters; only allow the documented actions.
**Tests:** URL parser table (valid, unknown action, hostile parameters).
**Gate (AUTO + HUMAN):** `cargo test url_scheme` · **[HUMAN]** `open "simrack://boot?device=Pixel%209"` boots the device in a packaged build.
**Commit:** `feat: simrack url scheme`
