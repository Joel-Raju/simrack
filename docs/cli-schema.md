# SimRack CLI JSON schema

`simrack list --json` writes a single JSON array. Every element has exactly the
properties below.

```json
[
  {
    "id": "android:Pixel_9a",
    "platform": "android",
    "name": "Pixel 9a",
    "os_version": "Android 16 (API 36)",
    "state": "shutdown",
    "pinned": false,
    "disk_bytes": 12884901888
  }
]
```

| Field | Type | Notes |
|---|---|---|
| `id` | string | Stable provider-qualified id: `ios:<udid>` or `android:<avd-name>`. |
| `platform` | string | `ios` or `android`. |
| `name` | string | Display name. |
| `os_version` | string | Human-readable runtime, e.g. `iOS 26.2`. |
| `state` | string | `shutdown`, `booting`, `booted`, `shutting_down`, or `unknown`. |
| `pinned` | boolean | Whether the device is pinned to the top of the list. |
| `disk_bytes` | number \| null | Measured data size, or `null` until measured. |

The array is sorted the same way as the desktop sidebar: pinned first, then
booted, booting, shutting down, shut down and unknown, then name.

## Other commands

`boot`, `shutdown`, `restart`, `wipe` and `delete` accept the global `--json`
flag and write a single object:

```json
{ "ok": true, "id": "android:Pixel_9a", "action": "boot" }
```

`action` is one of `boot`, `shutdown`, `restart`, `wipe`, `delete`.

`simrack screenshot <device>` writes the PNG path. With `--json` it writes
`{ "ok": true, "id": "...", "path": "..." }`.

`simrack record start <device> [-o path]` prints the output path and PID/state
file; `simrack record stop <device>` finalizes the file. The state file lives
under `~/Library/Application Support/SimRack/recordings/`.

`simrack rotate <device> [left|right]` rotates a booted device. Android uses the
emulator console (`adb emu rotate`), which cycles clockwise; `left` and `right`
both cycle once. iOS sends Cmd+←/→ to DeviceHub, needs macOS Accessibility, and
brings DeviceHub to the front. `--json` writes
`{ "ok": true, "id": "...", "direction": "left|right" }`.

`simrack location <device> set <lat> <lon>` sets a simulated location
(latitude −90..90, longitude −180..180); `clear` clears it on iOS. Android uses
`adb emu geo fix <lon> <lat>` (longitude first). `--json` writes
`{ "ok": true, "id": "...", "latitude": ..., "longitude": ..., "cleared": false }`
or `cleared: true` for clear.

`simrack shell <device>` replaces the CLI process with the interactive shell
(`adb -s <serial> shell`). iOS returns `Unsupported` because the simulator
runtime has no `sh`; use a one-shot `simctl spawn` command instead.

`simrack open-url <device> <url>` opens a URL with an explicit `scheme://`.
`--json` writes `{ "ok": true, "id": "...", "url": "..." }`.

`simrack push <device> <bundle-id> <payload.json>` sends a push payload (iOS
only; Android returns `Unsupported`). The JSON is validated and a temporary
payload file is removed after `simctl push`. `--json` writes
`{ "ok": true, "id": "...", "bundle_id": "..." }`.

`simrack wait-booted <device> [--timeout 120]` polls until the device reports
Booted. The timeout is in seconds and defaults to 120. `--json` writes
`{ "ok": true, "id": "...", "state": "booted" }`. A timeout exits 1.

`simrack up [--file simrack.json]` reads an optional project file and boots the
listed devices. Missing devices are reported, never created:

```json
{
  "devices": [
    { "name": "Pixel 9a", "boot": true },
    { "name": "iPhone 17 Pro" }
  ]
}
```

`boot` defaults to true. `--json` writes
`{ "ok": true, "booted": ["android:Pixel_9a"], "missing": [], "errors": [] }`.
A missing or invalid file exits 2; missing devices or failed boots exit 1 while
the remaining entries still run.

`simrack run ios|android --latest` boots the default device for the newest
installed runtime (creating it when needed) and prints its id. `--json` writes
`{ "ok": true, "id": "...", "platform": "ios", "created": true }`.

`simrack expo open <device>` probes `127.0.0.1:8081` and `8082` for a running
Expo dev server and opens `exp://127.0.0.1:<port>` through the normal open-url
action. `--json` writes
`{ "ok": true, "id": "...", "url": "exp://127.0.0.1:8081", "port": 8081 }`.
No server exits 1 with a hint to start `npx expo start`.

`simrack rn dev-menu <device>` sends Android `KEYCODE_MENU` (82);
`simrack rn reload <device>` sends `KEYCODE_R` (46) twice. Both are Android-only
in v1 and require a booted emulator with an adb serial. `--json` writes
`{ "ok": true, "id": "...", "action": "dev-menu|reload" }`.

`simrack flutter run <device> [--project dir]` resolves the Flutter device id
(iOS UDID or Android adb serial) and replaces the CLI process with
`flutter run -d <id>`. The project directory defaults to the current directory
and must contain `pubspec.yaml`. A missing `flutter` binary exits 3.

## `doctor --json`

`simrack doctor --json` writes an array of environment checks:

```json
[
  {
    "id": "xcode",
    "title": "Xcode",
    "status": "ready",
    "detail": "Xcode at /Applications/Xcode.app/Contents/Developer; license accepted.",
    "fix": null
  }
]
```

| Field | Type | Notes |
|---|---|---|
| `id` | string | Stable check id (for example `xcode`, `ios-runtime`, `android-sdk`, `java`, `accessibility`). |
| `title` | string | Display name. |
| `status` | string | `ready`, `missing`, `optional`, or `warning`. |
| `detail` | string | What was detected. |
| `fix` | string \| null | A concrete next step when the check is not ready. |

`doctor` exits `0` when every required check is `ready` (or `optional`) and `3`
otherwise.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success. |
| 1 | Runtime error (not found, provider failure, command failed). |
| 2 | Usage error, ambiguous selector, or a destructive command without `--yes`. |
| 3 | A required external tool is missing. |
