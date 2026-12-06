# SimRack

SimRack is a free, MIT-licensed macOS app for creating and controlling iOS Simulators and Android emulators. It ships with a `simrack` CLI built on the same core.

**Status:** pre-alpha, foundations (M0). See [`docs/plan/EXECUTION_PLAN.md`](docs/plan/EXECUTION_PLAN.md) for the plan and [`docs/progress/PROGRESS.md`](docs/progress/PROGRESS.md) for the task log.

## Development

Prerequisites: current Xcode with at least one iOS runtime, Android SDK + emulator, Rust (the pinned toolchain installs via rustup), `just`, `pnpm`, Node LTS, `jq`, `cargo-deny`.

```sh
just verify      # fmt check, clippy, tests, cargo-deny
just run         # desktop app (M3+)
just cli -- list # CLI
just fake        # desktop app against fixture data
```

## License

SimRack's source is MIT. Slint is used under the Slint Royalty-free Desktop, Mobile, and Web Applications License 2.0 with attribution; see [`docs/decisions/0001-slint-license.md`](docs/decisions/0001-slint-license.md). Slint's own license is not MIT.
