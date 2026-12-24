# QueryForge desktop + mobile release

Downloadable builds of QueryForge for Windows, macOS, Linux, and Android.

## What's new in v2.0.1

- **Fixed VS Code-style workspace layout**: the sidebar, sidebar resize splitter, and main editor/results area now align correctly side by side (previously the main workspace wrapped into the sidebar column, leaving the app stuck on the left). Both splitters are draggable with pointer capture-safe handling, saved widths/ratios, hover grip indicators, and proper collapse behavior.
- **Responsive sidebar defaults**: on narrow windows the sidebar starts collapsed as an overlay drawer instead of covering the workspace on launch.

## What's new in v2.0.0

- **Paste-and-parse database URLs**: paste a `postgres://`, `postgresql://`, `mysql://`, `mariadb://`, `mongodb://`, `mongodb+srv://`, `redis://`, `rediss://`, or `sqlite://` URL into the connection form to auto-detect the driver and fill host, port, username, password, and database. The full URL is stored encrypted and used for the connection.
- **Correct official brand icons**: replaced incorrect icons with official SVG brand marks (green MongoDB leaf, MySQL dolphin, MariaDB, PostgreSQL elephant, SQLite, Redis).
- **Polished home screen**: scroll-safe, responsive welcome layout with clean feature cards and no clipping on small screens or mobile.
- **Driver fixes**: SQLite pasted URIs now create missing files, SSL/TLS flags are detected from pasted URLs, and MySQL 8.4 `information_schema` schema/table/column discovery works correctly.
- **Android APK build**: CI builds a sideloadable debug-signed APK with a universal arm64 + x86_64 bundle, attached to this release with checksums.
- **VS Code-style workspace controls**: draggable sidebar and editor/results splitters with saved layout, a Results/Output panel switcher, and a query Output log (success/error/timestamped) with command-palette actions to show panels or reset layout.
- **Tab management improvements**: move the active tab left/right from the command palette.
- **7 polished themes** including Vercel/Linear clean dark, theme picker, and `Ctrl/Cmd+Shift+L` cycle.
- **Editor settings**: font size, word wrap, minimap, plus command palette actions.
- **Mobile/APK support (self-hosted backend)**: Android builds embed a default API address and allow setting the API address in Settings. The APK connects to your own `qf-server`; it does not bundle the desktop sidecar.
- **Quality pass**: expanded Rust tests for MongoDB URI/database resolution, authorization error detection, and BSON→JSON conversion; frontend production build and workspace tests validated.

## Previous fixes included

- Fixed **Schema load error: Request failed (422)** caused by session/schema request field naming mismatch.
- Fixed **MongoDB connection compatibility** for older managed MongoDB servers (wire version 6 / MongoDB 3.6+).
- Fixed managed MongoDB schema listing by resolving the configured/default database instead of relying on `admin` list permissions.
- Official database brand icons, responsive UI, reduced memory/startup footprint.

## Downloads

| Platform | Recommended | Alternative |
|---|---|---|
| Windows | `.msi` installer | `.exe` NSIS installer |
| macOS | `.dmg` | `.app.tar.gz` |
| Linux | `.deb` (Debian/Ubuntu) | `.AppImage`, `.rpm` |
| Android | `.apk` (debug-signed, sideload) | Build from source with your own signing key |

Download the file for your platform from the **Assets** section below. Verify it with `SHA256SUMS.txt` if you want to check integrity.

## Android / self-hosted web

The APK talks to a self-hosted QueryForge server (`cargo run -p qf-server`, or the Docker image) on one port. Set the API address in **Settings → API address** to a reachable URL such as `https://db.example.com/api` before use. Never expose an unauthenticated server to the public internet; place it behind HTTPS and authentication/VPN.

See `docs/ANDROID.md` in the repository for details.

## What is included

- PostgreSQL, MySQL, MariaDB, SQLite, MongoDB, and Redis drivers (real connections)
- Encrypted local credential storage (AES-256-GCM)
- Schema explorer, SQL/NoSQL editor, query history, and results grid
- CSV / JSON / SQL export and CSV / JSON import for SQL databases
- Dark-first UI with multiple themes, command palette, and keyboard shortcuts
- Desktop: embedded Rust API server started automatically by the app

## Signing

Desktop signing status is listed below. Unsigned desktop builds can trigger operating-system warnings; only install if you trust this repository and its source code. Invalid signing secrets are ignored and produce unsigned artifacts. The Android APK is built with the Android debug key for sideloading, not Play Store publishing.
