# 0002 — Shadow strategy and renderer

- **Status:** accepted (human-approved 2026-12-05; Skia, 150 MB / 700 ms)
- **Date:** 2026-12-05
- **Task:** M0-05
- **Deciders:** human, agent

## Context

`docs/design.md` assumed Slint had one drop shadow per rectangle and no inset shadow. Slint 1.18+ has `drop-shadow-*` on every renderer and `inner-shadow-*` on **Skia only**. The initial Skia attempt used Slint 1.19.1 and failed while compiling `bindgen`:

```text
trait bound `syn::file::File: syn::parse_quote::ParseQuote` is not satisfied
multiple different versions of crate `syn` (syn 3.0.10 vs syn 2.0.119)
```

Slint 1.19.1 pulls `skia-safe 0.157.0` → `bindgen 0.73.2` (syn 3), while `prettyplease 0.2.37` still uses syn 2. Pinning Slint to **1.18.1** pulls `skia-safe 0.153.3` → `bindgen 0.72.1` (syn 2) and builds cleanly. Slint 1.18.1 still has both `inner-shadow-*` and `SystemTrayIcon`.

## What was built

`spikes/slint-shadows/` contains the Key, Switch, Slider, DeviceCard and DisplayPanel with:

- **A — layered drop shadows:** two rectangles, one dark and one light `drop-shadow`; works on FemtoVG and Skia.
- **B — native inner shadow:** `inner-shadow-*` on the `Inset` card; Skia only.
- Cloud/Night toggle, a 9-slice-free inset fallback, and the built-in `SystemTrayIcon` (ADR 0006).

## Measurements

Release build, idle window visible. Startup is `interactive_ms`, median of five runs. Frame stats use `SLINT_DEBUG_PERFORMANCE=refresh_full_speed,console` (continuous rendering, not idle).

| Configuration | Idle RSS | Idle CPU | Startup | Binary | Frames |
|---|---|---|---|---|---|
| **Skia, Slint 1.18.1, accessibility + tray, LTO/strip** | **128 MB** | **0.0%** | **286–292 ms** | **12 MB** | 115–120 FPS |
| FemtoVG, Slint 1.18.1 | 120 MB | 0.0% | 424–492 ms | 12 MB | 104–120 FPS |
| FemtoVG, Slint 1.19.1 | 118 MB | 0.1% | 574–597 ms | 14 MB | 103–118 FPS |
| Software, Slint 1.19.1 | 101 MB | 0.0% | 291–502 ms | 14 MB | not captured |
| Skia, Slint 1.19.1 | — | — | — | — | build failed |

The Skia+LTO number is the app-like build: `accessibility`, `system-tray`, `backend-winit`, `renderer-skia`, no FemtoVG/software renderers, `lto="fat"`, `strip=true`.

## Decision

1. **Renderer: Skia**, pinned to **Slint 1.18.1**.
2. **Raised surfaces:** recipe **A** — two layered rectangles, one drop shadow each.
3. **Inset surfaces:** native `inner-shadow-*` (Skia); keep the border fallback for a non-Skia build.
4. **9-slice:** not needed.
5. **Budgets:** startup ≤ 700 ms, idle RSS ≤ 150 MB (20 devices ≤ 200 MB), idle CPU < 1%, binary ≤ 25 MB/arch, interactive frame target 8 ms. The Skia spike passes all of them.
6. **Features:** keep `accessibility`, `system-tray`, `backend-winit`, `compat-1-2`, `renderer-skia`; do not ship FemtoVG/software renderers in the app build.

## Why Skia now

- **Startup:** ~288 ms vs 424–492 ms (FemtoVG 1.18.1) and 574–597 ms (FemtoVG 1.19.1).
- **Inset quality:** native inner shadows instead of a border approximation.
- **Memory:** 128 MB, inside the revised 150 MB budget.
- **Binary:** 12 MB with the app's LTO/strip profile, well under 25 MB.
- **Build:** works on Slint 1.18.1; the 1.19.1 failure is a bindgen/prettyplease syn-3 issue, not a Skia limitation.

## Alternatives rejected

| Alternative | Why rejected |
|---|---|
| FemtoVG | No native inner shadows; slower startup; no advantage now that Skia fits the budget |
| Software renderer | Lowest RSS but CPU-only, no inner shadows, startup variance |
| Skia on Slint 1.19.1 | bindgen 0.73.2/prettyplease syn-2/syn-3 conflict; patching it is brittle |
| 9-slice assets | Extra assets/work; native inner shadows remove the need |
| Keep 60 MB / 300 ms | Slint's baseline cannot meet it; would force a toolkit change |

## Consequences

- Root `Cargo.toml` pins Slint **1.18.1** and `i-slint-backend-testing` **1.18.1**; ADR 0001 records the version and build reason.
- `simrack-ui`/`apps/desktop` must enable `renderer-skia`, `accessibility`, `system-tray`, `backend-winit`, `compat-1-2` with `default-features = false`; do not enable FemtoVG/software.
- M3-02 uses native `inner-shadow-*` for inset fields/tracks; `Raised` keeps the layered drop recipe.
- `cargo build --release --no-default-features --features skia` is the spike/Skia-only command; the app release profile supplies LTO/strip.
- The full app's RSS/binary will be measured in M3-07; the spike has ~22 MB RSS and ~13 MB binary headroom.
- Final visual QA against mockups A/G remains at M3-02/M6-05.

## Approval

Human approved the Skia path on 2026-12-05 after the 1.18.1 build and measurements. The tray visual check is carried to M6-02 (ADR 0006).
