# Game targets and Steam Deck preparation

Game targets are separate from the architecture of Companion itself. Beta 1
publishes Windows x64, Linux x64, experimental Linux ARM64 and Apple Silicon macOS
packages. Steam Deck uses **Linux x64**, without Proton. Windows DLLs cannot
substitute for Linux game libraries. Upstream controls CPU compatibility and IDs.

## Download packages

In Windows Companion, open Build options > Packages for other devices. Select a
target, then download it or all targets into a chosen folder. The CLI equivalent:

```sh
python3 -m companion fetch-releases --directory packages --channel preview --release v0.7.0-beta.1
```

Repeat `--target` to select `windows-x64`, `linux-x64`, `linux-arm64` or
`macos-arm64`. Without that argument all four are required. Missing packages fail
explicitly; another architecture is never substituted. Downloads retain published
names and produce `release-packages.json` with hashes and verification methods.
Selection excludes the mutable nightly tag; Stable excludes prereleases.

Windows and Linux require SHA-256 and the detached ECDSA signature against the
pinned upstream key. macOS publishes only SHA-256; the manifest records that
weaker verification. macOS downloads do not enable managed macOS preparation.

## Prepare locally on Linux

The Python CLI supports native Linux x64 and ARM64 preparation for the reviewed
Beta 1 contract. This is a source-based workflow, not a standalone Linux desktop
package. Supply Python 3.12+, `cryptography` and a matching native extractor from
the independently reviewed extraction kit. Windows managed tools cannot run on
Linux. Companion does not install system packages.

Run `python3 -m companion setup --config private-job.json` with the existing
private extraction fields: `base`, `update`, `dlc1`, `dlc2`, `keys`, `hactool`,
`work`, `build`, `channel`. Add `target: "linux-x64"` for Steam Deck. Use absolute
paths and keep the private job outside source control. Preparation must match the
host OS and architecture. Linux uses the AppImage's bundled compiler; the compiler
override is Windows-only. AppImage preparation uses upstream's FUSE-free mode,
with temporary files and intermediate outputs inside the working folder.

Linux requires `swgame.so` and its original ID. Target-specific workspaces, stage
keys and build metadata prevent reuse of Windows libraries and compiler objects.
Deployment preserves executable permissions, shared saves/settings and rollback.
Run `python3 -m companion launch --build <library>` to verify and start a build.
The installed `Play Savage Wind.sh` works without the checkout and accepts
`--config`; it needs Python 3.12+ but not cryptography. Add that shell script to
Steam as a non-Steam game with Proton disabled to preserve Companion's data paths.

## Prepare remotely from Windows

In Build options > Steam Deck remote preparation, enable remote preparation and
enter an SSH alias, port, optional identity file and absolute dedicated remote
folder. These are private local settings. Choose Test SSH connection before setup.
The device needs Linux x64, Python 3.12+, 75 GiB free and upstream's Vulkan support.
The PC also needs its extraction workspace and space for the transfer archive.

Pair first with SteamOS Devkit Client or configure OpenSSH access. Valve's
[deployment guide](https://partner.steamgames.com/doc/steamhardware/loadgames)
describes pairing and SSH keys. Companion uses the existing `ssh` executable and
SSH config/agent or the selected identity. The device host key must already be
trusted. No password prompts, automatic host-key acceptance, root installation or
SDK installation occur. Discovery, pairing and Steam library registration remain
external actions.

The connection test checks architecture, Python and free space, and reserves an
empty dedicated folder with a Companion marker. Unknown nonempty folders and
links are rejected. This check does not establish GPU or gameplay compatibility.

Setup extracts and validates on the PC, then transfers only verified extracted
content, the authenticated Linux AppImage and original Companion helpers over SSH.
Keys, source containers, private settings and Windows game libraries are excluded.
The remote worker verifies the transfer and inputs, runs native preparation,
verifies deployment and activates only complete outputs. It retains the prior
remote default. Local Windows defaults and saves remain unchanged; remote builds
are not listed as local Windows builds. Game update notifications describe local
Windows builds; remote preparation is explicitly started from the Deck settings.

The completed library is `<remote-folder>/library`. Use its `Play Savage Wind.sh`
directly or add it to Steam. This is remote native compilation. For CLI remote
setup, add `remote_host`, `remote_root`, optional `remote_port` and
`remote_identity`, plus the Linux `target`, to the private setup job.
`python3 -m companion remote-probe --config private-job.json` tests independently.
CLI remote jobs can also select `linux-arm64`; the desktop Deck option uses x64.

Cancellation attempts a separate SSH request; the remote preparer watches it and
terminates its process group. If connectivity is lost, inspect the retained job:
immediate cancellation cannot be guaranteed without a working connection. Failed
transfers and preparation remain in isolated job folders and cannot replace an
active build. Archives and job workspaces require explicit manual cleanup.
Remote jobs currently start fresh, without upload resume or cross-job object reuse.

## Validation limits

Source review covers Beta 1's headless interface, AppImage entry point, bundled
compiler, Linux library name and input contract. Synthetic tests cover native
orchestration, transfer verification, deployment, permissions, source preservation
and SSH quoting. Actual release download checks are separate from those tests.
These checks do not establish a real Deck SSH connection, real-file preparation,
Windows GUI execution or gameplay. Linux ARM64 remains experimental upstream.

`tools/remote-smoke.py`, run through the approved project launcher, additionally
exercises the real SSH transport against a disposable loopback server. It uses
synthetic files, temporary host/client keys and a synthetic native preparer. It
checks trusted-host enforcement, upload, deployment, preservation of local sources
and defaults, and cancellation of the remote process. This caught and fixed a
race where the local SSH process could exit before the cancellation watcher sent
its separate request. Passing this check is not a paired Steam Deck result.
