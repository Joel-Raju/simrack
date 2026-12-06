# 0005 — v1 visual decisions: Cloud palette, focus ring, Night key, icons

- **Status:** accepted
- **Date:** 2026-12-05
- **Task:** planning input for M3-02 (and tokens in M0-04)
- **Deciders:** human, agent

## Context

A doc review measured the token palette against WCAG AA and found Cloud failures that would only surface in M6-04, after every screen was built. Four visual questions were also still open in `docs/design.md` §10. They were decided one by one before implementation.

## Decision

1. **Cloud palette.** Darken the coral top and the Cloud LEDs; keep the base accent.
   - `accent-top`: `#EC5B3F` → `#C0392B`
   - `on-accent-muted`: `#FFE3DA` → `#FFFFFF` (hierarchy comes from 12 px mono vs 17 px label)
   - `status.ok`: `#2FA84F` → `#1F7A3A`
   - `status.warn`: `#E0A100` → `#8A6200`
   - `color.off`: `#8A97AD` → `#5E6A7C`
   - `accent` stays `#D4432B`; `on-accent` stays white.
2. **Focus ring.** 2 px `color.accent`, 3 px offset, both themes. No neutral ring.
3. **Night primary key.** Restore a subtle gradient: `accent-top` `#FF7A5A` → `accent` `#EB5E3D`, edge `#B8412A`.
4. **Icons.** Lucide (ISC), vendored as SVGs under `crates/simrack-ui/ui/icons/`, normalized to the 20 px grid and 1.75 px stroke. Key labels stay text-only. No second icon family.

Also resolved (previously open): the console primary key is state-dependent (Boot when shut down, Record when booted); the sidebar search filters and does not open the palette (⌘K does).

## Evidence

WCAG 2.1 contrast, computed from the token values. Text needs 4.5:1 (17 px/700 is below the large-text cutoff); non-text indicators need 3:1.

| Pair | Ratio |
|---|---|
| Cloud white on `accent-top #C0392B` | 5.44:1 |
| Cloud white on `accent #D4432B` (gradient bottom) | 4.53:1 |
| Cloud white hint on `accent` | 4.53:1 |
| Cloud `status.ok #1F7A3A` on surface | 4.82:1 |
| Cloud `status.warn #8A6200` on surface | 4.91:1 |
| Cloud `color.off #5E6A7C` on surface | 4.91:1 |
| Night `on-accent #1A1210` at gradient top / bottom | 7.19:1 / 5.45:1 |
| Night `on-accent-muted #3A1A12` at top / bottom | 6.12:1 / 4.64:1 |
| Night `accent #EB5E3D` on surface / canvas | 4.20:1 / 4.59:1 |

All pass. The failing originals were: white on `#EC5B3F` 3.42:1, `#FFE3DA` on accent 3.72:1, `#2FA84F` 2.75:1, `#E0A100` 2.03:1, `#8A97AD` 2.64:1.

## Alternatives rejected

| Alternative | Why rejected |
|---|---|
| Keep coral, use near-black Cloud labels | Passes contrast but diverges from the approved Cloud mockup and inverts the light/dark label logic |
| Keep colors, add a text scrim | Adds a visual layer and complicates the shadow recipe |
| Neutral focus ring | Introduces a second ring color and competes less with the selection ring, but loses the one-accent language |
| Keep the Night key flat | Faithful to the dark mockup, but inconsistent with the gradient used by standard keys |
| Custom icon set | Full control, but real design time and easy to make inconsistent |
| SF Symbols | Cannot be freely exported as SVG and is awkward to render in Slint |

## Consequences

- `packages/design-tokens/tokens.json` is the value source; `docs/design.md` §2.1/§2.3/§2.4, §4.5, §8.1 and §10 reflect these values.
- `cargo xtask contrast` is report-only in M0-04 and blocking in M6-04.
- Add Lucide ISC and the font OFL notices to `THIRD_PARTY_LICENSES.md` and About (M3-02, M6-01).
- Check two things in the M3-02 gallery: a selected+focused device card (ring ambiguity) and Night primary-key glare.
- Night's `accent` is slightly darker than the original mockup; the selection ring and slider thumb mark inherit it.
