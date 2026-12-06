# 0002 — Shadow strategy and renderer

- **Status:** accepted (human-approved 2026-12-05; revised budgets 150 MB / 700 ms)
- **Date:** 2026-12-05
- **Task:** M0-05
- **Deciders:** human, agent

## Context

`docs/design.md` assumed Slint had one drop shadow per rectangle and no inset shadow. The spike found that Slint 1.19.1 also has:

- `drop-shadow-*` with spread on every renderer;
- `inner-shadow-*`, **Skia only**;
- a built-in `SystemTrayIcon` (separate ADR 0006).

The spike in `spikes/slint-shadows/` builds the Key, Switch, Slider, DeviceCard and DisplayPanel, shows two shadow recipes, toggles Cloud/Night, and compares renderers.

## What was built

- **A — layered drop shadows:** two rectangles, one dark and one light `drop-shadow`, wrapped by `Raised`; inset is a border fallback in the A card. Works on FemtoVG and Skia.
- **B — native inner shadow:** `inner-shadow-*` on the `Inset` card. Rendered by Skia; FemtoVG ignores it and leaves the border fallback.
- **Renderer builds:** FemtoVG (default), software, Skia (`--features skia`).
- **Tray:** Slint `SystemTrayIcon` with Show/Quit menu; see ADR 0006.

## Measurements

Release build, 3 s after launch, idle window visible. Startup is the `interactive_ms` printed after the event loop starts, median of five runs. Frame stats use `SLINT_DEBUG_PERFORMANCE=refresh_full_speed,console` (continuous rendering, not idle).

| Configuration | Idle RSS | Physical footprint | Idle CPU | Startup | Binary | Frame stats |
|---|---|---|---|---|---|---|
| FemtoVG, default features | 118 MB | 139 MB | 0.1% | 574–597 ms (median 590) | 14 MB | 103–118 FPS (8.5–9.7 ms) |
| Software renderer | 101 MB | — | 0.0% | 291–502 ms (median 374) | 14 MB | not captured |
| FemtoVG, no accessibility/software | 123 MB | 137 MB | 0.7% | 593–636 ms (median 619) | 13 MB | not captured |
| Skia | — | — | — | — | — | build failed |

Skia build failure: `bindgen 0.73.2` fails with “multiple different versions of crate `syn`” (`syn 3` vs `syn 2`) under Rust 1.96.0. No Skia numbers exist.

Reference debug run (not used for budgets): 135 MB, 2.9% CPU, 655–769 ms startup.

## Decision (accepted)

1. **Renderer:** FemtoVG (Slint default).
2. **Raised surfaces:** recipe **A** — two layered rectangles, one drop shadow each.
3. **Inset surfaces:** border plus a subtle gradient fallback. Native inner shadows are not available on FemtoVG.
4. **Skia:** not adopted for v1. The only feature it adds is native inner shadows; the build currently fails, and it increases the binary/perf risk. Revisit only if the border inset fails visual review and the bindgen/syn conflict is fixed.
5. **9-slice:** not implemented in this spike. It was the original fallback; the native inner-shadow discovery made it unnecessary. Keep it as a follow-up only if the human rejects the border inset.
6. **Budgets:** the 60 MB idle RSS and 300 ms startup targets are not achievable with Slint 1.19.1 on macOS (measured ~118–123 MB and ~590–620 ms, and trimming accessibility/software did not help). **Approved revision: idle RSS ≤ 150 MB, startup ≤ 700 ms**, keep **idle CPU < 1%** and the **frame target at 8 ms** for interactive frames. The full app will be measured again in M3-07.

## Alternatives rejected

| Alternative | Why rejected |
|---|---|
| Skia renderer | Build failure with current dependencies; larger binary and only benefit is inner shadows |
| Software renderer | Saves ~17 MB and starts faster, but is CPU-only, has startup variance, and still misses 60 MB |
| Feature-trimmed FemtoVG | No memory win; loses accessibility/software renderer |
| 9-slice shadows now | More asset work; native inner shadows would have removed the need if Skia worked. Defer until visual review says the border inset is not good enough |
| Keep 60 MB / 300 ms | The spike cannot meet it; would force a toolkit change or a much smaller UI |

## Consequences

- **Approved 2026-12-05:** the revised budgets are applied to `EXECUTION_PLAN.md` §4.5, `docs/design.md` §9.4 and M3-07.
- M3-02 builds `Raised`/`Inset` with recipe A and the border inset; no `inner-shadow-*` in shipped components until Skia is revisited.
- The `slint-neumorphic-ui` skill's shadow guidance changes from “pre-rendered 9-slice” to “A layered drop + border inset”.
- The app keeps Slint’s default features (accessibility, software renderer, system tray); trimming did not reduce memory.
- The real app’s RSS will be higher than the spike’s because it loads the device list and more screens; the revised budget needs headroom.
- M3-07 must measure the packaged app and confirm the revised numbers.
- Final visual QA against mockups A/G remains at M3-02/M6-05; this spike approved the path, not every pixel.

## Approval

Human approved the shadow/renderer path and the revised budgets on 2026-12-05. Final visual QA against mockups A/G remains at M3-02/M6-05; the tray visual check is at M6-02.
