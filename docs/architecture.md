# Original prototype architecture

The replacement design and implementation gates are in
[launcher-plan.md](launcher-plan.md). This document records the original Python
pipeline and its integration findings; it is not the standalone product design.

Review date: 2026-11-28. The initial design preceded implementation; integration
findings below refine its transport and compiler adapters.

Savage Wind Companion is an independent Windows Python application with a Tk
interface over a command-line stage runner. The source contains no game material.
Use upstream's published Windows runtime, generator and compiler together. Do not
share TotK's generated code, compiler assumptions or caches with Savage Wind.

1. Inspect selected XCI/NSP containers with bounded parsers, decrypt NCA headers
   using the user's keys, and identify title IDs and content types. Reject wrong
   titles and ambiguous combined packages. Support base, update, and two separate
   DLC packages; compressed containers are a later phase.
2. In project scratch, copy only the selected NCAs, extract verified update ExeFS,
   merge base/update BKTR RomFS with the existing licensed patched hactool, and
   extract each DLC separately. Require integrity evidence and upstream's version,
   module build ID, file count and byte total. Never alter source packages or keys.
3. Select published Windows releases from paginated GitHub releases, excluding
   drafts. Stable excludes prereleases; Preview includes them. Check asset SHA-256
   and ECDSA P-256 signatures against the upstream pinned public key before use.
4. Unpack into project scratch. Stage a separate verified copy of the prepared
   files in `<scratch-data>/extracted` and run
   `savagewind --prepare --game <scratch-data>/extracted` with
   `SAVAGEWIND_DATA_ROOT` also in scratch. This keeps `.gamebuild`, generated code,
   compiler caches, packed data and game libraries out of the final destination.
   Read upstream progress and require a successful exit and complete outputs.
   Reverify retained staged assets after failure instead of copying them again.
   A reviewed optional llvm-mingw Clang 23.1.4 override uses upstream's compiler
   interface and flags. Fingerprint its complete SDK; clear compiled-object
   caches on toolchain changes. An original compiler adapter retains diagnostics
   and normalizes absolute link paths to forward slashes for large response-file
   compatibility. Never alter library IDs to accept another build.
5. Hash stage inputs and outputs. Resume only completed stages with matching
   fingerprints and verified output content. Record durations, logs and manifests.
   A cancelled stage is incomplete; terminate its process tree and retain earlier
   verified stages. Upstream controls compatible game-code object caching.
   For a WSL UNC scratch tree, an optional native helper runs the same hash and
   copy algorithms through the verified Linux project launcher. Windows final
   outputs remain verified on Windows. This changes filesystem transport only.
6. Deploy prepared data to a new prepared folder and complete runtime versions to
   versioned directories under the selected build folder. Switch a small atomic
   current-version pointer only after verification. Retain the previous version.
   Launch through the companion with a shared persistent data root for saves and
   settings. Never replace unknown destination files. Recovery after interrupted
   deployment must leave the current working runtime selectable.
   Retain completed shader prewarming under the preparing machine/driver's cache
   identity. Verify parallel Windows copies before renaming the cache into place;
   preserve existing live caches. Compiler object caches remain in scratch.
   If an identical input key produces different artifact bytes, retain the old
   deployment and suffix the new directory with its payload fingerprint.

No CPU tuning is added. Use the upstream portable target compatible with both
machines. GPU driver pipeline caches stay with each machine's persistent data
root. Copying a verified game DLL between machines is permitted only with the
same runtime/library ID, ABI, CPU feature requirements and game fingerprint;
there is no cross-machine import in the first workflow.

Phase 1: source inspection, extraction, release verification, headless setup,
CLI/GUI, resume, manifests, safe deployment, launch, rollback and synthetic tests.
Phase 2: dependency bundle packaging, stronger per-file reference catalogs, update
notifications, configurable automatic updates and cross-machine library import.
Measurement gate: record clean and unchanged repeat builds before changing any
game compiler optimization flags. Phase 3: handheld gameplay, frame-time profiling
and incremental work only where measurements identify a gap.

The first workflow deliberately requires an explicit setup/update action; it does
not silently update the runtime. Development checkouts remain separate from this
release workflow. No upstream PR is justified for the already-fixed path label.

Integration measurements confirmed that the published headless command still
generates and links with a full object-cache hit. The companion therefore skips
that whole stage only after verifying its input key and output hashes. The direct
repeat measurement preserves byte-different relinks as scratch artifacts and
restores only an already verified matching DLL/ID pair; it never rewrites IDs.

## Save bundles

Companion keeps immutable imported and backup bundles under the installation's
`userdata/save-bundles`. The selected bundle restores into `userdata/saves`, the
save root passed to both Configuration and direct Play. That root contains
`save_0` and its numbered slots. Native Switch imports preserve source bytes;
Wii U imports use the selected build's conversion tables. Folder selection locates
nested profiles and asks which one to use when several are present.

Restoring or importing first retains the current saves as a selectable backup.
Bundles and their active selection survive application restarts. Deleting an
inactive bundle requires inline confirmation and does not remove current saves.
Exporting current saves includes progress made after import; exporting a retained
bundle exports that snapshot. ZIP exports are verified before publication.
Bundle previews show each retained slot's `caption.jpg`, when readable, together
with its profile, slot number and save-file modification time. Missing or invalid
images use a placeholder. Previews describe the retained snapshot, including for
the active bundle; they do not imply that later gameplay has been backed up.
JPEG reads and decoded image sizes are bounded, and previewing never rewrites saves.
Storage totals are separate: they live only in memory for the application session
and change only after an explicit refresh following the first visit.

## Build updates and source choices

Home offers an update action for each installed build. Updating uses
that build's remembered source folders and exact package selections, verifies the
new output, then activates it while retaining the previous default for rollback.
Creating another build reuses those choices in the setup form and adds the result
without changing the default. The completed build becomes selected for play.
Choosing a different game folder clears the old individual package overrides.

The Files step validates keys against decrypted, hashed content before accepting
the selected title packages. Bounded PFS and IVFC root checks prove content-key
decryption; the update's ExeFS proves its shared key without reading a virtual
BKTR merge. Full extraction integrity checks remain required. Verified CNMT
metadata supplies each title ID and numeric title revision in collapsed content
rows; the supported update's module ID also identifies game version 1.9.0.
Key validation has a visible status, and rechecking clears prior selections so a
failed check cannot leave Continue enabled. Key values are never reported.

Private source paths are stored in local settings and each completed build's
`companion-inputs.json`, outside the runtime payload. They are rebuild preferences,
not copied game packages or keys. Existing builds without this record use the
saved settings; missing sources can be selected once in setup. Every rebuild still
validates the inputs and reuses only verified completed preparation stages.
Confirmation dialogs for cleanup, build removal, Companion installation and
launcher updates render inside Companion.

## Reclaimable setup data

Storage measures installed builds and shared setup files separately. The
reclaimable breakdown lists retained package contents, the prepared working copy,
compiler objects, shader preparation and translation caches, unpacked releases,
and downloaded archives. These categories are subsets of total managed storage;
they are not additional disk usage. The UI groups these into working copies,
preparation caches and release files, with one cleanup action. It explains whether recovery needs original packages and
keys, another extraction or compilation, or a download. Groups below 1 MiB are
collapsed by default; empty categories are omitted.

Cleanup is explicit, with a measured preview and inline confirmation. The combined
action preflights every recognized target before staging any deletion, holds both
the companion operation lock and the workflow lock, and rolls staged renames back
if staging fails or is cancelled. Working-copy removal requires the remembered
original packages and prod.keys to be present. When a workspace has a completed
build record, availability is checked against that build's source choices.
Availability does not replace input integrity validation on the next setup.

Installed runtimes, runtime caches, source packages and keys, saves, settings,
logs, stage records, backups and unrecognized workspace files are preserved.
Custom working folders remain outside automatic cleanup. Missing derived outputs
fail the worker's existing resume inventory checks and are recreated on the next
setup. Interrupted deletion retains its remaining staging folder; Storage includes
those files in total usage for manual review instead of reporting them as freed.

## Native Linux and remote preparation

The Python CLI now admits the reviewed Beta 1 Linux x64 and ARM64 AppImages.
Target selection binds the signed package, executable, library name, resume key
and deployment metadata. Unix copies retain executable permissions. Preparation
runs natively with the release's bundled toolchain and original library IDs.

The Windows desktop can orchestrate native Deck preparation over existing SSH.
Local extraction verifies inputs before transferring a bounded, hashed archive
containing extracted content, the authenticated AppImage and original helpers.
Keys and source containers stay local. The remote stdlib bootstrap verifies the
transfer, stages a separate job, runs preparation and verifies a new version
before activation. Saves/settings and the prior remote default are retained.
Remote completion never activates a Linux payload in the local Windows library.
Connection settings remain private local state. Source-based local Linux setup,
SSH prerequisites, cancellation limits and remaining hardware gates are described
in [targets.md](targets.md). The macOS DMG is available for digest-verified download
only; managed macOS preparation is not enabled.
