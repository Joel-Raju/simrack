# Desktop icons

Source artwork lives in `icons/` at the repo root.

| File | Use |
|---|---|
| `AppIcon.icns` | macOS `.app` bundle (`CFBundleIconFile`) |
| `app-icon.ico` | Windows executable resource |
| `icon-16.png`, `icon-32.png`, `icon-192.png`, `icon-512.png` | Linux launcher/desktop icons |

At runtime:

- macOS: `set_macos_dock_icon` sets `NSApplication.applicationIconImage` from the
  embedded `crates/simrack-ui/ui/assets/app-icon.png`; Slint's `Window.icon` is a
  no-op on macOS.
- Windows/Linux: Slint's `Window.icon` in `main_window.slint` sets the window
  icon.

The macOS bundle and Windows resource embedding land with M9 packaging.
