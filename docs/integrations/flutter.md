# Flutter

Flutter already discovers booted iOS Simulators and Android emulators. The
SimRack helper only resolves the right Flutter device id and starts
`flutter run` with the terminal attached.

## iOS

```sh
simrack boot "iPhone 17 Pro" --wait
simrack flutter run "iPhone 17 Pro"
```

`flutter run` receives the simulator UDID as `-d`.

## Android

```sh
simrack boot "Pixel 9a" --wait
simrack flutter run "Pixel 9a"
```

`flutter run` receives the live `emulator-5554` style serial as `-d`. A
shut-down AVD has no serial, so the helper asks you to boot it first.

## Project directory

Run from the Flutter project root, or pass it explicitly:

```sh
simrack flutter run "iPhone 17 Pro" --project ~/code/my_app
```

The directory must contain `pubspec.yaml`.

## Hot reload

`simrack flutter run` replaces itself with `flutter run`, so the normal Flutter
keys work in that terminal:

- `r` — hot reload
- `R` — hot restart
- `q` — quit

Hot reload from the SimRack UI is not part of v1.

## Missing Flutter

If `flutter` is not on `PATH`, the command exits 3 with:

> Flutter was not found on PATH

Install Flutter and add its `bin` directory to `PATH`.
