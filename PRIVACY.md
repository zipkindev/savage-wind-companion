# Privacy and local data

Companion has no telemetry, analytics account, crash-upload service or automatic
upload of keys, saves, game files or diagnostics. Source is available for review.
This describes Companion's behavior; downloaded upstream runtimes and external
services have their own behavior and policies.

Startup update checks request release metadata from this project's GitHub
repository and Savage Wind's repository. GitHub receives ordinary network
information such as the connecting IP address and application user agent. A
custom update feed receives equivalent requests if you configure one. Disable
startup checks in Settings to stop those automatic requests; manual checks still
make requests when chosen. No game content or keys are part of update requests.

Tool setup and explicit downloads contact the published package hosts, including
GitHub, Python's distribution servers and Python package hosting. Downloads are
verified before use. User-selected SSH preparation transfers verified extracted
game content to the selected device over SSH. The private key is used locally by
OpenSSH; application game keys remain on the source computer. Connection settings
and identity-file paths are stored locally. Pairing and trusted-host setup are
external actions; Companion does not accept unknown host keys automatically.

Portable mode keeps private application data in `companion-data` beside the
executable. Other modes use the platform's application-data location or an
explicitly selected data folder. Settings and per-build records may contain
source paths, package choices and SSH details. Logs and manifests may also reveal
paths, filenames, system details or diagnostic output. They are not suitable for
public release. Saves and user settings belong to the selected local or remote
installation. Deleting the launcher does not automatically erase those folders.

Public source snapshots and release ZIPs exclude personal configuration, source
packages, keys, saves, generated libraries and raw logs. Required upstream
copyright notices and public project handles remain as attribution. Automated
pattern scans do not prove that all identifying information has been found;
review screenshots, metadata, Git history and release contents before publication.
