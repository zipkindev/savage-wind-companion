# Contributing

Keep contributions suitable for a public source repository: original source,
documentation, licenses, original UI assets and synthetic tests only. Do not
include game packages, extracted content, generated code or game libraries,
keys, firmware, saves, personal configuration, private paths or raw logs. Review
images and Git commit author/email settings before sharing a branch.

Read `AGENTS.md`, `docs/architecture.md` and `docs/gap-analysis.md` before changing
game adapters. New runtime versions and targets require a reviewed compatibility
contract. Do not change library IDs to bypass checks or move extraction work into
the upstream game runtime.

Run Python 3.12+ tests with cryptography using `tools/test.py` and Rust checks with
`cargo test --locked --workspace`, through your environment's approved development
launcher. Keep generated files and complete logs outside the repository in its
approved scratch storage. No private development launcher is required to use the
distributed desktop application.

Native Windows tests, `tools/rust/Smoke-Windows.ps1` and the actual Python GUI
smoke are separate execution checks. Cross-compilation and synthetic tests do
not establish game preparation, target-device compatibility or gameplay. Describe
exactly what was tested, and keep real-file results separate from synthetic ones.

Preserve third-party notices. Original contributions use the project's MIT
license; third-party work retains its original license and provenance. Keep
changes focused and include the validation evidence relevant to the behavior.

For bug reports, include the application version, OS/target and a minimal redacted
description. Do not attach game material or secrets. See `SECURITY.md` for
sensitive reports and `PRIVACY.md` for local data handling.
