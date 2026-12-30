# 0007 — Owner-only heavy CI and release builds

- **Status:** accepted (human-approved 2026-12-30)
- **Date:** 2026-12-30
- **Task:** M9-04 (CI/release guard)
- **Deciders:** human, agent

## Context

SimRack is a public repository with Dependabot updates and external pull
requests. The desktop DMG job builds universal Rust binaries, imports the
Developer ID certificate, signs with entitlements, notarizes with Apple and
uploads release assets. It takes 17–26 minutes on a GitHub macOS runner and
consumes paid macOS minutes outside public-repo allowances when runners are
scarce. The Rust verification job also runs macOS builds and performance checks.

Running the DMG workflow on every push to `main` meant merges, Dependabot
branches and automation could trigger release-quality builds and use the signing
secrets without the owner starting them. The arm64 macOS runner queue also
cancelled a queued dispatch job after 26 minutes with no steps run.

## Decision

Heavy and release-producing GitHub Actions jobs are triggered only by the
repository owner (`github.actor == github.repository_owner`, currently
`Joel-Raju`):

- **Desktop DMG** runs only on `v*` tags or `workflow_dispatch`, never on a
  normal push to `main`. Its job and release-upload step require the owner
  actor.
- **Rust** `rust-verify` and `perf` jobs require the owner actor.
- The DMG workflow uses the standard `macos-15-intel` runner; the build is
  universal and cross-compiles both targets, so it does not need an arm64
  runner.
- **Web** verification remains enabled for pull requests because it is fast
  (~30 seconds) and Linux-hosted.

## Evidence

- `.github/workflows/desktop.yml`: tag/manual triggers only; `if:
  github.actor == github.repository_owner` on `dmg`.
- `.github/workflows/rust.yml`: owner guard on `rust-verify` and `perf`.
- `actionlint` passes on all workflows; `just verify` exits 0.
- GitHub Actions run 52686840447 showed the arm64 macOS queue cancelling a
  queued dispatch job before any step started; switched to
  `macos-15-intel` for the signing test.
- The owner-only changes are commit `8704287`.

## Alternatives considered

| Alternative | Why rejected |
|---|---|
| Run heavy jobs on every push and PR | Dependabot and automation consume macOS minutes and trigger signing/notarization without the owner |
| Require owner approval only on the release upload step | The expensive build and secret-bearing steps still run for non-owner triggers |
| Make Web verification owner-only too | It is a short Linux job and useful for public PRs; the concern is macOS/notarization time and signing secrets |
| Use arm64 macOS runners | Capacity cancellations; the Intel standard runner cross-compiles the universal build |

## Consequences

- Only the owner can spend the long macOS build/notarization minutes and publish
  DMG releases.
- Non-owner PRs skip `rust-verify`; branch protection requires that check, so
  external PRs cannot merge until the owner reviews/handles them. Web verify
  still runs for ordinary PRs.
- Tags pushed by non-owners are ignored by the DMG job; the signing secrets are
  only available to an owner-triggered job.
- Vercel preview deployments are outside GitHub Actions and must be restricted
  in the Vercel dashboard if desired.
- Revisit if the project adds trusted maintainers or moves to an organization;
  update the owner check and branch protection together.
