# Android emulator fixtures (M0-08)

Captured from a real emulator on 2026-12-06:

- Android emulator 37.2.13, adb 37.0.1
- API 36 `google_apis_playstore` arm64-v8a image
- disposable AVD `SimRack_M008` (deleted after the spike)

These fixtures were recorded during mutating spike commands (boot, rotate,
screenrecord, config edit, wipe); they are not from the read-only fixture
recorder. Home paths are redacted as `<HOME>`.

Notable quirks are in `rotate-windowed.txt`, `screenrecord.txt` and
`ram-disk-cold-boot.txt`.
