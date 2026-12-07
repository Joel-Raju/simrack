# simctl fixtures (M1-03)

- `devices-typical.json`, `runtimes-typical.json`, `devicetypes-typical.json`:
  captured from the local Xcode 27.2 / iOS 26.2 runtime by
  `scripts/record-fixtures.sh` (read-only). Home paths are `<HOME>`.
- `devices-empty.json` + `runtimes-empty.json` + `devicetypes-empty.json`:
  synthetic empty case.
- `devices-edge.json`: synthetic; one unavailable device, one unknown field,
  one `lastBootedAt` fallback, and a watchOS runtime that the iOS provider
  must ignore.
- `devices-malformed.json`: synthetic invalid JSON for the Parse-error test.
