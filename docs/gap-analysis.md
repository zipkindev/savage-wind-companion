# Upstream evidence and gaps

Reviewed 2026-11-28 against Savage Wind `test`
[`d13afb5893a7aaee6a38b187fa29334a0e88a76b`](https://github.com/Revivedx/SavageWindRecomp/tree/d13afb5893a7aaee6a38b187fa29334a0e88a76b)
and TotK
[`889da4e742729f9d810d0e6cafd20884b11e566b`](https://github.com/valentderah/totk-pc-recomp/tree/889da4e742729f9d810d0e6cafd20884b11e566b).
Published release metadata currently offers `v0.6.0-alpha.6` with a Windows ZIP,
GitHub SHA-256 digest and detached signature. Release source must be checked too;
development behavior is not automatically evidence about the published binary.

| Area | Savage Wind evidence | TotK evidence | Companion decision |
|---|---|---|---|
| Input discovery | `runtime/ui/launcher.mm`: already extracted folder | `docs/installer.md`, `tools/extract.py`: XCI/NSP and NSZ/XCZ | Add independent XCI/NSP inspection/extraction; reject compressed containers clearly |
| Integrity | `runtime/game_versions.h`: 1.9.0, main ID `cd57b23fa4bbad65`, 41,062 RomFS files, 15,129,626,830 bytes | Known module/image hashes plus IVFC and BKTR checks | Container title checks, verified NCA sections, upstream contract and content hashes; counts alone are insufficient |
| DLC | `launcher.mm`: separate DLC discovery and completeness | TotK has no equivalent BotW DLC workflow | Extract aoc1/aoc2 separately; never merge into main RomFS |
| Dependencies | `docs/BUILD-windows.md`: release includes swgen, slim Zig, DLLs and fonts | `tools/make_release.py`, third-party notices: pinned Python/LLVM/Ninja/hactool | Use matching signed Savage Wind release tools; inspect user's existing extraction kit; no TotK compiler reuse |
| Paths/UI | `launcher.mm` around 2855 uses Selected and puts full path in explanation; path overlap already fixed on test | `installer/dpi.py`, GUI, UTF-8 manifests; system DPI awareness | Separate form rows, browse controls, logs, scalable fonts; long/UNC paths need Windows execution testing |
| Progress | `launcher_prepare`: `progress <fraction> <text>`; nonzero on failure, no shader window | JSON events, per-stage progress, Ctrl+Break | Translate upstream progress into companion events, process-tree cancellation |
| Resume/cache | `gamebuild.c`: removes `.gamebuild` for new build, content-addressed gamecode cache under data root | Runner keys, verified finished steps, retained lift/object cache and Ninja | Hash stage inputs/outputs; skip entire verified prepare stage; preserve upstream cache in scratch |
| Resources | launcher checks free disk; gamebuild chooses bounded concurrency | Exact extraction-space calculation, host CPU/GPU checks | Conservative scratch/final disk checks; upstream chooses build jobs; measure peak RAM before tuning |
| Freshness | `gamelib.c`, Makefile IDs, headers/compiler/flags bind runtime/library compatibility | Runtime/lift keys and incremental chunk generation | Fingerprint complete release plus inputs and adapter version; never rewrite library IDs |
| Updates | `windows_update.c`, `sw_update_key.h`, `tools/sign_update.py`: signed manifest updates | Re-run installer, retain game/profile/INI | Explicit Stable/Preview selection, digest/signature verification, versioned activation and rollback |
| Deployment | `paths.c`: Windows data beside exe or explicit `SAVAGEWIND_DATA_ROOT` | Portable install with build kit, relative rebuild command | Versioned runtime plus shared mutable data; scratch-only intermediates |
| Performance | No verified BotW handheld measurements in this work | User reports flawless TotK at 1080p/60 | Product target only; do not predict BotW FPS from TotK |

Read Savage Wind [AGENTS.md](https://github.com/Revivedx/SavageWindRecomp/blob/d13afb5893a7aaee6a38b187fa29334a0e88a76b/AGENTS.md)
and [CONTRIBUTING.md](https://github.com/Revivedx/SavageWindRecomp/blob/d13afb5893a7aaee6a38b187fa29334a0e88a76b/CONTRIBUTING.md):
base focused PRs on current `test`; `main` tracks releases; no dumping/decryption
tooling or instructions upstream. Maintainers integrate PRs locally. Open PRs
were inspected via GitHub API (20 returned); none proposes the companion's
extraction workflow. Recent history already contains UI layout changes. Do not
duplicate the fixed path-label issue. No runtime modification is needed now.

The release tag `v0.6.0-alpha.6` resolves to
`02041fdf3f5ee0a1496c4fcc9898162fc362d1df`. Its `game_versions.h` confirms the
same 1.9.0 contract. Its `launcher.mm` also contains the Selected/path-explanation
fix and the `launcher_prepare` interface with progress and failure exit status.
The actual Windows archive passed its published GitHub SHA-256 digest and the
detached signature using the pinned upstream public key during integration.

The release's `launcher.mm` also explicitly supports selecting its own complete
`extracted/` tree: it skips the redundant copy and still performs normal version,
completeness and game-library checks. The companion stages an independently
verified regular-file copy there before invoking setup. No upstream patch or
compatibility bypass is needed for this orchestration.

Actual Windows integration found the release's Zig failing cache creation on
the WSL-backed scratch filesystem (`manifest_create Unexpected`). The upstream
`find_tools` code already supports `SAVAGEWIND_CC`. The user's generic llvm-mingw
Clang 23.1.4 targets x86_64 Windows GNU; a synthetic DLL compiled with the exact
upstream `-O1`, aliasing, visibility and x86-64-v3 flags loaded successfully on
Windows and returned its expected result. This establishes tool/ABI viability,
not gameplay correctness. The companion pins the whole compiler SDK and retains
the upstream generator, headers, flags, import library and compatibility checks.

The installed TotK kit's MacNativeGames helpers are MIT-licensed and have
hard-coded TotK title IDs. Only bounded container/header utilities are suitable
unchanged; title selection must be implemented for BotW. Its hactool is ISC with
bundled mbedtls and documented patches; invoke the user's copy without
redistributing it. Never execute TotK's installer against BotW inputs.

The published `v0.7.0-beta.1` input contract was also reviewed for Companion's
update workflow. Its [game_versions.h](https://github.com/Revivedx/SavageWindRecomp/blob/v0.7.0-beta.1/runtime/game_versions.h)
retains the same supported 1.9.0 module ID, RomFS file count and byte total.
Its [launcher implementation](https://github.com/Revivedx/SavageWindRecomp/blob/v0.7.0-beta.1/runtime/ui/launcher.mm)
retains `launcher_prepare`, progress output, in-place prepared-file handling and
normal runtime/library compatibility checks. Its
[entry point](https://github.com/Revivedx/SavageWindRecomp/blob/v0.7.0-beta.1/runtime/main.c)
still routes `--prepare --game` to that interface, and the
[release verification key](https://github.com/Revivedx/SavageWindRecomp/blob/v0.7.0-beta.1/runtime/platform/sw_update_key.h)
matches Companion's pinned key. Beta 1 is therefore admitted to the reviewed
release list. Source review and synthetic orchestration checks do not establish
successful real-file preparation or gameplay for that release.

## Additional targets reviewed 2026-11-29

The [Beta 1 assets](https://github.com/Revivedx/SavageWindRecomp/releases/tag/v0.7.0-beta.1)
also contain signed x86-64 and aarch64 Linux AppImages and an Apple Silicon macOS
DMG with a published digest, but no detached signature. All four packages were
downloaded and checked; Windows and both Linux packages also passed the pinned
ECDSA verification. No game material was used for these download checks.

The release's [Linux documentation](https://github.com/Revivedx/SavageWindRecomp/blob/v0.7.0-beta.1/docs/linux.md),
[AppRun](https://github.com/Revivedx/SavageWindRecomp/blob/v0.7.0-beta.1/tools/linux/AppRun),
[packaging script](https://github.com/Revivedx/SavageWindRecomp/blob/v0.7.0-beta.1/tools/linux/package.sh)
and [gamelib header](https://github.com/Revivedx/SavageWindRecomp/blob/v0.7.0-beta.1/runtime/gamelib.h)
establish the entry point, bundled native toolchain and `swgame.so` output.
Steam Deck uses x86-64; ARM64 remains experimental upstream. macOS supports
Apple Silicon and requires a separate managed-preparation review.

Companion supports native Linux preparation through the Python CLI and remote
native preparation over SSH from Windows. The remote device compiles; this does
not establish Windows cross-compilation. See [targets.md](targets.md) for
requirements and validation limits. No upstream patch or ID bypass is needed.

## Release selection and nightly review, 2026-11-29

Published release source was inspected through Alpha 1–6 and Beta 1. Alpha 5 and
earlier do not provide the `--prepare`/`launcher_prepare` headless interface used
by this adapter; Alpha 4 and earlier also differ from the admitted input contract.
These releases are not pending a label change: automated preparation requires a
separate adapter. The desktop now omits them with that explanation.

Nightly snapshot `0.7.0-beta.1-nightly.202611292317` targets immutable upstream
commit [`25ea15fe14cb53fa045eb4929539331ce9d16e21`](https://github.com/Revivedx/SavageWindRecomp/tree/25ea15fe14cb53fa045eb4929539331ce9d16e21).
Its `game_versions.h` retains the admitted 1.9.0 contract; its entry point and
launcher retain headless preparation and the complete extracted-folder path.
The native Linux AppRun contract is unchanged. Upstream added a separate nightly
verification key while retaining its regular-release key. An initial nightly
download correctly failed under the regular key; all three nightly packages then
passed SHA-256 and ECDSA verification using the separately pinned public nightly
key from this source commit. Synthetic tests ensure the two keys cannot substitute
for each other. No signature verification is skipped.
The shared `recipes/game-releases.json` pins this snapshot's timestamped version
and exact package names/digests for Windows x64, Linux x64 and Linux ARM64.
Mutable future nightly assets are not implicitly admitted. The original runtime,
tools and compatibility IDs remain together; no ID bypass is involved.
