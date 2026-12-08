# Progress fixtures

- `sdkmanager-real.txt` — real non-TTY output from a small Android SDK package
  download (`sdkmanager "sources;android-37.1"`). It has the URL and `Unzipping`
  lines, but no percentage.
- `sdkmanager.txt` — synthetic percentage/bytes/speed shapes for the parser.
- `xcodebuild.txt` — synthetic `xcodebuild -downloadPlatform` progress shapes.

The real end-to-end download and cancel are covered by the M5-02 human gate.
