---
name: perf-budget-check
description: Measure SimRack against its performance budgets and enforce PASS/FAIL in just perf and CI. Use for M3-07 and any change that risks startup, memory, CPU or binary size.
---

# Performance budget check

Never loosen a budget to make a run pass. A budget change needs a human-approved ADR.

## Budgets

| Budget | Target |
|---|---|
| Startup | < 300 ms (median) |
| Idle RSS | < 60 MB with 5 fake devices; < 90 MB with 20 |
| Idle CPU | < 1% |
| Binary size | < 25 MB per arch |
| Action acknowledgment | < 50 ms |
| Frame time | < 8 ms at 120 Hz |

## Measurement rules

- Use a **release** build (`--release`, LTO, stripped) built by the same profile as packaging.
- Use `SIMRACK_FAKE=1` with a fixed fake-device count. Do not measure with real simulators booted.
- **Warm up**, then take the median of at least 5 runs. Record min/median/max.
- Startup = process start to the `interactive` log line emitted after the first frame that shows data. Do not measure the splash or the window creation only.
- Idle = no input, no device booting, window visible (unless the budget is for hidden), measured for at least 10 s after settling.
- Measure RSS with `ps -o rss=` or `footprint`; state which one.
- Measure size with `du -k` on the stripped universal binary, per arch.
- Close other apps and note the machine (model, macOS, Xcode) in the output.

## Scripts

`scripts/perf/startup.sh`, `rss.sh`, `cpu.sh`, `size.sh`, driven by `just perf`:

- Build once, run all scripts, print a table with PASS/FAIL and the measured number.
- Exit non-zero if any budget fails.
- Write a machine-readable summary to `target/perf/report.json` for CI.

## When a budget fails

1. Re-run once to rule out noise.
2. Profile (Instruments / `samply`) and identify the cause.
3. Fix the cause, then re-run.
4. If the budget is genuinely wrong, write an ADR with evidence and ask the human. Never edit the threshold silently.

## CI

- Run `just perf` on `macos-latest`.
- Report-only for the first week, then blocking.
- CI numbers are noisier than local ones: use the same median-of-5 method and keep the raw output as an artifact.
