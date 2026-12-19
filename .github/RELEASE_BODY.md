# QueryForge desktop release

First downloadable desktop build of QueryForge. Installers are generated automatically from this tag for Windows, macOS, and Linux.

## Downloads

| Platform | Recommended | Alternative |
|---|---|---|
| Windows | `.msi` installer | `.exe` NSIS installer |
| macOS | `.dmg` | `.app.tar.gz` |
| Linux | `.deb` (Debian/Ubuntu) | `.AppImage`, `.rpm` |

Download the file for your platform from the **Assets** section below. Verify it with `SHA256SUMS.txt` if you want to check integrity.

## What is included

- PostgreSQL, MySQL, MariaDB, SQLite, MongoDB, and Redis drivers
- Encrypted local credential storage (AES-256-GCM)
- Schema explorer, SQL/NoSQL editor, query history, and results grid
- CSV / JSON / SQL export and CSV / JSON import for SQL databases
- Dark-first UI with light theme, command palette, and keyboard shortcuts
- Sortable/filterable results and a JSON result view
- Embedded Rust API server started automatically by the desktop app (no separate backend to run)
- Fixed Windows packaging: the server sidecar is staged under Tauri's exact target-triple filename before bundling

## Signing

The exact signing status of this release is listed below. Unsigned builds can
trigger operating-system warnings; only install if you trust this repository and
its source code. The release workflow signs automatically when certificates are
configured in GitHub Actions secrets, as documented in [docs/SIGNING.md](../docs/SIGNING.md).

## Known limitations

The desktop app bundles both the web frontend and the Rust `qf-server` connection engine. Remaining planned work is listed in [docs/ROADMAP.md](../docs/ROADMAP.md).

## Source and docs

- Repository: https://github.com/Saff9/db-client
- Setup and usage: [README.md](../README.md)
- Architecture: [docs/ARCHITECTURE.md](../docs/ARCHITECTURE.md)
- Security notes: [docs/SECURITY.md](../docs/SECURITY.md)
- Signing setup: [docs/SIGNING.md](../docs/SIGNING.md)
- Roadmap: [docs/ROADMAP.md](../docs/ROADMAP.md)
