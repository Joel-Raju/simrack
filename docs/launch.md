# Launch checklist

Status as of 2026-12-09. Check items only when the linked evidence exists.

## Repository

- [x] README explains what SimRack is, who it is for, features, screenshots and install paths.
- [x] MIT `LICENSE` and `THIRD_PARTY_LICENSES.md`.
- [x] `CONTRIBUTING.md` and `CODE_OF_CONDUCT.md`.
- [x] Bug report and feature request issue templates.
- [x] Security review in `docs/security-review.md`.
- [x] Rust, web and Desktop DMG workflows.
- [x] Default branch protected; required checks are `rust-verify` and `web-verify`.
- [x] Good first issues labelled: #9, #10, #11.
- [x] Repository description and topics set: `macos`, `ios-simulator`, `android-emulator`, `react-native`, `expo`, `flutter`, `kotlin-multiplatform`, `rust`, `slint`, `cli`, `developer-tools`, `nextjs`.

## Website and docs

- [x] Site live at <https://simrack.vercel.app>.
- [x] Home copy leads with integrations and the developer workflow.
- [x] Docs, CLI reference, shortcut list and integration guides.
- [x] Canonical URLs, sitemap, robots and `SoftwareApplication` JSON-LD.
- [x] Lighthouse mobile budgets and axe checks pass on the updated copy.
- [ ] Custom domain connected, if the human wants one; set `NEXT_PUBLIC_SITE_URL` and redeploy.
- [x] Vercel Analytics and Speed Insights off.

## Release

- [x] Universal x86_64 + arm64 DMG script and CI artifact.
- [x] Bundled MIT, Slint royalty-free, OFL and Lucide notices.
- [x] Paid Apple Developer Program membership.
- [x] Signing secrets added to GitHub (`APPLE_CERTIFICATE_*`, `APPLE_API_*`).
- [x] `v0.1.0` tag produces a signed, notarized, stapled DMG and checksum.
- [ ] `spctl -a -vv -t exec` accepts the app and the DMG opens without a Gatekeeper warning on a second Mac.
- [ ] GitHub Release notes reviewed.
- [ ] `homebrew-simrack` tap created and cask tested; see `docs/homebrew.md`.
- [x] Website `/download` resolves to the release DMG.

## Acceptance

- [ ] `docs/traceability.md` lists every P0 task with evidence.
- [ ] `docs/acceptance.md` clean-Mac script passed.
- [ ] iOS rotation opt-in, Accessibility explainer and focus warning checked.
- [ ] iOS shell control is absent with a reason; Android shell works.

## Naming and legal

- [ ] Confirm the GitHub organization/repository name.
- [ ] Confirm the domain.
- [ ] Run a trademark search for “SimRack” in the relevant jurisdictions.
- [ ] Confirm the Slint attribution wording and no Slint badge on the site.
- [ ] Confirm the app icon and screenshots are approved for public use.

## Announcement drafts

### React Native and Expo

> SimRack is a free, MIT-licensed macOS device layer for React Native and Expo.
> Boot an iOS Simulator or Android emulator, get the device id, then keep your
> normal `expo run:*` or Metro flow. `simrack expo open` opens the running dev
> server on the device. No telemetry. macOS 13+.

### Flutter

> SimRack is a free macOS device layer for Flutter. It resolves the simulator
> UDID or emulator serial, then attaches `flutter run` so hot reload and quit
> keys keep working. No telemetry. macOS 13+.

### Kotlin Multiplatform

> SimRack adds `simrackBootIos` and `simrackBootAndroid` Gradle tasks, so a KMP
> run configuration boots its simulator or emulator before Xcode or Gradle
> installs the app. Free and MIT licensed.

### General

> SimRack is a native macOS console for the iOS Simulators and Android emulators
> already on your Mac. It handles lifecycle, runtime controls, SDK downloads and
> the device handoff for React Native, Expo, Flutter and Kotlin Multiplatform.
> No account, no analytics, MIT licensed.

## Post-launch

- [ ] Watch issues for environment-check and integration failures.
- [ ] Add the first signed release to the Homebrew tap.
- [ ] Revisit the unmaintained Slint transitive advisories when Slint moves.
- [ ] Decide whether to publish a Homebrew core cask.
