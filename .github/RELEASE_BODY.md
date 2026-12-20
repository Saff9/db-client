# QueryForge desktop release

Downloadable desktop build of QueryForge for Windows, macOS, and Linux.

## What's new in this release

- **Official database brand icons** for PostgreSQL, MySQL, MariaDB, SQLite, MongoDB, and Redis across the app (connection list, connection picker, welcome screen).
- **Responsive UI/UX improvements**: mobile-friendly sidebar overlay/toggle, better small-screen layout, collapsible sidebar (`Ctrl/⌘+B`), improved top bar/actions, and cleaner spacing.
- **Query workflow improvements**: configurable row limit (100–5000), improved results toolbar, JSON/grid result view, clearer status/empty states.
- **Polish**: refreshed branding, settings/about panel, and general UX cleanup.

## Previous fixes included

- Fixed **Schema load error: Request failed (422)** caused by session/schema request field naming mismatch.
- Fixed **MongoDB connection compatibility** for older managed MongoDB servers (wire version 6 / MongoDB 3.6+).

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
- Embedded Rust API server started automatically by the desktop app

## Signing

The exact signing status of this release is listed below. Unsigned builds can trigger operating-system warnings; only install if you trust this repository and its source code.
