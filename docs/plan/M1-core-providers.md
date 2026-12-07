# M1 — Core and providers
Outcome: `simrack-core`, `simrack-ios`, `simrack-android` can list devices and run lifecycle actions, fully tested with `FakeRunner` and fixtures. Skills: `simctl-adapter`, `android-tools-adapter`, `fixture-recorder`.

### M1-01 Domain model and errors (P0)
**Goal:** the shared vocabulary.
**Details:** in `simrack-core` implement the types in EXECUTION_PLAN §4.2 (`Platform`, `DeviceState`, `DeviceId` with `FromStr`/`Display` and strict parsing, `Device`, `Capability`, `CapabilitySet`, `BootOptions {cold: bool, headless: bool}`), the `DeviceProvider` trait as in §4.2, and extend the `SimError` enum from M0-06 with the domain variants (`Parse`, `Unsupported(Capability)`, `InvalidInput`, `State`, `ToolMissing{tool,fix}`), including `user_message`/`fix_hint` tests.
**Tests:** DeviceId roundtrip and rejects malformed; every `SimError` variant returns a non-empty `user_message`; `CapabilitySet` operations.
**Gate (AUTO):** `cargo test -p simrack-core` · `RUSTDOCFLAGS="-D warnings" cargo doc -p simrack-core --no-deps` clean · `just verify`.
**Commit:** `feat(core): domain model, errors and provider trait`

### M1-02 State store and diffing (P0)
**Goal:** a UI-independent store.
**Details:** `Store` holds `tokio::sync::watch<Arc<Vec<Device>>>`; `Store::apply(Vec<Device>)` computes a `Diff { added, removed, changed }` keyed by `DeviceId` and publishes only when something changed; `Command` and `Event` enums (Boot, Shutdown, … / Started, Succeeded, Failed{error}); dispatcher skeleton that routes a `Command` to the right `DeviceProvider` by platform and emits events.
**Tests:** diff for add/remove/change/no-op; no publish on identical snapshot; ordering stable (sorted by pinned, state, name).
**Gate (AUTO):** `cargo test -p simrack-core store` · `just verify`.
**Commit:** `feat(core): store, diff and command dispatcher`

### M1-03 iOS: list devices, runtimes, device types (P0)
**Goal:** parse `simctl` JSON.
**Details:** create `scripts/record-fixtures.sh` (read-only commands only; redact home paths; stamp tool versions) and record fixtures for `list -j devices|runtimes|devicetypes`. Implement `IosProvider::list` using `ToolRunner`. Parse with `serde` (`#[serde(default)]` everywhere, unknown fields ignored). Map: id `ios:<udid>`, `os_version` from runtime name/version, state strings, drop `isAvailable == false`, `last_used` from `lastBootedAt`.
**Tests:** ≥ 3 fixtures (typical, empty, includes unavailable device and unknown extra fields); malformed JSON → `Parse` error; command builder asserts exact args `["xcrun","simctl","list","-j","devices"]`.
**Gate (AUTO):** `cargo test -p simrack-ios` · `just verify`. Optional **[HUMAN]**: `just it-ios` lists real simulators.
**Commit:** `feat(ios): list simulators from simctl JSON`

### M1-04 iOS: lifecycle (P0)
**Goal:** boot, shutdown, restart, wipe, delete, create.
**Details:** implement per the `simctl-adapter` skill. Boot = `simctl boot <udid>` then `open -a DeviceHub --args -CurrentDeviceUDID <udid>` (Xcode 27; older Xcode: `Simulator`); "already Booted" counts as success; `headless` skips the UI open. Restart = shutdown, wait until `Shutdown` (poll `simctl list -j devices` with a 15 s timeout), boot. Wipe = shut down first, then `simctl erase`; delete = shut down first, then `simctl delete`. Create takes a `CreateOptions { name, device_type, runtime }`, runs `simctl create`, and returns the new `DeviceId`. Validate names (`^[A-Za-z0-9._ -]{1,64}$`) and UDIDs (UUID format) before any command.
**Tests:** FakeRunner asserts exact arg arrays for every action (boot/open/shutdown/erase/delete/restart/create); already-booted and already-shutdown state mapping; restart sequence order; invalid input and Android IDs rejected before any command runs; headless boot skips the UI. Optional **[HUMAN]**: `just it-ios` runs the ignored real-simctl list check.
**Gate (AUTO):** `cargo test -p simrack-ios` · `just verify`. Optional **[HUMAN]**: `just it-ios` boots and shuts down a real simulator (`#[ignore]` test).
**Commit:** `feat(ios): simulator lifecycle actions`

### M1-05 Android: SDK and tool discovery (P0)
**Goal:** find the SDK, tools and JDK; explain what is missing.
**Details:** implement `AndroidSdk::discover()` per the `android-tools-adapter` skill (env vars, default path, user override from config). Return `{root, emulator, adb, avdmanager, sdkmanager}` as `Option<PathBuf>` plus `java: Option<PathBuf>`; `ToolMissing` errors carry a fix hint (for example "Install Android command-line tools in Android Studio ▸ SDK Manager").
**Tests:** temp-dir fake SDK trees (full, missing cmdline-tools, missing emulator, env var priority, `cmdline-tools/<version>` layout).
**Gate (AUTO):** `cargo test -p simrack-android discover` · `just verify`.
**Commit:** `feat(android): sdk and tool discovery`

### M1-06 Android: list AVDs and running state (P0)
**Goal:** list AVDs with details and which are running.
**Details:** names from `emulator -list-avds`; details from each `config.ini`. Implement the read-only `ConfigIni` parser in this task (M1-07 adds comment-preserving setters and validation on top of it) so there is one parser, not two. Running map from `adb devices` + `adb -s <serial> emu avd name`. Device: id `android:<name>`, `os_version` "Android X (API N)" derived from the image path / `image.sysdir.1`, model from `hw.device.name` or `avd.ini`, serial when running, `Booting` when serial is listed as `offline`.
**Tests:** fixtures from M0-08 plus synthetic ones (no AVDs, AVD without config, emulator offline → Booting).
**Gate (AUTO):** `cargo test -p simrack-android list` · `just verify`.
**Commit:** `feat(android): list avds and running emulators`

### M1-07 Android: config.ini editor (P0)
**Goal:** safely edit AVD resources.
**Details:** `ConfigIni` preserves comments, order and unknown keys; typed setters for `hw.ramSize`, `disk.dataPartition.size`, `hw.cpu.ncore`, `vm.heapSize`, `hw.camera.back/front`; validation per the skill's limits (inputs: host RAM and free disk injected for testability); atomic write (temp file + rename). RAM/core/heap return `needs_cold_boot = true`; `disk.dataPartition.size` returns `needs_wipe = true` (M0-08 — a cold boot does not resize data). Preserve the existing value format (`2G`, `10G`) and provide a read-back helper; the emulator may raise RAM to a minimum.
**Tests:** roundtrip equality for fixtures when nothing changes; unknown keys preserved; each setter rejects out-of-range values; atomic write leaves the original intact on failure (simulate by read-only dir); disk edit sets `needs_wipe`, not just cold boot.
**Gate (AUTO):** `cargo test -p simrack-android config` · `just verify`.
**Commit:** `feat(android): comment-preserving avd config editor`

### M1-08 Android: lifecycle (P0)
**Goal:** boot, shutdown, restart, wipe, delete, create.
**Details:** boot = `spawn_detached(emulator -avd <name> [-no-snapshot] [-no-window])`, then poll `adb devices` until the serial appears and `sys.boot_completed` is `1` (timeout 120 s, cancellable). A headless (`-no-window`) boot has no Android Rotate capability; reflect that in the capability set. Shutdown = `adb -s <serial> emu kill` and wait for disappearance. Restart = shutdown + boot. Wipe = ensure stopped, boot with `-wipe-data`. Delete = `avdmanager delete avd -n`. Create = `avdmanager create avd -n <name> -k <image> -d <device>` with stdin `no\n`. Validate AVD names with `^[A-Za-z0-9._-]+$`.
**Tests:** FakeRunner asserts arg arrays and order; boot completes only after `boot_completed=1`; timeout path returns `Timeout`; hostile names rejected before any command.
**Gate (AUTO):** `cargo test -p simrack-android lifecycle` · `just verify`. Optional **[HUMAN]**: `just it-android` boots and kills a real emulator.
**Commit:** `feat(android): emulator lifecycle actions`

### M1-09 Refresh engine (P0)
**Goal:** live updates with near-zero idle cost.
**Details:** in `simrack-core::refresh`: `notify` watchers on `~/Library/Developer/CoreSimulator/Devices/device_set.plist` (iOS) and the AVD directory (Android) trigger refresh; adaptive polling (2 s while anything is booting/booted and the app is visible; 10 s otherwise; paused when hidden; debounce 200 ms). Expose `visible(bool)` control and a `Handle` to stop it. Runs on tokio; publishes to `Store`.
**Tests:** with `tokio::time::pause`: polling interval escalation/decay, paused when hidden, debounce collapses bursts, stops cleanly.
**Gate (AUTO):** `cargo test -p simrack-core refresh` · `just verify`.
**Commit:** `feat(core): refresh engine with adaptive polling`

### M1-10 Disk usage (P0)
**Goal:** per-device disk size without blocking.
**Details:** `DiskUsage::measure(path)` walks the dir (bounded concurrency 4, skips symlinks), caches by (path, mtime); results update `Device.disk_bytes` asynchronously after the first list. iOS path from `dataPath`; Android `<name>.avd` dir.
**Tests:** tempdir trees with known sizes; symlink loop safe; cache hit avoids re-walk.
**Gate (AUTO):** `cargo test -p simrack-core disk` · `just verify`.
**Commit:** `feat(core): cached async disk usage`
