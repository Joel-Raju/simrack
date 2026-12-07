# SimRack — Execution Plan (v1, macOS)

For OpenCode + DeepSeek. Read this file once per session; then read only the milestone file for your task.

## 1. How to run this with the agent

**Kickoff prompt (first session):**
> Read `AGENTS.md` and `docs/plan/EXECUTION_PLAN.md`. Then open `docs/progress/PROGRESS.md`, take the first `todo` task, read only that task from its milestone file, and execute it with the `task-gate-runner` skill. Stop after the gate passes and the commit is made.

**Per-task prompt (every later session):**
> Continue: read `docs/progress/PROGRESS.md`, execute the next `todo` task using `task-gate-runner`. Stop at any **[HUMAN]** gate or blocker.

Tips for DeepSeek: keep one task per session/context; never paste the whole plan; make it run `cargo check` after each file; when it hallucinates an API, tell it to read `docs.rs` / `--help` and retry.

**Human prerequisites:** a Mac (Apple Silicon or Intel) with current Xcode (license accepted, at least one iOS runtime), Android SDK + command-line tools + JDK 17 + one emulator image, Rust (rustup), `just`, `pnpm`, Node LTS, `jq`, `cargo-deny`, a GitHub repo. An Apple Developer account is needed only for M9 signing.

## 2. Fixed decisions (do not reopen)
| Topic | Decision |
|---|---|
| Name / license | SimRack source is MIT. Slint is used under the free **Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0** — not MIT, and not GPLv3 (which would force the distributed app under GPL). Attribution via `AboutSlint` in the About dialog only; no Slint badge on the site. See ADR 0001. `deny.toml` must allow the exact `LicenseRef` `cargo metadata` reports |
| Stack | Rust (stable, pinned) + Slint; CLI `simrack` on the same core; Next.js (App Router, TS) marketing site; Cargo workspace + pnpm + Turborepo monorepo |
| Platforms | macOS v1 only. iOS Simulator + Google's Android emulator only |
| Control model | SimRack controls the native Simulator/emulator windows. **No embedding** of device displays, ever |
| iOS limits | No RAM/storage resizing and no camera on iOS — those controls do not exist for iOS |
| Telemetry | None. No analytics |
| Daemon | Not in v1. CLI is in v1 |
| iOS rotation | P1 opt-in (ADR 0003): DeviceHub Cmd+←/→ via Accessibility; focus theft accepted with a warning; no private frameworks |
| iOS shell | no interactive shell in the simulator (M0-07); one-shot `simctl spawn` or capability absent |
| Android licenses | Never auto-accepted |
| Themes | Light = "Cloud" (mockup A), Dark = "Night" (mockup G); follows OS by default |

## 3. Pragmatic deviations from the mockups (confirm with the human before M3)
1. **Location screen:** v1 has coordinate entry, saved spots and presets — **no map** (map tiles/geocoding are post-v1). Route playback is a stretch task.
2. **Menu bar:** v1 uses a native tray menu (`tray-icon`) with pinned devices. The neumorphic popover from the mockup is post-v1.
3. **Updates:** no in-app updater in v1 (Homebrew/manual). Hide the "Check for updates" setting.
4. **Android status-bar demo mode, airplane mode on iOS, route playback:** post-v1.
5. **URL scheme `simrack://`:** stretch (M7-05).
6. Dials from exploration C are not in v1 UI except Android resource sliders.

### 3.1 Platform truths to verify before promising them
These are not reopened decisions; they are facts that must be checked in a spike before the task is scheduled as P0.

1. **iOS shell:** confirm in M0-07 (ADR 0003) that `xcrun simctl spawn <udid> sh` works on the current runtime. If it does not, M4-05 ships one-shot `simctl spawn` commands and the iOS shell capability is absent (hidden with a reason), not faked.
2. **Apple Events:** rotate (System Events) and open-shell (Terminal) need the hardened-runtime entitlement `com.apple.security.automation.apple-events`, an `NSAppleEventsUsageDescription`, and user TCC consent. A dev build can pass without these and the notarized build then fails. Test with a signed build in M0-07/ADR 0003 and list them in M9-03.
3. **Tray menu:** `tray-icon` + `muda` must integrate with Slint's `NSApplication` event loop. Check it in M0-05/ADR 0006; the fallback is a minimal native menu via `objc2` or deferring the tray to post-v1.
4. **iOS rotation:** ADR 0003 outcome is **P1 opt-in** (DeviceHub Cmd+←/→, Accessibility explainer, focus-theft warning). If a future DeviceHub exposes a Rotate command, revisit; private frameworks remain ruled out. The iOS shell is absent; use one-shot `simctl spawn` or hide it.

## 4. Architecture reference

### 4.1 Workspace layout
```
simrack/
├─ apps/desktop/            # binary crate `simrack-desktop` (wires UI + core)
├─ apps/web/                # Next.js marketing site
├─ crates/
│  ├─ simrack-core/         # domain model, DeviceProvider trait, store, config, env check
│  ├─ simrack-proc/         # ToolRunner trait, RealRunner, FakeRunner
│  ├─ simrack-ios/          # simctl/xcodebuild adapter
│  ├─ simrack-android/      # sdk discovery, avdmanager/sdkmanager/emulator/adb adapter, config.ini
│  ├─ simrack-sdk/          # download manager (sdkmanager / xcodebuild), license flow
│  ├─ simrack-ui/           # Slint components, screens, view-models
│  └─ simrack-cli/          # binary `simrack` (clap)
├─ xtask/                   # `cargo xtask tokens|contrast|docs`
├─ packages/design-tokens/  # tokens.json (single source of truth)
├─ packages/integrations/   # expo, flutter, kmp helpers
├─ docs/                    # design.md, plan, ADRs (docs/decisions), progress
├─ spikes/                  # throwaway spike code (not shipped)
├─ scripts/                 # perf, fixtures, release
├─ justfile  rust-toolchain.toml  Cargo.toml  pnpm-workspace.yaml  turbo.json  deny.toml
```

### 4.2 Core types (starting point; refine with tests)
```rust
pub enum Platform { Ios, Android }
pub enum DeviceState { ShutDown, Booting, Booted, ShuttingDown, Unknown }
pub struct DeviceId(pub String);               // "ios:<udid>" | "android:<avd-name>"
pub struct BootOptions { pub cold: bool, pub headless: bool }
pub struct CreateOptions { pub name: String, pub device_type: String, pub runtime: String }
pub struct Device {
    pub id: DeviceId, pub platform: Platform, pub name: String,
    pub os_version: String,                    // "iOS 18.2" | "Android 15 (API 35)"
    pub model: String, pub state: DeviceState,
    pub disk_bytes: Option<u64>, pub last_used: Option<std::time::SystemTime>,
    pub pinned: bool, pub serial: Option<String>, // android emulator serial when booted
}
pub enum Capability { Boot, Shutdown, Restart, Wipe, Delete, Screenshot, Record, Rotate,
    Location, OpenShell, OpenUrl, Push, Appearance, StatusBar, AddMedia, Install, ResourceEdit, CameraConfig }
#[async_trait::async_trait]
pub trait DeviceProvider: Send + Sync {
    fn platform(&self) -> Platform;
    async fn list(&self) -> Result<Vec<Device>, SimError>;
    fn capabilities(&self, d: &Device) -> CapabilitySet;
    async fn boot(&self, id: &DeviceId, opts: BootOptions) -> Result<(), SimError>;
    async fn shutdown(&self, id: &DeviceId) -> Result<(), SimError>;
    async fn wipe(&self, id: &DeviceId) -> Result<(), SimError>;
    async fn delete(&self, id: &DeviceId) -> Result<(), SimError>;
    async fn screenshot(&self, id: &DeviceId, out: &Path) -> Result<(), SimError>;
    async fn create(&self, options: &CreateOptions) -> Result<DeviceId, SimError>;
    // ...one method per capability; unsupported ones return SimError::Unsupported
}
#[async_trait::async_trait]
pub trait ToolRunner: Send + Sync {
    async fn run(&self, cmd: ToolCommand) -> Result<ToolOutput, SimError>;          // timeout enforced
    async fn spawn_stream(&self, cmd: ToolCommand) -> Result<ToolStream, SimError>; // lines + cancel
    async fn spawn_detached(&self, cmd: ToolCommand) -> Result<u32, SimError>;      // new process group
}
```
`ToolCommand { program: PathBuf, args: Vec<OsString>, env, timeout, stdin: Option<Vec<u8>> }`. `FakeRunner` matches exact arg arrays against scripted responses and records calls.

### 4.3 State flow
Providers → refresh engine (watch `device_set.plist` / `~/.android/avd` with `notify`, plus adaptive polling: 2 s while any device is booting/booted and the window is visible, 10 s otherwise, paused when hidden) → `Store` (tokio `watch` snapshot of `Vec<Device>`) → view-model diff → Slint models. Commands flow the other way: UI → `Command` enum → dispatcher → provider → result event → toast/state.

### 4.4 Config and paths
`directories` crate: config `~/Library/Application Support/SimRack/config.toml` (theme, terminal choice, pinned ids, saved locations, SDK path override, confirm-destructive, reduce-motion), logs `~/Library/Logs/SimRack/` (rotated, no PII), screenshots/recordings `~/Pictures/SimRack/`, Launch at login `~/Library/LaunchAgents/dev.simrack.app.plist` (M6-01 only; prefer `SMAppService` on macOS 13+ if it is simpler to make reliable).

### 4.5 Performance budgets
Startup < 700 ms · idle RSS < 150 MB (20 devices < 200 MB) · idle CPU < 1% · binary < 25 MB/arch · action ack < 50 ms. Revised in ADR 0002 after the M0-05 spike; Skia/Slint 1.18.1 baseline ~128 MB, ~288 ms, 12 MB with LTO/strip. Release profile: `lto="fat"`, `codegen-units=1`, `strip=true`, `panic="abort"`.

### 4.6 Engineering standards (pragmatic)
`cargo fmt`, `clippy -D warnings`, `cargo deny`, tests with `FakeRunner` + fixtures, `tracing` logs, ADRs for non-obvious decisions (`docs/decisions/NNNN-title.md`: context, decision, consequences), conventional commits, small PRs/commits. No mocks of our own code beyond `FakeRunner`. Integration tests that need real simulators are `#[ignore]` and run via `just it-ios` / `just it-android`.

## 5. Design reference

### 5.1 `packages/design-tokens/tokens.json` (create in M0-04)
```json
{
 "color": {
  "canvas":{"light":"#E8F0F8","dark":"#20242C"},
  "surface":{"light":"#EDF3FA","dark":"#262B34"},
  "shadow-dark":{"light":"#C9D6E6","dark":"#15181E"},
  "shadow-light":{"light":"#FFFFFF","dark":"#2F3541"},
  "text":{"light":"#2B3446","dark":"#E6EAF0"},
  "text-muted":{"light":"#55627A","dark":"#A3ACBB"},
  "accent":{"light":"#D4432B","dark":"#EB5E3D"},
  "accent-top":{"light":"#C0392B","dark":"#FF7A5A"},
  "accent-edge":{"light":"#9E2E1B","dark":"#B8412A"},
  "accent-glow":{"light":"#E5B4A8","dark":"#4A2A24"},
  "on-accent":{"light":"#FFFFFF","dark":"#1A1210"},
  "on-accent-muted":{"light":"#FFFFFF","dark":"#3A1A12"},
  "key-top":{"light":"#F6F9FC","dark":"#2E3440"},
  "key-bottom":{"light":"#DCE5F0","dark":"#232832"},
  "key-edge":{"light":"#B5C4D8","dark":"#14171C"},
  "destructive":{"light":"#B3321E","dark":"#FF8A7A"},
  "track-fill":{"light":"#9FB3CF","dark":"#5C6B85"},
  "off":{"light":"#5E6A7C","dark":"#8A97AD"},
  "status-ok":{"light":"#1F7A3A","dark":"#3DDC84"},
  "status-warn":{"light":"#8A6200","dark":"#E0A100"},
  "display-bg":{"light":"#14161A","dark":"#0E1014"},
  "display-bezel":{"light":"#2A2D33","dark":"#2A2D33"},
  "display-text":{"light":"#FF8A5B","dark":"#FF8A5B"},
  "display-heading":{"light":"#FFB08C","dark":"#FFB08C"},
  "display-grille":{"light":"#FF8A5B","dark":"#FF8A5B"}
 },
 "opacity":{"grille":0.7},
 "radius":{"card":22,"key":20,"field":16,"pill":14,"switch":17},
 "space":[4,8,10,12,14,16,20,22,28],
 "type":{"ui":"Space Grotesk","mono":"JetBrains Mono",
         "display":38,"logo":26,"title":17,"body":15,"caption":13,"mono-label":12,"mono-value":14},
 "shadow":{
  "raised":[8,8,18],"raised-sm":[4,4,9],"inset":[4,4,9],"inset-sm":[3,3,7],
  "key":{"edge":6,"blur":18,"y":12},"key-pressed":{"edge":2}},
 "motion":{"press":80,"release":120,"state":150,"switch":160,"panel":200,"toast-in":220,"toast-out":160,"pulse":1200}
}
```

### 5.2 Component specs (full detail in `docs/design.md`)
Key (radius 20, min height 92 console / 64 small, press travel 4 px), Pill (min 44, selected = inset), InsetField (radius 16), Switch (64×34, knob 24), Slider (track 12, thumb 28), DeviceCard (min 64, radius 22, selected ring 2 px accent), DisplayPanel (always dark, grille 150×64), LED (11 px; green/amber-pulse/grey, always with text). Window 1200×760 reference, min 960×600, sidebar 330, padding 28.

### 5.3 Mockup reference
The visual mockups live in the Claude artifact "SimRack — Mockup". Only the **main window** (boards Light Cloud and Dark Night) is approved. Wizard, Location, Menu bar, Settings and Environment check exist as exploratory boards, not final specs.

The implementation contract is `docs/design.md` §5–6 plus this file. Where a screen has no final spec, the agent builds from the component rules, presents the result at the task's **[HUMAN]** gate, and changes it there — it must not invent a new visual language. The menu-bar popover remains post-v1; the command palette is specified in `design.md` §8.3. If the agent cannot open the artifact, that is not a blocker.

## 6. Task format and gates
Each task has: **Goal**, **Details** (files, signatures, behavior), **Steps** (only when order matters), **Gate** (commands and expected result), **Commit**. A task also lists its cross-milestone inputs; do not start it before they exist.
Gate kinds: **AUTO** (run commands), **FILE** (named file exists with required content), **HUMAN** (stop and ask the person to look at or run something). A task is done only when its Gate passes and `just verify` passes. Priority tags: **P0** must ship in v1, **STRETCH** do only if time allows, after all P0 tasks of the milestone.

## 7. Milestone index
| Milestone | File | Outcome |
|---|---|---|
| M0 Foundations & spikes | `M0-foundations.md` | Repo, CI, tokens, runner, shadow and rotation spikes decided |
| M1 Core & providers | `M1-core-providers.md` | Listing and lifecycle for iOS and Android with tests |
| M2 CLI | `M2-cli.md` | `simrack list/boot/shutdown/restart/wipe/delete/doctor` |
| M3 Desktop shell | `M3-desktop-shell.md` | Themed app, sidebar, console, lifecycle, palette, perf gates |
| M4 Runtime controls | `M4-runtime-controls.md` | Screenshot, record, rotate, location, shell, links, appearance |
| M5 Create flow & SDK | `M5-create-sdk.md` | Wizard, downloads, env check, onboarding, Android resources |
| M6 Settings & polish | `M6-settings-polish.md` | Settings, tray menu, errors, accessibility, dark QA |
| M7 Integrations | `M7-integrations.md` | CLI helpers, Expo/RN, Flutter, KMP |
| M8 Website & docs | `M8-website-docs.md` | Next.js site, docs, download page |
| M9 Release | `M9-release.md` | Security review, packaging, notarization, Homebrew, acceptance |

Recommended order: M0 → M1 → M2 → M3 → M4 → M5 → M6 → M7 → M9; M8 can run any time after M2 (it only needs tokens and the CLI).

## 8. Definition of done for v1
All P0 tasks done with gates passed · `just verify`, `just perf`, `just web` pass · every P0 task traced to a test or manual check in `docs/traceability.md` (if a PRD is supplied later, add its requirement IDs to that table) · acceptance script run on a clean Mac · signed, notarized `.dmg` published · site live · `docs/decisions/` ADRs 0001–0004 present.
