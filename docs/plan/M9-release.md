# M9 — Release hardening and launch

### M9-01 Security and robustness review (P0)
**Details:** write `docs/security-review.md` with evidence for each: all subprocess calls go through `ToolRunner` (`grep -rn "Command::new" crates apps | grep -v simrack-proc` empty outside tests); no `sh -c` anywhere; hostile-name tests exist for every command builder (list them); `cargo deny check` and `cargo audit` clean; no `unwrap`/`expect` in non-test code (the `unwrap_used`/`expect_used` lints are on in `just lint`; tests are exempt via `clippy.toml`); panic hook logs to file; recordings/temp files cleaned; license acceptance never automatic (test names); bundled license notices present for Slint (royalty-free 2.0), fonts (OFL) and Lucide (ISC). Add `proptest` tests for the two most fragile parsers (simctl JSON, `sdkmanager --list`) asserting no panics.
**Gate (AUTO):** the greps above are empty · `cargo audit` and `cargo deny check` pass · `cargo test` incl. proptests pass · review doc complete.
**Commit:** `chore(security): review and hardening`

### M9-02 Packaging (P0)
**Details:** `scripts/release/macos.sh`: build `aarch64-apple-darwin` and `x86_64-apple-darwin` release binaries, `lipo` into a universal binary, assemble `SimRack.app` (Info.plist with bundle id `dev.simrack.app`, version from Cargo, icon `.icns`, `LSMinimumSystemVersion` set to the lowest macOS you actually tested), build a DMG (`create-dmg`). Bundle `Contents/Resources/licenses/` with SimRack's MIT text and the Slint royalty-free license text per ADR 0001. Also ship the `simrack` CLI (inside the app bundle at `Contents/MacOS/simrack` plus a Homebrew cask `binary` stanza). Generate the app icon from the design (orange key motif) via a script. `design.md` has no icon spec yet; add a minimal one (1024 px source, orange key motif) or use a generated placeholder and get human approval at the gate.
**Gate (AUTO):** script produces `dist/SimRack-<version>.dmg` · `lipo -info` shows both archs · `plutil -lint` on Info.plist · `dist/SimRack.app/Contents/Resources/licenses/` contains the MIT, Slint royalty-free, font OFL and Lucide ISC notices · `open dist/SimRack.app` launches (**[HUMAN]** confirm window appears).
**Commit:** `build: macos packaging scripts`

### M9-03 Sign and notarize (P0) **[HUMAN]**
**Details:** document in `docs/release.md` the exact steps and secrets (`APPLE_ID`, team id, app-specific password or API key, signing certificate) for `codesign --options runtime`, `xcrun notarytool submit --wait`, `xcrun stapler staple`. Sign the nested `simrack` CLI as well as the app. If rotation or open-shell uses `osascript`/System Events, add the `com.apple.security.automation.apple-events` entitlement and `NSAppleEventsUsageDescription`, and verify with `codesign -d --entitlements :- dist/SimRack.app`. Prefer CGEvent for rotation so Accessibility is the only permission. Agent writes the workflow step guarded by secrets; the human runs the first signing.
**Gate (HUMAN):** `spctl -a -vv -t exec dist/SimRack.app` reports "accepted, source=Notarized Developer ID" and the DMG opens without Gatekeeper warnings on a second Mac.
**Commit:** `ci: signing and notarization workflow`

### M9-04 Release workflow and Homebrew (P0)
**Details:** `release.yml` on tag `v*`: verify, perf, build, package (signed if secrets exist), create GitHub Release with DMG, checksums and changelog (`git-cliff`). Prepare a Homebrew cask file in a separate tap repo `homebrew-simrack` (human creates the repo); workflow opens/updates the cask PR or documents the manual step.
**Gate (AUTO + HUMAN):** dry run on a test tag `v0.0.0-test` in a fork or with `workflow_dispatch` produces the expected assets · **[HUMAN]** `brew install --cask <tap>/simrack` works.
**Commit:** `ci: release workflow and homebrew cask`

### M9-05 Traceability and acceptance (P0) **[HUMAN]**
**Details:** `docs/traceability.md`: table of every P0 task (from `docs/progress/PROGRESS.md`) → test or manual check → evidence. If a PRD is supplied, add its requirement IDs as a column; without one, the milestone tasks are the requirement set. Mark anything not delivered with the reason (deviations from EXECUTION_PLAN §3 are expected). `docs/acceptance.md`: a 20-step script for a clean Mac: install DMG → first run → env check → create iOS and Android devices → boot → screenshot, record, rotate, location, shell, open URL → wipe → delete → CLI `list --json` → tray menu → theme switch → quit. iOS rotation is **P1 opt-in**: check the opt-in, Accessibility explainer, focus warning and right-device selection. The iOS shell is **absent**; the step confirms the control is hidden with a reason. Android rotate/shell remain normal. 
**Gate (AUTO + HUMAN):** every P0 task row has evidence or a documented gap · `just verify`, `just perf`, `just web` pass · **[HUMAN]** runs `docs/acceptance.md` on a clean Mac and reports pass/fail per step; failures become new tasks.
**Commit:** `docs: traceability and acceptance script`

### M9-06 Launch checklist (P0) **[HUMAN]**
**Details:** `docs/launch.md` checklist: repo README (what/why/screens/install/CLI examples), CONTRIBUTING, issue templates, code of conduct, `v0.1.0` tag, site live, announce posts for Expo/Flutter/KMP communities (drafts), "good first issue" labels. Name checks before going public: confirm GitHub org/repo name, domain and trademark search for "SimRack" (not verified by the agent).
**Gate (HUMAN):** human ticks every box in `docs/launch.md`.
**Commit:** `docs: launch checklist`
