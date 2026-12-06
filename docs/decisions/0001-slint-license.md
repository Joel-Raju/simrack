# 0001 — Slint license: MIT app, royalty-free Slint

- **Status:** accepted (human-approved 2026-12-05; the Slint crate enters the graph in M0-05, where `cargo deny check licenses` is re-checked)
- **Date:** 2026-12-05
- **Task:** M0-03
- **Deciders:** human, agent

## Context

SimRack's source is MIT and must stay MIT. Slint is not offered under MIT. The Slint framework is triple-licensed; we must pick one option and record the obligations. SimRack is a macOS desktop application, not an embedded system.

## Decision

**SimRack source code stays MIT. Slint is used under the free Slint Royalty-free Desktop, Mobile, and Web Applications License, Version 2.0.**

- SimRack's own files remain MIT.
- Slint remains under its own license; MIT does not relicense Slint.
- Attribution is satisfied **only** by displaying the `AboutSlint` widget in the app's About dialog, accessible from the top-level menu. The website does not carry the Slint badge.
- No GPLv3 and no commercial license in v1.

## Why this option

| Option | Result |
|---|---|
| **Royalty-free 2.0** | Free for a proprietary or MIT desktop app; requires attribution. Keeps SimRack MIT. |
| GPLv3 | Free, but the distributed combined work must be GPLv3 — contradicts the MIT-only goal. |
| Commercial 3.0 | Keeps SimRack MIT but adds a paid subscription; unnecessary for a desktop app. |

## Obligations (exact terms)

From the **Slint Royalty-free Desktop, Mobile, and Web Applications License, Version 2.0**:

- **§1 Grant of Rights:** worldwide, royalty-free, non-exclusive right to use, reproduce, modify, display, perform and distribute Slint as part of a Desktop Application.
- **§2 License Conditions — Attribution:** do **either**
  - (a) display the `AboutSlint` widget in an "About" screen or dialog accessible from the top-level menu, or
  - (b) display the Slint attribution badge on a public webpage, preferably where the binaries are downloaded.

  SimRack uses **(a) only**. The website does not carry the badge.
- **§3 Limitations:** do not distribute Slint standalone; do not use it in an Embedded System; do not distribute an application that exposes Slint's APIs; do not remove or alter Slint's license notices.
- **§4 Warranty and Liability:** provided "as is".

Sources:
- License text: <https://slint.dev/terms-and-conditions.html#royalty-free>
- Licensing overview: <https://github.com/slint-ui/slint/blob/master/LICENSE.md>
- Pricing: <https://slint.dev/pricing>

## Implementation requirements

1. Update the `EXECUTION_PLAN.md` §2 decision row and the `M6-01` About screen to include the `AboutSlint` widget in an About dialog reachable from the macOS application menu (not only Settings). Verify the widget API against the pinned Slint version. If it cannot be embedded, **stop and revisit this ADR** — do not ship without attribution and do not fall back to a website badge.
2. Bundle the Slint royalty-free license text in the app (`Contents/Resources/licenses/`) and in `THIRD_PARTY_LICENSES.md` (M3-02/M9-02).
3. `deny.toml` must accept the exact expression `cargo metadata` reports for the pinned `slint` version. The crate is expected to express `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0`; allow the royalty-free `LicenseRef` (and clarify the crate if cargo-deny rejects custom refs). Prove it with `cargo deny check licenses`.
4. Do not expose Slint APIs from the app; do not ship Slint as a standalone library.
5. If SimRack ever targets an embedded system, stop and switch to the commercial license.

## Consequences

- The app's About screen carries the Slint widget; the site carries no Slint badge.
- The distributed binary includes Slint's license notice; the MIT `LICENSE` covers SimRack code only.
- `cargo deny check licenses` is part of `just verify`; the allow-list entry is in place. Slint is not in the dependency graph yet, so the crate expression is re-checked when M0-05 adds it.
- Slint is pinned to 1.18.1; the repo pins Rust 1.96.0. 1.18.1 is required for Skia: 1.19.1 pulls `skia-safe 0.157` / `bindgen 0.73.2`, which fails with a syn-3/prettyplease conflict. 1.18.1 uses `skia-safe 0.153.3` / `bindgen 0.72.1` and supports both `inner-shadow-*` and `SystemTrayIcon`.
- No copyleft obligation on SimRack's source; no license fee for v1.
