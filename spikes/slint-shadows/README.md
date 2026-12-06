# Slint shadow spike (M0-05)

Throwaway spike for choosing the shadow recipe and renderer. Not shipped.

## Run

```sh
cargo run --release
```

- Top-right switch toggles Cloud / Night.
- The orange key in the menu bar is a Slint `SystemTrayIcon`; its menu has **Show SimRack** and **Quit**.
- **A** card: two layered rectangles, one drop shadow each. Works on FemtoVG and Skia.
- **B** card: native `inner-shadow-*` properties. Slint 1.19 renders these with Skia only; FemtoVG ignores them and leaves the border fallback.

## Renderers

```sh
cargo run --release                                  # default: FemtoVG
cargo run --release --features skia                  # build Skia
SLINT_BACKEND=winit-skia cargo run --release --features skia
SLINT_BACKEND=winit-femtovg cargo run --release
```

## Smoke and measurements

`SPIKE_EXIT_AFTER_MS` quits after the given delay, which makes scripted runs possible.

```sh
SPIKE_EXIT_AFTER_MS=6000 ./target/release/slint-shadows-spike &
pid=$!
sleep 3
ps -o pid=,rss=,pcpu=,etime= -p "$pid"
wait "$pid"
```

The app prints `interactive_ms=<n>` when the event loop first runs.

## Notes

- Slint 1.19.1, Rust 1.96.0.
- Slint has a built-in `SystemTrayIcon` (default `system-tray` feature). This spike uses it instead of `tray-icon` + `muda`; see ADR 0006.
- Slint 1.19 has native `inner-shadow-*` (Skia only). The Skia build currently fails with a bindgen/syn conflict; the measured build is FemtoVG. See ADR 0002.
- The 9-slice fallback was not implemented; the border inset is the current fallback. See ADR 0002.
