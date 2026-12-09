# Expo and React Native

These flows assume SimRack is installed and `simrack` is on your `PATH`.
`simrack boot --wait` returns once the device reports Booted, so the next
command can connect immediately.

## Expo

iOS simulator:

```sh
simrack boot "iPhone 16 Pro" --wait
npx expo run:ios --device <udid>
```

`<udid>` is the value after `ios:` in `simrack list --json`.

Android emulator:

```sh
simrack boot "Pixel 9a" --wait
npx expo run:android --device <serial>
```

`<serial>` is `emulator-5554` style; it is shown by `adb devices`.

If Metro is already running, open the project in Expo Go:

```sh
simrack expo open "iPhone 16 Pro"
```

`expo open` probes `127.0.0.1:8081` and `127.0.0.1:8082` for a running dev
server, then opens `exp://127.0.0.1:<port>` on the device. For an Expo
development build, start the build with its own scheme and open the resulting
URL in the app; the generic command uses Expo Go’s `exp://` URL.

## React Native

iOS simulator:

```sh
simrack boot "iPhone 16 Pro" --wait
npx react-native run-ios --udid <udid>
```

Android emulator:

```sh
simrack boot "Pixel 9a" --wait
npx react-native run-android --deviceId <serial>
```

Once the app is running, the Android helpers send the platform key events:

```sh
simrack rn dev-menu "Pixel 9a"   # KEYCODE_MENU (82)
simrack rn reload "Pixel 9a"     # KEYCODE_R (46) twice
```

These helpers are Android-only in v1. On iOS, use the in-app developer menu
(shake, or the React Native debug shortcut) instead.

## JSON output

Both helpers accept the global `--json` flag:

```json
{ "ok": true, "id": "android:Pixel_9a", "action": "reload" }
```

`simrack expo open --json` also reports the URL and probe port:

```json
{ "ok": true, "id": "ios:...", "url": "exp://127.0.0.1:8081", "port": 8081 }
```
