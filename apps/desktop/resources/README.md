# Desktop icons and app metadata

Source artwork lives in `icons/` at the repo root.

| File | Use |
|---|---|
| `AppIcon.icns` | macOS `.app` bundle (`CFBundleIconFile`) |
| `Info.plist` | Development macOS bundle metadata (`CFBundleName=SimRack`, id `dev.simrack.app`) |
| `app-icon.ico` | Windows executable icon |
| `SimRack.rc` | Windows version resource (`ProductName` / `FileDescription` = SimRack) |
| `SimRack.desktop` | Linux desktop entry (`Name=SimRack`) |
| `icon-16.png`, `icon-32.png`, `icon-192.png`, `icon-512.png` | Linux launcher/desktop icons |

The visible app name is **SimRack** on every platform: the `Info.plist`
`CFBundleName`/`CFBundleDisplayName`, the Windows `.rc` product fields, the Linux
`.desktop` `Name`, and `MainWindow.title` in `main_window.slint`.

At runtime:

- macOS: `set_macos_dock_icon` sets `NSApplication.applicationIconImage` from the
  embedded `crates/simrack-ui/ui/assets/app-icon.png`; Slint's `Window.icon` is a
  no-op on macOS.
- Windows/Linux: Slint's `Window.icon` in `main_window.slint` sets the window
  icon.

`just bundle` builds `target/debug/SimRack.app`; `just run` runs the bundle
binary and `just app` opens the bundle through LaunchServices. The signed
release bundle, Windows resource embedding and Linux install layout land with
M9/post-v1 packaging.
