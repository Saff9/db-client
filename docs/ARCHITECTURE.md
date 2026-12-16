# QueryForge Architecture

## Goals
- Fast startup and low overhead (Rust core, lightweight UI)
- Real database connectivity with a safe local-first model
- Modular driver system for easy extension
- Clear separation between UI and privileged data access

## Components

### 1. `qf-core` (Rust)
Shared domain layer:
- **models**: connection profiles, sessions, query results, schema/table metadata
- **crypto**: AES-256-GCM encryption for secrets at rest, master-key management
- **session**: in-memory session registry (metadata)
- **error**: typed errors mapped to safe API responses

### 2. `qf-drivers` (Rust)
Driver layer:
- `DatabaseDriver` trait defines the contract (test/connect/disconnect/query/schema/tables/describe/preview)
- `SqlDriver` implements Postgres/MySQL/MariaDB/SQLite via `sqlx` (async, pooled)
- `MongoDriver` implements MongoDB via official `mongodb` crate
- `RedisDriver` implements Redis via `redis` crate (multiplexed async connection)
- `DriverRegistry` resolves driver by kind

To add a new database:
1. Implement `DatabaseDriver` in a new module.
2. Register it in `DriverRegistry::new()`.
3. Add the driver kind to `DriverKind` enum and frontend options.

### 3. `qf-server` (Rust / Axum)
Local API server:
- Exposes REST endpoints under `/api/*`
- Holds AppState (registry, sessions, storage, crypto, live handles)
- Serves the built frontend static files for production/web-preview mode
- Stores connections/history in local data dir (encrypted secrets)

### 4. Frontend (React + Vite + Monaco)
- Connection manager (create/test/save/edit/delete)
- Schema explorer (schemas/dbs -> tables/collections -> preview/structure)
- Monaco query editor with SQL/JSON/plaintext modes
- Results grid, export (CSV/JSON/SQL), history
- Command palette and keyboard shortcuts

### 5. Desktop (Tauri v2)
- Native window shell loading the frontend
- Intended production model: bundle/start the local Rust server (sidecar) and point the webview to localhost
- Keeps DB credentials out of browser-accessible remote contexts

## Data flow

UI -> `/api` -> Axum route -> DriverRegistry -> Driver -> Database
                      \-> Storage (encrypted) for profiles/history

## Security notes
- Secrets encrypted at rest with AES-256-GCM.
- Master key file permissions set to 0600 on Unix.
- Passwords are not returned by connection list/get endpoints.
- Error redaction avoids leaking credentials in connection strings.
- Import/preview includes basic identifier/filter validation.

## Performance notes
- SQL pools capped (max 5 connections per session handle).
- Query/preview limits cap result size returned to UI.
- Async I/O throughout (Tokio).
- Frontend uses simple, lightweight components; Monaco loaded on demand by component.

## Known MVP limitations
- SSH tunneling fields are modeled but tunnel establishment is not fully wired yet.
- Table editing is query-driven (no full visual row-edit commit UI yet).
- Large result sets are capped (not yet virtualized/streamed).
- Autocomplete is Monaco baseline (not live schema-aware yet).
- Desktop bundling uses a shell; production should run server as sidecar/embedded service.

See [`ROADMAP.md`](ROADMAP.md) for the complete implemented/partial/upcoming feature status and planned release phases.
