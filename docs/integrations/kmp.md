# Kotlin Multiplatform

The SimRack Gradle plugin adds two tasks that boot a device before a Kotlin
Multiplatform run:

- `simrackBootAndroid` — boots an Android emulator.
- `simrackBootIos` — boots an iOS Simulator.

Both call:

```sh
simrack boot <device> --wait --json
```

`--wait` returns once the device reports Booted, so the next Gradle task or
IDE run configuration can install and launch immediately.

## Requirements

- JDK 17 or newer.
- SimRack installed with `simrack` on your `PATH`, or `simrack.executable`
  pointed at the binary.

## Apply the plugin

The plugin lives at `packages/integrations/gradle-plugin` and is not published
to a repository. Include it as a composite build in `settings.gradle.kts`:

```kotlin
pluginManagement {
    includeBuild("/path/to/simrack/packages/integrations/gradle-plugin")
}
```

Then apply it in `build.gradle.kts`:

```kotlin
plugins {
    id("dev.simrack")
}

simrack {
    executable.set("simrack")
    androidDevice.set("Pixel 9a")
    iosDevice.set("iPhone 17 Pro")
}
```

`executable` defaults to `simrack`. The device values are any selector that
`simrack boot` accepts: a device name, an AVD name, a simulator UDID, or an
`emulator-5554` serial.

## Tasks

```sh
./gradlew simrackBootIos
./gradlew simrackBootAndroid
```

Run `./gradlew tasks --group simrack` to list them. If a device selector is
missing, the task fails before running anything:

> Set simrack.androidDevice in build.gradle.kts before running
> simrackBootAndroid.

If the CLI cannot be executed, the task reports the command it tried and a hint
to install SimRack or set `simrack.executable`.

## Verify the plugin

The plugin and a sample project live together:

```sh
cd packages/integrations/gradle-plugin
./gradlew build

cd sample
./gradlew build
./gradlew tasks --group simrack
```

Set `JAVA_HOME` to a JDK 17+ installation if Gradle cannot find one.

## Xcode-less iOS run recipe

Kotlin Multiplatform iOS apps still need an Xcode project to produce the `.app`
bundle, but you can drive it from the terminal without opening Xcode.

1. Boot the simulator with SimRack and capture its UDID:

   ```sh
   simrack boot "iPhone 17 Pro" --wait --json
   simrack list --json
   ```

   The iOS UDID is the value after `ios:`.

2. Build the app for that simulator:

   ```sh
   xcodebuild \
     -project iosApp/iosApp.xcodeproj \
     -scheme iosApp \
     -configuration Debug \
     -destination "platform=iOS Simulator,id=<udid>" \
     -derivedDataPath build/ios \
     build
   ```

3. Install and launch it:

   ```sh
   xcrun simctl install <udid> build/ios/Build/Products/Debug-iphonesimulator/iosApp.app
   xcrun simctl launch <udid> com.example.myapp
   ```

   Use the bundle identifier from your Xcode project. Pass
   `--console-pty` to `simctl launch` if you want the app's stdout in the
   terminal.

For a first build, resolve the shared framework first
(`./gradlew :shared:linkDebugFrameworkIosSimulatorArm64` or the task your
project uses) so Xcode finds the generated framework.
