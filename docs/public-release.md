# Preparing a public release

The original application source uses the MIT license in `LICENSE`. Reused code,
downloaded tools, fonts and dependencies retain their own licenses. Keep
`THIRD_PARTY_NOTICES.md`, `CREDITS.md` and all vendored notices. The package builder
collects the resolved Windows dependency licenses and rejects missing notices.

## Source privacy

Run `tools/public-audit.py --output <external-report> --export <new-source-folder>`
through the approved project launcher. The audit checks current source, reachable
Git blobs, commit messages, identity fields and PNG metadata. It reports categories
without printing matched private values. Review visible images and attribution
separately; an automatic scan cannot prove that no private information exists.

The current source audit found no private-content matches. Original reachable
history contains personal author/committer identity metadata and old machine
setup paths. The export copies
audited current files and a SHA-256 source manifest, excluding `.git`, original
commits, refs, remotes and local configuration. Preserve the original checkout
privately. Publish the clean export with a generic project identity or a separate
clean repository. Do not simply change the existing repository's visibility:
that would expose its original history and potentially issues, attachments or
automation logs that the source audit does not cover.

Use synthetic reports and examples. Exclude game material, keys, generated game
libraries, extracted resources, saves, settings and raw diagnostics. Public
upstream account links and required copyright names are intentional attribution.
Check the intended public author/email identity before every commit.

## Companion releases and notifications

The default update source is GitHub Releases for
`zipkindev/savage-wind-companion`. It becomes usable when the repository and
release assets are public; no access token is embedded. A private or inaccessible
endpoint reports a failed check, rather than claiming the installation is current.
If publishing under a different owner or repository, change `RELEASES_API` in
`launcher/src/updater.rs` before building, or configure a trusted HTTPS feed.

Use a semantic-version tag newer than the installed version. Attach the complete
portable ZIP as `Savage-Wind-Companion-preview-windows-x64.zip` or
`Savage-Wind-Companion-windows-x64.zip`, with GitHub's `sha256:` asset digest present.
Do not publish both matching asset names in the same release. Drafts are ignored;
Stable excludes prereleases and Preview admits them. Packages must contain the
generated complete file manifest. Retain all dependency notices and verify the
actual ZIP with `tools/rust/verify-package.py` before publishing.

Startup checks notify independently for Companion and game releases. They do not
install or build automatically. The user chooses a download, then confirms a
Companion restart after verified staging. Game updates still require a reviewed
compatibility recipe; discovery never bypasses library compatibility checks.
The previous launcher and working game build remain available for recovery.

## Execution checks before distribution

Run `tools/test.py` with Python 3.12+ and cryptography, and
`cargo test --locked --workspace`, through the approved project launcher. Build
and inspect the actual distributed package. Cross-compilation does not validate
Windows execution: run the cross-built test kit, `tools/rust/Smoke-Windows.ps1`
and `tools/gui-smoke.py` on Windows. A real Deck SSH preparation and launch also
requires a connected target and user-supplied inputs. Keep these results separate
from synthetic tests and gameplay claims.

Read `USAGE.md`, `PRIVACY.md`, `SECURITY.md` and the validation record before
announcing support. Enable a private security-reporting channel where available.
Preparing a clean source snapshot and local packages does not publish a release
or change repository visibility.
