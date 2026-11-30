# Using Savage Wind Companion

Companion manages Savage Wind runtimes and prepares game files you provide. It
does not include a game, keys, firmware or generated game libraries. The current
desktop package targets Windows x64. Linux preparation is available through
the Python CLI or over SSH to a Linux device; a standalone Linux desktop package
and managed macOS preparation are not provided.

## First setup on Windows

1. Download the complete portable ZIP from this project's Releases page. Extract
   it into a writable folder and open `Savage Wind Companion.exe`. Keep its
   notices and package manifest beside the executable. The desktop application
   downloads its managed tools; no system Python or developer toolkit is needed.
2. Choose **Add build**. Select your game-package folder and keys folder. The
   reviewed input contract requires the base game, the supported update and both
   DLC packages; review the detected selections before continuing. Compressed
   NSZ/XCZ inputs are not currently supported.
3. Choose **Continue** to reach **Location**, which contains **Build options**.
   Choose the release channel and storage locations. **Pre-release** includes
   GitHub pre-releases. An empty Release channel is reported explicitly. Review
   the space check and keep original packages and keys available for rebuilding.
4. Start setup. Companion verifies releases and inputs, extracts into working
   storage, invokes the matching upstream preparation tools and verifies the
   completed deployment before activation. Cancelling keeps completed verified
   stages and the previous working build.
5. Choose **Configure & Play** for upstream Configuration or **Play** to launch
   directly. First setup opens Configuration by default; change this in Settings
   if desired. Installed builds share the library's saves and settings.

**Install Companion** in Settings copies the complete application to another new
folder. Existing folders and unknown files are preserved. Keep a backup of your
saves; a retained runtime is not a backup of progress made during gameplay.

For multiple builds, use the **Select for play** circle on the left of a build
card. The chosen build has a filled circle, **Selected for play** label, green tint
and bright outline. The top Play card uses that selection. **Make default** sets
the library's default separately.

![Home and installed-build controls](docs/media/home.png)

### Selecting a build

The animation shows three captured app states: the default build selected, an
older installed build selected for play, and an update confirmation for that older
build. These are a step-by-step illustration, not a continuous recording. Choosing
a build does not start a game or change the default.

![Build selection and exact-version update confirmation](docs/media/build-selection.gif)

## Updates and notifications

At startup, Companion checks its own published GitHub releases and Savage Wind's
published releases in the background. The checks are independent and do not
install anything. Companion's **Check for updates** button sits beside the current
version at the top right on every page. The status underneath confirms **Up to
date**, reports a failed check, or shows the available version. It changes to a
single **Update now** button when an update is available. Home's **Check game
updates** button checks game releases; game update actions stay on build rows.
Settings lets you disable startup checks or choose Release/Pre-release channels.

For Companion, choose **Update now** to download and verify the package, then
confirm the restart in the app. Cancelling leaves the verified package ready;
**Update now** opens the confirmation again. The updater
checks the published SHA-256 and complete package manifest, preserves application
data and retains the previous launcher. A custom HTTPS feed is optional; the
project's public GitHub releases are used by default. Offline, inaccessible or
rate-limited checks report errors rather than claiming there is no update.
Companion packages are checksum-verified, not
independently signature-verified.

For the game, choose **Build type** in Home's Updates card, then choose a
**Version** from its associated dropdown. Types appear when GitHub publishes
them: **Release**, **Pre-release**, and the separate **Nightly** stream (which
GitHub also marks as a pre-release). Choose an installed
build's **Update build** action, review the source and target versions in the
app's confirmation, then choose **Confirm update**. The selected target is pinned
to that confirmation. Only newer reviewed release contracts can be prepared.
Newer upstream versions that
still need review are reported without bypassing compatibility checks. Updating
retains the previous default for rollback. **Verify files** checks an installed
build without fetching a different release. No game or Companion update is
installed merely because a check succeeds, including with older saved preferences
for automatic game preparation.

![In-app confirmation before updating a specific installed build](docs/media/game-update-confirmation.png)

The header's Companion updater uses the same in-app confirmation style. A staged
package stays available if you cancel; no restart happens until you confirm.

### Latest on channel, nightly and omitted versions

**Latest on channel** chooses the highest reviewed version number within the
selected Release or Pre-release type. It does not choose by publication time and
does not include nightly. Choosing a specific version pins that target until you
change it. Setup and Home use the same filters.

**Nightly** selects the current reviewed, timestamped snapshot behind upstream's
moving `nightly` tag. You can select it in Home, then use **Update build** on an
existing compatible release build; creating a separate nightly installation first
is not required. Preparing it still creates a verified retained build, rather than
rewriting the selected build in place. Once installed, its timestamped version
and Nightly badge identify it; **Verify files**, play selection and rollback work
like other builds. Checks never rebuild it automatically. When a newer reviewed
nightly becomes available, choose it and confirm **Update build** again.

Only the reviewed nightly package digests are admitted, authenticated with the
separately pinned upstream nightly signing key. If upstream replaces the
nightly packages, this Companion reports that the new snapshot needs review;
updating Companion may be required before preparing that snapshot. It does not
silently treat every future nightly as compatible. A nightly can be less stable
than a tagged release, and no nightly gameplay result is claimed here.

Alpha 5 and earlier lack the required headless preparation interface or use an
older input contract. They are omitted from preparation selectors rather than
shown with the vague **support pending** label. Download availability is separate
from automated preparation support. Compatibility IDs are never rewritten.

![Reviewed nightly selection and native update confirmation](docs/media/nightly-update.gif)

## Architectures and Steam Deck

Open **Add build → Continue → Location → Build options**. These controls are on
Location, not the first Files page:

- **Steam Deck remote preparation**: expand this section and enable **Prepare and
  deploy on Steam Deck over SSH**. Enter your connection settings and test SSH.
  This selects remote Linux x64 preparation; leaving it off selects local Windows
  x64 preparation.
- **Packages for other devices**: expand this section to choose a runtime package
  architecture, then download the selected target or all targets. This dropdown
  downloads upstream runtimes; it does not change where a complete game build is
  prepared.

![Location page with remote preparation and package architecture controls expanded](docs/media/build-targets.png)

The Windows app does not currently offer a single full-build architecture
selector or cross-compile a complete Linux game library on Windows. Native Linux
preparation runs on the Linux device, either through the CLI there or through
Windows SSH orchestration. Downloading a package alone does not produce a prepared
Steam Deck installation. See the [support table and detailed setup](docs/targets.md).

## Saves and storage

Save files supports retained bundles, backups, restore, ZIP export, native Switch
imports and Wii U conversion using the selected game's conversion tables. Review
the detected profile and confirm an import before replacing current saves. A
backup is retained first. Original import sources are preserved.

Storage can measure builds and working data and preview cleanup. Read the recovery
requirements before confirming; removing derived caches can require downloading,
extracting or compiling again. Installed builds, saves and unknown files are not
ordinary cleanup targets. Use the retained default/rollback action when needed.

For Steam Deck use Linux x64 with Proton disabled. Build options offers SSH
connection settings, a connection test and remote native preparation. Keys stay
on the source PC; verified extracted content is transferred only to the selected
device. See [targets and remote setup](docs/targets.md) for Python, SSH, storage,
local CLI setup and the remaining hardware validation limits. The completed
remote library includes `Play Savage Wind.sh` for adding to Steam.

## Troubleshooting and reporting

Check the header and Home update statuses for offline/rate-limit errors and retry later. Review
the current task's details for setup failures. Do not delete original inputs to
resolve a cache problem. Never edit a library ID to force compatibility.

An issue report should include the Companion version, OS/architecture, target,
selected release and a short redacted error. Do not attach keys, game packages,
extracted files, generated game libraries, saves, personal settings or raw logs.
Logs can contain private paths; inspect and redact any excerpt before sharing.
All illustrations use synthetic demonstration data; they do not establish a
Steam Deck hardware build or gameplay result. Read [Privacy](PRIVACY.md) and [Validation](docs/validation.md) for the limits of
the current release.
