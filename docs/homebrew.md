# Homebrew cask

The cask lives in the separate tap repository `Joel-Raju/homebrew-simrack`.
This file is the template to copy there after a signed release.

## Publish the tap

1. Create a public repository named `homebrew-simrack`.
2. Add a `Casks/` directory.
3. Copy `packaging/homebrew/Casks/simrack.rb` to `Casks/simrack.rb`.
4. Replace `REPLACE_WITH_RELEASE_SHA256` with the SHA-256 from the published
   `SimRack-<version>.dmg.sha256` file.
5. Commit and push the tap.

Users install it with:

```sh
brew install --cask joel-raju/simrack/simrack
```

Or:

```sh
brew tap joel-raju/simrack
brew install --cask simrack
```

The cask installs `SimRack.app` and exposes the bundled `simrack` CLI. Do not
publish the cask until the DMG is signed and notarized; Homebrew users should
get the same Gatekeeper-clean build as the website download.

## Check the cask

```sh
brew audit --cask --strict simrack
brew install --cask joel-raju/simrack/simrack
simrack --version
```

A future Homebrew core submission can replace the tap, but the tap is the
supported path for the pre-alpha releases.
