# Savage Wind Companion

An unofficial launcher and build manager for
[Savage Wind Recomp](https://github.com/Revivedx/SavageWindRecomp).
Its custom interface focuses on a simple workflow: select your files, prepare a
build and play.

## Status

The standalone Rust desktop application provides:

- Separate game and keys folders, with automatic content identification.
- Managed build tools, game preparation, retained builds and verified Windows launch.
- Startup update checks, with availability and Companion actions in Home's Updates card.
- Exact game-version selection with GitHub Release/Pre-release labels and in-app update confirmation.
- Selectable save bundles, backups, restore and ZIP export.
- Direct Switch save import, Wii U conversion and storage management.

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
