---
name: task-gate-runner
description: Execute exactly one SimRack plan task, run its gate, record the evidence, and commit. Use at the start of every task and before claiming any task is done.
---

# Task gate runner

The plan is the contract. A task is done only when its **Gate** passes, `just verify` passes, and the evidence is written to `docs/progress/PROGRESS.md`.

## Procedure

1. **Read the next unfinished task.**
   - Read `docs/progress/PROGRESS.md`. Take the first row whose state is `todo`.
   - If the row is `blocked`, stop and report the blocker. Do not work around it.
2. **Read only that task.** Open the milestone file named in the row and read the task section. Read `AGENTS.md` rules once per session. Do not read the whole `docs/plan/` folder.
3. **Load the task skill**, if the task names one (`.opencode/skill/<name>/SKILL.md`).
4. **Preflight.**
   - Check the task is not waiting on an earlier gate (ADR, HUMAN decision, fixture).
   - Re-read the exact command shapes from `--help` / `docs.rs` before writing code. Never guess.
5. **Execute the task.** One task only. `cargo check` after every file you write. Keep the change inside the task's stated scope.
6. **Run the gate exactly as written.** Run the commands, capture their output, and do not substitute a weaker check.
7. **Run `just verify`.** If it fails, fix it before recording anything as done.
8. **Record evidence.** Set the row to `done`, add the commit hash, and paste a short command + result summary into the evidence cell. For long output, summarise the key lines (pass counts, measured numbers) — do not paste whole logs.
9. **Commit.** One commit per task: `type(scope): summary`, conventional commits. The body lists the gate evidence and any new dependency with its reason.
10. **Stop.** Do not start the next task in the same context.

## Rules

- **[HUMAN] gates:** stop and ask the person. Do not mark the task done until they reply.
- **Never loosen a gate** or a performance budget to make it pass. A budget change needs a human-approved ADR.
- **Two failures for the same reason = blocker.** Stop, write it under `## Blocked` in `PROGRESS.md`, and ask the human.
- **Needs a Mac setup/credential you don't have:** same blocker protocol.
- **No skipped tests** without `#[ignore]` and a written reason.
- **Never use `std::process::Command` / `tokio::process::Command` outside `simrack-proc`.**
- **Never build a shell string.** Pass argument arrays. No `sh -c` with interpolated input.
- **No `unwrap()` / `expect()` outside tests.** Libraries use `thiserror`; user-facing errors carry a short message plus a fix hint.
- **Never block the UI thread.** Slint runs on the main thread; I/O runs on tokio and reports back through `slint::invoke_from_event_loop`.
- **No hex colors** in `.slint` or CSS component files. Use generated tokens.
- **Never auto-accept Android SDK licenses.**
- **No telemetry or network calls** except downloads the user explicitly asks for.

## Gate evidence format

```
M0-04 | done | a1b2c3d
`cargo xtask tokens --check` → ok; `cargo test -p xtask` → 6 passed; `just verify` → ok
```

If a gate fails, leave the row `in-progress` and write the failing command and the first actionable error line in the evidence cell.

## Blocked format

```
## Blocked
- M1-06 — needs M0-08 fixtures (`emulator -list-avds`, `adb devices`). Human: run the M0-08 spike or provide fixtures.
```
