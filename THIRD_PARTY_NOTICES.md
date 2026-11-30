# Third-party notices

Companion's original source uses the MIT license in `LICENSE`. This does not
relicense upstream code, downloaded components, Nintendo property or game-derived
outputs. See [Credits](CREDITS.md) for project/team roles. Required upstream
copyright notices and full license texts are retained below and in the source.

## Actual source reuse

The extraction helper and patches below were reviewed in TotK Recomp at
https://github.com/valentderah/totk-pc-recomp, commit
`889da4e742729f9d810d0e6cafd20884b11e566b`. Its installer/build scripts, generated
game code, runtime libraries, shader caches and compiler artifacts are not reused.

* `companion/vendor/extract_exefs.py`: unchanged MacNativeGames helper as vendored
  by the inspected TotK checkout (line endings may differ). Source:
  https://github.com/ly05010419/MacNativeGames at
  `b75be8cfa704df3701e86130c8ced268e79d6b11`, via TotK commit above.
  Copyright (c) 2026 MacNativeGames contributors. MIT; full text in
  `companion/vendor/LICENSE`. TotK's MIT notice is also retained in
  `companion/vendor/TotK-LICENSE`. We invoke only bounded container/NCA header
  utilities; the file's TotK-specific `program_nca` and extraction CLI are not
  invoked. BotW selection and orchestration are independent companion code.
* The public verification key constant in `companion/releases.py` is from
  Savage Wind's `runtime/platform/sw_update_key.h`, release `v0.6.0-alpha.6`
  (`02041fdf3f5ee0a1496c4fcc9898162fc362d1df`). Copyright (c) 2026 Revivedx and
  the Savage Wind Recomp contributors; Copyright (c) 2026 Peiikai (LAS Recomp).
  MIT; full upstream notice in `companion/vendor/SavageWind-LICENSE`.
* `companion/vendor/botw_save_convert.py`: Savage Wind's unchanged save converter
  from the same release commit. MIT, with the upstream notice above. It reads
  the user's game files to obtain conversion tables; no game data is included.
* `patches/extractor/`: portable/BKTR, Unicode and mbedtls build patches retained
  from the reviewed TotK checkout above. MIT notices are retained in
  `companion/vendor/LICENSE` and `companion/vendor/TotK-LICENSE`.

## External tools and dependencies

The release build compiles its own extractor from SciresM/hactool
`1d64a83450e025622f3468c28fc4164dad2c5ef6` (ISC), with the patches above.
The packaged extractor includes its ISC, mbedtls and patch notices. No installed
copy of another project's tools is required.

The desktop launcher downloads a private Python worker and cryptography, cffi and
pycparser from pinned official packages when needed. Their license files remain
with those packages. Python uses the PSF license; cryptography uses Apache-2.0 OR
BSD-3-Clause. The legacy Python GUI separately requires Tcl/Tk. The native desktop
interface does not require a system Python installation or Tcl/Tk.

The companion can download a pinned llvm-mingw fallback to compile Savage Wind's
generated C through its compiler override. LLVM uses Apache-2.0 with LLVM
exceptions; mingw-w64 and bundled components retain their own notices. Downloaded
SDKs keep those notices. No compiler binaries are committed to this repository.

Signed Savage Wind release archives are downloaded into local scratch and used
without modification. Their included licenses and notices are preserved during
deployment. Downloaded runtime components are not committed to this repository.
Nintendo game data and locally generated game code are outside this project's
source license and are never redistributed.

## Rust desktop application

The interface embeds unmodified Source Sans 3 Regular and Semibold from Adobe,
licensed under SIL OFL 1.1. The license and pinned source provenance are in
`launcher/assets/fonts/`. The font license is included in distributed packages.

The Rust launcher uses egui/eframe, rfd, reqwest, serde, serde_json, sha2,
semver, dirs, walkdir, tempfile, zip, anyhow and winreg, with transitive Rust
packages pinned in Cargo.lock. They retain their respective licenses. Distributed
packages must include the dependency license texts and a package/license
inventory generated from the locked build. The Rust interface does not include
code or assets copied from Longshot, Prism or Playnite.
