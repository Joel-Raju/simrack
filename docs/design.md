# SimRack Design System

*Version 0.3 · Source: mockups **A · Cloud** (light) and **G · Night** (dark) · Implementation reference from M3 onward; `packages/design-tokens/tokens.json` is the value source of truth*

**How to read this document.** Color, type, radii, shadows and component dimensions are **extracted from the approved mockups**. Motion, keyboard shortcuts, and behaviors that a static mockup cannot show are **proposed** and marked *(proposed)*. Anything marked *(verify)* needs a prototype check.

---

## 1. Design language: "Tactile Instrument"

SimRack should feel like a well-made piece of hardware: soft extruded surfaces, keys that physically press, a dark "display" window that reports status, and one warm accent.

### 1.1 Principles

1. **Instant.** Every control acknowledges within one frame. Long work shows progress, never a frozen UI.
2. **Tactile, but legible.** The soft shadows are for controls only. Text, lists and logs sit on flat, high-contrast surfaces.
3. **One accent.** Coral (light) / bright coral (dark) is reserved for the primary action and for things needing attention.
4. **Honest.** If a capability is unavailable on a platform, hide or disable it with a reason. Never fake it.
5. **Safe by default.** Destructive actions are confirmed, with undo where technically possible.
6. **Keyboard-first, mouse-delightful.**

### 1.2 Metaphor map

| Real-world object | SimRack element |
|---|---|
| Display window | Selected-device status panel, device-card header |
| Key (pushable) | One-shot actions: Screenshot, Record, Rotate, Restart, Wipe, Delete |
| Toggle switch | Modes: Dark mode, Airplane mode, Clean status bar |
| Slider / jog | Continuous values: playback speed |
| Indicator LED | Device state |
| Speaker grille | Decorative texture on the display only |

---

## 2. Color

Two themes from one token set. Token names are identical in both; only values change.

### 2.1 Core palette

| Token | Role | Cloud (light) | Night (dark) |
|---|---|---|---|
| `color.canvas` | Window background | `#E8F0F8` | `#20242C` |
| `color.surface` | Raised cards, pills, keys' resting surface | `#EDF3FA` | `#262B34` |
| `color.shadow-dark` | Dark half of the soft shadow | `#C9D6E6` | `#15181E` |
| `color.shadow-light` | Light half of the soft shadow | `#FFFFFF` | `#2F3541` |
| `color.text` | Primary text | `#2B3446` | `#E6EAF0` |
| `color.text-muted` | Secondary text, hints, captions | `#55627A` | `#A3ACBB` |
| `color.accent` | Primary action, selection ring, slider thumb mark | `#D4432B` | `#EB5E3D` |
| `color.accent-top` | Top of the primary key gradient | `#C0392B` | `#FF7A5A` |
| `color.accent-edge` | Bottom "thickness" of the primary key | `#9E2E1B` | `#B8412A` |
| `color.accent-glow` | Soft glow under the primary key | `#E5B4A8` | `#4A2A24` |
| `color.on-accent` | Label on the primary key | `#FFFFFF` | `#1A1210` |
| `color.on-accent-muted` | Hint text on the primary key | `#FFFFFF` | `#3A1A12` |
| `color.key-top` | Top of the standard key gradient | `#F6F9FC` | `#2E3440` |
| `color.key-bottom` | Bottom of the standard key gradient | `#DCE5F0` | `#232832` |
| `color.key-edge` | Bottom "thickness" of standard keys | `#B5C4D8` | `#14171C` |
| `color.destructive` | Delete label, destructive confirmation | `#B3321E` | `#FF8A7A` |
| `color.track-fill` | Filled part of a slider | `#9FB3CF` | `#5C6B85` |
| `color.off` | Off-state knob, "shut down" LED | `#5E6A7C` | `#8A97AD` |

### 2.2 Display panel (identical concept in both themes)

| Token | Cloud | Night |
|---|---|---|
| `display.bg` | `#14161A` | `#0E1014` |
| `display.bezel` | `#2A2D33` | `#2A2D33` |
| `display.text` | `#FF8A5B` | `#FF8A5B` |
| `display.heading` | `#FFB08C` | `#FFB08C` |
| `display.grille` | `#FF8A5B` at 70% opacity (`display-grille` + `opacity.grille`) | same |

The display is always dark with orange glyphs, in both themes. It is the one place the hardware reference shows through.

### 2.3 Status colors

| State | Token | Cloud | Night | Note |
|---|---|---|---|---|
| Booted / on | `status.ok` | `#1F7A3A` | `#3DDC84` | LED also gets a `0 0 8px` glow of the same color |
| Booting / busy | `status.warn` | `#8A6200` | `#E0A100` | LED pulses *(proposed)* |
| Shut down / off | `color.off` | `#5E6A7C` | `#8A97AD` | No glow |
| Error | `color.destructive` | `#B3321E` | `#FF8A7A` | Always paired with text, never color alone |

### 2.4 Color rules

- Never use color alone to convey state. LED color is always accompanied by a text label ("Booted", "Booting", "Shut down").
- Text contrast target: WCAG AA (4.5:1 for body; 3:1 for large text, defined as ≥ 24 px regular or ≥ 18.66 px bold). **Resolved in planning:** Cloud `accent-top` is `#C0392B` (white 5.44:1), the primary-key hint is white (4.53:1 at the darkest gradient stop), and the Cloud LEDs are `status.ok` `#1F7A3A` (4.82:1), `status.warn` `#8A6200` (4.91:1), `color.off` `#5E6A7C` (4.91:1) on surface. Night passes as well: near-black on the primary-key gradient is 7.19:1 at the top and 5.45:1 at the bottom. `cargo xtask contrast` enforces this from M6-04.
- The accent appears at most once per region: one primary key per panel.
- Orange glyphs appear only on the display panel; do not use `display.text` elsewhere.

---

## 3. Typography

| Role | Family | Weight | Notes |
|---|---|---|---|
| UI and headings | **Space Grotesk** | 500, 700 | Fallback: Inter, system sans |
| Display labels, values, shortcuts | **JetBrains Mono** | 500 | Fallback: system monospace |

Both are open-licensed Google Fonts and will be bundled with the app (no network font loading).

### 3.1 Scale (from the mockups)

| Token | Size | Weight | Use |
|---|---|---|---|
| `type.display` | 36–40 px | 700 | Device name on the display panel |
| `type.logo` | 24–26 px | 700 | Wordmark |
| `type.title` | 17–18 px | 700 | Device card name, key labels |
| `type.body` | 15–16 px | 500 | Toggle labels, field text |
| `type.caption` | 13 px | 500 | Secondary text (OS, state) |
| `type.mono-label` | 12 px | 500 mono | Display eyebrow ("BOOTED · iOS 18.2"), shortcut hints |
| `type.mono-value` | 14 px | 500 mono | Coordinates and other values in inset fields |

Rules: sentence case for UI text; uppercase only for display-panel eyebrows and mono labels. Minimum text size 12 px.

---

## 4. Layout, spacing, shape

### 4.1 Window

- Reference size **1200 × 760**, minimum **960 × 600** *(proposed)*.
- Two regions: **sidebar** (fixed 330 px) and **console** (fills the rest).
- Outer padding 28 px; gap between regions 28 px.

### 4.2 Spacing scale

`4 · 8 · 10 · 12 · 14 · 16 · 20 · 22 · 28`

| Use | Value |
|---|---|
| Window padding | 28 |
| Region gap | 28 |
| Gap between console blocks | 22 |
| Gap between keys | 20 |
| Gap between sidebar items | 16 |
| Card padding | 20 × 22 |
| Device card padding | 14 × 16 |

### 4.3 Radii

| Token | Value | Use |
|---|---|---|
| `radius.card` | 22 | Cards, display panel, device cards |
| `radius.key` | 20 | Action keys |
| `radius.field` | 16 | Inset fields, search |
| `radius.pill` | 14 | Filter pills |
| `radius.switch` | full (17) | Switches |
| `radius.thumb` | full | Slider thumb, LED (computed as half the element size; not a token value) |

### 4.4 Elevation (the neumorphic recipes)

| Level | Recipe (Cloud) | Recipe (Night) | Use |
|---|---|---|---|
| `raised` | `8 8 18 shadow-dark, -8 -8 18 shadow-light` | same tokens | Cards, device cards |
| `raised-sm` | `4 4 9 shadow-dark, -4 -4 9 shadow-light` | same tokens | Pills |
| `inset` | inset `4 4 9 shadow-dark, inset -4 -4 9 shadow-light` | same tokens | Fields, tracks, selected pill |
| `inset-sm` | inset `3 3 7 …, inset -3 -3 7 …` | same tokens | Switch track |
| `key` | `0 6 0 key-edge, 0 12 18 shadow-dark` | same tokens | Standard keys |
| `key-primary` | `0 6 0 accent-edge, 0 12 18 accent-glow` | same tokens | Primary key |
| `display` | inset `0 0 0 3 display.bezel` | same | Display panel |
| `selected` | 2 px inner ring in `color.accent` | same | Selected device card |

**Slint implementation note** *(verified in ADR 0002)*: Slint has one drop shadow per `Rectangle` and native `inner-shadow-*` on Skia. ADR 0002 uses Skia (Slint 1.18.1): two layered drop shadows for raised surfaces and native inner shadows for inset. 9-slice assets are not needed. The app build enables `renderer-skia`, `accessibility`, `system-tray`, `backend-winit`, `compat-1-2` with default features off. Idle RSS is budgeted at 150 MB and startup at 700 ms (revised from 60 MB/300 ms after the M0-05 spike).

### 4.5 Iconography

Inline stroke icons from **Lucide** (ISC), vendored as SVGs under `crates/simrack-ui/ui/icons/` (no runtime dependency), normalized to the 20 px grid, 1.75 px stroke, rounded caps, drawn in `color.text`. Key labels stay text-only as in the mockups; icons are for icon-only controls, tray items and empty/error states. No emoji, ever. Attribution: ISC notice in the bundled licenses file and in About. Do not mix in a second icon family.

---

## 5. Components

Every interactive component must be a real focusable control with a visible focus ring (see 8.1).

### 5.1 Device card (sidebar item)

| Property | Value |
|---|---|
| Size | full sidebar width, min height 64 |
| Surface | `raised`, `radius.card` |
| Content | LED (11 px) · name (`type.title`) · caption `OS version · State` |
| Selected | `selected` ring (2 px accent) |

**States:** rest · hover (shadow brightens, 4% lighter surface) *(proposed)* · pressed (switches to `inset`) · selected · focus-visible · disabled.
**LED states:** Booted (green + glow) · Booting (amber, pulsing) · Shut down (grey).

### 5.2 Display panel

| Property | Value |
|---|---|
| Surface | `display.bg`, `display` bezel, `radius.card` |
| Padding | 22 × 26 |
| Left | eyebrow (mono, `display.text`): `STATE · OS VERSION`, then device name (`type.display`, `display.heading`), then mono caption `ORIENTATION · APPEARANCE` |
| Right | speaker grille: 150 × 64, dots 2.4 px on a 15 px grid, 70% opacity, decorative (`aria-hidden`) |

Read-only. It reports live state: updating it never causes a layout shift.

### 5.3 Key (action button)

| Variant | Surface | Label | Shadow |
|---|---|---|---|
| Standard | gradient `key-top` → `key-bottom` | `color.text` | `key` |
| Primary | gradient `accent-top` → `accent` | `color.on-accent` | `key-primary` |
| Destructive | standard surface | `color.destructive` | `key` |

| Property | Value |
|---|---|
| Size | min height 92 in the console grid (3 columns, 20 px gap); 64 for the "+ New device" key |
| Radius | `radius.key` |
| Content | label (`type.title`, 700) over a shortcut or hint (`type.mono-label`, `color.text-muted`) |

**One primary key per panel.** In the console it is state-dependent: **Boot** when the device is shut down (the action that makes it usable), **Record** when booted. Elsewhere the primary is the main forward action (for example "+ New device", "Create").
**Pressed state:** the key travels down 4 px and the edge shadow shrinks from 6 px to 2 px (see motion, 7.2).

### 5.4 Filter pill

Min height 44, padding 10 × 16, `radius.pill`. Rest: `raised-sm`. Selected: `inset-sm` plus bold label. Used for All / iOS / Android.

### 5.5 Search field

Inset field, `radius.field`, padding 14 × 16, min height 44, placeholder includes the shortcut hint (`Search devices   ⌘K`). The sidebar field filters the device list; it does not open the command palette (⌘K does).

### 5.6 Inset field (read-only value)

Inset surface, mono value (`type.mono-value`). Used for coordinates. Editable variant adds a caret and `selected` ring on focus.

### 5.7 Switch

| Property | Value |
|---|---|
| Track | 64 × 34, `inset-sm` |
| Knob | 24 px circle, 6 px inset |
| Off | knob left, `color.off` |
| On | knob right, `status.ok` |

Implemented as a real `switch` with an accessible name. The whole row (label plus switch) is the hit target, min height 44.

### 5.8 Slider / jog

Track 12 px high, inset, filled part in `color.track-fill`. Thumb 28 px circle, `raised-sm`, with a 4 px accent underline mark. Keyboard: arrows step, Page keys jump, Home/End go to ends. Value shown in a mono label.

### 5.9 Dial *(approved direction, not in the A/G mockups)*

From exploration C, kept for Android-only resource controls (RAM, storage). Circular raised surface, tick ring around it (1° ticks every 6°), a 14 px accent marker at the value angle, large value in `type.display`, caption in mono uppercase. Keyboard: arrows step, shift-arrows step ×10. Not used for iOS devices (iOS has no resource controls).

### 5.10 Components without a final spec

Build these from the rules above; the task's **[HUMAN]** gate is the design approval. The map and neumorphic menu-bar popover are post-v1 (EXECUTION_PLAN §3).

| Component | Needed for |
|---|---|
| Command palette (`⌘K`) | Fuzzy search over devices and actions |
| Create-device wizard | Hardware profile, OS version, name, SDK download |
| Progress bar and download row | SDK and runtime downloads |
| Dialog | Confirmations (delete, wipe) |
| Toast with undo | Result of actions |
| Tooltip | Icon-only controls, truncated names |
| Location picker | Coordinate card and saved spots (map post-v1) |
| Menu bar mini panel | Native tray menu in v1 (neumorphic popover post-v1) |
| Empty and error states | No devices, missing SDK, failed command |

---

## 6. Screens and layout

### 6.1 Main window (approved)

```
┌───────────────┬──────────────────────────────────────────────┐
│ ● SimRack     │ DISPLAY: STATE · OS   Device name     ░░░░░░ │
│ [Search ⌘K]   │──────────────────────────────────────────────│
│ (All)(iOS)(A) │ [Boot*]        [Record]       [Rotate]       │
│ ┌───────────┐ │ [Shut down]    [Restart]      [Screenshot]   │
│ │ iPhone ●  │ │ [Wipe data]    [Delete]                      │
│ │ iPad    ○ │ │──────────────────────────────────────────────│
│ │ Pixel 9 ● │ │ ┌ Location ───────────┐ ┌ Appearance ──────┐ │
│ │ Tablet  ◐ │ │ │ coordinates         │ │ Dark mode   (●)  │ │
│ └───────────┘ │ │ speed slider        │ │ Airplane    ( )  │ │
│ [+ New device]│ └─────────────────────┘ │ Status bar  (●)  │ │
└───────────────┴──────────────────────────────────────────────┘
* primary: Boot when shut down; Record when booted
```

- The sidebar shows all devices. Selecting one updates the whole console.
- Boot is always available for a shut-down device; Record is primary when booted.
- iOS Rotate is **P1 opt-in** (ADR 0003): the first use explains Accessibility and warns that DeviceHub comes to the front. It is not part of the default flow.
- Keys that do not apply are **hidden or disabled with a reason**, not faked (for example, Android-only resource controls do not appear for iOS devices).
- Console cards reflow into a single column below 1080 px width *(proposed)*.

### 6.2 Screens beyond the main window

The main window is the only approved mockup. The other screens have exploratory boards at most; build them from §5 plus the milestone task, and treat the task's **[HUMAN]** gate as the design approval.

1. Create-device wizard with SDK download progress — M5-03; exploratory board.
2. Location — v1 is a coordinate card plus saved spots, **no map** (EXECUTION_PLAN §3, deviation 1); the map screen is post-v1.
3. Menu bar — native tray menu in v1; the neumorphic popover is post-v1.
4. Settings and environment health check — exploratory boards; build from §5 (M5-04, M6-01).
5. Command palette overlay — proposed; spec in §8.3.

---

## 7. Interaction and motion

*(All values in this section are proposed; the mockups are static.)*

### 7.1 Principles

- Motion confirms an action, never decorates. Nothing animates continuously except the "booting" LED.
- All interactions must hold **120 Hz** with no dropped frames. Prefer animating `opacity` and `transform`-like properties over layout changes.
- Respect the OS **reduce motion** setting: replace travel and pulses with instant state changes.

### 7.2 Timing tokens

| Token | Duration | Easing | Use |
|---|---|---|---|
| `motion.instant` | 0 ms | none | Reduced motion |
| `motion.press` | 80 ms | ease-out | Key press down |
| `motion.release` | 120 ms | ease-out with slight overshoot | Key release |
| `motion.state` | 150 ms | ease-in-out | Hover, selection ring, pill swap |
| `motion.switch` | 160 ms | ease-in-out | Switch knob travel and color |
| `motion.panel` | 200 ms | ease-out | Display text change, palette open |
| `motion.toast` | 220 ms in / 160 ms out | ease-out / ease-in | Toasts |
| `motion.pulse` | 1200 ms loop | ease-in-out | Booting LED |

### 7.3 Interaction specs

| Element | Interaction |
|---|---|
| Key | Press: moves down 4 px, edge shadow 6 → 2 px, glow shrinks. Release: returns with a small overshoot. Acknowledges within 50 ms, even if the action takes longer |
| Device card | Hover lightens the surface; press switches `raised` → `inset`; selection animates the accent ring in |
| Switch | Knob slides and recolors; no toggle bounce |
| Slider | Thumb follows the pointer 1:1, no easing while dragging; value label updates live |
| LED | Booting: opacity pulse 100% ↔ 55%. Booted: one 300 ms glow flare on arrival, then steady |
| Display panel | Text swaps cross-fade (200 ms). Width and height never change |
| Long action (record, boot, download) | Key shows a busy state: label becomes a running timer or "Booting…"; a thin progress line appears under the display |
| Destructive action | Dialog with the device name and size reclaimed; after confirm, a toast with **Undo** for 8 seconds where undo is technically possible |
| List updates | New or removed devices fade/slide 150 ms; no full list re-render |

### 7.4 Feedback timing rules

| Elapsed | Behavior |
|---|---|
| < 50 ms | Visual acknowledgment (press travel) |
| 50 ms – 1 s | Busy state on the key |
| > 1 s | Progress or an indeterminate bar plus a description of the step |
| > 10 s | Cancellable, with a clear cancel key |

---

## 8. UX patterns

### 8.1 Accessibility

- Every interactive control is keyboard reachable, with a **2 px focus ring** in `color.accent`, 3 px offset, visible on both themes (decided; check a selected+focused device card in the gallery — if it reads as a double ring, revisit).
- Minimum hit target 44 × 44 px.
- Icon-only controls have accessible names and tooltips.
- LEDs and colors always paired with text.
- The soft shadows are decoration. Every control keeps a non-shadow affordance (label, outline on focus, distinct disabled style).
- Full support for screen readers where Slint platform support allows *(verify)*; text scales with OS settings where possible.

### 8.2 Keyboard shortcuts *(proposed)*

| Action | Shortcut |
|---|---|
| Command palette | `⌘K` |
| New device | `⌘N` |
| Screenshot | `⌘S` |
| Record start/stop | `⌘R` |
| Rotate left / right | `⌘←` / `⌘→` |
| Restart | `⌘⇧R` |
| Delete (opens confirmation) | `⌘⌫` |
| Next / previous device | `⌘]` / `⌘[` |

On Windows and Linux, `⌘` becomes `Ctrl`. Global shortcuts are suppressed while a text field or the palette input has focus (except the palette's own keys).

### 8.3 Command palette

Opened with `⌘K`. A single field with fuzzy search across devices and actions ("boot pixel", "wipe iphone"). Results grouped as Devices and Actions. `Enter` runs, `Esc` closes, arrows navigate, recently used first. The sidebar search field filters the device list; it does not open the palette.

### 8.4 Destructive actions

| Action | Confirmation | Undo |
|---|---|---|
| Delete device | Dialog: name, OS, disk space reclaimed | Not possible; the confirm key is destructive-styled and not the default focus |
| Wipe data | Dialog explaining app data is erased | Not possible |
| Restart | None | n/a |

Rule: the default focused button in a destructive dialog is **Cancel**.

### 8.5 States and empty cases

| Situation | Treatment |
|---|---|
| First run | Environment check screen listing detected tools with green/grey LEDs and one-line fixes |
| No devices | Centered empty state with the primary "+ New device" key |
| Tool missing (Xcode, SDK) | Inline banner with the exact fix and a "Re-check" key |
| Command failed | Toast with a short message and a "Details" link to the captured output |
| Unsupported on this device | Control hidden, or disabled with a tooltip explaining why |

### 8.6 Content and voice

Short, specific, plain. Verbs on keys ("Record", "Wipe data"). Errors say what happened and what to do next. No exclamation marks, no humor in error states.

---

## 9. Implementation notes

### 9.1 Token source of truth

Tokens live in `packages/design-tokens` in the monorepo and generate both Slint globals and the website's CSS variables, so the app and marketing site stay identical. The full schema is `EXECUTION_PLAN.md` §5.1; the snippet below is an **illustrative subset**, not the file to create.

Naming: dotted names here (`status.ok`, `radius.card`) become kebab-case properties (`Theme.status-ok`, `Theme.radius-card`). `space` is generated as `Theme.space-<value>`.

```json
{
  "color": {
    "canvas":   { "light": "#E8F0F8", "dark": "#20242C" },
    "surface":  { "light": "#EDF3FA", "dark": "#262B34" },
    "text":     { "light": "#2B3446", "dark": "#E6EAF0" },
    "accent":   { "light": "#D4432B", "dark": "#FF6B4A" }
  },
  "radius": { "card": 22, "key": 20, "field": 16, "pill": 14 },
  "motion": { "press": 80, "state": 150, "panel": 200 }
}
```

### 9.2 Theming

- Follow the OS appearance by default, with a manual override (Light / Dark / System).
- Both themes ship in the first release.
- Theme switch is instant, with no cross-fade, to keep the performance budget.

### 9.3 Web (marketing site)

CSS variables on `:root`, redefined under `prefers-color-scheme: dark` and a `data-theme` override. The hero demo uses the same key, switch and slider specs.

### 9.4 Performance guardrails

| Budget | Target |
|---|---|
| Startup | < 700 ms |
| Idle RSS | < 150 MB (20 devices < 200 MB) |
| Frame time | < 8 ms at 120 Hz |
| Action acknowledgment | < 50 ms |
| Idle CPU | ~0% (no continuous animations except a booting LED) |
| Shadow rendering | ADR 0002: Skia; layered drop shadows for raised, native inner-shadow for inset; 9-slice not needed |

---

## 10. Design decisions (resolved)

Recorded with evidence in `docs/decisions/0005-v1-visual-decisions.md`.

1. **Primary key:** resolved for implementation — state-dependent (Boot when shut down, Record when booted). Confirm the visual at the M3-02 human gate.
2. **Dial usage:** resolved — Android resource sliders only in v1; no dials elsewhere (EXECUTION_PLAN §3, deviation 6).
3. **Focus-ring color:** resolved — 2 px accent, 3 px offset, both themes. Check the selected+focused card in the gallery; if it reads as a double ring, revisit.
4. **Night primary key:** resolved — subtle gradient (`accent-top` `#FF7A5A` → `accent` `#EB5E3D`, edge `#B8412A`); near-black label passes at both stops. Check glare in the gallery.
5. **Icon set:** resolved — Lucide (ISC), vendored SVGs normalized to 20 px/1.75 px; key labels stay text-only. Attribution in the licenses file and About.
6. **Cloud contrast:** resolved — `accent-top` `#C0392B`, hint white, LEDs `#1F7A3A` / `#8A6200` / `#5E6A7C`; all measured pairs pass (see §2.4). The hint shares the label color; hierarchy comes from 12 px mono vs 17 px label.
7. **Search vs palette:** resolved — the sidebar field filters; ⌘K opens the palette.
