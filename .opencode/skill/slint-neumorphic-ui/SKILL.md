---
name: slint-neumorphic-ui
description: Build SimRack's Slint components and screens in the Tactile Instrument style using generated tokens, the ADR 0002 shadow approach, and accessible focusable controls. Use for M3 and any .slint work.
---

# Slint neumorphic UI

`docs/design.md` is the visual contract. `packages/design-tokens/tokens.json` is the only source of color, radius, spacing and motion values.

## Non-negotiables

- **No hex values** in `.slint` or CSS component files. Use `Theme.*` from the generated `theme.slint`. The only exception is the generated theme file itself.
- **No guessed properties.** Check the Slint docs for the version pinned in `Cargo.toml` (`slint::Rectangle`, `TouchArea`, `accessible-*`, `states`, animations, `drop-shadow-*`). If unsure, run the gallery and check the compiler error.
- **Use the shadow approach in `docs/decisions/0002-shadows.md`.** Accepted recipe: Skia (Slint 1.18.1), two layered drop shadows for raised surfaces, native `inner-shadow-*` for inset. Keep the border fallback only for a non-Skia build. Do not invent a third approach.
- Use the pinned Slint feature set: `std`, `backend-winit`, `renderer-skia`, `accessibility`, `system-tray`, `compat-1-2`, with default features off; do not enable FemtoVG or the software renderer.
- Do not exceed the revised budgets: idle RSS ≤ 150 MB, startup ≤ 700 ms, idle CPU < 1%, binary ≤ 25 MB/arch.
- **Never block the UI thread.** No I/O, sleeps or file walks in `.slint` or on the main thread. Send results with `slint::invoke_from_event_loop`.

## Component checklist

For every interactive component (`Key`, `Pill`, `Switch`, `Slider`, `InsetField`, `DeviceCard`, `Led`, `Search`):

- [ ] Real focusable control with `accessible-role` and `accessible-label`.
- [ ] Visible 2 px focus ring in `color.accent`, 3 px offset, on both themes.
- [ ] Minimum hit target 44 × 44 px.
- [ ] Rest, hover, pressed, selected, focus-visible, disabled states where applicable.
- [ ] Disabled state carries a non-empty reason (shown as a tooltip or caption). Unsupported capabilities are hidden, not faked.
- [ ] Hit target applies to the whole row for switches and card-like controls.
- [ ] No color-only state: LEDs and status always carry a text label.
- [ ] Motion uses `Theme.motion-*` and collapses to 0 when reduced motion is on.

## Component anatomy (from design.md §5)

| Component | Key facts |
|---|---|
| `DeviceCard` | min height 64, `radius.card`, LED 11 px + name + `OS · State`, selected = 2 px accent ring |
| `DisplayPanel` | always dark, `display.bg` + bezel, eyebrow `STATE · OS`, name `type.display`, mono caption, decorative grille |
| `Key` | min height 92 (64 for "+ New device"), label + mono hint, press travel 4 px, edge 6 → 2 px |
| `Pill` | min 44, selected = inset + bold |
| `Switch` | track 64 × 34, knob 24, off `color.off`, on `status.ok` |
| `Slider` | track 12, thumb 28, accent underline mark, live value label |
| `InsetField` | inset surface, mono value, radius 16 |
| `Led` | green + glow, amber pulse, grey; busiest state only when reduced motion is off |

**Primary key:** the console has exactly one primary key per state. When the device is shut down, Boot is primary; when booted, Record is primary. Confirm the visual at the M3-02 human gate.

## Motion

- Use `Theme.motion-press/release/state/switch/panel/toast-*`.
- Animate opacity/transform-like properties, not layout.
- Nothing animates at idle. The booting LED pulse is the only exception, and it stops under reduced motion.
- Never cross-fade the whole window on theme change.

## Testing

- Use `i-slint-backend-testing` (version must match the pinned `slint` crate) for click, keyboard Space/Enter, disabled-does-not-fire, and focus order.
- View-model tests (filters, selection, capability gating, palette ranking) live in Rust, not in `.slint`.
- For visuals the testing backend cannot cover, use the gallery example and the human gate.

## Performance

- Idle CPU ~0%, frame time < 8 ms, no continuous timers except the booting LED.
- Revised budgets (ADR 0002): idle RSS ≤ 150 MB, startup ≤ 700 ms.
- Do not rebuild `VecModel`s. Apply minimal insert/remove/update operations from the diff.
- No layout shift when display-panel text updates; reserve space.
- Respect the budgets in `EXECUTION_PLAN.md` §4.5 and run `just perf` for M3-07.

## Constraints

- v1 is macOS only.
- No embedding of device displays.
- No iOS RAM/storage/camera controls.
- No emoji. Icons are inline stroke, 1.75–2 px, rounded caps, 20 px grid.
