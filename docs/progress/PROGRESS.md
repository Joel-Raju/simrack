# Progress log

Update after every task. Newest last. States: `todo` · `in-progress` · `blocked` · `done`. A row stays `in-progress` until the gate and `just verify` pass. Keep gate evidence short (command + key result), not a full log.

## Status
| Task | State | Commit | Gate evidence (paste command + result summary) |
|---|---|---|---|
| M0-01 Scaffold the monorepo (P0) | done | aad3ac4 | `cargo check --workspace` exit 0 · `just verify` exit 0 (fmt/clippy/0 tests/deny) · `pnpm install --frozen-lockfile && just web` exit 0 (3 tasks) |
| M0-02 CI (P0) | done | 3abb224 | YAML parse ok (3 files) · actionlint 1.7.12 ok · `just verify` exit 0 · rust.yml runs `just verify`; web.yml runs `pnpm install --frozen-lockfile` + `pnpm turbo run lint typecheck build` |
| M0-03 Slint license decision (P0 ·HUMAN gate) | done | 2972528 | ADR 0001 (MIT + royalty-free 2.0, `AboutSlint` only) · human approved 2026-12-05 · `cargo deny check licenses` exit 0 (Slint enters the graph in M0-05) |
| M0-04 Design tokens pipeline (P0) | done | fa6ad66 | `cargo xtask tokens --check` ok · `cargo xtask contrast --table` 38 checks, 0 failed (report-only) · `cargo test -p xtask` 6 passed · `just verify` exit 0 |
| M0-05 Spike: Slint tactile controls and shadows (P0 ·HUMAN gate) | done | 246da05 | Skia + Slint 1.18.1 accepted; 128 MB RSS, 0.0% CPU, 286–292 ms startup, 12 MB LTO binary; FemtoVG 1.18.1 120 MB/424–492 ms; Skia on 1.19.1 build failed (bindgen/syn) → pinned 1.18.1; ADR 0002/0006 accepted; tray visual at M6-02 |
| M0-06 ToolRunner and process crate (P0) | done | caa7cf7 | `cargo test -p simrack-proc` 8 passed · `just verify` exit 0 (fmt/clippy/deny) · `cargo xtask tokens --check` ok |
| M0-07 Spike: iOS rotation, shell and Apple Events (P0 ·HUMAN gate) | done | 0724cb6 | P1 opt-in accepted; visual rotation confirmed via DeviceHub Cmd+←/→; focus theft; 295–357 ms host overhead; no Rotate menu; multi-device titles non-unique; `sh` absent, one-shot `launchctl` works; ADR 0003 accepted |
| M0-08 Spike: Android emulator control (P0 ·HUMAN gate) | done | 05730cc | emulator 37.2.13/adb 37.0.1 API36 arm64; windowed rotate 0→3, headless 0; screenrecord host SIGINT fails, device SIGINT works; RAM 3G applied on cold boot, disk 12G only after wipe; AVD deleted; fixtures + ADR 0004 accepted |
| M1-01 Domain model and errors (P0) | done | 8d08f00 | `cargo test -p simrack-core` 6 passed · `RUSTDOCFLAGS="-D warnings" cargo doc -p simrack-core --no-deps` clean · `just verify` exit 0 |
| M1-02 State store and diffing (P0) | done | 201fcf7 | `cargo test -p simrack-core store` 3 passed · full core suite 11 passed · `RUSTDOCFLAGS="-D warnings" cargo doc -p simrack-core --no-deps` clean · `just verify` exit 0 |
| M1-03 iOS: list devices, runtimes, device types (P0) | done | 45791e5 | `cargo test -p simrack-ios` 6 passed · fixtures from Xcode 27.2/iOS 26.2 (typical/empty/edge/malformed) · `just verify` exit 0 |
| M1-04 iOS: lifecycle (P0) | done | 4e72062 | `cargo test -p simrack-ios` 16 passed, 1 ignored · `just it-ios` real-simctl list 1 passed · `just verify` exit 0 |
| M1-05 Android: SDK and tool discovery (P0) | done | 4d355b8 | `cargo test -p simrack-android discover` 7 passed · `RUSTDOCFLAGS="-D warnings" cargo doc -p simrack-android --no-deps` clean · `just verify` exit 0 |
| M1-06 Android: list AVDs and running state (P0) | done | 324af3f | `cargo test -p simrack-android` 13 passed, 1 ignored · `cargo test -p simrack-android list` 5 passed · `just it-android` real AVD list 1 passed · `just verify` exit 0 |
| M1-07 Android: config.ini editor (P0) | done | dcb6dac | `cargo test -p simrack-android config` 12 passed · full suite 22 passed, 1 ignored · `just verify` exit 0 |
| M1-08 Android: lifecycle (P0) | done | 5e3dcad | `cargo test -p simrack-android lifecycle` 12 passed · full suite 34 passed, 2 ignored · `cargo test -p simrack-proc` 9 passed · `just verify` exit 0 |
| M1-09 Refresh engine (P0) | done | 4e8fb21 | `cargo test -p simrack-core refresh` 6 passed · full core suite 17 passed · `just verify` exit 0 |
| M1-10 Disk usage (P0) | done | a2b0d76 | `cargo test -p simrack-core disk` 7 passed · full core suite 24 passed · `just verify` exit 0 |
| M2-01 CLI skeleton and device commands (P0) | done | d667800 | `cargo test -p simrack-cli` 11 passed · fake `list --json` length 4 · `just verify` exit 0 |
| M2-02 `simrack doctor` and shared env check (P0 ·HUMAN gate) | done | 0771231 | `cargo test -p simrack-core env` 9 passed · `cargo test -p simrack-cli doctor` 3 passed · real `doctor` exit 0, all required Ready; human confirmed matches · `just verify` exit 0 |
| M3-01 App bootstrap (P0) | done | 49092c1 | `cargo test -p simrack-desktop` 5 passed · `gtimeout 5 just fake` logged `interactive elapsed_ms=317` · `just verify` exit 0 |
| M3-02 Component library (P0 ·HUMAN gate) | done | cd6ebd6 | `cargo test -p simrack-ui` 6 passed · gallery opens · human approved Cloud/Night · `just verify` exit 0 |
| M3-03 Sidebar (P0) | done | d640202 | `cargo test -p simrack-ui sidebar` 6 passed · `just fake` fixture sidebar human-approved · `just verify` exit 0 |
| M3-04 Console screen (P0) | done | abd74a9 | `cargo test -p simrack-ui console` 4 passed · full ui suite 16 passed · `just fake` starts · `just verify` exit 0 |
| M3-05 Lifecycle actions in the UI (P0 ·HUMAN gate) | done | ff72ad7 | `cargo test -p simrack-desktop actions` 5 passed · full desktop suite 10 passed · real UI lifecycle gate human-approved · `just verify` exit 0 |
| M3-06 Motion and reduced motion (P0 ·HUMAN gate) | done | 5605119 | `cargo test -p simrack-ui motion` 2 passed · full ui suite 18 passed · motion feel human-approved · `just verify` exit 0 |
| M3-07 Performance gates (P0) | done | 867c7c2 | `just perf` PASS: startup 267/700 ms · RSS 120.0/150 MB (5) and 120.2/200 MB (20) · CPU 0.0/1% · size 14.9/25 MB · `just verify` exit 0 |
| M3-08 Command palette ⌘K (P0) | done | 494ab36 | `cargo test -p simrack-ui palette` 5 passed · full ui suite 23 passed · `just fake` starts · `just verify` exit 0 |
| M3-09 Shortcuts, focus, keyboard-only use (P0 ·HUMAN gate) | done | 6ccca59 | `cargo test -p simrack-ui shortcuts` 6 passed · full ui suite 30 passed · keyboard-only gate human-approved (screenshot deferred to M4-01) · `just verify` exit 0 |
| M4-01 Screenshot (P0 ·HUMAN gate) | done | e31e7a6 | `cargo test screenshot` 10 passed · real iOS + Android screenshots open correctly (human-approved) · `just verify` exit 0 |
| M4-02 Screen recording (P0 ·HUMAN gate) | done | a438a58 | `cargo test record` 7 passed · real 10 s recordings on iOS + Android play (human-approved) · `just verify` exit 0 |
| M4-03 Rotate (P0 ·HUMAN gate) | done | ae8ac60 | `cargo test rotate` 15 passed (core 4, iOS 3, Android 4, CLI 3, UI 1) · real Pixel + iPad rotated; right device with two booted (human-approved) · `just verify` exit 0 |
| M4-04 Location (P0 ·HUMAN gate) | done | d21248a | `cargo test location` 12 passed · real iOS + Android spots reached Maps (human-approved) · toasts now auto-hide after 3 s with a close button · `just verify` exit 0 |
| M4-05 Open shell (P0 ·HUMAN gate) | done | eb9f2e7 | `cargo test shell` 7 passed · real Android `adb shell` opened in Terminal; iOS shows no fake shell key (human-approved) · `just verify` exit 0 |
| M4-06 Open URL and push (P0) | done | ebcd12a | `cargo test openurl` 3 + `open_url` 5 + `push` 6 passed (cargo rejects two filters) · real iOS open-url + push worked · `just verify` exit 0 |
| M4-07 Appearance and status bar (P0 ·HUMAN gate) | done | 6e4ab40 | `cargo test appearance` 12 passed · real iOS dark/status bar + Android dark/airplane toggled (human-approved) · `just verify` exit 0 |
| M4-08 Media, install, camera config (STRETCH) | done | 720c251 | `cargo test media` 7 + `cargo test install` 3 + `cargo test camera` 2 passed · real iOS `simctl addmedia` · `just verify` exit 0 |
| M5-01 Catalog of hardware and system images (P0) | done | 61b2307 | `cargo test -p simrack-android -p simrack-ios catalog` 7 passed · `just verify` exit 0 |
| M5-02 Download manager (P0 ·HUMAN gate) | done | 613333a | `cargo test -p simrack-sdk` 12 passed · real Android image downloaded end to end + another cancelled cleanly with Ctrl+C (human-approved) · `just verify` exit 0 |
| M5-03 New device wizard (P0 ·HUMAN gate) | done | 2e59617 | `cargo test -p simrack-ui wizard` 6 passed · Android and iOS devices created through the wizard (human-approved) · `just verify` exit 0 |
| M5-04 Environment check screen and Accessibility check (P0 ·HUMAN gate) | done | 384f090 | `cargo test -p simrack-ui env` 6 passed · `cargo test -p simrack-core env` 10 passed · screen matches the dev Mac + missing-JDK state (human-approved) · `just verify` exit 0 |
| M5-05 First-run onboarding (P0 ·HUMAN gate) | done | 2ed2e2c | `cargo test -p simrack-desktop onboarding` 3 passed · delete-config/relaunch tested for both ready and missing-JDK routes, flag persisted (human-approved) · `just verify` exit 0 |
| M5-06 Android resources in the console (P0 ·HUMAN gate) | done | 2e7d41c + dc92a8e + df3c58c + 7ad820e + fc10751 + b4c54ad + 149429d + 733b3d0 + aee2bbf | `cargo test resources` passed (Android + UI) · real RAM change + cold boot confirmed in `/proc/meminfo`, storage wipe warning checked (human-approved) · scrolled console, key-grid columns, full-width URL/Push row, URL button below its field · `just verify` exit 0 |
| M6-01 Settings screen (P0 ·HUMAN gate) | done | f2e1c87 | `cargo test -p simrack-desktop settings` 8 passed · Launch at login written/removed and app started after logout/login (human-approved) · `just verify` exit 0 |
| M6-02 Tray menu (P0 ·HUMAN gate) | done | 9be92b8 | `cargo test -p simrack-ui tray` 5 passed · pinned device booted/stopped from the menu-bar tray, screenshot/open/quit checked (human-approved) · `just verify` exit 0 |
| M6-03 Errors, empty states, copy (P0) | done | d94db99 | `cargo test -p simrack-core error_copy` 1 passed · text-only UI exclamation grep: none · `just verify` exit 0 |
| M6-04 Accessibility and contrast audit (P0 ·HUMAN gate) | done | 47a243a | `cargo xtask contrast` 38 checks, 0 failed (blocking) · keyboard-only walkthrough + VoiceOver spot check (human-approved) · `just verify` exit 0 |
| M6-05 Light/dark QA (P0 ·HUMAN gate) | done | f96d3c9 | hardcoded-color grep: none · 10 screenshots in `docs/screens/` approved in both themes (human-approved) · `just verify` exit 0 |
| M7-01 Scriptable CLI additions (P0) | done | 2185d26 | `cargo test -p simrack-cli` 31+3 passed · `just verify` exit 0 |
| M7-02 React Native and Expo (P0 ·HUMAN gate) | done | 5fc48fb + e814d9e | `cargo test -p simrack-cli expo` 2 + `rn` 1 passed · real Expo project loaded via `expo open` on iOS; Android `rn dev-menu`/`reload` ok (human-approved) · `just verify` exit 0 |
| M7-03 Flutter (P0) | done | f923d9f | `cargo test -p simrack-cli flutter` 3 passed · throwaway Flutter project ran on iPhone 17 Pro via `simrack flutter run` · `just verify` exit 0 |
| M7-04 Kotlin Multiplatform (STRETCH) | done | 00fe62b | `./gradlew build` in plugin + sample BUILD SUCCESSFUL (JDK 25) · throwaway project booted iPhone 17 Pro via `simrackBootIos`; missing CLI exit 1 with install hint; removed + simulator shut down · `just verify` exit 0 |
| M7-05 URL scheme `simrack://` (STRETCH) | done | 514d859 | `cargo test -p simrack-desktop url_scheme` 3 passed · packaged `open "simrack://boot?device=iPhone%2017%20Pro"` selected and booted the simulator (human-approved) · `just verify` exit 0 |
| M8-01 Next.js app and shell (P0) | done | abe88dd | `pnpm turbo run lint typecheck build` 3 successful · `pnpm -F web start` served `/` (HTTP 200) · Lighthouse CI mobile 0.98 perf / 1.00 a11y / 1.00 SEO · `just verify` exit 0 |
| M8-02 Landing page and tactile hero demo (P0 ·HUMAN gate) | done | 5a45574 | `pnpm turbo run lint typecheck build` 3 successful · axe 0 violations · Lighthouse mobile 0.94–0.96 perf / 1.00 a11y / 1.00 SEO (3 runs) · keyboard demo works (Enter/Space/ArrowRight) · visual approval in both themes (human-approved) · `just verify` exit 0 |
| M8-03 Docs (P0) | done | 8ab4864 | `cargo xtask docs && git diff --exit-code` clean · `lychee apps/web/content --offline` 39 OK / 0 errors · `pnpm turbo run lint typecheck build` 3 successful · axe 0 violations on `/`, `/docs`, `/docs/getting-started`, `/docs/cli`, `/integrations/flutter` · `just verify` exit 0 |
| M8-04 Download page and SEO (P0) | done | e91b119 + 88b84d6 | `pnpm turbo run lint typecheck build` 3 successful · Lighthouse mobile `/` 0.94, `/integrations` 0.98, `/download` 0.97 perf; 1.00 a11y/SEO · axe 0 violations · `just verify` exit 0 · live at https://simrack.vercel.app with canonical, sitemap, robots and JSON-LD on the production origin (human connected Vercel) |
| M9-01 Security and robustness review (P0) | done | 1cca836 | process `Command` outside `simrack-proc`: none · `cargo audit` 0 vulnerabilities / 7 documented unmaintained warnings · `cargo deny check` ok · proptests for simctl JSON + sdkmanager list 1 passed each · `just verify` exit 0 · `docs/security-review.md` complete (Apple Events entitlement deferred to M9-03) |
| M9-02 Packaging (P0) | done | 316b753 | `scripts/release/macos.sh` produced `dist/SimRack-0.1.0.dmg` (23 MB) · `lipo -info` x86_64 + arm64 for app and CLI · `plutil -lint` OK · licenses include MIT, Slint royalty-free, OFL fonts and Lucide · human confirmed `dist/SimRack.app` opens · `just verify` exit 0 |
| M9-03 Sign and notarize (P0 ·HUMAN gate) | done | ec1f75f + 490d8f2 + 5612036 | CI run 53047385652 success: notarization Accepted, `spctl` accepted Notarized Developer ID · local `stapler validate` and quarantine-simulated DMG accepted · human confirmed no Gatekeeper warning from `dist/SimRack-0.1.0.dmg` · `just verify` exit 0 |
| M9-04 Release workflow and Homebrew (P0) | in-progress | f373d20 + v0.1.0 | tag `v0.1.0` run 53053502424 success · GitHub Release v0.1.0 has `SimRack-0.1.0.dmg` + corrected `.sha256` · `shasum -c`, `stapler validate`, `spctl` accepted Notarized Developer ID · live `/download` links the DMG + checksum · Homebrew skipped by human for now |
| M9-05 Traceability and acceptance (P0 ·HUMAN gate) | in-progress | 5af3fd6 | `docs/traceability.md` maps 63/63 PROGRESS tasks · `docs/acceptance.md` 20-step script + 2026-12-09 dry run (screenshots, recording, rotation, location, URLs, push, wipe/delete passed) · `just verify` exit 0 · `just perf` PASS (startup 355/700 ms, RSS 114.4/150 MB, size 18.5/25 MB) · `just web` exit 0 · signed-DMG/UI acceptance pending |
| M9-06 Launch checklist (P0 ·HUMAN gate) | todo | | |

## Dependencies

Do not start a task before these inputs exist.

| Task | Needs |
|---|---|
| M0-05 | M0-04 tokens (`Theme`), ADR 0001 approved (Slint license) |
| M1-06 | M0-08 fixtures (`emulator -list-avds`, `adb devices`, `config.ini` samples) |
| M1-07 | M1-06 read-only `ConfigIni` parser |
| M3-02 | M0-04 tokens, ADR 0002 |
| M3-07 | M3-01…M3-06 |
| M3-08 | M3-03, M3-04 |
| M4-01..M4-03 | M1-04 (iOS) and M1-08 (Android) lifecycle; M4-03 also ADR 0003 |
| M4-05 | M0-07 shell result (ADR 0003) |
| M5-03 | M5-01, M5-02 |
| M5-04 | M2-02 shared env check |
| M5-05 | M5-04 |
| M6-01 | M3-01 config/theme, ADR 0001 (`AboutSlint`) |
| M6-02 | M0-05 tray result (ADR 0006), M3-01 |
| M8-01 | M0-04 tokens |
| M8-03 | M2-01 CLI |
| M9-05 | all P0 tasks |

## Blocked
(none)

## Notes for next session

- User-requested pre-work for M9: `scripts/release/macos.sh` builds a universal
  app and DMG, and `.github/workflows/desktop.yml` uploads it as an artifact and
  publishes it on `v*` tags. Signing and notarization run only when the Apple
  Developer secrets are set; see `docs/release.md`. Homebrew cask and the human
  Gatekeeper check remain. The site is live at https://simrack.vercel.app
  (Vercel root `apps/web`); M8-03 and M8-04 are done.
- M9-03 entitlement pre-work is done: `NSAppleEventsUsageDescription` and
  `SimRack.entitlements` are in the bundle and the release script signs with
  them. Only the paid membership, secrets and human Gatekeeper check remain.
- M9-04 Homebrew cask template (`packaging/homebrew/Casks/simrack.rb`), tap
  instructions (`docs/homebrew.md`) and M9-06 launch/community files are ready.
  The tap repo, `v0.1.0` tag and brew install test are still human steps.
- M0-02 done. `actionlint` 1.7.12 is installed under `.tools/bin` (gitignored) for local workflow checks.
- M0-01 done. Local dev tools are under `.tools/` (gitignored): `just` 1.59.0, `cargo-deny` 0.21.0.
- Toolchain bumped to Rust 1.96.0 in M0-05: Slint 1.19.1's dependency graph requires it. Slint is now pinned to 1.19.1.
- All design decisions in `design.md` §10 are resolved: Cloud contrast, focus ring, Night gradient, icons, primary key, search/palette.
- License: SimRack MIT + Slint Royalty-free 2.0 (ADR 0001). M0-03 still needs the exact `cargo metadata` SPDX expression, `cargo deny check licenses`, and the human sign-off.
- M0 complete (M0-01…M0-08). ADRs 0001–0004 accepted; fixtures committed; disposable Android AVD deleted.
- Next: M1-01 domain model and errors.
- M0-07 accepted: iOS rotate is **P1 opt-in** via DeviceHub Cmd+←/→, with an Accessibility explainer and focus-theft warning. No Rotate menu; multi-device targeting and final latency are M4-03 items. No interactive iOS shell: one-shot `simctl spawn` only.
- M0-07 spike: `spikes/ios-rotate/`; the rotation keys are Cmd+←/→ (no menu item in DeviceHub 27).
- M0-05 accepted: Skia + Slint 1.18.1, layered drop for raised, native inner shadows for inset; budgets 150 MB / 700 ms (ADR 0002). Tray is the built-in `SystemTrayIcon` (ADR 0006); visual check at M6-02.
- M0-05 spike: `cd spikes/slint-shadows && cargo run --release` (Skia-only); toggle Night and compare the A/B cards.
- M0-05 now also checks tray integration (ADR 0006); M0-07 now also records the iOS shell and Apple Events facts (ADR 0003).
- Next milestone gate before UI work: M0-01 → M0-04 → ADR 0001/0002 → M3-02. The Cloud palette is now `accent-top #C0392B`, hint white, LEDs `#1F7A3A`/`#8A6200`/`#5E6A7C`; Night is `accent-top #FF7A5A` → `accent #EB5E3D`.
- Skills now live in `.opencode/skill/` (six). Load the one named by the task.
- Traceability is task-based until a PRD is supplied (`docs/plan/M9-release.md`, M9-05).
