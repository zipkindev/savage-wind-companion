# Savage Wind Companion

An unofficial launcher and build manager for
[Savage Wind Recomp](https://github.com/Revivedx/SavageWindRecomp).
Its custom interface focuses on a simple workflow: select your files, prepare a
build and play.

## Why Companion

Companion grew out of the manual steps between having your own game packages and
the extracted files Savage Wind expects. Savage Wind supplies the native runtime,
configuration and game-preparation tools. Companion adds guided package
identification and extraction, then coordinates those tools in one app so setup
is easier to follow and repeat.

The focus is managing your installation over time: track available builds, choose
an exact upgrade version, confirm changes and retain a working build for rollback.
Manage save bundles, backups, imports and exports alongside your builds, and see
where disk space goes before cleaning up regenerable setup files. Original game
packages, keys, saves and settings are preserved. See the
[illustrated guide](USAGE.md) for these workflows and the
[upstream comparison](docs/gap-analysis.md) for the technical boundaries.

## Status

The standalone Rust desktop application provides:

- Separate game and keys folders, with automatic content identification.
- Managed build tools, game preparation, retained builds and verified Windows launch.
- Startup update checks and a compact Companion check/update button beside the header version.
- Verified in-place Companion updates with restart confirmation and a retained rollback copy.
- Separate build-type and version selectors, reviewed nightly snapshots and in-app game update confirmation.
- Selectable save bundles, backups, restore and ZIP export.
- Direct Switch save import and Wii U conversion.
- Per-build and shared storage usage, with a cleanup preview for regenerable setup files.

The desktop application prepares Windows x64 builds and offers Steam Deck preparation
over SSH. The Python CLI also supports native Linux preparation. Package downloads
cover Windows, Linux x64/ARM64 and Apple Silicon macOS; managed macOS preparation
is unavailable. See [targets and remote setup](docs/targets.md) for requirements
and validation limits.

## Use

[Download the latest release](https://github.com/zipkindev/savage-wind-companion/releases/latest).

Extract the complete portable ZIP into a writable folder and open
`Savage Wind Companion.exe`. It needs no external Python or developer toolkit.
Choose **Add build**, select your game and keys folders, review the detected
content and release, then start setup. The reviewed contract requires the base
game, supported update and both DLC packages. See [Usage](USAGE.md) for the full
workflow, storage requirements and troubleshooting.

Use **Configure & Play** to open Savage Wind Configuration, or **Play** to start
directly. Configuration opens after the first successful build by default; this
can be changed during setup or in Settings.

Supply your own game files and keys. The companion does not distribute them.
Never commit game data, keys, generated libraries, saves, or personal configuration.
Startup checks contact GitHub but never install an update automatically. Choose
an available update when ready, or disable startup checks in Settings.

## See the app

![Home, build selection and in-app update confirmation](docs/media/build-selection.gif)

[Illustrated usage guide](USAGE.md) · [Build-selection walkthrough](docs/media/build-selection.gif)
· [Architectures and Steam Deck setup](docs/targets.md)

Screenshots use synthetic demonstration data. Package downloads, local preparation
and remote preparation have different support; the target guide explains each.

## Details

- [Implementation plan](docs/launcher-plan.md)
- [Development](docs/launcher-development.md)
- [Validation](docs/validation.md)
- [Public-release preparation](docs/public-release.md)
- [Release notes](RELEASE_NOTES.md)
- [Third-party notices](THIRD_PARTY_NOTICES.md)
- [Credits](CREDITS.md) · [Privacy](PRIVACY.md) · [Contributing](CONTRIBUTING.md)

Not affiliated with or endorsed by Savage Wind's maintainers or Nintendo.
Companion source is MIT licensed; third-party components retain their own licenses.
