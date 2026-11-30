# Standalone launcher implementation

## Product

One source folder, one installation location, automatic input discovery and
managed dependencies. Home, Builds, Saves, Storage and Settings. Technical paths,
tool overrides and diagnostics stay under collapsed Advanced settings. Use plain
labels such as Save files. No personal paths or development infrastructure in the
product. Existing installations and saves must remain usable during migration.

## Architecture

Rust core and egui/eframe desktop interface. The launcher runtime is packaged in
its executable; no Python, browser runtime or SDK is required to open it. A native
Linux build supports development; a Windows x64 executable is cross-built on Linux
and executed on Windows. Host architecture and game output target are separate.
Advertise only targets verified for the upstream release.

Keep the existing Python pipeline as the reference implementation during migration.
Reuse its test vectors, extraction behavior, manifests, release verification and
upstream commands. Do not silently depend on the old toolkit or NAS launchers.
Only an explicitly packaged worker could be used as a temporary migration bridge.

## Managed layout

Portable: `<app>/companion-data/`; installed: platform user application data.
A user-selected game library contains retained versioned runtimes and persistent
userdata. Launcher data holds settings, pinned tools, downloads, work and backups.
These are implementation details, with a storage summary and optional location
controls. Do not duplicate prepared trees as permanent user-facing destinations.
Do not introduce links/shared mutable files until update isolation is tested.
Private paths belong only in local settings, never release packages or examples.

## Milestones and gates

1. Desktop foundation: native navigation, persisted atomic settings, read-only
   source discovery, release checks, existing-build discovery, verified launch,
   save backup, storage accounting. Build Windows executable from Linux and run it
   on Windows. Empty states must not claim successful discovery or installation.
2. Dependency manager: independently reproducible pinned extraction tool and
   compiler packages, licenses, HTTPS/digest verification, transactional download
   and unpack, offline reuse and per-version tool locks. Test the upstream bundled
   compiler on local Windows storage before adopting the NAS-specific override.
3. Setup engine: authoritative package metadata inspection and release requirements;
   encrypted content validated with user keys. Automatic role selection, ambiguous
   inputs resolved explicitly, cancellable/resumable extraction, upstream prepare,
   per-stage progress, disk checks, verified deployment. Port reference tests.
4. Build manager: add/adopt existing installations, retained versions and channels,
   activation/rollback, independent launcher and game updates. Signed release
   verification and explicit build recipes; source builds are a separate capability
   from published-release preparation. Automatic updates run outside gameplay.
5. Save and storage management: backup/restore/import with conflict preview,
   pre-migration backups, safe cleanup preview, cache deletion isolated from saves,
   move with verification and pointer update. No destructive action on source data.
6. Distribution: clean Windows test with no other projects or development tooling,
   portable package and installer, self-update rollback, DPI/touch/keyboard checks.
   ARM and additional OS outputs require separate upstream/toolchain validation.

The Windows development preview includes portable packaging and in-app installation.
Completed checks and limits are recorded in validation.md. Additional targets,
verified storage moves and production distribution remain separate milestones.
Prototype images contain illustrative data.

## Validation

Develop through the active environment's approved scratch launcher; do not hardcode
it into product behavior. Capture complete logs outside tracked files. Test malformed
settings/manifests, path traversal, links, corrupted outputs, cancellation, failed
updates, save preservation and migration. Validate actual Windows process behavior.
Measure local disk copying/hashing, extraction, generation, compilation and deployment
separately before optimizing caches or storage sharing. Gameplay is a separate gate.

## Navigation and controls

Home: selected build, Play, Game settings, update status and installed builds.
Builds: version/channel/target, create/import, select default, verify, repair,
update, retain/rollback and remove. Supported options belong here, not Advanced.
Save files: shared saves/profiles, backup, restore/import/export and locations.
Storage: measured sizes, cleanup preview, retained builds, downloads, tools and
cache management. Display the consequences of removing reusable build files.
Settings: separate launcher/game channels, update timing, application preferences.

Setup has two independent source choices: Game files and Keys. Expand Base game,
Update and DLC individually to inspect automatic selections or choose replacements.
Do not search unrelated disks or treat filename matches as validated content.
The normal flow includes installation location and supported target selection.
Advanced is collapsed: custom dependency/tool paths, compiler arguments, environment
overrides and diagnostic logging. Validate overrides and retain their identities in
the build record. Keep credentials and key contents out of diagnostics.

The revised visual reference is `prototypes/home-v3.png` and
`prototypes/setup-v3.png`: a narrow left rail, restrained separators and fewer boxes.
Earlier concepts are retained as design iterations, not implemented feature claims.

Reference review: [Longshot updates and saves](https://longshot.magicbean.dev/saves/),
[Prism instance management](https://prismlauncher.org/), and
[Playnite portable/library interface](https://playnite.link/). Use their workflow
principles as references; no code or visual assets from them have been copied.
