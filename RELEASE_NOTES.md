# Savage Wind Companion 0.4.3

Companion update controls now live beside the current version in the top-right
header on every page. **Check for updates** becomes **Update now** when a newer
Companion release is detected, with a subtle version notice beneath the current
version. A completed check reports **Up to date**; failed checks remain visible
and can be retried.

**Update now** downloads and verifies the complete portable package, then asks
for an in-app confirmation before closing, updating in place and reopening.
Cancelling keeps the verified package ready. Startup checks remain enabled by
default and never install anything automatically. Home's **Check game updates**
checks game releases separately. Duplicate Companion actions were removed from
Home and Settings; Settings still supports offline update ZIPs.

Extract the complete Windows x64 ZIP to a writable folder, or update an existing
portable installation in the app. Settings, game files, saves and the desktop
shortcut stay in place; the previous launcher is retained for recovery.

Validation: locked Rust workspace and native Windows tests passed, including
actual header-button input, native restart confirmation, matched Home cards and
updater rollback. The Python suite passed 68 tests with one platform skip; the
Windows desktop and Python GUI smokes passed. No Steam Deck hardware or gameplay
result is claimed.

The initial release features and target-device limitations below still apply.

# Savage Wind Companion 0.4.2 — Initial public release

Savage Wind Companion is an unofficial, portable launcher and build manager for
Savage Wind Recomp. Its custom interface keeps the workflow simple: select your
files, prepare a build and play. No game files, keys or generated game libraries
are included. Original Companion source is MIT licensed; reused components retain
their own licenses and notices.

## Download and start

Download `Savage-Wind-Companion-windows-x64.zip` from this release and extract the
entire archive to a writable folder. Open `Savage Wind Companion.exe`; keep the
manifest, notices and dependency licenses beside it. The portable app stores its
private data in `companion-data`. A desktop shortcut can point to the executable
in this folder. No external Python or developer toolkit is required.

Choose **Add build**, select separate game-package and keys folders, review the
detected content and start setup. The reviewed game contract requires the base
game, supported update and both DLC packages. Setup downloads verified managed
tools, prepares and verifies the result, then activates a complete build. Your
original inputs remain intact. See [Usage](https://github.com/zipkindev/savage-wind-companion/blob/v0.4.2/USAGE.md) for the full workflow.

## Included in this release

- Managed Windows x64 game preparation, retained builds, verification, rollback,
  direct **Play** and upstream **Configure & Play**.
- Explicit **Select for play** circles on build cards, a filled selection marker,
  bright outline and tint, with the library's default identified separately.
- Equal-width, equal-height Selected build and Updates cards on Home, sized to
  fit their content.
- Startup checks for Companion and game releases, independent Release/Pre-release
  channels and availability in the Home Updates card. Companion download/restart
  actions appear there; game updates stay on build rows. Checks never install
  updates automatically and can be disabled in Settings.
- Exact game-version selection, with GitHub Release/Pre-release labels. Each
  installed build's Update action uses the selected newer supported version and
  waits for an in-app confirmation showing the source and target. The confirmed
  target stays pinned even if a later selection changes.
- An in-place Companion updater: choose a download, verify the package, confirm
  restart, close the launcher, replace its files and reopen from the same folder.
  Settings, saves, the game library and desktop shortcut are preserved; the
  previous launcher is retained for recovery.
- Save bundles, backups, restore, ZIP export, native Switch save import and Wii U
  conversion, with review and confirmation before replacement.
- Measured storage usage and cleanup previews that preserve source inputs,
  installed builds, saves and unknown files.
- Reviewed package downloads for Windows x64, Linux x64/ARM64 and Apple Silicon
  macOS. Native Linux preparation is available through the Python CLI. Windows
  can orchestrate native Steam Deck/Linux preparation over SSH.
- Steam Deck connection settings, connection testing, explicit remote preparation
  and a remote launch script suitable for adding to Steam. SSH identity and host
  trust stay under the user's control; game keys remain on the source PC.
- Usage, privacy, security, contribution and credit documentation, required
  third-party notices and a resolved Windows dependency-license inventory.

## Updating an existing portable installation

Keep using your existing folder and desktop shortcut. When a newer Companion
release appears, choose **Download Companion update**, then **Restart and update
Companion**, and confirm. The updater checks GitHub's published SHA-256 digest and
the complete package manifest before replacement. Do not copy only the executable
out of the release ZIP. Offline installations can choose the complete update ZIP
in Settings. Keep a separate backup of your saves.

For testing this initial public release, a local 0.4.1 build can discover 0.4.2
through the default public GitHub endpoint. An installation already on 0.4.2
correctly reports no newer Companion release. Game update discovery is separate;
unreviewed upstream releases do not bypass compatibility checks.

## Validation and known limits

Python synthetic checks and locked Rust workspace checks passed. Cross-built
Windows test suites were executed on Windows; real-game tests remain excluded.
The Python GUI smoke was also executed on Windows. Release artifacts are checked
against their complete manifest, current embedded worker sources, Windows x64
identity and dependency notices. The native desktop smoke rendered all five
pages and closed normally. These checks do not establish gameplay correctness.

Synthetic Linux and real loopback SSH tests cover transfers, host-key rejection,
permissions, deployment verification, cancellation and preserved saves. A real
Steam Deck SSH build, target-device graphics and gameplay have not been validated
for this release. Remote preparation requires Python 3.12+ and a trusted SSH
connection on the device. Cross-platform package availability does not imply
managed preparation support on every platform: macOS preparation is unavailable,
and its reviewed package has SHA-256 verification without a detached signature.

Only reviewed game versions and architectures are supported. Compressed NSZ/XCZ
inputs are unsupported. Downloads need network access; offline or rate-limited
checks report errors rather than claiming an installation is current. Companion
releases use SHA-256 over HTTPS and are not independently signed.

Startup checks send ordinary network metadata to GitHub. Companion has no
telemetry or automatic upload of game files, keys, saves or diagnostics. Local
settings and logs can contain private paths; do not attach raw logs or game
material to public reports. See [Privacy](https://github.com/zipkindev/savage-wind-companion/blob/v0.4.2/PRIVACY.md),
[Security](https://github.com/zipkindev/savage-wind-companion/blob/v0.4.2/SECURITY.md) and
[Validation](https://github.com/zipkindev/savage-wind-companion/blob/v0.4.2/docs/validation.md).

## Credits

Savage Wind Recomp and its contributors provide the game runtime, release tools,
verification key and reused save converter; their LAS Recomp attribution remains
intact. TotK Recomp supplied the reviewed extraction-helper and patch provenance,
with MacNativeGames, hactool and Mbed TLS credited for their respective code.
[Longshot](https://longshot.magicbean.dev/), by Team MagicBean, provided light UI
inspiration; Companion's interface and workflow are custom work. Adobe Source Sans, Rust/Python dependencies and
their maintainers are credited in [Credits](https://github.com/zipkindev/savage-wind-companion/blob/v0.4.2/CREDITS.md) and
[Third-party notices](https://github.com/zipkindev/savage-wind-companion/blob/v0.4.2/THIRD_PARTY_NOTICES.md).

This project is not affiliated with or endorsed by Nintendo, Valve or Savage
Wind's maintainers. No game material or original private development history is
part of the public source release.
