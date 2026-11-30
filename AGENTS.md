# Savage Wind Companion

Keep tracked content suitable for public release. Only source, documentation, licenses, original
resources and synthetic tests may be committed. Never commit or upload game
packages, extracted files, generated code, game libraries, keys, firmware,
fonts, saves, personal configuration or machine-specific dependency paths.

Read docs/gap-analysis.md and docs/architecture.md before changing adapters.
Keep extraction independent of Savage Wind upstream. Inspect current upstream
history and PRs before proposing a narrow upstream change; development is test,
main tracks releases. Do not modify library IDs to bypass compatibility checks.

Follow the active environment's storage and launcher instructions for development
builds, tests, fixtures, clones and intermediate outputs. Keep machine-specific
paths and launcher configuration outside tracked files. Development infrastructure
must not become a requirement of the distributed application. Preserve full logs
outside the repository and publish only generic validation summaries.

Do not commit personal names, internal network addresses, hostnames, absolute
personal paths, local configuration, credentials or raw diagnostic logs. Use
synthetic examples. Keep README.md short, accurate and free of machine-specific
setup instructions. Do not change repository visibility without explicit approval.

Run Rust service checks with cargo test --locked --workspace through the approved
project launcher. Run the cross-built tests and tools/rust/Smoke-Windows.ps1 on
Windows before claiming a Windows executable is validated.

Run tools/test.py with a Python 3.12+ environment containing cryptography through
the appropriate launcher. Test the actual Windows GUI with tools/gui-smoke.py.
Keep real-file integration results separate from synthetic tests and gameplay.
Never claim a build or gameplay result without evidence.

Preserve all existing source inputs, destinations, saves and settings. Activate
only complete verified deployments. Retain a working version for rollback.
