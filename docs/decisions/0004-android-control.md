# 0004 — Android emulator control

- **Status:** accepted (human-approved 2026-12-06; fixtures recorded)
- **Date:** 2026-12-06
- **Task:** M0-08
- **Deciders:** human, agent

## Context

Verify the Android emulator commands the provider will rely on, on a real AVD, and record fixtures for M1/M4. The spike used a disposable AVD (`SimRack_M008`) created from the installed API 36 image and deleted afterwards. Raw/redacted captures are in `crates/simrack-android/tests/fixtures/android/`.

Environment:

- Android emulator **37.2.13.0**, adb **37.0.1**
- API 36 `google_apis_playstore` **arm64-v8a** image
- Java **25.0.1** (Homebrew; plan says JDK 17)
- macOS arm64
- emulator/cmdline-tools exist under `$ANDROID_HOME` but were **not on PATH**

## Commands confirmed

| Command | Result |
|---|---|
| `emulator -list-avds` | listed the installed AVDs |
| `adb devices -l` | `emulator-5554` / `device` |
| `adb -s … emu avd name` | `SimRack_M008` then `OK` |
| `adb -s … emu rotate` (windowed) | `OK`; `mCurrentOrientation` **0 → 3** |
| `adb -s … emu rotate` (headless `-no-window`) | `OK`; orientation stayed **0** |
| `adb -s … emu geo fix -122.4194 37.7749` | `OK` (longitude first) |
| `adb -s … exec-out screencap -p` | valid PNG, **1080×2424**, ~1.3 MB |
| `adb shell screenrecord …` + device SIGINT | valid MP4, **784,784 bytes**, pull 60.9 MB/s, rm |
| `adb -s … emu kill` | `OK`; serial disappeared in **3 s** |
| `emulator -avd … -wipe-data` | booted in 25.8 s; `/data` **12G**; boot_completed 1 |
| `avdmanager delete avd -n SimRack_M008` | deleted |

Boot times: headless 26.2 s, windowed 18.0 s, cold 3G 15.5 s, wipe-data 25.8 s.

### RAM / disk config

- Before: `hw.ramSize=2G`, `disk.dataPartition.size=10G`.
- After: `hw.ramSize=3G`, `disk.dataPartition.size=12G`.
- Cold boot (no wipe): `MemTotal` **3,046,940 kB**; `/data` still **10G**.
- Wipe-data boot: `MemTotal` **3,046,940 kB**; `/data` **12G**.
- With `hw.ramSize=2G`, the emulator log said “Increasing RAM size to 2560MB” — the emulator enforces a higher minimum.

## Quirks

1. **Rotation requires an emulator window.** `-no-window` returns `OK` but leaves `mCurrentOrientation=0`; the windowed run changed to 3. `exec-out screencap` stayed 1080×2424 in both, so **screenshot dimensions are not an orientation oracle**. Use `dumpsys display | mCurrentOrientation` or the host window.
2. **screenrecord stop:** SIGINT to the host `adb shell screenrecord` process returns 0 but does **not** stop the device-side recorder. Send SIGINT to the device process (`adb shell pidof screenrecord` → `adb shell kill -INT <pid>`) or use `--time-limit`. The 3-minute limit still applies.
3. **Disk resize requires `-wipe-data`.** A cold boot applies RAM but not the data partition size. Wiping erases app data — warn and confirm.
4. **RAM minimum/rounding:** `hw.ramSize=2G` became 2560 MB; read back `/proc/meminfo` for the effective value.
5. **Tool paths:** emulator/avdmanager/sdkmanager are under `$ANDROID_HOME` but may not be on `PATH`; discovery must use the SDK root and return a `ToolMissing` fix, not assume PATH.
6. **sdkmanager is deprecated** in this SDK: it recommends `android sdk`. Keep `sdkmanager` for now but isolate it behind the adapter so it can be swapped.
7. **Java:** Java 25 worked for `avdmanager`; the plan lists JDK 17. Treat 17 as the minimum and note 25 as tested, or verify the exact supported range.

## Decision

1. The command shapes above are confirmed for the provider; use the exact arrays and the device-side screenrecord stop.
2. **Android rotation is available only when the emulator has a window.** If the device was booted with `--headless`/`-no-window`, mark Rotate unavailable with a reason; do not fake it.
3. **Resource edits:** RAM on next cold boot; disk size on the next **wipe-data**, not a plain cold boot. The UI must warn that a disk resize erases data and must not claim “next cold boot” for disk.
4. **Minimum emulator version:** verified on **37.2.13**. Older versions are untested; require 37.2.13+ for now (revisit with a real matrix).
5. Update the `android-tools-adapter` skill with these quirks.

## Consequences

- M1-06/M1-08 fixtures use the recorded AVD list, config, and outputs.
- M4-02 stops screenrecord on the device, not the host adb.
- M4-03 Rotate is gated on a windowed boot; headless shows the reason.
- M5-06 and M1-07 split RAM (cold boot) from disk (wipe + confirmation) and read back the effective RAM.
- M2-02 env check: Java 17+ (25 tested); sdkmanager deprecation noted.
- No user AVD was modified; the disposable AVD was deleted.

## Human gate

Approved on 2026-12-06: the emulator was available and the fixture-backed results are real. The disposable AVD was deleted; no user AVD was modified. The headless-rotate, device-side screenrecord stop, and disk-resize/wipe quirks are accepted.
