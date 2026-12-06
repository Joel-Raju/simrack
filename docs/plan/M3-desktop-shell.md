# M3 — Desktop shell
Outcome: a themed, fast desktop app that lists devices live and runs lifecycle actions. **Before starting, the human confirms the deviations in EXECUTION_PLAN §3.** Skill: `slint-neumorphic-ui`; `perf-budget-check` for M3-07.

### M3-01 App bootstrap (P0)
**Goal:** window, runtime bridge, config, theme.
**Details:** `apps/desktop`: start a multi-thread tokio runtime on background threads; create the Slint window (reference 1200×760, min 960×600); bridge with `slint::invoke_from_event_loop` and a `Weak<MainWindow>`; load `config.toml` (`serde`+`toml`, `directories`; missing file → defaults; corrupt file → backup `.bak` and defaults); detect OS appearance (`dark-light` crate or equivalent) with an override setting (`system|light|dark`) mapped to `Theme.dark`; `tracing` init (file log in `~/Library/Logs/SimRack/`, rotated); emit `tracing::info!(elapsed_ms, "interactive")` after the first frame that shows data. `SIMRACK_FAKE=1` uses fixture providers.
**Tests:** config roundtrip, corrupt-file recovery, theme resolution table (system/light/dark × OS light/dark).
**Gate (AUTO):** `cargo test -p simrack-desktop` · `just fake` starts and the log contains an `interactive` line (run under a 5 s watchdog: `gtimeout 5` if coreutils is installed, otherwise `perl -e 'alarm 5; exec @ARGV' -- just fake`) · `just verify`.
**Commit:** `feat(desktop): bootstrap window, runtime, config and theme`

### M3-02 Component library (P0)
**Goal:** every component from `docs/design.md` §5 with all states.
**Details:** build in `simrack-ui/ui/components/` using the shadow approach from ADR 0002: `Raised`, `Inset`, `Key` (standard/primary/destructive, press travel), `Pill`, `Switch`, `Slider`, `InsetField`, `Led` (green glow, amber pulse, grey), `DeviceCard`, `DisplayPanel`, `Card`, `Toast`, `Dialog`. Every interactive element: `accessible-role`, `accessible-label`, focus ring, min 44×44, disabled style with reason property. Add `cargo run -p simrack-ui --example gallery` showing all components in both themes with a theme toggle. Motion durations from `Theme`. Vendor Lucide SVGs (ISC) under `simrack-ui/ui/icons/`, normalized to 20 px/1.75 px; key labels stay text-only. Add `THIRD_PARTY_LICENSES.md` entries for Space Grotesk/JetBrains Mono (OFL) and Lucide (ISC). Add Slint to `simrack-ui` with `default-features = false` and features `std`, `backend-winit`, `renderer-skia`, `compat-1-2`, `system-tray`, `accessibility`; do not enable FemtoVG or the software renderer. The Cloud palette is resolved in `docs/design.md` §2.4/§10; use it and do not change tokens.
**Tests:** Slint testing backend (`i-slint-backend-testing`) for click → callback, keyboard activation (Space/Enter), disabled does not fire, focus order. Where the testing backend cannot cover visuals, rely on the human gate.
**Gate (AUTO + HUMAN):** `cargo test -p simrack-ui` · `cargo run -p simrack-ui --example gallery` opens. **[HUMAN]** compare gallery to mockups A (light) and G (dark): colors, radii, press feel.
**Commit:** `feat(ui): component library and gallery`

### M3-03 Sidebar (P0)
**Goal:** search, filters, device list.
**Details:** logo, search field (`nucleo-matcher` fuzzy over name/OS), pills All/iOS/Android, device cards bound to the store through a diff-updated `VecModel` (stable ids; never recreate the model), selection, pinned-first sort, "+ New device" key (opens the wizard in M5), empty state ("No devices yet" + primary key). Disk size shown lazily when available.
**Tests:** view-model: filter × search table; selection survives list updates; model diff applies minimal operations (count insert/remove calls); empty state shown when no devices.
**Gate (AUTO):** `cargo test -p simrack-ui sidebar` · `just fake` shows fixtures (**[HUMAN]** quick look) · `just verify`.
**Commit:** `feat(ui): sidebar with fuzzy search and filters`

### M3-04 Console screen (P0)
**Goal:** display panel + keys + cards for the selected device.
**Details:** DisplayPanel bound to the device (eyebrow `STATE · OS`, name, caption); key grid (Boot [primary when shut down], Shut down, Screenshot, Record [primary when booted], Rotate, Restart, Wipe data, Delete) gated by `CapabilitySet`: unsupported → hidden; unavailable now → disabled with a reason. Boot is the action that makes a shut-down device usable, so it is always present for a shut-down device and becomes the primary key in that state; Record is primary when booted. Wipe and Delete are available in either state, with the provider shutting the device down first when needed; Screenshot/Record/Rotate/Restart require booted. Placeholder cards for Location and Appearance (wired in M4). Layout reflows to one column under 1080 px width.
**Tests:** view-model capability gating table for iOS booted / iOS shut down / Android booted / Android shut down; reason strings non-empty for disabled keys; exactly one primary key per state.
**Gate (AUTO):** `cargo test -p simrack-ui console` · `just verify`.
**Commit:** `feat(ui): device console screen`

### M3-05 Lifecycle actions in the UI (P0)
**Goal:** boot/stop/restart/wipe/delete from the app.
**Details:** wire keys → `Command` → dispatcher → provider. Busy state on the key while running (label "Booting…"), results as toasts (success short; failure with message, fix hint and "Details" showing captured stderr). Delete/Wipe open a `Dialog` (device name, OS, disk reclaimed when known); **default focus is Cancel**; respect the `confirm_destructive` setting only for Wipe (Delete always confirms). Prevent double-submits; one in-flight action per device.
**Tests:** dispatcher with FakeProvider: success, failure, double-submit ignored; dialog default focus is Cancel; busy flag lifecycle.
**Gate (AUTO + HUMAN):** `cargo test -p simrack-desktop actions` · `just verify`. **[HUMAN]** with a real simulator and emulator: boot, stop, restart, wipe, delete a throwaway device; state updates live in the UI within 3 s.
**Commit:** `feat(desktop): lifecycle actions with confirmations and toasts`

### M3-06 Motion and reduced motion (P0)
**Goal:** the interaction feel from the design doc.
**Details:** apply `Theme` motion tokens: key press 80 ms/release 120 ms with 4 px travel and edge 6→2 px, selection ring 150 ms, switch 160 ms, panel text cross-fade 200 ms, toast in 220/out 160, booting LED pulse (opacity only, 1200 ms loop; stops when reduced motion is on). Setting `reduce_motion` (default from OS if detectable, else off) swaps all durations to 0.
**Tests:** reduced-motion turns every duration to 0 (Theme test); LED pulse disabled when set.
**Gate (AUTO + HUMAN):** `cargo test -p simrack-ui motion` · `just verify`. **[HUMAN]** feel check: keys press and release smoothly, nothing animates at idle.
**Commit:** `feat(ui): motion tokens and reduced motion`

### M3-07 Performance gates (P0) — skill `perf-budget-check`
**Goal:** budgets are measured and enforced.
**Details:** create `scripts/perf/startup.sh`, `rss.sh`, `cpu.sh`, `size.sh` and `just perf` (builds release, runs all, prints PASS/FAIL per budget with numbers, exits non-zero on any FAIL). Add a CI job that runs `just perf` on `macos-latest` (report only for the first week, then blocking). If a budget fails, profile first, fix the cause, rerun; never loosen a budget without a human-approved ADR. The budgets were revised in ADR 0002: startup < 700 ms, idle RSS < 150 MB (5 fake devices) and < 200 MB (20), idle CPU < 1%, binary < 25 MB.
**Gate (AUTO):** `just perf` prints PASS for: startup median < 700 ms, idle RSS < 150 MB (5 fake devices) and < 200 MB (20), idle CPU < 1%, binary < 25 MB.
**Commit:** `chore(perf): measure and enforce performance budgets`

### M3-08 Command palette ⌘K (P0)
**Goal:** keyboard-first access to everything.
**Details:** overlay (`Palette`) opened by ⌘K. The sidebar search field filters the device list and does **not** open the palette. Fuzzy search (`nucleo-matcher`) over Devices and Actions ("boot pixel", "wipe iphone"); results grouped, recents first; ↑/↓ navigate, Enter run, Esc close; actions that need a device apply to the selected device or prompt to pick; run through the same dispatcher as the keys.
**Tests:** ranking table (exact > prefix > fuzzy, recents boost), grouping, empty query shows recents, action availability follows capabilities.
**Gate (AUTO):** `cargo test -p simrack-ui palette` · `just verify`.
**Commit:** `feat(ui): command palette`

### M3-09 Shortcuts, focus, keyboard-only use (P0)
**Goal:** everything reachable without a mouse.
**Details:** shortcut map (single table in Rust and shown in Settings later): ⌘K palette, ⌘N new device, ⌘S screenshot, ⌘R record toggle, ⌘← / ⌘→ rotate, ⌘⇧R restart, ⌘⌫ delete (opens dialog), ⌘] / ⌘[ next/previous device. Tab order: search → pills → device list → console keys → cards. Visible focus ring everywhere. Global shortcuts are inert while a text field or the palette input has focus (except the palette's own keys); test this explicitly.
**Tests:** every action has a unique shortcut (table test); no duplicates with macOS system shortcuts listed in a deny-list test; focus order test via testing backend.
**Gate (AUTO + HUMAN):** `cargo test -p simrack-ui shortcuts` · `just verify`. **[HUMAN]** complete boot → screenshot → delete using only the keyboard.
**Commit:** `feat(ui): shortcuts and keyboard navigation`
