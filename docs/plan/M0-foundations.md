# M0 — Foundations & spikes
Outcome: repo builds, CI is set, tokens generate, the runner exists, and the risky unknowns (Slint shadows/tray, iOS rotation/shell/Apple Events, Android control) are decided in ADRs.

### M0-01 Scaffold the monorepo (P0)
**Goal:** empty but compiling workspace with all tooling.
**Details:**
- `git init`, `LICENSE` (MIT, "SimRack contributors"), `README.md` (replace the agent-pack text with a short product stub; the full README is M9-06), `.gitignore`, `.editorconfig`.
- `rust-toolchain.toml` pinned to an exact stable version (`channel = "x.y.z"`, not `stable`; components rustfmt, clippy). Root `Cargo.toml` workspace with `[workspace.dependencies]`, `resolver = "2"`, release profile from EXECUTION_PLAN §4.5, members: `apps/desktop`, `crates/*`, `xtask`. Pin `slint` and `i-slint-backend-testing` to the same exact version in `[workspace.dependencies]`.
- Create empty crates per EXECUTION_PLAN §4.1 (each `lib.rs` with a doc comment; `simrack-cli` and `apps/desktop` are bins named `simrack` and `simrack-desktop`).
- `pnpm-workspace.yaml`, root `package.json` (private), `turbo.json` with `build`, `lint`, `typecheck` pipelines, `apps/web` as a placeholder package with those scripts (echo for now).
- `justfile` recipes: `fmt`, `lint` (`cargo clippy --workspace --all-targets -- -D warnings -D clippy::unwrap_used -D clippy::expect_used`), `test` (`cargo test --workspace`), `deny` (`cargo deny check`), `verify` (fmt check + lint + test + deny), `run`, `cli`, `fake`, `perf`, `web` (`pnpm turbo run lint typecheck build`), `it-ios`, `it-android` (the last two run the `#[ignore]` integration tests, e.g. `cargo test -p simrack-ios -- --ignored`).
- `deny.toml`: allow MIT, Apache-2.0, BSD-2/3, ISC, Unicode-3.0, Zlib, MPL-2.0; deny unknown registries; check advisories. Once ADR 0001 lands, add Slint's exact license expression (it includes a custom `LicenseRef-Slint-*`) to the allow list or a `[licenses.clarify]` block, and prove it with `cargo deny check licenses`.
- `clippy.toml` with `allow-unwrap-in-tests = true` so tests may use `unwrap()`/`expect()` while production code cannot.
- `docs/decisions/` with `README.md` and `TEMPLATE.md` (already present in the pack; keep them).
**Gate (AUTO):** `cargo check --workspace` ok · `just verify` ok · `pnpm install && just web` ok · `git status` clean after commit.
**Commit:** `chore: scaffold monorepo, toolchain and justfile`

### M0-02 CI (P0)
**Goal:** GitHub Actions mirror the local gates.
**Details:** `.github/workflows/rust.yml` on `macos-latest`: checkout, toolchain, cache (`Swatinem/rust-cache`), `just verify` (install `just` and `cargo-deny` via `taiki-e/install-action`). `web.yml` on `ubuntu-latest`: pnpm + Node, `pnpm install --frozen-lockfile`, `pnpm turbo run lint typecheck build`. `dependabot.yml` for cargo, npm, github-actions (weekly). Trigger on push to main and PRs. No secrets needed.
**Gate (AUTO):** `ruby -ryaml -e 'Dir[".github/workflows/*.yml"].each { |f| YAML.load_file(f) }'` ok · `actionlint` ok (install it via `taiki-e/install-action` or note if unavailable) · commands inside the workflows are identical to `just verify` / `just web`.
**Commit:** `ci: add rust and web workflows`

### M0-03 Slint license decision (P0) **[HUMAN]**
**Goal:** be sure an MIT repo may use Slint.
**Details:** review and, if needed, correct `docs/decisions/0001-slint-license.md`. The decision is: SimRack source stays MIT; Slint is used under the free **Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0**; attribution via `AboutSlint` in the About dialog only (no site badge). Record the exact SPDX expression `cargo metadata` reports for the pinned `slint` version and update `deny.toml` to allow the royalty-free `LicenseRef` (use `[licenses.clarify]` if cargo-deny rejects custom refs). Quote the exact clause names with links; do not guess. Add the Slint license text to `THIRD_PARTY_LICENSES.md`.
**Gate (FILE + HUMAN):** ADR exists with those sections; `cargo deny check licenses` passes with the recorded expression; ask the human to read it and reply "approved" (or choose another UI approach). Do not continue to M0-05 before approval.
**Commit:** `docs: ADR 0001 slint license`

### M0-04 Design tokens pipeline (P0)
**Goal:** one JSON → Slint theme + CSS variables.
**Details:**
- Create `packages/design-tokens/tokens.json` exactly as in EXECUTION_PLAN §5.1 (it includes `display-grille` and `opacity.grille`).
- Naming convention: dotted design names map to kebab-case Slint properties and CSS variables (`status.ok` → `Theme.status-ok` / `--color-status-ok`). `space` is an array; generate `Theme.space-<value>` (e.g. `space-4`, `space-28`). Document the mapping in the xtask source so there is one convention, not two.
- `xtask tokens` generates `crates/simrack-ui/ui/theme.slint` (a `global Theme` with a `dark: bool` property and each color as `property <color>` computed from it, radii, spacing, opacity and durations as `duration`) and `apps/web/src/styles/tokens.css` (`:root` light values, `@media (prefers-color-scheme: dark) { :root:not([data-theme="light"]) {...} }`, `:root[data-theme="dark"] {...}`). Generated files start with `// GENERATED — run cargo xtask tokens`.
- `cargo xtask tokens --check` fails if committed files differ from output.
- `cargo xtask contrast --table` reads the tokens and prints WCAG ratios for every text/background pair and every LED-on-surface indicator in both themes. In M0-04 it is report-only (exits 0); M6-04 makes it blocking. This exists early so palette failures are known before the UI is built.
- Bundle fonts (Space Grotesk 500/700, JetBrains Mono 500; SIL OFL) under `crates/simrack-ui/ui/fonts/` with their license files; load in Slint.
**Gate (AUTO):** `cargo xtask tokens && git diff --exit-code` · `cargo xtask tokens --check` ok · `cargo xtask contrast --table` prints the table · `cargo test -p xtask` (tests: every light key has a dark key, all colors parse as `#RRGGBB`, every `space` value has a name).
**Commit:** `feat(tokens): generate slint theme and css variables`

### M0-05 Spike: Slint tactile controls and shadows (P0) — skill `slint-neumorphic-ui` **[HUMAN]**
**Goal:** decide how to render the two-sided soft shadows within budget.
**Details:** in `spikes/slint-shadows/` build a window with a Key (standard + primary, press travel), Switch, Slider, DeviceCard, DisplayPanel using `Theme`. Implement shadows two ways: **A** layered rectangles (one drop shadow per layer; works on FemtoVG and Skia); **B** native drop + `inner-shadow-*` with Skia (Slint 1.19 supports inner shadows on Skia only). Use pre-rendered 9-slice assets only if neither meets the visual or performance budget. Add a theme toggle. Measure for each: idle RSS, idle CPU %, frame time while pressing/hovering (Slint debug stats or manual timing), visual match. Also compare Slint renderers (`femtovg` vs `skia`) on the same scene.

In the same spike, check **tray feasibility**: prefer Slint's built-in `SystemTrayIcon` (default `system-tray` feature) with a menu; only fall back to `tray-icon` + `muda` if the built-in cannot integrate. Write `docs/decisions/0006-tray-integration.md` with the result and fallback. If neither works, recommend the minimal `objc2` menu or defer the tray to post-v1; do not block M6-02 on an unproven crate.

Write `docs/decisions/0002-shadows.md`: table of measurements, chosen approach and renderer, how `Raised`/`Inset` components will be built.
**Gate (FILE + HUMAN):** ADR 0002 has measured numbers and a decision; ADR 0006 records the tray result or fallback; criteria to pass: idle RSS < 150 MB, idle CPU < 1%, startup < 700 ms (revised in ADR 0002). Human approved the Skia path on 2026-12-05; final visual QA against mockups A/G remains at M3-02/M6-05, and the tray visual check is at M6-02.
**Commit:** `docs: ADR 0002 shadows and ADR 0006 tray check (+spike)`

### M0-06 ToolRunner and process crate (P0)
**Goal:** the only way the codebase runs external commands.
**Details:** implement `simrack-proc` per EXECUTION_PLAN §4.2: `ToolCommand`, `ToolOutput {status, stdout, stderr}`, `ToolStream` (async line receiver + `cancel()` that sends SIGINT then SIGKILL after 3 s), `RealRunner` (tokio::process, args arrays only, timeout default 30 s, `kill_on_drop(true)` except `spawn_detached` which uses `setsid`/`process_group(0)`), `FakeRunner` (scripted `(program,args) → response`, records calls, errors on unscripted calls). Define `SimError` in `simrack-core` with the process-facing variants (Io, Timeout, NonZeroExit{code,stderr}, Cancelled, NotFound) plus `user_message`/`fix_hint`. M1-01 adds the domain variants (Parse, Unsupported(Capability), InvalidInput, State, ToolMissing{tool,fix}) to the same enum — an additive change, not a second error type. `simrack-proc` depends on it.
**Tests:** timeout kills a `sleep 5`; cancel stops a streaming `yes`; stream preserves line order; missing program → `NotFound`; detached child survives dropping the runner; FakeRunner rejects unscripted calls and records args; a test proving args containing `;`, `$()` and spaces are passed literally (`echo` roundtrip).
**Gate (AUTO):** `cargo test -p simrack-proc` all pass · `just verify`.
**Commit:** `feat(proc): ToolRunner with real and fake implementations`

### M0-07 Spike: iOS rotation, shell and Apple Events (P0) **[HUMAN]**
**Goal:** decide whether iOS rotation ships as P0, P1 (opt-in Accessibility) or is cut; also record the iOS shell and Apple Events facts. Private frameworks are ruled out.
**Details:** in `spikes/ios-rotate/` implement via `osascript` + System Events: click Device ▸ Rotate Left / Rotate Right in Simulator.app (and try Cmd+Left/Right keystrokes as the alternative). Handle: Simulator not running, several simulators booted (target the window whose title contains the device name), Accessibility not granted (detect and report). Check whether the newest Xcode's `simctl` gained any orientation command (`xcrun simctl help`). Measure latency and whether focus is stolen.
Success criteria: works on the current Xcode and the previous major if available; right device when several are booted (iPhone and iPad); < 200 ms; no focus theft; at most one permission (Accessibility) in a dev build.
Also record two adjacent iOS platform truths in ADR 0003:
- **Shell:** run `xcrun simctl spawn <udid> sh` and `xcrun simctl spawn <udid> /bin/sh -c 'echo ok'` on a booted simulator. Note whether an interactive shell works and whether one-shot `simctl spawn <udid> <binary>` is the only option. This decides M4-05's iOS shell capability.
- **Apple Events:** build the spike with the hardened runtime, `com.apple.security.automation.apple-events` and `NSAppleEventsUsageDescription`; test System Events and Terminal; note the TCC prompt and whether it survives re-signing. If the Cmd+Left/Right route works, prefer it for rotation and drop the Apple Events dependency there.
Write `docs/decisions/0003-ios-rotation.md` with a results table, the shell/Apple Events results, and the decision.
**Gate (FILE + HUMAN):** ADR 0003 accepted **P1 opt-in** (human confirmed the DeviceHub window visually rotated on 2026-12-06). Focus theft and 295–357 ms host overhead are recorded; multi-device targeting and final latency are M4-03 acceptance items. iOS shell is absent; Apple Events are avoided by preferring CGEvent. Ask the human only if a future DeviceHub exposes a Rotate command.
**Commit:** `docs: ADR 0003 ios rotation, shell and Apple Events (+spike)`

### M0-08 Spike: Android emulator control (P0) **[HUMAN]**
**Goal:** confirm console commands and AVD config behavior on a real emulator.
**Details:** with one AVD, verify and record outputs for: `adb devices`, `adb -s <serial> emu avd name`, `emu rotate`, `emu geo fix <lon> <lat>`, `emu kill`, `exec-out screencap -p`, `screenrecord` + SIGINT + `pull`, editing `hw.ramSize` / `disk.dataPartition.size` in `config.ini` then cold boot (`-no-snapshot`) and confirming via `adb shell cat /proc/meminfo`, and `emulator -wipe-data`. Note any differences from the `android-tools-adapter` skill and update the skill if reality differs. Save raw outputs under `crates/simrack-android/tests/fixtures/` (use the `fixture-recorder` skill).
Write `docs/decisions/0004-android-control.md` (commands confirmed, quirks, minimum emulator version).
**Gate (FILE + HUMAN):** ADR + fixtures committed; human confirms the emulator was available and results are real. ADR 0004 records the windowed-rotate vs headless, device-side screenrecord stop, and disk-resize/wipe quirks; the disposable AVD was deleted. Approve before M1.
**Commit:** `docs: ADR 0004 android control (+fixtures)`
