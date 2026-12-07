# M2 — CLI
Outcome: `simrack` works from the terminal using the same core. Useful on its own and the base for integrations.

### M2-01 CLI skeleton and device commands (P0)
**Goal:** `simrack list|boot|shutdown|restart|wipe|delete` with `--json`.
**Details:** `clap` derive. Global flags `--json`, `--quiet`. Device selector: exact id, UDID, exact name, or unique case-insensitive prefix; ambiguous → exit 2 with candidates. `boot --wait` blocks until booted. `wipe`/`delete` require `--yes` (no prompt in non-interactive mode; prompt with default No when a TTY). Exit codes: 0 ok, 1 error, 2 usage/ambiguous, 3 tool missing. Errors print `user_message` and `fix_hint`. `SIMRACK_FAKE=1` swaps providers for fixture-backed fakes (used by tests, `just fake`, and perf runs).
JSON schema for `list --json` documented in `docs/cli-schema.md`: array of `{id, platform, name, os_version, state, pinned, disk_bytes}`.
**Tests:** `assert_cmd` tests with `SIMRACK_FAKE=1`: list text and JSON; selector exact/prefix/ambiguous; `wipe` without `--yes` refuses; exit codes; JSON validates against the documented shape using `serde_json` assertions.
**Gate (AUTO):** `cargo test -p simrack-cli` · `SIMRACK_FAKE=1 cargo run -q -p simrack-cli -- list --json | jq 'length'` prints a number > 0 · `just verify`.
**Commit:** `feat(cli): list and lifecycle commands`

### M2-02 `simrack doctor` and shared env check (P0)
**Goal:** one environment check used by the CLI and later the Env screen.
**Details:** `simrack-core::env::check()` returns a list of `{id, title, status: Ready|Missing|Optional|Warning, detail, fix}` for: Xcode (+ license accepted via `xcodebuild -license check`), command line tools (`xcrun simctl help` responds), iOS runtime installed, Android SDK, emulator, platform tools, Java (17+; 25 tested in M0-08), Accessibility access (`Optional`, check stub returns Unknown until M5-04). Note that `sdkmanager` is deprecated in current SDKs (`android sdk` replacement). `doctor` prints a table/`--json`; exit 0 if all required are Ready, else 3.
**Tests:** table-driven with FakeRunner and temp SDK dirs for each status; JSON shape stable.
**Gate (AUTO):** `cargo test -p simrack-core env` · `cargo test -p simrack-cli doctor` · `just verify`. **[HUMAN]** run `cargo run -p simrack-cli -- doctor` on the dev Mac; output must match reality.
**Commit:** `feat(cli): doctor command and shared env check`
