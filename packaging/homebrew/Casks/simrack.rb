# Template for Joel-Raju/homebrew-simrack/Casks/simrack.rb.
# Replace the version and SHA-256 after a signed release.
cask "simrack" do
  version "0.1.0"
  sha256 "REPLACE_WITH_RELEASE_SHA256"

  url "https://github.com/Joel-Raju/simrack/releases/download/v#{version}/SimRack-#{version}.dmg"
  name "SimRack"
  desc "macOS device layer for React Native, Expo, Flutter and Kotlin Multiplatform"
  homepage "https://simrack.vercel.app/"

  depends_on macos: ">= :ventura"

  app "SimRack.app"
  binary "#{appdir}/SimRack.app/Contents/MacOS/simrack"

  zap trash: [
    "~/Library/Application Support/SimRack",
    "~/Library/Logs/SimRack",
    "~/Library/LaunchAgents/dev.simrack.app.plist",
  ]
end
