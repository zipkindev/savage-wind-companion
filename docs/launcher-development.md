# Rust launcher development

The native desktop application lives in `launcher/`. It embeds the setup worker's
source and downloads a pinned private Python runtime when needed. It does not
require a system Python installation or another project's checkout. See
[the implementation plan](launcher-plan.md) for integration gates.

## Build

Install a compatible Rust toolchain; development verification pins Rust 1.95.0.
Use Cargo.lock for reproducible dependency resolution.

```sh
cargo test --locked --workspace
cargo build --locked --release -p savage-wind-companion
```

Linux desktop development also needs the platform windowing development libraries
required by eframe/winit. Windows requires a working Windows Rust linker/toolchain.
To cross-build Windows x64 on Linux, install MinGW-w64 and the Rust target:

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --locked --release --target x86_64-pc-windows-gnu
```

The target linker is configured in `.cargo/config.toml`. Native C dependencies
must also use a compatible Windows cross-compiler. This builds the launcher; game
build targets are a separate upstream compatibility concern.

In managed development environments, run these commands through the required
project launcher with caches, test fixtures and outputs in approved scratch.
`tools/rust/build.sh` uses those exported directories and an optional RUSTUP_BIN.
It remaps source paths in release binaries and copies final output to the artifact
folder. No build-environment launcher is used by the resulting executable.
Distribution builds also compile the pinned extractor with the patches in this
repository. `SWC_EXTRACTOR_BUNDLE` can reuse an already verified scratch bundle.
Use `bash tools/rust/build.sh verify` for the complete Windows distribution build.
It downloads and verifies the pinned interface fonts into the build cache and
embeds them alongside the extractor. Raw Cargo builds use fallback fonts and
require an explicit extractor bundle for setup; they are development builds.

`bash tools/rust/build.sh windows-tests` cross-builds the synthetic Windows test
executables and produces a separate validation ZIP. On Windows, extract that kit
and run its `Run-Checks-Windows.ps1 -Executable <preview-executable>` through the
approved project launcher. It checks the test hashes, runs the test executables
and invokes `Smoke-Windows.ps1` against the actual GUI. Cross-building this kit is
not evidence that the Windows tests have run; ignored real-game tests stay ignored.

The portable preview package includes the target/Steam Deck guide. Connection
settings remain in private local settings and are never included in a package.
`tools/remote-smoke.py` checks the real SSH transport with disposable loopback
fixtures; it does not require a paired Deck or use real game files.
After packaging, `python3 tools/rust/verify-package.py <preview-zip>` checks the
actual manifest, hashes, PE architecture, embedded worker resources and notices
through the approved project launcher. This is artifact verification, not native
Windows execution.

## Run

Open the executable normally. Settings default to platform-local application data.
A `portable.flag` beside the executable selects `companion-data/` beside it.
`--data-dir <folder>` selects a separate local data directory explicitly.
Never include personal settings in a release package.

Home and each installed build provide **Configure & Play** and **Play**.
Configuration uses `savagewind.exe --config`, the same entry point opened by
upstream's `Savage Wind Configuration.exe`; direct Play uses `--play`. Tracking
the runtime itself keeps Companion aware of the process when Configuration starts
the game. Both routes use the selected library's persistent saves and settings.
The first successful interactive build opens Configuration by default. Setup and
Settings offer direct Play or staying in Companion instead. User-requested updates,
existing-build updates and failed or cancelled builds do not auto-launch.

Home contains installed-build actions, including verification, default selection,
removal and rollback. Shared setup cleanup and storage locations live in Storage.
Build details expand automatically when setup starts. The sidebar stays visible;
choosing another page collapses details into the task bar. The Build progress
sidebar item reopens them and shimmers only while setup is running. The stage list retains operation milestones, elapsed times and the
final success, failure or cancellation result. Another installed version can be
launched while setup runs; the version being updated stays unavailable until
setup finishes. One game or configuration process can run at a time.

The Updates card checks releases across the library and offers Add build for a
separate installation. Updates are offered on individual build rows only when
the channel has a newer reviewed release; equal versions and downgrades are
blocked, including when installed version names contain deployment fingerprints.
Verify files checks an existing version without downloading it again. The selected
row is highlighted and marked Selected for play; Default is a separate library
choice. Build actions have hover help, including disabled-action explanations.
Restore previous build is available only when a retained previous default exists.

Progress percentages and live estimates describe the current operation. The
overall estimate uses the previous completed build's local timings, falling back
to the existing worker manifest's total duration on the first run of this UI.
Successful runs save new stage timings in application data. Historical estimates
are approximate: release, cache and storage changes affect them. An overrun is
shown explicitly instead of counting down to a false zero.

`--smoke-test --data-dir <test-folder> --smoke-report <report.json>` renders all five
pages and closes automatically. `tools/rust/Smoke-Windows.ps1` runs this check and
requires a successful report. It does not install tools, start the game, or modify
an existing installation.

`tools/rust/Interact-Windows.ps1` feeds pointer events through the actual widgets
and checks navigation and Add build. `tools/rust/Capture-Windows.ps1` captures the
application framebuffer, without including other desktop windows. Both require
the managed development launcher. Capture accepts `-Width` / `-Height` for startup
and `-ResizeWidth` / `-ResizeHeight` to resize an already-open native window and
verify the resulting framebuffer dimensions. `tools/rust/Check-Updates-Windows.ps1`
clicks the actual update button and checks its completed result; `-Offline` gives
only the test process an unavailable loopback proxy and checks its visible error.
These checks use separate test data folders.

The ignored Windows `native_launch` integration
test needs a verified game installation and a separate test library; it starts
the game with isolated userdata and checks a normal window close.

The complete package can install itself from Settings or with
`--install-to <new-folder>`. Installation verifies every payload file and refuses
to overwrite an existing application folder. Start menu shortcuts preserve
existing entries. Advanced settings can relocate the managed worker runtime;
normal installations keep it in application data.

## Current scope

Local settings, separate source/key folder selection, package candidate scanning,
individual package selections, game release checks, existing companion build
recognition, manifest-based verification, Windows launch, save backup and measured
storage usage. Build records retain compatibility with the original deployment.

The managed worker connects content inspection, setup, resumable preparation,
save-format detection, conversion and transactional import. Build activation,
rollback, removal, cleanup and separate launcher update staging are connected.
These paths require the integration checks in the validation record before a
production release. Target expansion remains a separate milestone.

Dependency recipes pin official HTTPS downloads and SHA-256 digests. Signed game
releases retain upstream verification. Startup checks request Companion and game
metadata independently and notify without downloading or building. Users can
disable startup checks and choose each update explicitly. Companion checks use
the project's public GitHub Releases endpoint by default. Custom feeds are optional HTTPS
JSON documents with `schema: 1` and a `releases` array containing `version`,
`target` (`windows-x64`), `url` and `sha256`. The default endpoint requires public
releases with an eligible Windows ZIP asset and GitHub's published SHA-256 digest.
Packages include a complete file manifest; application data is excluded from
replacement. The previous launcher is retained during replacement.

`--worker-command <operation> --job <local-json> --data-dir <test-folder>` exercises
the same managed engine without the GUI. `tools/rust/Run-Worker.ps1` captures its
complete output and exit code in approved development scratch. Keep job files and
real-file diagnostics out of source control. Existing-installation verification
and launch do not establish gameplay correctness.
