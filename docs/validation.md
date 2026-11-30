# Validation record

2026-11-28, Windows host, original supplied game packages. This record separates
automated checks from real-file integration and gameplay observations.

## Standalone desktop application

Revision 0.3.6 adds a Home release-channel selector, Preview defaults for new game
settings, and storage measurements cached only for the application session.
Actual Windows pointer checks verified channel selection and persistence, one
scan across repeated Storage visits, a second scan only after Refresh usage, and
inline save-import confirmation and cancellation. All six pages rendered, with
populated save bundles checked at normal and narrow window sizes.

Imports and backups now persist as selectable save bundles with restore, deletion
of inactive bundles, and verified ZIP export. Native Switch files are copied
unchanged even across save-revision differences; Wii U conversion remains available.
Nested source folders are detected, with a selection when multiple profiles exist.
Owned copies are writable even when source backups carry read-only attributes;
publication retries temporary Windows access errors. Tests cover tampering,
running-game locks, metadata-write rollback, legacy backup adoption and avoiding
duplicate backup bundles on restart. Rust passed 20 Linux and 19 Windows service
tests plus the ETA unit test. Both platforms passed the 48-test Python suite with
one platform/storage-specific skip each.

The final executable imported a supplied Switch backup into isolated NAS storage
without conversion: all 278 files across six slots matched the source hashes.
Bundle backup, restore and deletion passed, followed by native Rust ZIP export and
worker ZIP restoration with identical file contents. The source backup was unchanged.
Configuration opened with six copied slots; direct Play loaded the compiled game
DLL, kept a visible window for 30 seconds, and closed normally. Its filesystem log
confirmed the isolated imported save root. These are startup and routing checks,
not new gameplay validation.

An installed build had a missing compatibility sidecar and a changed game DLL.
The sidecar alone was insufficient to repair it. A separate retained build was
assembled and fully verified before activation, preserving the changed version,
settings and active saves. No library IDs or verification requirements were changed.

Revision 0.3.5 adds Configuration and direct Play actions to Home and individual
builds. The first successful interactive build defaults to Configuration; the
saved preference also supports direct Play or staying in Companion. Synthetic
policy checks cover older settings, all choices, and suppression for updates and
background setup. The Rust suites passed 18 Linux and 17 Windows service tests,
plus the ETA test. Both platforms passed the 40-test Python suite with one
platform/storage-specific skip each. The Windows GUI rendered all six pages and
passed navigation and narrow-window checks. Real-runtime tests observed the
upstream Configuration window and tracked its process through normal close;
direct Play kept the compiled game DLL loaded with a visible window for 30 seconds
and closed normally. These checks used isolated saves and settings. This revision
does not claim a new complete game build or gameplay validation.

Interface revision 0.3.4 passed 17 Linux service tests and its ETA unit test;
the 16 applicable service tests and ETA test also passed as native Windows
executables. All six native pages rendered, and pointer input exercised navigation,
Add build and the update button. Framebuffer captures checked the compact layout
at 1120×760, with already-open Windows clients resized to 800×680 and 1600×1000;
the narrow setup page retained its Continue button. Preview checking reported the
installed release as current, Stable checking explained the absence of stable
releases, and a process-local unavailable proxy produced a visible retry message.
The inset background gradient and overflowing decorative lines were removed.
Controls include hover lighting and press feedback. The task tray displays elapsed
time, measured progress or an indeterminate activity bar, and a per-step ETA only
after sufficient observed progress; it does not estimate the whole build.
No new gameplay or game-build performance claim is made by these interface checks.

Rust 0.3.3 was cross-compiled on Linux with Rust 1.95.0 and MinGW-w64 and executed
on Windows. The Rust suite passed 17 service tests on Linux and 16 applicable tests
as native Windows executables. The Python suite ran 40 tests on each platform,
with one platform/storage-specific skip each. Coverage includes content-based DLC
routing, resumable preparation, cached-metadata inventories, save conversion and
rollback, upstream-compatible save locks, archive rejection, launcher-package
verification and protected storage cleanup. File inventories use at most eight
concurrent reads and sixteen pending files, retaining full SHA-256 checks and
rejecting links. In-flight cancellation joins the workers before returning.
Windows deployment uses multithreaded copies, including filtered transfers that
omit temporary build files and logs while preserving actual game assets.

The actual Windows interface rendered Home, Setup, Builds, Save files, Storage
and Settings and closed normally. Pointer input through the real widgets checked
navigation and Add build. Framebuffer captures verified the implemented layout;
they do not include other desktop applications. Interface fonts and the independent
extractor are embedded in the distribution executable. Its imports require only
Windows system DLLs to open, without Python, a browser runtime or another toolkit.

The native installer copied and verified the complete package to a separate
application folder. From a cold state, the installed executable downloaded and
verified its private worker runtime and inspected the actual game inputs.
Complete 0.3.0 to 0.3.1 and 0.3.1 to 0.3.2 replacements restarted and closed normally,
verified all installed payload hashes, preserved private settings and runtime
files, and retained the previous executable and package metadata. An additional
failure-injection check restored the previous launcher and metadata. The update
helper also passed BOM-free UTF-8 configurations with Unicode paths and recovery
after simulated corruption during copying. Installed files are checked before an
update is marked complete.

The installed Rust executable imported a supplied Switch backup into an isolated
test library. Automatic conversion processed six save slots and retained 278 files.
Output flag saves passed the target revision check. Source hashes were unchanged,
and replacing synthetic existing saves retained a recoverable backup. Active user
saves were not changed.

The companion's independently compiled extractor bundle and managed Windows
dependency downloads completed. A hash-verified runtime-only copy on local
Windows storage passed a cryptography AES known-answer check. Using that runtime,
real-file content inspection identified the base game, required update and both
DLC packages while the inputs, keys and diagnostic output remained on NAS storage.
The same runtime started from direct SMB could not read or load its stable-ABI
DLL, although a locally started process could read and load that same SMB file.
A fresh Windows-created SMB copy and execute-permission check reproduced this
difference. Its cause remains unresolved; this is not evidence that native Windows
execution or general NAS access is unavailable. Normal application data and managed
runtime storage use local Windows storage; game inputs and build work can use NAS
storage. The test-only runtime relocation and NAS permission adjustments are not
distributed application requirements.

The final installation also passed cold real-input inspection using its own
managed runtime, with no compiler, runtime or working-folder overrides configured
in its private settings. Its application folder and shortcuts are separate from
the retained development previews.

All complete logs, real-input jobs and private configuration remain outside the
repository. A targeted scan found no personal paths, network addresses or hostnames
in proposed source text or distribution binaries; this is not a full secrets audit.

## Fresh standalone build

The managed worker completed a separate Windows build from the supplied game
packages using the independently compiled extractor, authenticated upstream
`v0.6.0-alpha.6` release and its bundled Zig compiler. No other project's toolkit
was used. Main RomFS matched 41,062 files and 15,129,626,830 bytes; the two DLC
trees remained separate. The generated library was built with zero of 1,059
pieces reused, with upstream reporting 383 seconds for generation and compilation.
Shader preparation reported 21,515 translations made and 24 translation failures
in 162.1 seconds. These are errors reported by the upstream translator; a
successful setup does not establish gameplay correctness.

The separate installation activated only after 48,300 runtime and game files
passed verification. Controlled cancellation preserved completed extraction and
compilation checkpoints. The final resume verified and skipped main RomFS in
142.5 seconds and the completed preparation in 161.3 seconds. That resumed setup,
including deployment and verified machine-specific shader-cache transfer, ended
successfully in 1,216.2 seconds. This is not a clean end-to-end duration: the
retained preparation stage recorded 1,641.3 seconds, including its earlier serial
verification. An earlier same-tree RomFS check took 802.9 seconds; cache conditions
were not controlled, so these are observed checks rather than a general benchmark.
The existing working installation and active save files were not test output.

## Original pipeline checks

24 synthetic tests passed using the existing Windows Python through the verified
development test launcher. Tests cover title/BKTR selection, bundled cartridge
updates, public DLC content, UTF-8/UTF-16 and pipe-delimited synthetic keys,
truncated containers, output corruption/resume, failed and cancelled stages,
running-process cancellation, Stable/Preview SemVer selection, paginated release
discovery, asset checksum rejection, ECDSA signatures and tampering, unsafe ZIP
paths, launch with shared saves/settings and isolated GPU caches, rejection of
inherited toolchain overrides, PowerShell UTF-8 BOM configuration, offline helper
installation and critical-file validation without spawning a game, and rollback
preserving synthetic user data while
refusing corrupt files. Native WSL path mapping rejects traversal. A separate
integration smoke check produced identical Windows/native inventories for
synthetic Unicode and empty-file fixtures on network-backed storage.
The shader-cache test exercises Windows Robocopy with synthetic files, excludes
compiler objects, rejects a mismatched release and preserves an existing live cache.
Windows deployment and rollback also exercise Unicode names and spaces. Additional
tests retain a byte-different rebuild as a separate artifact, preserve the prior
version, and restore only a hash-matching library/ID pair after measurement;
an unexpected compatibility ID is rejected without modification.

The real Tk Windows form opened and closed successfully in a separate GUI smoke
run through the same launcher. This does not constitute a handheld usability test.

The first Linux suite attempt could not import cryptography in the system Python;
no Linux cryptography-dependent suite result is claimed. Windows tests used the
existing compatible Python environment instead; the native WSL filesystem helper
was checked separately. All fixtures, outputs and complete logs remained in
project scratch.

## Original pipeline real-file integration

The official `v0.6.0-alpha.6` Windows ZIP passed its published SHA-256 digest and
upstream ECDSA signature. The actual cartridge contains a base and bundled older
update; selection found the unique base program. All four selected NCAs passed
their content-addressed filename hashes. The external 1.9.0 update's ExeFS was
successfully extracted and verified. All six IVFC levels of the merged RomFS
passed; the extracted tree matches the expected count and byte total, and its
content-hash record completed for all 41,062 files. Both separate DLC trees passed
all six IVFC levels, report version 3.0, and have completed per-file hash records. The
original shell transport ended after approximately 37 minutes; the Windows worker
saved the completed RomFS record before its output pipe closed. Setup resumed in
a detached Windows launcher process. No source package or key was modified.

The bundled Zig failed its cache-manifest operation on WSL-backed scratch.
The reviewed Clang 23.1.4 override compiled generated units but initially failed
linking. Retained linker diagnostics identified doubled backslashes in Clang's
large linker response file. A synthetic long-response test reproduced that
failure and passed with equivalent forward-slash paths. The original compiler
adapter now applies that link-path normalization and preserves detailed logs.
Synthetic DLL loading, Unicode/space paths, import libraries, large UNC links,
and intentional undefined-symbol failure diagnostics passed on Windows.
The real headless setup subsequently exited successfully. Upstream reported
0 of 1,059 pieces reused, and a 404-second generation/compilation/link pass.
Shader precompilation reported 21,539 translations: 21,515 made, none cached,
24 failed, in 543.0 seconds. These upstream translation warnings are retained;
they are not evidence that the affected shaders render correctly in gameplay.
All four prepared folders and the complete versioned runtime were copied to the
requested Windows destinations and passed content verification. Setup exited 0.
The installed offline PowerShell play helper successfully read the full deployment
manifest and verified the executable, game DLL and ID without starting a game.
Completed shader prewarming was copied to the desktop's machine/driver cache
bucket and verified before activation. Compiler object caches remained in scratch.
The companion UI shortcut and offline play helper were installed; the final
offline validation passed after startup and cache deployment.
The installed companion shortcut also opened and closed the real GUI and About
screen successfully without starting setup.
No generated game code, assets, keys or private configuration were committed.

## Gameplay and measurements

| Measurement | Clean | Unchanged-input repeat |
|---|---:|---:|
| Entire upstream headless prepare process | 998.7416635 s | 516.1445788 s |
| Upstream generation/compile/link log | 404 s | 365 s |
| Game-code pieces reused | 0 / 1,059 | 1,059 / 1,059 |
| Shader preparation log | 543.0 s | 102.4 s |
| Translations made / cached / failed | 21,515 / 0 / 24 | 1 / 21,514 / 24 |
| Process exit status | 0 | 0 |

Exact process durations came from Windows process start/end timestamps. They
include upstream checks, game-code generation/compilation/link and shader
preparation (plus the clean run's optional NVIDIA DLSS fetch), excluding companion
staging, final hashing and deployment. The repeat observer attached after the
process started; its cache-discovery snapshot is not an initial-state snapshot.
The caller had verified the existing library and all inputs before the command.
The successful resumed setup invocation, including its final copies and hashes,
took 4,508.7533364 seconds; earlier extraction and failed diagnostic attempts are
excluded from that invocation's duration.
The compiler flags remained upstream's `-O1 -fno-strict-aliasing -Wno-return-type
-Wno-unused-label -fvisibility=hidden -D_FILE_OFFSET_BITS=64 -march=x86-64-v3`.
No game compiler optimization changes were made.

The direct upstream repeat regenerated and relinked despite its object-cache hits,
and made two compiler-adapter invocations. The compatibility ID stayed unchanged,
but the DLL bytes differed. The original measurement harness incorrectly treated
that difference as a failed repeat; the process itself succeeded. Its exact timing
was retained by the independent observer. The regenerated DLL/ID pair was archived
in scratch, and the already verified matching installed pair was copied back to
scratch to preserve the companion's completed-stage hashes. No ID was edited.
Deployment now gives a byte-different artifact with the same input key a distinct
suffix and retains the working version for rollback. The companion's own verified
stage cache can skip upstream preparation entirely; this experiment measured the
upstream command directly.

The real installed runtime loaded the 1.9.0 game library and accepted x86-64-v3.
A visible desktop window remained alive for 30 seconds with scratch-only saves,
settings and caches. It closed normally with exit 0, without forced termination or
a fatal log message. This is a startup smoke test, not observed gameplay.

Gameplay and handheld performance have not been validated. No FPS or frame-time
result is claimed.

## Standalone launch and scope

The same Rust service used by Play verified the new game build and launched its
real Windows runtime with isolated saves and settings and a copy of its prepared
cache. An independent Windows module snapshot confirmed `swgame.dll` stayed loaded
with a visible window for 30 seconds; the process closed normally with exit 0.
Its log confirmed game version 1.9.0 and x86-64-v3, with no fatal message. This is
a startup smoke check, not gameplay validation. Optional NVIDIA DLSS was off in
the observed runtime and has not been validated in this standalone build.

The stronger check caught a routing regression that a window-only smoke test
missed: upstream's default start can open Configuration. Play now uses the
release's direct `--play` mode after critical-file verification; Game settings uses
`--config`. The runtime still performs its library compatibility checks on load.
The interface is documented in the reviewed release's
[main.c](https://github.com/Revivedx/SavageWindRecomp/blob/02041fdf3f5ee0a1496c4fcc9898162fc362d1df/runtime/main.c).

The standalone desktop's local adapter targets Windows x64. The Python CLI also
admits reviewed Beta 1 Linux x64/ARM64 packages, and Windows can orchestrate native
Linux preparation over SSH. These additions have synthetic validation, not a real
Steam Deck integration result. Arbitrary new releases and source builds require
separate compatibility recipes. Stable/Preview discovery is independent of updates.
Companion discovery defaults to the project's public GitHub Releases endpoint,
with an optional custom HTTPS feed. An unavailable endpoint must not be shown as
up to date. The initial public release uses clean source history and the project's
public release endpoint.

## Alternative targets and SSH (2026-11-29)

All four Beta 1 packages were downloaded into external project scratch and passed
their published GitHub SHA-256 checks. Windows and both Linux AppImages also
passed detached ECDSA verification. macOS has no detached signature and is marked
as digest-only. The real Linux x64 AppImage reached its headless preparation
entry point in FUSE-free mode and rejected missing `--game` as expected. This was
an argument-handling check without game files, not a game build or GPU test.

Synthetic fixtures run a stand-in native Linux preparer through the local pipeline
and through the SSH agent's archive/verification/deployment path. They cover Linux
library names, input checksums, executable permissions, retained saves, corruption
rejection and SSH quoting. The complete Python suite and locked Rust workspace
checks pass. Full logs and downloaded artifacts remain outside the repository.
No real Deck SSH session, real-file Linux preparation, Windows executable/GUI
validation or gameplay is claimed for this change. See [targets.md](targets.md).

## Public-release preparation and update notifications

Startup checks independently request Companion and game release metadata, including
while the library is loading. Installation requires a user action; legacy settings
that enabled automatic game builds no longer start them. Headless egui tests cover
startup scheduling, disabling checks and rendering the dedicated Updates card
without starting an installation. Target-selection tests pin the confirmed game
version and reject unsupported releases. Release-selection tests cover channels, publication,
versions, required SHA-256 digests and malformed packages. These checks supplement,
and do not replace, native Windows GUI validation.

The privacy audit scans current source, reachable history, commit messages and
image metadata. Required third-party attribution remains intact. Original Git
history contains personal identity metadata and old machine paths and is preserved
privately. A clean
source export excludes that history; see [public-release.md](public-release.md).

The real SSH transport was also exercised against a disposable local SSH server
with synthetic host/client keys and synthetic game inputs. Host-key rejection,
upload, native synthetic preparation, verified activation, local source/default
preservation and remote process cancellation passed. This check found a watcher
race in cancellation delivery; the completion path now guarantees the cancellation
request is attempted even if the local SSH process exits first. The test server
and synthetic preparer were stopped afterward. It does not establish Deck GPU or
gameplay compatibility.

Preview 0.4.0 was cross-built as a Windows x64 executable and packaged with its
embedded extraction bundle, target setup guide and dependency notices. The actual
ZIP passed complete manifest/hash checks, PE architecture checks and a comparison
of all 26 embedded worker resources against the current source. All 254 resolved
dependency notice entries had license texts. Four synthetic Windows test
executables were cross-built into a separate validation kit. They have not been
executed on Windows; the kit includes the native test and GUI-smoke runner for a
connected Windows environment. Packaging does not establish native validation.

## Initial public release 0.4.2 (2026-11-29)

The final locked Rust workspace and Python synthetic suites passed. All five
cross-built Windows test executables were then run on Windows: synthetic tests
passed and the two real-game integration tests remained ignored. The actual
native desktop smoke rendered all five pages and exited normally. The separate
Python GUI smoke also passed on Windows.

Actual native widget input selected a different installed build and persisted
that choice without changing the default. The selected-build and Updates cards
both measured 450 by 300 pixels in the captured wide layout. A second widget
check opened the in-app game-update confirmation with the exact source and
target versions and did not start preparation before consent. The redundant
top update strip was removed; Companion download/restart actions live in the
Home Updates card and game updates stay on their build rows.

Windows updater checks passed Unicode-path replacement, retained launcher
backups, failed-copy and changed-source rollback, manifest replacement and
unchanged application data. The actual release ZIP passed its complete file
inventory, SHA-256, Windows x64 identity, 26 embedded worker-resource comparisons,
embedded extractor and 254 resolved dependency notice checks. Local build
identities and home/checkout paths were absent from the executable's UTF-8 and
UTF-16 strings. Full logs and synthetic captures remain in external scratch.

The local portable 0.3.9 installation was upgraded to 0.4.1 as a real updater
baseline. Settings were byte-for-byte unchanged, the existing desktop shortcut
was preserved and the launcher reopened successfully. The public 0.4.2 release
provides a genuinely newer version for this baseline. None of these results
establish real Deck preparation, target GPU behavior or gameplay for 0.4.2.

## Companion header update controls 0.4.3 (2026-11-29)

The locked Rust workspace passed, including header placement, independent startup
checks, passive availability and staged-update confirmation coverage. The Python
suite passed 68 tests with one platform skip. Cross-built synthetic tests passed
on Windows, with the two real-game cases still ignored; the native desktop smoke
rendered all five pages, and the separate Python GUI smoke passed.

Actual Windows widget input checked Companion independently of game releases,
rendered its available-version notice and opened the native restart confirmation
from the single header action. The compact control and version were visually
reviewed at the far right, with status below. Build selection and exact-target
confirmation still worked, and the Home cards retained matching sizes. Windows
updater replacement, Unicode paths, failed-update rollback and application-data
preservation checks passed. These are synthetic and desktop UI results, not
Steam Deck hardware or gameplay validation.

## Reviewed nightly and illustrated guide 0.4.4 (2026-11-29)

The locked Rust workspace passed, including snapshot digest admission and
semantic-version comparisons. The Python suite passed 70 tests with one platform
skip, including opt-in nightly resolution and rejection of cross-stream signing
keys. All five cross-built native Windows regression executables passed, and the
actual desktop smoke rendered five pages and exited normally. The separate
Windows Python GUI smoke passed.

Actual widget input selected a retained build, opened a normal update confirmation,
changed Build type to Nightly, and opened confirmation from an installed Beta
build to the exact reviewed nightly version. No preparation started before that
confirmation. A combined widget run missed one normal-confirmation interaction;
isolated normal and nightly widget checks subsequently passed. Full results remain
in external scratch. Windows replacement, failed-update rollback and preserved
application-data checks passed separately.

Windows x64 and both Linux nightly packages passed their published SHA-256 values
and the pinned upstream nightly ECDSA key. The regular-release key correctly
rejected nightly before the separate key was added. Source review and verified
downloads do not establish real-file nightly preparation or gameplay, and no
Steam Deck hardware build was attempted.

Documentation screenshots were captured from the Windows interface with synthetic
metadata and example SSH settings. A scratch-only fixture presets setup state and
expanded panels without changing production rendering. Two GIFs combine reviewed
native framebuffer captures into step-by-step illustrations; they are not real
preparation or gameplay recordings. Original runtime inputs, settings and saves
are absent from the public media.
