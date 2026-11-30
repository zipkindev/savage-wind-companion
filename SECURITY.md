# Security reports

Use GitHub's private vulnerability reporting option in the repository's Security
tab when it is available. If no private channel is configured, open an issue
requesting a private reporting channel without publishing exploit details,
credentials, game data or personal diagnostics. Do not send keys or saves.

Companion validates release hashes, package inventories and upstream game
release signatures where published. Companion's own releases use GitHub's
published SHA-256 over HTTPS; they are not independently signed. A checksum does
not protect against a compromised publisher or update service. Use only the
project's releases or an explicitly trusted custom feed.

Updates require user action. A complete verified package is staged before an
in-app restart confirmation. Local game inputs, saves and settings are not update
payload files, and the previous launcher is retained for recovery. Report any
case where malformed input, an unsafe path or cancellation violates these rules.
