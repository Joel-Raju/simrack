# SimRack — Agent Instructions

SimRack is a free, MIT-licensed macOS desktop app (Rust + Slint) plus a `simrack` CLI for creating and controlling iOS Simulators and Android emulators. A Next.js marketing site lives in the same monorepo. Windows/Linux come after v1 and are out of scope for this plan.

## Read first, every session
1. `docs/progress/PROGRESS.md` — find the next unfinished task.
2. `docs/plan/EXECUTION_PLAN.md` — rules, fixed decisions, architecture, tokens (read once per session).
3. Only the milestone file that contains your task, e.g. `docs/plan/M3-desktop-shell.md`.
4. Load the skill named in the task, if any (`.opencode/skill/<name>/SKILL.md`).
Do not read the whole `docs/plan/` folder. Keep your context small.

## Hard rules
- One task at a time. Finish its **Gate** (run the commands, paste the output into PROGRESS.md) before starting the next task.
- Never guess a crate API, CLI flag or Slint property. Check `docs.rs`, `cargo doc`, `<tool> --help`, or the Slint docs. Run `cargo check` after every file you write.
- Every external command goes through the `ToolRunner` trait in `crates/simrack-proc`. Never call `std::process::Command` or `tokio::process::Command` anywhere else. Never build a shell string; pass argument arrays. Never use `sh -c` with interpolated input.
- No `unwrap()`/`expect()` outside tests. Libraries use `thiserror`; user-facing errors carry a short message plus a fix hint.
- Never block the UI thread. Slint runs on the main thread; all I/O runs on the tokio runtime and reports back through `slint::invoke_from_event_loop`.
- Be honest about platform limits: use the capability system, never fake an unsupported control. iOS simulators have no RAM/storage resizing — do not add it.
- No telemetry, analytics or network calls except where a task explicitly says so (SDK/runtime downloads the user asks for).
- Never auto-accept Android SDK licenses. Never modify files outside the repo, except app config/data paths named in the plan.
- Colors, radii, spacing and motion come from generated tokens. No hex values in `.slint` or CSS component files.
- New dependency? Prefer std/existing deps. If you add one, note why in the commit body and run `cargo deny check`.
- A task is **not done** if any gate command fails, any test is skipped without `#[ignore]` + reason, or `just verify` fails.
- If a gate fails twice for the same reason, or a task needs a Mac setup/credential you don't have, STOP and write the blocker in PROGRESS.md under "Blocked", then ask the human. Do not work around it.
- Tasks marked **[HUMAN]** need a person: stop at that gate and ask.

## Commands
- `just verify` — fmt check, clippy (-D warnings), tests, cargo-deny. Must pass before every commit.
- `just run` — run the desktop app. `just cli -- <args>` — run the CLI.
- `just fake` — run the app against fixture data (`SIMRACK_FAKE=1`).
- `just perf` — performance budgets. `just web` — web verify (lint, typecheck, build).

## Commits
One commit per task: `type(scope): summary` (conventional commits), body lists gate evidence. Example: `feat(ios): list simulators from simctl JSON`.

## Skills (in `.opencode/skill/`)
`task-gate-runner`, `simctl-adapter`, `android-tools-adapter`, `slint-neumorphic-ui`, `fixture-recorder`, `perf-budget-check`.
