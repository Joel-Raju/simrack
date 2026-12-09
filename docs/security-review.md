# Security and robustness review

Date: 2026-12-09 · Task M9-01

## Summary

- All external commands go through `simrack-proc`; there are no direct
  `std::process::Command` or `tokio::process::Command` calls outside it.
- Production code never builds a shell string. The only `sh -c` construction is
  a runner streaming test.
- Device names, ids and package names are passed as argv entries. The command
  builder tests cover hostile names and exact argument arrays.
- `cargo audit` reports no vulnerabilities. Seven unmaintained transitive
  advisories remain and are accepted in `deny.toml`/documented below.
- `cargo deny check` passes advisories, bans, licenses and sources.
- Clippy runs with `-D clippy::unwrap_used -D clippy::expect_used`; the only
  `unwrap`/`expect` calls are in test modules (allowed by `clippy.toml`).
- The desktop app installs a panic hook that writes the panic to the rolling
  file log and then runs the default hook.
- Active recordings are finalized on quit. The download manager streams through
  the runner without creating temporary files.
- Android SDK licenses are never accepted automatically; both the read-only and
  install paths only send `y` when the user chose Accept.
- The app bundle copies the MIT, Slint royalty-free, font OFL and Lucide ISC
  notices, and the About dialog embeds `AboutSlint`.
- Two parser proptests assert that malformed `simctl` JSON and `sdkmanager
  --list` output cannot panic.

## Subprocess boundary

```sh
grep -rnE "std::process::Command|tokio::process::Command" \
  crates apps xtask --include="*.rs" | grep -v "crates/simrack-proc"
```

No output. Providers and the SDK manager build `ToolCommand` values and hand
them to a `ToolRunner`; `RealRunner` is the only implementation that spawns a
process. `FakeRunner` scripts the same call keys in tests.

## Shell strings

```sh
grep -rn "sh -c" crates apps xtask --include="*.rs"
```

No output. `crates/simrack-proc/src/lib.rs` has a streaming test that passes
`"sh"` and `"-c"` as separate argv entries; it is test-only and does not use
interpolated input. The terminal helper also passes the command as an
`osascript` argument rather than embedding it in the script:

- `terminal_scripts_pass_the_command_as_argv` asserts the script uses
  `item 1 of argv` and contains no `{}` placeholder.
- `shell_command_quoting_table` covers spaces, quotes, semicolons, backticks,
  newlines and non-ASCII names.

## Command builders and hostile input

| Area | Tests |
|---|---|
| iOS `simctl` | `command_builder_uses_exact_arguments`, `invalid_name_is_rejected_before_any_command`, `android_id_is_rejected_before_any_command` |
| iOS rotation | `rotate_passes_the_device_name_as_an_osascript_argument` — a name containing `do shell script "echo pwned"` stays a separate argv item and never enters the script |
| iOS push | `push_rejects_invalid_json_before_running_simctl` |
| Android lifecycle | `list_command_arguments_are_exact`, `lifecycle_create_rejects_hostile_input_before_any_command`, `lifecycle_rejects_ios_ids_before_any_command` |
| Android shell | `shell_command_uses_adb_serial_shell`, `shell_command_rejects_a_shutdown_emulator` |
| Android screenshots | `screenshot_rejects_a_shutdown_emulator`, `screenshot_rejects_non_png_bytes` |
| SDK install | `license_choice_only_accepts_on_accept`, `android_licenses_never_accepts`, `ios_download_uses_xcodebuild` |
| URL handling | `openurl::tests::url_validation_table` rejects spaces, control characters, missing schemes and non-HTTP schemes |
| CLI | `assert_cmd` tests cover JSON shapes and exit codes; command arguments stay arrays |

The exact command shapes are also asserted, so a refactor that joins arguments
into one string fails a test.

## Panic handling

`apps/desktop/src/logging.rs` installs a hook after the rolling file logger
starts:

```rust
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(panic = %info, "application panicked");
        default_hook(info);
    }));
}
```

`main` calls it immediately after `logging::init`, before config, providers or
the Slint window. The default hook still prints to stderr, so terminal runs are
unchanged.

## Recordings and temporary files

- `main` drains `RECORDINGS` after the Slint event loop returns, calls
  `RecordMachine::quit` and asks the provider to stop the recording.
- `record::tests::recording_quit_finalizes` covers the quit path.
- Downloads use `ToolCommand::stdin` and streamed runner output; no scratch file
  is created. Tests that need a filesystem use `tempfile::TempDir`, which
  removes its directory on drop.

## Android SDK licenses

`DownloadManager::android_licenses` runs `sdkmanager --licenses` with `n` on
stdin. `install_command` sends `y` only when the UI passes
`LicenseChoice::Accept`; `LicenseChoice::Keep` sends `n`. The tests
`android_licenses_never_accepts` and `license_choice_only_accepts_on_accept`
assert the bytes on stdin.

## Dependency audit

```sh
cargo audit
```

Result: 0 vulnerabilities, 7 allowed warnings for unmaintained transitive
crates:

| Crate | Path | Note |
|---|---|---|
| `bincode` | Target-specific transitive dependency | Not in the macOS graph |
| `chrono` | `i-slint-core` | Slint 1.18.1 |
| `pin-utils` | `accesskit` | Slint backend |
| `ttf-parser` | `winit` / `sctk-adwaita` | Slint windowing |
| `zbus_names`, `zvariant`, `zvariant_derive` | `accesskit` / `zbus` | Slint backend |

`deny.toml` records the Slint-lockstep exceptions with the ADR 0002 note. The
unmaintained warnings have no replacement in the pinned Slint 1.18.1 release.
`serde` was updated from the yanked 1.0.229 to 1.0.230 as part of this review.

```sh
cargo deny check
```

Result: `advisories ok, bans ok, licenses ok, sources ok`.

## Parser fuzzing

`proptest` 1.12 is a dev-dependency of `simrack-ios` and `simrack-android`.

- `simctl_json_parser_never_panics` feeds arbitrary bytes to the devices,
  runtimes, device-types and generic JSON parsers.
- `sdkmanager_list_parser_never_panics` feeds arbitrary text to
  `parse_system_images` and asserts that package ids stay unique and non-empty.

Both pass with proptest’s default case count. Run them with:

```sh
cargo test -p simrack-ios simctl_json_parser_never_panics
cargo test -p simrack-android sdkmanager_list_parser_never_panics
```

## Bundled notices

`apps/desktop/resources/licenses/` contains:

- `LICENSE` — SimRack MIT
- `LicenseRef-Slint-Royalty-free-2.0.md`
- `OFL-SpaceGrotesk.txt`
- `OFL-JetBrainsMono.txt`
- `Lucide-ISC.txt`
- `THIRD_PARTY_LICENSES.md`

`scripts/release/macos.sh` copies the directory into
`SimRack.app/Contents/Resources/licenses/`. `settings.slint` embeds the
`AboutSlint` widget and `settings.rs` asserts that the About page still contains
it.

## M9-03 signing prerequisites

- The app sends Apple Events with `osascript` for iOS rotation, the media file
  picker and opening a terminal shell. `NSAppleEventsUsageDescription` is in
  `Info.plist`, and `apps/desktop/resources/SimRack.entitlements` grants
  `com.apple.security.automation.apple-events`. The release script passes the
  entitlements file to `codesign`; inspect the signed app with
  `codesign -d --entitlements :- dist/SimRack.app`.
- Developer ID signing and notarization still need the paid Apple Developer
  Program secrets and the human Gatekeeper check.
- The unmaintained `cargo audit` warnings should be revisited when the pinned
  Slint version moves.
