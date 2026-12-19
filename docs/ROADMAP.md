# QueryForge Roadmap

This document records the features that are **implemented**, **partially implemented**, or **upcoming**. Anything listed as upcoming is intentionally not faked in the UI.

## Current MVP

Implemented and verified in this repository:

- Rust core with typed models, errors, sessions, and AES-256-GCM secret encryption
- Real database connections for PostgreSQL, MySQL, MariaDB, SQLite, MongoDB, and Redis
- Connection create/edit/delete/test/save flow
- Encrypted credential storage; passwords and URIs are not returned to the browser
- Axum local API server with CORS, logging, and local JSON persistence
- React/Vite UI with dark-first Linear/VS Code-inspired styling
- Monaco SQL/JSON editor with query execution and results grid
- Schema/database explorer with table/collection preview and structure view
- Query history
- CSV/JSON/SQL export and CSV/JSON import for SQL databases
- Command palette and keyboard shortcuts, plus an in-app shortcuts reference
- Connection status pill, transient toasts, and searchable query history
- Sortable/filterable result grid with a JSON view for document-style results
- Tauri v2 desktop shell with the Rust API server bundled and started as a managed sidecar
- Rust tests, SQLite integration tests, CI workflow, smoke test script

## Partially implemented

These areas have foundations but are not production-complete yet:

| Area | Current state | Remaining work |
|---|---|---|
| SSH tunneling | Fields modeled in connection profile and request payloads | Full tunnel lifecycle, host-key verification, key/passphrase support, and per-connection routing |
| TLS configuration | Basic SSL boolean and URL mode handling | CA/cert/key UI, mutual TLS, verification controls, per-driver behavior |
| Desktop packaging | Tauri shell embeds the Rust server as a managed sidecar; installers are published automatically | Supply valid signing certificates to activate the configured signing/notarization steps |
| Table editing | Query-driven insert/update/delete through editor and import | Visual row editor with safe prepared-statement commits and dirty-cell validation |
| Autocomplete | Monaco baseline language support | Live schema-aware completions from backend metadata |
| Large results | Result limits and pagination on preview | Streaming rows, cancellation, and virtualized grid rendering |
| Import | CSV/JSON to SQL tables | Mongo/Redis import, batch transactions, dry run, column mapping, error rows |

## Upcoming releases

### Phase 1 — Production hardening

- Full SSH tunnel support with host-key verification
- TLS certificate management UI and mutual TLS support
- Query cancellation and timeout controls
- Streaming result sets and virtualized data grid for millions of rows
- Live schema-aware SQL autocomplete and signature help
- Safer structured CRUD with prepared/parameterized statements
- OS keychain integration for the master secret:
  - macOS Keychain
  - Windows Credential Manager
  - Linux libsecret
- Replace local master-key file usage as the default on desktop
- Better error redaction and secret-safe audit logging
- Request size limits, rate limiting, and stricter local bind defaults

### Phase 2 — Advanced data tooling

- Visual table editor with inline row add/edit/delete
- Primary-key-aware row updates and conflict detection
- ERD/visual schema relationships view
- DDL editor and migration helpers
- Query formatter per SQL dialect
- Execution plans where supported
- Saved queries, favorites, snippets, and workspace templates
- Import/export wizard with column mapping and preview
- MongoDB and Redis visual editors for documents/keys
- Batch import with transactions and per-row error reporting

### Phase 3 — Collaboration and workspaces

- Encrypted workspace files and portable profiles
- Team sharing with role-based access
- Optional multi-user server mode with authentication
- Audit trails for query execution and schema changes
- Plugin architecture for external drivers and themes

### Phase 4 — Additional databases

Planned drivers, added by implementing `DatabaseDriver` and registering them in `DriverRegistry`:

- ClickHouse
- Microsoft SQL Server
- Oracle
- Cassandra / ScyllaDB
- DuckDB
- Elasticsearch/OpenSearch
- Snowflake
- BigQuery

### Phase 5 — Distribution

- GitHub Release workflow for Windows, macOS, and Linux installers (done)
- Signing/notarization steps wired into the release workflow; activated by the certificates documented in `docs/SIGNING.md`
- macOS Apple Silicon and Intel DMG builds with signing and notarization
- Windows MSI/EXE installers with code signing
- Linux AppImage, DEB, and RPM packages
- Auto-update support with signed updater artifacts
- Bundle the local Rust server with the Tauri desktop app as a managed sidecar (done)

## Explicit non-goals for MVP

The following were deliberately left out of the first working release:

- Mock database connections or fake query results
- Exposing stored database credentials to browser JavaScript
- Full visual editing with implicit writes
- Presenting unsigned installers as production-ready without disclosure
- Unbounded query results that can exhaust memory
- Placeholder buttons without real backend behavior

## Related documents

- `README.md` — setup, architecture overview, supported databases
- `docs/ARCHITECTURE.md` — component design and data flow
- `docs/SECURITY.md` — credential handling and hardening recommendations
- `docs/SIGNING.md` — code signing and notarization setup
