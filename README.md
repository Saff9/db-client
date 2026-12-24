<p align="center">
  <img src="frontend/public/icon-512.png" alt="QueryForge logo" width="96" />
</p>

<h1 align="center">QueryForge</h1>

<p align="center">
  <a href="https://github.com/Saff9/db-client/actions/workflows/ci.yml"><img src="https://github.com/Saff9/db-client/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/Saff9/db-client/releases/latest"><img src="https://img.shields.io/github/v/release/Saff9/db-client?display_name=tag&sort=semver" alt="Latest release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="License: MIT" /></a>
  <a href="https://github.com/Saff9/db-client/releases/latest"><img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android-5b6ef5" alt="Platforms" /></a>
</p>

<p align="center">
  A fast, local-first database client for <strong>PostgreSQL, MySQL, MariaDB, SQLite, MongoDB, and Redis</strong>.<br />
  One workspace, real async Rust drivers, encrypted credentials, and a VS Code-inspired interface.
</p>

<p align="center">
  Ships as a <strong>Tauri desktop application</strong> with an embedded Rust backend, or as a <strong>single-port self-hosted web server</strong>.
</p>

## Screenshots

<p align="center">
  <img src="docs/screenshot-01.png" alt="QueryForge desktop workspace" width="100%" />
</p>

<p align="center">
  <img src="docs/screenshot-02.png" alt="QueryForge explorer, editor, and results" width="100%" />
</p>

## Features

- **Real database connections** — no mocks or placeholders; native async Rust drivers for all six supported engines
- **Paste-and-parse connection URLs** — paste `postgres://`, `postgresql://`, `mysql://`, `mariadb://`, `sqlite://`, `mongodb://`, `mongodb+srv://`, `redis://`, or `rediss://` to auto-detect the driver and populate the form, including SSL/TLS flags
- **VS Code-style workspace** — draggable, persistent sidebar and editor/results splitters, collapsible sidebar, Results/Output panel switcher, and timestamped query output log
- **Monaco SQL / JSON editor** — syntax-aware editing, configurable font size, word wrap, minimap, and 7 polished themes (including Vercel and Linear dark)
- **Schema explorer** — browse schemas/databases, tables/collections, preview rows, and inspect column structure
- **Query workflow** — tabbed editor, result grid and JSON view, sorting/filtering, query history, and CSV / JSON / SQL export plus CSV / JSON import for SQL databases
- **Encrypted credentials** — passwords and connection URIs encrypted at rest with AES-256-GCM; secrets never returned to the frontend or written to logs
- **Command palette and shortcuts** — `Ctrl/Cmd+K` palette, `Ctrl/Cmd+Enter` run, `Ctrl/Cmd+B` toggle sidebar, `Ctrl/Cmd+Shift+L` cycle themes

## Supported databases

| Database | Connect | Query | Schema browse | Table preview | Driver |
| :--- | :---: | :--- | :--- | :--- | :--- |
| PostgreSQL | ✅ | SQL | ✅ | ✅ | `sqlx` + rustls |
| MySQL | ✅ | SQL | ✅ | ✅ | `sqlx` + rustls |
| MariaDB | ✅ | SQL | ✅ | ✅ | `sqlx` (MySQL protocol) |
| SQLite | ✅ | SQL | ✅ | ✅ | `sqlx` (file / `:memory:`) |
| MongoDB | ✅ | JSON commands | ✅ databases / collections | ✅ find / aggregate | `mongodb` |
| Redis | ✅ | Redis commands | ✅ key scan | ✅ key preview | `redis` |

## Install

Download the latest release for your platform from **[GitHub Releases](https://github.com/Saff9/db-client/releases/latest)**.

| Platform | Recommended | Alternative |
| :--- | :--- | :--- |
| Windows | `.msi` installer | `.exe` NSIS installer |
| macOS | `.dmg` | `.app.tar.gz` |
| Linux | `.deb` (Debian/Ubuntu) | `.AppImage`, `.rpm` |
| Android | `.apk` (debug-signed, sideload) | Build from source with your own key |

Verify downloads with the `SHA256SUMS.txt` asset attached to each release. Desktop builds are currently unsigned; see [docs/SIGNING.md](docs/SIGNING.md) for code-signing setup. The Android APK connects to a self-hosted `qf-server` and does not embed the desktop sidecar — see [docs/ANDROID.md](docs/ANDROID.md).

## Web / Self-hosting

The Rust server serves both the API and the built frontend on a single port.

**Local:**

```bash
cargo run -p qf-server
# http://127.0.0.1:8787
```

**Docker:**

```bash
docker build -t queryforge .
docker run --rm -p 8787:8787 -v queryforge-data:/root/.local/share/queryforge queryforge
# http://localhost:8787
```

**Docker Compose:**

```bash
docker compose up --build
# http://localhost:8787
```

Suitable hosting targets include a local machine, a private LAN, a VPS behind Caddy/Nginx with HTTPS, or any Docker-capable PaaS.

> **Security:** QueryForge is a privileged database client. Do **not** expose it publicly without protection. For remote access, place it behind HTTPS and authentication (VPN, Tailscale, SSO/reverse-proxy auth, or an IP allowlist). Credentials are encrypted at rest locally, but the running application itself grants database access.

## Quick start (development)

**Prerequisites:** stable Rust + Cargo, Node.js 18+, npm, and a database to connect to (or a local SQLite file).

```bash
# 1. Install frontend dependencies
cd frontend && npm install && cd ..

# 2. Start the API server (http://127.0.0.1:8787)
cargo run -p qf-server

# 3. In a second terminal, start the Vite dev server
cd frontend && npm run dev
# http://localhost:5173 — /api is proxied to the Rust server
```

To produce a production frontend build:

```bash
npm --prefix frontend run build
# served by qf-server from frontend/dist by default
```

### Desktop (Tauri)

Packaged desktop builds bundle `qf-server` as a managed sidecar, so no separate backend process is required.

```bash
# Rebuild the embedded server sidecar after Rust changes
node scripts/build-sidecar.mjs

# Run from apps/desktop/src-tauri
cd apps/desktop/src-tauri
npm --prefix ../../../frontend exec -- tauri dev
npm --prefix ../../../frontend exec -- tauri build
```

`apps/desktop/src-tauri` is an independent Cargo workspace to avoid conflicts with the root workspace. Packaging requires platform toolchains (Xcode on macOS, WebView2/MSVC on Windows, `webkit2gtk` on Linux).

## Usage notes

**Paste a connection URL** into the New Connection form to auto-fill driver, host, port, credentials, and database. SSL is detected from `rediss://`, `sslmode=require`, or `tls=true`.

**MongoDB** queries use JSON commands in the editor:

```json
{ "db": "mydb", "collection": "users", "op": "find", "filter": { "active": true }, "limit": 50 }
```

Supported ops: `find`, `aggregate`, `insertOne`, `updateMany`, `deleteMany`, plus `show dbs` and `show collections <db>`.

**Redis** accepts native commands directly:

```text
PING
SET mykey "hello"
GET mykey
HGETALL myhash
```

## Configuration

| Variable | Description | Default |
| :--- | :--- | :--- |
| `PORT` | HTTP server port | `8787` |
| `QUERYFORGE_DATA_DIR` | Data directory for connections, encrypted master key, and history | OS app data dir |
| `QF_STATIC_DIR` | Static frontend directory served by `qf-server` | `frontend/dist` |

For mobile/self-hosted builds, the API base URL can be overridden in **Settings → API address** (stored locally as `qf.api.base`) or at build time with `VITE_QF_API_BASE`.

## Architecture

```text
queryforge/
  crates/
    qf-core/        # shared models, errors, AES-256-GCM crypto, sessions
    qf-drivers/     # DatabaseDriver trait + six real driver implementations
  apps/
    server/         # Axum API server; serves the built frontend in production
    desktop/        # Tauri v2 desktop/mobile shell and sidecar lifecycle
  frontend/         # React + Vite + TypeScript + Monaco UI
  docs/             # architecture, security, signing, Android, and roadmap notes
```

- **Security model:** the Rust backend owns all connections and credentials; the frontend never receives stored passwords or URIs. A local master key with restrictive file permissions encrypts saved secrets, and URL errors are redacted before logging.
- **Performance:** Tokio async runtime, `sqlx` connection pooling, query/preview row limits, lazy-loaded Monaco editor, and a trimmed release profile. No Electron.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Security](docs/SECURITY.md)
- [Android / APK](docs/ANDROID.md)
- [Signing](docs/SIGNING.md)
- [Maintainability](docs/MAINTAINABILITY.md)
- [Roadmap](docs/ROADMAP.md)

## Testing

```bash
cargo test --workspace
npm --prefix frontend run build
```

## Contributing

Issues and pull requests are welcome. Please keep changes focused, run the checks above before opening a PR, and do not commit credentials or secrets.

## License

[MIT](LICENSE) — see the [LICENSE](LICENSE) file for details.
