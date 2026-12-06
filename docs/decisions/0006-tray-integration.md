# 0006 — Tray integration

- **Status:** accepted (human-approved 2026-12-05; tray visual check at M6-02)
- **Date:** 2026-12-05
- **Task:** M0-05
- **Deciders:** human, agent

## Context

The plan originally called for `tray-icon` + `muda` and assumed the tray had to share `NSApplication` with Slint. Slint 1.19.1 ships a built-in `SystemTrayIcon` element behind the default `system-tray` feature, with a native `Menu`/`MenuItem` tree. The spike evaluates the built-in first.

## Decision (accepted)

Use Slint's built-in `SystemTrayIcon` for the v1 tray menu. Do **not** add `tray-icon` or `muda`.

- The `spikes/slint-shadows` `AppTray` inherits `SystemTrayIcon`, embeds `assets/tray.png`, exposes Show SimRack and Quit menu items, and wires the callbacks in Rust.
- The built-in tray keeps Slint's event loop alive while visible and shares no window lifecycle hacks.
- Keep the `system-tray` feature enabled. If the app ever builds Slint with `default-features = false`, add `system-tray` explicitly.

## Evidence

- The spike compiles and runs with the `SystemTrayIcon` component; no external tray crates are in the dependency graph.
- Menu callbacks reach Rust (`show-window`, `quit-app`).
- Smoke run exits cleanly; the window and tray are created without runtime errors.
- **Visual confirmation is carried into M6-02:** the orange key should appear in the macOS menu bar, and its menu should show Show SimRack / Quit. The human approved the built-in path; if the packaged app does not show it, switch to the `tray-icon`/`muda` fallback.

## Alternatives rejected

| Alternative | Why rejected |
|---|---|
| `tray-icon` + `muda` | Redundant once the built-in exists; adds an event-loop integration risk |
| Custom `objc2` menu | More code; only a fallback if the built-in fails |
| Defer the tray to post-v1 | Built-in support makes v1 cheap; keep it in M6-02 |

## Consequences

- M6-02 uses `SystemTrayIcon`; the plan's `tray-icon`/`muda` reference is removed.
- The tray needs a bundled icon asset and a menu model; state changes rebuild the menu reactively.
- If the human gate cannot see the icon or the menu is broken: fall back to `tray-icon` + `muda` only after checking the Slint event loop, or defer the tray with a documented reason.

## Approval

Human approved the built-in tray path on 2026-12-05. The visual menu-bar check is carried into M6-02; if the packaged app does not show the icon or menu, switch to the `tray-icon`/`muda` fallback.
