# QueryForge

**QueryForge** is a fast, secure, cross-platform database client built with a Rust core and a modern React UI. It supports **PostgreSQL, MySQL, MariaDB, SQLite, MongoDB, and Redis** from a single workspace.

> Status: MVP foundation (working core + real connections + production-minded architecture). Built for local-first use, with a web preview mode and a Tauri desktop shell.

## Install (Desktop)

Download the latest ready-to-install desktop build from the GitHub Releases page:

**https://github.com/Saff9/db-client/releases/latest**

Pick the file for your OS:

- **Windows:** `.msi` or `.exe`
- **macOS:** `.dmg` or `.app.tar.gz`
- **Linux:** `.deb`, `.rpm`, or `.AppImage`
- **Android:** `.apk` (debug-signed for sideloading; connects to a self-hosted server). See [docs/ANDROID.md](docs/ANDROID.md).

Release assets are unsigned until signing secrets are configured. New tags are
signed automatically once the certificates are added in GitHub Actions secrets;
see [docs/SIGNING.md](docs/SIGNING.md) for the exact setup. Check release notes
and `SHA256SUMS.txt` before installing.

## Web / Self-host

QueryForge can also run as a **self-hosted web app**. The Rust server serves both the API and the built frontend on one port.

### Easiest (local)
```bash
cargo run -p qf-server
# open http://127.0.0.1:8787
```

### Docker (recommended for self-hosting)
```bash
docker build -t queryforge .
docker run --rm -p 8787:8787 -v queryforge-data:/root/.local/share/queryforge queryforge
# open http://localhost:8787
```

Or with Docker Compose:
```bash
docker compose up --build
# open http://localhost:8787
```

### Where to host (web)
- **Local machine / LAN**: easiest and safest for database tools.
- **VPS** (Hetzner/DigitalOcean/etc.) with Docker + reverse proxy (Caddy/Nginx) + HTTPS.
- **PaaS** that supports Docker (Fly.io, Railway, Render, etc.).

**Security note (important):** QueryForge is a database client. Do **not** expose it publicly without protection. If you host it on the web, put it behind HTTPS and authentication (VPN, Tailscale, SSO/reverse-proxy auth, or IP allowlist). Credentials are encrypted at rest locally, but the app itself should be treated as privileged admin access.

## Highlights

- **Real database connections** (no mock data) via async Rust drivers
- **Paste-and-parse connection URLs** (`postgres://`, `mysql://`, `mariadb://`, `sqlite://`, `mongodb://`, `mongodb+srv://`, `redis://`, `rediss://`) to auto-fill the connection form
- **Dark-first premium UI** inspired by Linear / VS Code / TablePlus, with 7 themes, official database brand icons, draggable/resizable workspace panels (sidebar + editor/results), output panel, and tab actions
- **Secure credential storage**: passwords/URIs encrypted at rest locally (AES-256-GCM master key in app data dir)
- **SQL + NoSQL editor**: Monaco-based editor, query execution, results grid, history
- **Schema explorer**: browse schemas/databases, tables/collections, preview data, inspect structure
- **Data tools**: export results to CSV/JSON/SQL, import CSV/JSON into SQL tables (MVP)
- **Modular driver architecture**: add new databases by implementing the `DatabaseDriver` trait
- **Cross-platform desktop setup**: Tauri v2 shell (macOS/Windows/Linux packaging config)

## Supported databases (MVP)

| Database   | Connect | Query | Schema browse | Table preview | Notes |
|------------|---------|-------|---------------|---------------|-------|
| PostgreSQL | ✅ | ✅ SQL | ✅ | ✅ | sqlx + rustls |
| MySQL      | ✅ | ✅ SQL | ✅ | ✅ | sqlx + rustls |
| MariaDB    | ✅ | ✅ SQL | ✅ | ✅ | mysql protocol via sqlx |
| SQLite     | ✅ | ✅ SQL | ✅ | ✅ | local file / :memory: |
| MongoDB    | ✅ | ✅ JSON commands | ✅ dbs/collections | ✅ sample/find | JSON query format |
| Redis      | ✅ | ✅ commands | ✅ key scan | ✅ key preview | command-style queries |

## Architecture

```
queryforge/
  crates/
    qf-core/        # shared models, errors, crypto, sessions
    qf-drivers/     # driver trait + postgres/mysql/sqlite/mongo/redis implementations
  apps/
    server/         # Axum API server (local backend, serves frontend in prod)
    desktop/        # Tauri v2 desktop shell
  frontend/         # React + Vite + Monaco UI
  docs/             # architecture & security notes
```

### Security model

- The **Rust backend** owns all database connections and credentials. The frontend never receives stored passwords.
- Connection secrets are **encrypted at rest** using AES-256-GCM with a local master key stored in the app data directory (`~/.local/share/queryforge/.master.key` on Linux) with restrictive permissions.
- The API binds to `0.0.0.0` in server mode for the web preview; for desktop/local use prefer `127.0.0.1` (configurable via `PORT`/deployment). 
- SQL table preview uses conservative identifier validation and filter sanitization; query execution is explicit user-driven (like any DB client).
- No plaintext passwords in logs (connection URL errors are redacted).

### Performance choices

- Rust + Tokio async runtime for low-overhead concurrency
- Connection pooling via `sqlx` (SQL drivers)
- Lightweight React UI (no heavy state framework), virtual-friendly table rendering structure
- Pagination/limits on query and preview results (`LIMIT`/caps) to protect memory
- Minimal dependencies; no Electron

## Quick start (development)

### Prerequisites
- Rust (stable) + Cargo
- Node.js 18+ and pnpm (or npm)
- A running database to connect to (or a local SQLite file)

### 1) Run the backend

```bash
cd /path/to/queryforge
cargo run -p qf-server
```

The API server starts on `http://127.0.0.1:8787` (default).

### 2) Run the frontend

```bash
cd frontend
pnpm install
pnpm dev
```

Open `http://localhost:5173`. Vite proxies `/api` to the Rust server.

### 3) Build production frontend

```bash
cd frontend
pnpm install
pnpm build
```

Then run `qf-server` and set `QF_STATIC_DIR` if needed; it serves `frontend/dist` by default.

## Desktop (Tauri) - setup

The Tauri shell is scaffolded in `apps/desktop/src-tauri`. Packaged builds bundle
`qf-server` as a sidecar, so the installed app does not need a separately running
backend.

```bash
# install deps once (includes the prebuilt Tauri CLI)
cd frontend && npm install && cd ..

# build the embedded server sidecar (run after Rust changes)
node scripts/build-sidecar.mjs

# dev (runs frontend dev server)
cd apps/desktop/src-tauri
npm --prefix ../../../frontend exec -- tauri dev

# build
npm --prefix ../../../frontend exec -- tauri build
```

`apps/desktop/src-tauri` is an independent Cargo workspace, so Cargo commands run
from that directory no longer conflict with the root workspace. You can still use
`cargo tauri dev/build` if you prefer installing `tauri-cli` with Cargo.

Path note: Tauri runs the `beforeDevCommand`/`beforeBuildCommand` hooks from
`apps/desktop`, so they use `../../frontend`. `frontendDist` is resolved from
`src-tauri`, so it uses `../../../frontend/dist`. The outer `tauri` command above
is launched from `src-tauri`, hence its `../../../frontend` npm prefix.

> Note: Packaging requires platform toolchains (Xcode on macOS, WebView2/MSVC on Windows, webkit2gtk on Linux). In CI, build per-platform.

## MongoDB query format (MVP)

MongoDB queries use JSON commands in the editor:

```json
{ "db": "mydb", "collection": "users", "op": "find", "filter": {"active": true}, "limit": 50 }
```

Supported ops: `find`, `aggregate`, `insertOne`, `updateMany`, `deleteMany`. Also supports `show dbs` and `show collections <db>`.

## Redis query format

Use Redis commands directly, e.g.:

```
PING
SET mykey "hello"
GET mykey
HGETALL myhash
```

## Configuration

- `PORT` - server port (default `8787`)
- `QUERYFORGE_DATA_DIR` - override local data directory (connections, encrypted key, history)
- `QF_STATIC_DIR` - override static frontend directory for the server

## Testing

```bash
# Rust tests
cargo test

# Frontend typecheck/build
cd frontend && pnpm build
```

## Roadmap / upcoming work

The full plan is documented in [`docs/ROADMAP.md`](docs/ROADMAP.md). It tracks implemented MVP features, partially implemented areas, and upcoming releases.

Highlights:

- Full SSH tunneling and TLS certificate management
- Query cancellation, streaming results, and virtualized grids
- Live schema-aware autocomplete and SQL formatting
- Visual table/document/key editors with safe commits
- OS keychain integration and stronger audit controls
- Encrypted workspaces, team sharing, and role-based access
- More database drivers, plus signed cross-platform installers once certificates are configured

## License

MIT (see LICENSE).

## Verified in this environment

- Rust `qf-core` tests: passing
- Rust workspace/server check: passing
- React + Vite production build: passing
- SQLite real-driver integration test: passing
- End-to-end HTTP smoke script: `scripts/smoke-test.sh`

## Project status note

This repository is a serious, working MVP foundation with real DB drivers, encrypted secret storage, a production API server, a polished UI, tests, docs, and packaging setup. It is not yet a final commercial release; features explicitly listed as roadmap (SSH tunnels end-to-end, live-schema-aware autocomplete, virtualized streaming grids, keychain master key) are intentionally documented as next steps rather than faked. Signing and notarization automation is wired into the release workflow and activates when the certificates in [`docs/SIGNING.md`](docs/SIGNING.md) are provided.
