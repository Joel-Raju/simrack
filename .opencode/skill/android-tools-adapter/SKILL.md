---
name: android-tools-adapter
description: Implement and test the Android adapter in simrack-android using sdkmanager, avdmanager, emulator, adb and config.ini through ToolRunner. Use for M1-05..M1-08, M4, M5 Android work, and any emulator/adb command shape.
---

# Android tools adapter

All commands go through `ToolRunner`. Pass argument arrays, never a shell string.

## Before writing a command

1. Run the tool's own help: `emulator -help`, `adb help`, `avdmanager --help`, `sdkmanager --help`.
2. Record a real fixture (see `fixture-recorder`).
3. If a flag is not in help, do not use it.

## SDK discovery

Look in this order and return the first complete root:

1. Explicit user override from `config.toml`.
2. `ANDROID_HOME`, then `ANDROID_SDK_ROOT`.
3. `~/Library/Android/sdk`.
4. Android Studio default under `~/Library/Android/sdk` (same path; keep it once).

Resolve tools under the root:

- `emulator/emulator`
- `platform-tools/adb`
- `cmdline-tools/<version>/bin/avdmanager`
- `cmdline-tools/<version>/bin/sdkmanager`
- `cmdline-tools/latest/bin/...` is a valid layout; accept both.
- Java: `JAVA_HOME/bin/java`, then `java` on `PATH`.

Return `Option<PathBuf>` per tool. Missing tools produce `SimError::ToolMissing { tool, fix }` with a concrete fix (for example "Install Android command-line tools in Android Studio ▸ SDK Manager").

## Command shapes to verify

| Action | Shape |
|---|---|
| List AVDs | `emulator -list-avds` |
| List devices | `adb devices -l` |
| Emulator name | `adb -s <serial> emu avd name` |
| Kill | `adb -s <serial> emu kill` |
| Rotate | `adb -s <serial> emu rotate` — windowed emulator only; headless `-no-window` does not apply |
| Location | `adb -s <serial> emu geo fix <lon> <lat>` — **longitude first** |
| Screenshot | `adb -s <serial> exec-out screencap -p` → capture bytes in Rust, write the PNG |
| Record | `adb -s <serial> shell screenrecord /sdcard/simrack-<ts>.mp4`; stop with SIGINT to the **device-side** screenrecord process, then `adb pull` and `adb shell rm` |
| Boot | `emulator -avd <name> [-no-snapshot] [-no-window]` via `spawn_detached` |
| Wipe | stop, then `emulator -avd <name> -wipe-data` |
| Create | `avdmanager create avd -n <name> -k <image> -d <device>` with stdin `no\n` |
| Delete | `avdmanager delete avd -n <name>` |
| System images | `sdkmanager --list` |
| Licenses | `sdkmanager --licenses` (read only; see below) |
| Dark mode | `adb -s <serial> shell cmd uimode night yes\|no` |
| Airplane | `adb -s <serial> shell cmd connectivity airplane-mode enable\|disable` |

## Invariants

- **AVD names:** accept only `^[A-Za-z0-9._-]+$`. Reject before any command runs.
- **Boot completion:** poll `adb devices` until the serial appears, then poll `adb -s <serial> shell getprop sys.boot_completed` until `1`. Timeout 120 s, cancellable. A serial listed as `offline` means `Booting`, not `Booted`.
- **`geo fix`:** longitude before latitude. Add an explicit test for the order.
- **Rotation needs a window.** `-no-window` returns `OK` but `mCurrentOrientation` stays 0 (M0-08). Verify with `dumpsys display`; screenshot dimensions are not an orientation oracle. A headless device has no Rotate capability; disable it with a reason.
- **Screenrecord stop:** SIGINT to the host `adb` process does **not** stop the device-side recorder (M0-08). Use `adb shell pidof screenrecord` + `adb shell kill -INT <pid>`, or `--time-limit`; then pull and rm. Notify the user about the ~3-minute limit.
- **`exec-out`:** read raw bytes from stdout. Never use shell redirection.
- **Shutdown:** `emu kill`, then wait for the serial to disappear.
- **Wipe/delete:** ensure the emulator is stopped first.
- **Licenses:** **never auto-accept.** Show the text, require an explicit click, and only then write acceptance to stdin. Do not accept during fixture recording.
- **Tool paths:** `emulator`, `avdmanager` and `sdkmanager` may live under `$ANDROID_HOME` and not be on `PATH`; discover them. `sdkmanager` is deprecated in current SDKs (`android sdk` is the replacement) — isolate it. Java 17+ is expected; Java 25 worked in M0-08.

## config.ini

- Preserve comments, key order and unknown keys.
- Typed setters for `hw.ramSize`, `disk.dataPartition.size`, `hw.cpu.ncore`, `vm.heapSize`, `hw.camera.back`, `hw.camera.front`.
- Validate against host RAM and free disk (inject both for tests). `ConfigIni` enforces:
  - RAM: 512 MiB to half of host RAM.
  - CPU cores: 1 to `min(host logical cores, 16)`.
  - Heap: 16 MiB to `min(configured RAM, 1 GiB)`.
  - Data partition: 1 GiB to free disk.
- Bare size numbers are MiB. `K`/`M`/`G` suffixes are accepted; keep the unit style the key already used when rewriting (`2G` stays `2G`).
- Write atomically: temp file in the same directory, then rename.
- After changing RAM, cores or heap, return `needs_cold_boot = true`. After changing `disk.dataPartition.size`, return `needs_wipe = true` (not merely a cold boot) — a cold boot does **not** resize the data partition (M0-08); wiping erases app data and must be confirmed.
- The emulator may raise `hw.ramSize` to a minimum (2G became 2560 MB in M0-08). Read back `/proc/meminfo` for the effective value.
- Camera values: `none`, `emulated`, `virtualscene`, `webcam0`.

## Catalog

- Hardware profiles: `avdmanager list device -c` for ids, plus a small built-in display-name table.
- System images: parse `sdkmanager --list` into `{package, api, variant, abi, installed}`; keep `google_apis` and `google_apis_playstore`.
- ABI: `arm64-v8a` on Apple Silicon, `x86_64` on Intel.
- Mark the highest installed API as "Latest".

## Tests

- `FakeRunner` asserts exact args and order for every action.
- Boot completes only after `boot_completed=1`; timeout returns `Timeout`.
- Hostile names rejected before any command.
- Config roundtrip preserves everything when nothing changes; each setter rejects out-of-range values; disk edits require the wipe flag.
- Headless boot marks Rotate unavailable; screenrecord stop targets the device process.
- Real-emulator tests are `#[ignore]` and run via `just it-android`.
