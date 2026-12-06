---
name: fixture-recorder
description: Record real tool output into committed fixtures for FakeRunner, with redaction and version stamps. Use before writing any parser or FakeRunner script for simctl, adb, emulator, avdmanager or sdkmanager.
---

# Fixture recorder

Fixtures make provider tests deterministic. Record them from a real machine, commit them, and keep them free of personal data.

## Rules

- **Read-only commands only.** Do not boot, wipe, install, accept a license, or write during recording.
- **No secrets, no PII.** Redact home directories, hostnames, usernames, serial numbers, account names and API keys.
- **Stamp versions.** The fixture must say which Xcode / Android SDK / emulator version produced it.
- **Raw + normalized.** Keep the raw output untouched under `raw/` and the redacted, stable copy under the fixture directory the tests read.
- **Deterministic.** Sort JSON keys or normalize whitespace only if the parser should not care; otherwise keep the real ordering.
- **Never modify files outside the repo** while recording.
- **Do not add fixtures by hand** unless the task says so. Synthetic fixtures are allowed for edge cases, but they must be labelled.

## Layout

```
{ crate }/tests/fixtures/{tool}/
├─ raw/                  # untouched capture (gitignored only if large/sensitive)
├─ {case}.json           # normalized output used by tests
└─ VERSIONS.md           # tool versions + capture date + command
```

Use stable case names: `typical`, `empty`, `unavailable-and-unknown-fields`, `malformed`.

## Script

`scripts/record-fixtures.sh` records read-only commands. It must:

1. Verify the tool exists and print its version.
2. Run the command with argument arrays.
3. Pipe the output through the redactor.
4. Write the normalized fixture and append to `VERSIONS.md`.
5. Never accept prompts (licenses, "press any key").

Example capture set:

- iOS: `xcrun simctl list -j devices|runtimes|devicetypes`
- Android: `emulator -list-avds`, `adb devices -l`, `sdkmanager --list`, `avdmanager list device -c`
- emulator: one boot log, `adb shell getprop sys.boot_completed`, `adb exec-out screencap -p | wc -c`

## After recording

- Load the fixture in a test through `FakeRunner`.
- Assert the exact `(program, args)` array the provider builds.
- Add at least one edge-case fixture (empty, unavailable device, unknown fields, malformed).
- Regenerate when a tool version changes and note it in `VERSIONS.md`.
