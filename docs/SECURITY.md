# Security Notes

## Credential handling
- Database passwords and URI secrets are stored encrypted at rest in `connections.json`.
- Encryption: AES-256-GCM with a random 256-bit master key.
- Master key is generated on first run and stored at `<data_dir>/.master.key` (0600 on Unix).
- The API never returns secret fields; it returns `hasUri`/metadata only.

## Recommendations for production hardening
- Replace local master key file with OS keychain integration (macOS Keychain, Windows Credential Manager, Linux libsecret).
- Bind the local server to `127.0.0.1` only for desktop mode.
- Add per-workspace user auth when exposing over a network.
- Add TLS for remote deployments and optional mutual TLS for DB connections.
- Implement full SSH tunnel support with host-key verification.
- Add audit logging (without secrets) and configurable log redaction.
- Use prepared/parameterized queries for all structured data-edit operations.
- Add rate limiting and request size limits for the API.
- Sign desktop binaries/installers (Apple notarization, Windows code signing, Linux package signatures).

Security hardening work is tracked in [`ROADMAP.md`](ROADMAP.md) under Phase 1 and Phase 5.
