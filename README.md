# SimRack

[![Rust](https://github.com/Joel-Raju/simrack/actions/workflows/rust.yml/badge.svg)](https://github.com/Joel-Raju/simrack/actions/workflows/rust.yml)
[![Web](https://github.com/Joel-Raju/simrack/actions/workflows/web.yml/badge.svg)](https://github.com/Joel-Raju/simrack/actions/workflows/web.yml)
[![Desktop DMG](https://github.com/Joel-Raju/simrack/actions/workflows/desktop.yml/badge.svg)](https://github.com/Joel-Raju/simrack/actions/workflows/desktop.yml)

SimRack is the free, MIT-licensed macOS device layer for React Native, Expo,
Flutter and Kotlin Multiplatform. It creates, boots and controls iOS Simulators
and Android emulators, then hands the right device id to the toolchain you
already use. The same core powers the `simrack` CLI.

**Status:** pre-alpha. The desktop app, CLI, integrations, docs and website are
live at <https://simrack.vercel.app>. Signed and notarized release packaging is
being finished.

![SimRack main console](apps/web/public/screens/main-light.webp)

## Screenshots

| New device | Settings | Environment |
|---|---|---|
| <img src="apps/web/public/screens/wizard-light.webp" alt="SimRack new device wizard" width="280"> | <img src="apps/web/public/screens/settings-light.webp" alt="SimRack settings" width="280"> | <img src="apps/web/public/screens/env-light.webp" alt="SimRack environment check" width="280"> |

The web app ships the same captures in light and dark themes under
`apps/web/public/screens/`.

## Features

### Device lifecycle

- Create iOS Simulators and Android AVDs from one wizard.
- Boot, shut down, restart, wipe and delete with live state updates.
- Boot a whole rack from `simrack.json`, or the newest runtime with
  `simrack run --latest`.
- See Android RAM, cores and storage; unsupported iOS controls stay hidden
  instead of pretending.

### Runtime controls

- Appearance and iOS status bar overrides.
- Location, saved spots and clear.
- Rotation for iOS and Android; iOS rotation is opt-in through macOS
  Accessibility.
- Open URL, push notifications, screenshots and screen recording.
- Open an Android shell; iOS intentionally has no fake shell.
- Per-device busy state and destructive-action confirmation.

### SDK and downloads

- Browse Android system images and installed simulators.
- See sizes before downloading; download only what you choose.
- Never accept Android SDK licenses automatically.
- Surface missing Xcode, Android SDK, `adb`, emulator and JDK tools with fix
  hints.

### Integrations

- **React Native / Expo:** boot first, then run or open the Metro URL.
- **Flutter:** resolve the simulator UDID or emulator serial and attach
  `flutter run` with hot reload keys intact.
- **Kotlin Multiplatform:** `simrackBootIos` and `simrackBootAndroid` Gradle
  tasks that call `simrack boot --wait --json`.
- **URL scheme:** `simrack://boot?device=…` and `simrack://screenshot`.

### CLI

- `simrack list`, `boot`, `shutdown`, `restart`, `wipe`, `delete`,
  `screenshot`, `record`, `rotate`, `location`, `open-url`, `push` and `shell`.
- `wait-booted`, `up`, `run --latest` and JSON output for scripts.
- `expo`, `rn` and `flutter` helpers.
- Clear exit codes and fix hints.

### Desktop

- Native Slint UI with a Tactile Instrument visual system.
- Light and dark themes, reduced motion and keyboard shortcuts.
- Menu-bar tray with pinned-device actions.
- Settings, first-run onboarding and environment check.
- Launch at login through a LaunchAgent.

### Privacy

- No telemetry, no analytics and no account.
- Network access only for the SDK or runtime download you start.
- Local config and logs; nothing is uploaded.

## Install

The supported target is macOS 13 or newer. Windows and Linux are planned after
v1.

### GitHub Releases

Once a tagged release is published, download the latest `.dmg` from
[GitHub Releases](https://github.com/Joel-Raju/simrack/releases/latest), open it
and drag SimRack to Applications. Until then, the `Desktop DMG` workflow builds
an unsigned artifact on every push to `main`; download it from the latest
Actions run.

Tagging `v0.1.0` (or any `v*` tag) publishes the DMG and its SHA-256 file on the
GitHub Release. Signed and notarized builds are produced when the Apple
Developer secrets are configured; otherwise the app is unsigned and macOS
requires right-click → **Open** the first time. The setup is documented in
[`docs/release.md`](docs/release.md).

### Homebrew

```sh
brew tap joel-raju/simrack
brew install --cask simrack
```

The Homebrew tap is not published yet; use the DMG or build from source.

### Build from source

You need Xcode, the Android SDK, Rust and `just`.

```sh
git clone https://github.com/Joel-Raju/simrack.git
cd simrack
just run
```

Build the CLI on its own:

```sh
cargo build -p simrack-cli
target/debug/simrack --help
```

## CLI quickstart

```sh
simrack list
simrack boot "iPhone 17 Pro" --wait
simrack screenshot "iPhone 17 Pro"
simrack rotate "Pixel 9a" left
simrack open-url "iPhone 17 Pro" https://example.com
```

Every read command supports `--json`. The full reference is generated from the
clap definitions at `simrack --help` and on the docs site.

## Development

```sh
just verify      # fmt check, clippy (-D warnings), tests, cargo-deny
just run         # build and open the macOS app
just cli -- list # run the CLI
just fake        # app against fixture data
just perf        # performance budgets
just web         # website lint, typecheck and build
```

The website lives in `apps/web` (Next.js App Router, CSS Modules over generated
design tokens). The desktop app is Rust + Slint. See
[`docs/plan/EXECUTION_PLAN.md`](docs/plan/EXECUTION_PLAN.md) for architecture
and [`docs/progress/PROGRESS.md`](docs/progress/PROGRESS.md) for the task log.

Useful docs:

- [`docs/cli-schema.md`](docs/cli-schema.md) — CLI JSON shapes
- [`docs/integrations/`](docs/integrations) — Expo/RN, Flutter and KMP guides
- [`docs/url-scheme.md`](docs/url-scheme.md) — `simrack://` links
- [`docs/release.md`](docs/release.md) — Vercel hosting and macOS release builds
- [`docs/decisions/`](docs/decisions) — architecture decisions

## Contributing

Read [`CONTRIBUTING.md`](CONTRIBUTING.md) for the development workflow, code
rules and pull-request checklist. The launch checklist lives in
[`docs/launch.md`](docs/launch.md).

## License

SimRack source is MIT. Slint is used under the Slint Royalty-free Desktop,
Mobile, and Web Applications License 2.0 and is attributed in the app's About
dialog. Fonts use the SIL Open Font License and icons use the Lucide ISC
license. See [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md).
