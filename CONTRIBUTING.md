# Contributing to SimRack

SimRack is a free, MIT-licensed macOS app and CLI for iOS Simulators and
Android emulators. Contributions are welcome, especially around the
integrations, device providers and documentation.

## Prerequisites

- macOS 13 or newer.
- Xcode with at least one iOS runtime, and/or the Android SDK with an emulator.
- Rust 1.96.0 via `rustup` (the repository pins it in `rust-toolchain.toml`).
- `just`, `pnpm` 12 and Node.js 24.
- `cargo-deny` for the license and advisory checks.

## Setup

```sh
git clone https://github.com/Joel-Raju/simrack.git
cd simrack
just verify
just run
```

`just run` builds and opens `target/debug/SimRack.app`. `just fake` runs the app
against the committed fixtures without touching real devices.

## Workflow

1. Pick the next task in `docs/progress/PROGRESS.md` or open an issue first for
   a new idea.
2. Read only the matching milestone file in `docs/plan/`.
3. Keep the change scoped to one task.
4. Run the task gate, then `just verify`.
5. Record the evidence in `PROGRESS.md` and commit with a conventional message.

Do not start several plan tasks in one branch. Human-gated tasks stay open until
the person confirms them.

## Code rules

- Every external command goes through the `ToolRunner` trait in
  `crates/simrack-proc`. Never call `std::process::Command` or
  `tokio::process::Command` elsewhere, and never build a shell string.
- No `unwrap()` or `expect()` outside tests. User-facing errors carry a short
  message and a fix hint.
- Never block the Slint UI thread. I/O runs on the tokio runtime and reports
  back through `slint::invoke_from_event_loop`.
- Colors, radii, spacing and motion come from the generated design tokens. No
  hex colors in `.slint` or CSS component files.
- No telemetry, analytics or unrequested network calls.
- Never accept Android SDK licenses automatically.
- Tests must be deterministic. Use fixtures and `FakeRunner` rather than a
  developer's local simulators.

## Useful commands

```sh
just verify      # fmt, clippy, tests, cargo-deny
just cli -- list # CLI
just fake        # app against fixtures
just perf        # performance budgets
just web         # website lint, typecheck, build
```

The website lives in `apps/web`; run it with `pnpm -F @simrack/web dev`.

## Commit messages

Use conventional commits, for example:

```text
feat(ios): add runtime download
fix(android): reject a shutdown emulator before adb
docs(integrations): explain Expo device ids
ci: build the universal DMG
```

The body should mention the gate evidence and any new dependency with the reason
for it.

## Pull requests

- Keep the description short: what changed, why, and how it was tested.
- List the exact commands you ran.
- Include screenshots for UI changes in both themes.
- Do not mix generated files with unrelated refactors.
- Confirm that the change is MIT-compatible and that any third-party asset has
  its license recorded in `THIRD_PARTY_LICENSES.md`.

## Security

Do not open a public issue for a vulnerability. Use GitHub's private
vulnerability reporting for the repository, or contact the maintainer through
GitHub, and include a minimal reproduction and the affected version.

## License

By contributing, you agree that your contribution is licensed under the MIT
License, the same license as the project.
