# `simrack://` links

The packaged macOS app registers the `simrack` URL scheme. Links are handled by
the running app, or they launch it first. Only two actions are accepted.

## Boot a device

```sh
open "simrack://boot?device=Pixel%209"
open "simrack://boot?device=iPhone%2017%20Pro"
```

The `device` value uses the same selector as the CLI: an id, a simulator UDID or
AVD name, an exact name, or a unique case-insensitive prefix. Spaces must be
percent-encoded as `%20`.

The app selects the matching device in the sidebar and boots it. If it is
already booted, the app just selects it and shows a message.

## Take a screenshot

```sh
open "simrack://screenshot"
```

This takes a screenshot of the device currently selected in the app, copies it
to the clipboard, and saves it in the usual screenshot folder.

## Validation

Links are decoded and checked before any device lookup or command runs:

- Unknown actions or query parameters are rejected.
- `boot` requires exactly one non-empty `device` value.
- Duplicate `device` values, fragments, unexpected paths, invalid
  percent-encoding, control characters, and oversized links are rejected.
- The device value is only used to match a device that already exists in
  SimRack; it is never used as a path or shell argument.

Rejected links show a toast and do nothing else. Quotes, spaces, and other
shell-sensitive characters should be percent-encoded or quoted as usual.

## Development build

`cargo run` does not create an app bundle, so LaunchServices cannot advertise
the scheme. Test links against the packaged app:

```sh
just bundle
open target/debug/SimRack.app
open "simrack://boot?device=iPhone%2017%20Pro"
```

Quit any older running copy first, otherwise macOS may route the link to the
old build.
