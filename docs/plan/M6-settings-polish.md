# M6 — Settings, tray menu, polish
Outcome: the app feels finished: settings, tray menu, helpful errors, accessibility and both themes verified.

### M6-01 Settings screen (P0)
**Details:** screen per mockup, General page: Theme (Light/Dark/System), Launch at login (write/remove atomically; prefer `SMAppService` on macOS 13+ and fall back to a `~/Library/LaunchAgents/dev.simrack.app.plist` only if `SMAppService` cannot be made reliable; the plist path is an allowed app path in EXECUTION_PLAN §4.4), Show in menu bar, Confirm before wipe, Terminal choice, Android SDK path (path picker + validation via `AndroidSdk::discover`), Reduce motion. **Hide "Check for updates" in v1** (no updater). Include the privacy note: no telemetry; network only for downloads the user asks for. Other nav items: Shortcuts (read-only table from the single shortcut map), About (version, license, **`AboutSlint` widget per ADR 0001**, font and Lucide ISC notices, links). The same About dialog is reachable from the standard macOS application menu ("About SimRack"), which is the attribution route in ADR 0001. Devices and Paths pages can be thin.
**Tests:** every setting persists and applies live (theme, reduce motion); LaunchAgent/SMAppService content test (valid plist or service registration, correct program path); invalid SDK path rejected with message; the About dialog is reachable from the macOS application menu and contains the `AboutSlint` widget.
**Gate (AUTO + HUMAN):** `cargo test -p simrack-desktop settings` · `just verify`. **[HUMAN]** toggle Launch at login, log out/in, app starts.
**Commit:** `feat: settings screen and persistence`

### M6-02 Tray menu (P0)
**Details:** `tray-icon` + `muda` native menu: pinned devices (each with Boot or Stop, state in the label), "Screenshot focused device", "Open SimRack", "Quit". Pin/unpin from device card context menu and the console. The menu rebuilds only when the pinned set or states change. (The neumorphic popover is post-v1.) M0-05/ADR 0006 decides whether the tray integrates with Slint's event loop; if it failed, use the documented fallback (minimal `objc2` menu or post-v1) — do not block M6 on an unproven crate.
**Tests:** menu model builder (pinned order, labels per state, empty state "No pinned devices"); actions map to commands.
**Gate (AUTO + HUMAN):** `cargo test tray` · `just verify`. **[HUMAN]** boot and stop a pinned device from the menu bar.
**Commit:** `feat: menu bar tray menu with pinned devices`

### M6-03 Errors, empty states, copy (P0)
**Details:** audit every `SimError` path and every UI failure: message says what happened and what to do next (fix hint), no exclamation marks, verbs on keys, sentence case. Standard states: no devices, tool missing, command failed (toast + Details), unsupported (hidden or disabled with reason). Add a test that iterates all `SimError` variants and asserts non-empty message and, for `ToolMissing`, a fix. Prefer a small `xtask copy` or unit test over grep; the grep below is a smoke check only.
**Gate (AUTO):** `cargo test error_copy` · `grep -rn '!"' crates/simrack-ui/ui | grep -v '!='` finds no user-facing exclamation marks (inspect any hit; the grep is not proof) · `just verify`.
**Commit:** `feat: error messages, empty states and copy pass`

### M6-04 Accessibility and contrast audit (P0)
**Details:** `cargo xtask contrast` computes WCAG ratios for every text/background pair in both themes (text on canvas/surface, muted on surface, on-accent on accent, display text on display bg, destructive on key) and for non-text indicators (LED colors on surface, 3:1), and fails below 4.5 (3.0 for large text: ≥ 24 px regular or ≥ 18.66 px bold; 3.0 for non-text). If a token fails, propose the closest passing value and **ask the human** before changing the palette. Keyboard-only walkthrough of all screens; every control has an accessible label; VoiceOver smoke check where Slint supports it.
**Gate (AUTO + HUMAN):** `cargo xtask contrast` exits 0 and prints the table · **[HUMAN]** keyboard-only pass and a VoiceOver spot check.
**Commit:** `chore(a11y): contrast audit and accessibility pass`

### M6-05 Light/dark QA (P0) **[HUMAN]**
**Details:** switch themes live on every screen; fix any hardcoded color (`grep -rnE '#[0-9A-Fa-f]{6}' crates/simrack-ui/ui --include=*.slint | grep -v theme.slint` must return nothing). Compare each screen to the mockups (Light Cloud, Dark Night, plus Wizard, Location, Settings, Env in the matching theme).
**Gate (AUTO + HUMAN):** the grep above is empty · human approves screenshots of all screens in both themes (save to `docs/screens/`).
**Commit:** `chore(ui): light and dark theme QA`
