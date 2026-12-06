# Slint shadow spike (M0-05)

Throwaway spike for choosing the shadow recipe and renderer. Not shipped.

## Run

```sh
cargo run --release
```

- Top-right switch toggles Cloud / Night.
- The orange key in the menu bar is a Slint `SystemTrayIcon`; its menu has **Show SimRack** and **Quit**.
- **A** card: two layered rectangles, one drop shadow each.
- **B** card: native `inner-shadow-*`. Rendered by Skia; the border remains as the fallback.

The default feature is Skia, the accepted renderer.

## Renderers

```sh
cargo run --release                                            # Skia (default)
cargo run --release --no-default-features --features femtovg   # FemtoVG only
cargo run --release --features femtovg                         # both; pick with SLINT_BACKEND
SLINT_BACKEND=winit-femtovg cargo run --release --features femtovg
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

The app prints `interactive_ms=<n>` when the event loop first runs. Add
`SLINT_DEBUG_PERFORMANCE=refresh_full_speed,console` for FPS.

## Results (release, LTO/strip)

| Renderer | Idle RSS | Idle CPU | Startup | Binary | Frames |
|---|---|---|---|---|---|
| Skia | ~128 MB | 0.0% | 286–292 ms | 12 MB | 115–120 FPS |
| FemtoVG | ~120 MB | 0.0% | 424–492 ms | 12 MB | 104–120 FPS |

## Notes

- Slint **1.18.1**, Rust **1.96.0**.
- Slint 1.18.1 is required for Skia: 1.19.1 pulls `skia-safe 0.157` / `bindgen 0.73.2`, which fails with a syn-3/prettyplease conflict. 1.18.1 uses `skia-safe 0.153.3` / `bindgen 0.72.1`.
- The built-in `SystemTrayIcon` is used instead of `tray-icon` + `muda`; see ADR 0006.
- Native `inner-shadow-*` is Skia-only; that is why Skia is the accepted renderer (ADR 0002). The 9-slice fallback was not needed.
