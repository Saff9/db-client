# Maintainability Guide

This document describes the conventions that keep QueryForge scalable as features/drivers are added.

## Principles

- **Modular drivers**: add databases by implementing `DatabaseDriver` and registering it in `DriverRegistry` (no route/UI rewrites).
- **Thin routes, thick services**: HTTP handlers validate/translate; business logic lives in core/driver/storage layers.
- **Typed boundaries**: shared request/response models live in `crates/qf-core`.
- **Secure by default**: secrets never leave the backend; never log passwords/URIs/tokens.
- **Small, testable units**: prefer focused helpers and integration tests.

## Backend layout

```
apps/server/src/
  main.rs      # bootstrap/config only
  state.rs     # dependency container (registry/sessions/storage/handles)
  storage.rs   # encrypted local persistence
  routes.rs    # API router + handlers (split by domain when it grows)
crates/
  qf-core/     # models, crypto, errors, sessions
  qf-drivers/  # driver trait + DB implementations
```

When `routes.rs` grows, split into `routes/mod.rs` + domain modules (`connections.rs`, `query.rs`, `schema.rs`, `data.rs`) without changing the API contract.

## Frontend layout (target)

```
frontend/src/
  App.tsx            # composition/root (keep shrinking)
  lib/api.ts         # typed API client
  lib/types.ts       # UI types
  components/        # feature components (connections/explorer/editor/results)
  hooks/             # data/state hooks
  styles/index.css
```

`App.tsx` is currently monolithic; new work should extract feature components/hooks rather than adding more inline state.

## Adding a database driver

1. Add a `DriverKind` variant in `crates/qf-core/src/models.rs`.
2. Implement `DatabaseDriver` in `crates/qf-drivers/src/<name>_driver.rs`.
3. Register it in `crates/qf-drivers/src/registry.rs`.
4. Add driver metadata in `apps/server/src/routes.rs` (`driver_meta` / `/api/drivers`).
5. Add frontend driver option + default query template.
6. Add tests and README notes.

## Quality gates

- `cargo fmt --all`
- `cargo test --workspace`
- `cd frontend && pnpm build`
- `./scripts/smoke-test.sh` (end-to-end API sanity)

## Safety rules

- Never return secrets from API responses.
- Never log credentials.
- Enforce query/result limits and timeouts; add cancellation for long-running queries.
- Validate identifiers and reject dangerous filter tokens.
- Keep on-disk storage format versioned/migratable.
