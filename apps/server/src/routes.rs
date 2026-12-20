use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use qf_core::error::QfError;
use qf_core::models::*;
use serde::Deserialize;
use std::collections::BTreeMap;

/// Build the API router. `main.rs` stays focused on bootstrap/config only.
pub fn api_router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route("/workspace", get(workspace_info))
        .route("/drivers", get(list_drivers))
        .route(
            "/connections",
            get(list_connections).post(upsert_connection),
        )
        .route(
            "/connections/:id",
            get(get_connection).put(update_connection),
        )
        .route("/connections/:id/delete", post(delete_connection))
        .route("/connections/:id/duplicate", post(duplicate_connection))
        .route("/connections/test", post(test_connection))
        .route("/connect", post(connect))
        .route("/disconnect", post(disconnect))
        .route("/sessions", get(list_sessions))
        .route("/query", post(run_query))
        .route("/schemas", post(list_schemas))
        .route("/tables", post(list_tables))
        .route("/describe", post(describe_table))
        .route("/preview", post(preview_table))
        .route("/history", get(list_history))
        .route("/history/clear", post(clear_history))
        .route("/export", post(export_query))
        .route("/import", post(import_data))
}

pub async fn static_handler(uri: axum::http::Uri) -> Response {
    let dir = std::env::var("QF_STATIC_DIR").unwrap_or_else(|_| {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../frontend/dist");
        p.to_string_lossy().to_string()
    });
    let root = std::path::PathBuf::from(&dir);
    let path = uri.path().trim_start_matches('/');
    let candidate = root.join(path);
    let file = if path.is_empty() || !candidate.is_file() {
        root.join("index.html")
    } else {
        candidate
    };
    match tokio::fs::read(&file).await {
        Ok(bytes) => {
            let mime = match file.extension().and_then(|e| e.to_str()).unwrap_or("") {
                "html" => "text/html; charset=utf-8",
                "js" | "mjs" => "application/javascript; charset=utf-8",
                "css" => "text/css; charset=utf-8",
                "svg" => "image/svg+xml",
                "png" => "image/png",
                "json" => "application/json",
                _ => "application/octet-stream",
            };
            (
                StatusCode::OK,
                [(axum::http::header::CONTENT_TYPE, mime)],
                bytes,
            )
                .into_response()
        }
        Err(_) => (
            StatusCode::OK,
            [(axum::http::header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            "QueryForge API is running. Frontend not built yet. Run `npm run build` in frontend/ or set QF_STATIC_DIR.",
        )
            .into_response(),
    }
}

pub async fn health() -> impl IntoResponse {
    Json(serde_json::json!({
        "ok": true,
        "name": "QueryForge",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

pub async fn workspace_info(State(state): State<AppState>) -> impl IntoResponse {
    Json(WorkspaceInfo {
        data_dir: state.storage.data_dir().to_string_lossy().to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

/// Driver metadata endpoint keeps frontend/backend in sync as new drivers are added.
pub async fn list_drivers() -> impl IntoResponse {
    let drivers = vec![
        driver_meta(DriverKind::Postgres),
        driver_meta(DriverKind::Mysql),
        driver_meta(DriverKind::Mariadb),
        driver_meta(DriverKind::Sqlite),
        driver_meta(DriverKind::Mongodb),
        driver_meta(DriverKind::Redis),
    ];
    Json(serde_json::json!({ "drivers": drivers }))
}

fn driver_meta(kind: DriverKind) -> serde_json::Value {
    let (name, default_port, is_sql, supports_schemas, supports_ssl, query_language) = match kind {
        DriverKind::Postgres => ("PostgreSQL", Some(5432), true, true, true, "sql"),
        DriverKind::Mysql => ("MySQL", Some(3306), true, true, true, "sql"),
        DriverKind::Mariadb => ("MariaDB", Some(3306), true, true, true, "sql"),
        DriverKind::Sqlite => ("SQLite", None, true, false, false, "sql"),
        DriverKind::Mongodb => ("MongoDB", Some(27017), false, true, true, "json"),
        DriverKind::Redis => ("Redis", Some(6379), false, false, true, "commands"),
    };
    serde_json::json!({
        "id": kind.as_str(),
        "name": name,
        "defaultPort": default_port,
        "isSql": is_sql,
        "supportsSchemas": supports_schemas,
        "supportsSsl": supports_ssl,
        "queryLanguage": query_language,
    })
}

fn err(e: QfError) -> (StatusCode, Json<qf_core::error::ErrorResponse>) {
    let status = match &e {
        QfError::InvalidInput(_) => StatusCode::BAD_REQUEST,
        QfError::ConnectionNotFound(_) | QfError::SessionNotFound(_) => StatusCode::NOT_FOUND,
        QfError::UnsupportedDriver(_) => StatusCode::BAD_REQUEST,
        QfError::Auth(_) => StatusCode::UNAUTHORIZED,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (status, Json(e.to_response()))
}

// ---------------------------------------------------------------------------
// Connections
// ---------------------------------------------------------------------------

pub async fn list_connections(State(state): State<AppState>) -> Response {
    match state.storage.list_connections() {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(e).into_response(),
    }
}

pub async fn get_connection(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match state.storage.get_connection(&id) {
        Ok(v) => Json(ConnectionProfilePublic::from(&v)).into_response(),
        Err(e) => err(e).into_response(),
    }
}

pub async fn upsert_connection(
    State(state): State<AppState>,
    Json(req): Json<UpsertConnectionRequest>,
) -> Response {
    if req.name.trim().is_empty() {
        return err(QfError::InvalidInput("name is required".into())).into_response();
    }
    if DriverKind::from_str(&req.driver).is_none() {
        return err(QfError::UnsupportedDriver(req.driver.clone())).into_response();
    }
    match state.storage.upsert_connection(req) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(e).into_response(),
    }
}

pub async fn update_connection(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(mut req): Json<UpsertConnectionRequest>,
) -> Response {
    req.id = Some(id);
    upsert_connection(State(state), Json(req)).await
}

pub async fn delete_connection(Path(id): Path<String>, State(state): State<AppState>) -> Response {
    let sessions = state.sessions.list_for_connection(&id);
    let mut handles_to_close = Vec::new();
    {
        let mut handles = state.handles.write();
        for s in &sessions {
            if let Some((_, handle)) = handles.remove(&s.session_id) {
                handles_to_close.push((s.driver.clone(), handle));
            }
        }
    }
    for (driver_kind, handle) in handles_to_close {
        if let Ok(driver) = state.registry.get(&driver_kind) {
            let _ = driver.disconnect(&handle).await;
        }
    }
    for s in &sessions {
        state.sessions.remove(&s.session_id);
    }
    match state.storage.delete_connection(&id) {
        Ok(_) => Json(serde_json::json!({"ok": true})).into_response(),
        Err(e) => err(e).into_response(),
    }
}

/// Duplicate a connection, preserving encrypted secrets via the normal upsert path.
pub async fn duplicate_connection(
    Path(id): Path<String>,
    State(state): State<AppState>,
) -> Response {
    let existing = match state.storage.get_connection(&id) {
        Ok(v) => v,
        Err(e) => return err(e).into_response(),
    };
    let secret = existing.secret.clone().unwrap_or_default();
    let req = UpsertConnectionRequest {
        id: None,
        name: format!("{} (Copy)", existing.name),
        driver: existing.driver.as_str().to_string(),
        host: existing.host.clone(),
        port: existing.port,
        username: existing.username.clone(),
        password: secret.password.clone(),
        database: existing.database.clone(),
        file_path: existing.file_path.clone(),
        uri: secret.uri.clone(),
        ssl: Some(existing.ssl),
        tls: existing.tls.clone(),
        ssh: existing.ssh.clone().map(|mut s| {
            s.password = secret.ssh_password.clone();
            s
        }),
        color: existing.color.clone(),
        read_only: Some(existing.read_only),
    };
    match state.storage.upsert_connection(req) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(e).into_response(),
    }
}

pub async fn test_connection(
    State(state): State<AppState>,
    Json(req): Json<TestConnectionRequest>,
) -> Response {
    let kind = match DriverKind::from_str(&req.driver) {
        Some(k) => k,
        None => return err(QfError::UnsupportedDriver(req.driver.clone())).into_response(),
    };
    let driver = match state.registry.get(&kind) {
        Ok(d) => d,
        Err(e) => return err(e).into_response(),
    };
    match driver.test(&req).await {
        Ok(r) => Json(r).into_response(),
        Err(e) => err(e).into_response(),
    }
}

// ---------------------------------------------------------------------------
// Sessions / query execution
// ---------------------------------------------------------------------------

pub async fn connect(State(state): State<AppState>, Json(req): Json<ConnectRequest>) -> Response {
    let profile = match state.storage.get_connection(&req.connection_id) {
        Ok(p) => p,
        Err(e) => return err(e).into_response(),
    };
    let secret = profile.secret.clone().unwrap_or_default();
    let driver = match state.registry.get(&profile.driver) {
        Ok(d) => d,
        Err(e) => return err(e).into_response(),
    };
    let handle = match driver.connect(&profile, &secret).await {
        Ok(h) => h,
        Err(e) => return err(e).into_response(),
    };
    let session = state.sessions.create(
        profile.id.clone(),
        profile.driver.clone(),
        profile.database.clone(),
    );
    state
        .handles
        .write()
        .insert(session.session_id.clone(), (session.clone(), handle));
    Json(session).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisconnectRequest {
    pub session_id: String,
}

pub async fn disconnect(
    State(state): State<AppState>,
    Json(req): Json<DisconnectRequest>,
) -> Response {
    let entry = { state.handles.write().remove(&req.session_id) };
    if let Some((info, handle)) = entry {
        if let Ok(driver) = state.registry.get(&info.driver) {
            let _ = driver.disconnect(&handle).await;
        }
        state.sessions.remove(&req.session_id);
        Json(serde_json::json!({"ok": true})).into_response()
    } else {
        err(QfError::SessionNotFound(req.session_id)).into_response()
    }
}

pub async fn list_sessions(State(state): State<AppState>) -> Response {
    Json(state.sessions.list()).into_response()
}

fn is_probably_mutating_sql(sql: &str) -> bool {
    let t = sql.trim_start().to_lowercase();
    // Conservative check for read-only mode (SQL drivers). Not a security boundary by itself.
    let mutating_prefixes = [
        "insert", "update", "delete", "drop", "alter", "create", "truncate", "replace", "merge",
        "grant", "revoke", "vacuum", "reindex", "attach", "detach",
    ];
    mutating_prefixes.iter().any(|p| t.starts_with(p))
        || (t.starts_with("with")
            && (t.contains(" insert ") || t.contains(" update ") || t.contains(" delete ")))
}

pub async fn run_query(
    State(state): State<AppState>,
    Json(mut req): Json<QueryRequest>,
) -> Response {
    // Hard cap to protect memory/latency. Clients can request smaller limits.
    req.limit = req.limit.clamp(1, 10_000);

    let (info, handle) = {
        let g = state.handles.read();
        match g.get(&req.session_id).cloned() {
            Some(v) => v,
            None => return err(QfError::SessionNotFound(req.session_id.clone())).into_response(),
        }
    };

    // Enforce read-only mode as a server-side guard (UI also warns).
    if let Ok(profile) = state.storage.get_connection(&info.connection_id) {
        if profile.read_only {
            let blocked = match info.driver {
                DriverKind::Postgres
                | DriverKind::Mysql
                | DriverKind::Mariadb
                | DriverKind::Sqlite => is_probably_mutating_sql(&req.sql),
                DriverKind::Mongodb => {
                    let l = req.sql.to_lowercase();
                    l.contains("\"insert")
                        || l.contains("\"update")
                        || l.contains("\"delete")
                        || l.contains("\"replac")
                }
                DriverKind::Redis => {
                    let cmd = req
                        .sql
                        .trim_start()
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_uppercase();
                    !matches!(
                        cmd.as_str(),
                        "GET"
                            | "MGET"
                            | "HGETALL"
                            | "HGET"
                            | "HMGET"
                            | "LRANGE"
                            | "SMEMBERS"
                            | "ZRANGE"
                            | "ZRANGEBYSCORE"
                            | "SCAN"
                            | "SSCAN"
                            | "HSCAN"
                            | "ZSCAN"
                            | "EXISTS"
                            | "TTL"
                            | "PTTL"
                            | "TYPE"
                            | "KEYS"
                            | "PING"
                            | "ECHO"
                            | "INFO"
                            | "DBSIZE"
                            | "LLEN"
                            | "SCARD"
                            | "ZCARD"
                            | "HLEN"
                            | "STRLEN"
                            | "GETRANGE"
                    )
                }
            };
            if blocked {
                return err(QfError::InvalidInput(
                    "Connection is read-only: mutating query blocked".into(),
                ))
                .into_response();
            }
        }
    }

    let driver = match state.registry.get(&info.driver) {
        Ok(d) => d,
        Err(e) => return err(e).into_response(),
    };
    let result = driver.query(&handle, &req).await;
    let entry = HistoryEntry {
        id: new_id("hist"),
        session_id: Some(req.session_id.clone()),
        connection_id: Some(info.connection_id.clone()),
        driver: Some(info.driver.as_str().to_string()),
        sql: req.sql.clone(),
        success: result.is_ok(),
        execution_ms: result.as_ref().ok().map(|r| r.execution_ms),
        row_count: result.as_ref().ok().map(|r| r.rows.len()),
        error: result.as_ref().err().map(|e| e.to_string()),
        created_at: chrono::Utc::now(),
    };
    let _ = state.storage.append_history(entry);
    match result {
        Ok(r) => Json(r).into_response(),
        Err(e) => err(e).into_response(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaRequest {
    pub session_id: String,
}

pub async fn list_schemas(
    State(state): State<AppState>,
    Json(req): Json<SchemaRequest>,
) -> Response {
    let (info, handle) = {
        let g = state.handles.read();
        match g.get(&req.session_id).cloned() {
            Some(v) => v,
            None => return err(QfError::SessionNotFound(req.session_id.clone())).into_response(),
        }
    };
    let driver = match state.registry.get(&info.driver) {
        Ok(d) => d,
        Err(e) => return err(e).into_response(),
    };
    match driver.list_schemas(&handle).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => {
            // For MongoDB, users on managed/shared clusters often lack listDatabases permission.
            // Fall back to the connection's configured database so browsing still works.
            if info.driver == qf_core::models::DriverKind::Mongodb {
                if let Ok(conns) = state.storage.list_connections() {
                    if let Some(conn) = conns.into_iter().find(|c| c.id == info.connection_id) {
                        if let Some(db) = conn.database.clone().filter(|s| !s.trim().is_empty()) {
                            return Json(vec![qf_core::models::SchemaInfo { name: db }]).into_response();
                        }
                        // No configured DB: return a clear actionable error instead of raw admin command failure.
                        return err(QfError::InvalidInput(
                            "MongoDB user is not authorized to list databases. Set a default Database in the connection (e.g. the db name from your URI/hosting panel), then reconnect.".into(),
                        ))
                        .into_response();
                    }
                }
            }
            err(e).into_response()
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TablesRequest {
    pub session_id: String,
    pub schema: Option<String>,
}

pub async fn list_tables(
    State(state): State<AppState>,
    Json(req): Json<TablesRequest>,
) -> Response {
    let (info, handle) = {
        let g = state.handles.read();
        match g.get(&req.session_id).cloned() {
            Some(v) => v,
            None => return err(QfError::SessionNotFound(req.session_id.clone())).into_response(),
        }
    };
    let driver = match state.registry.get(&info.driver) {
        Ok(d) => d,
        Err(e) => return err(e).into_response(),
    };
    match driver.list_tables(&handle, req.schema.as_deref()).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(e).into_response(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DescribeRequest {
    pub session_id: String,
    pub schema: Option<String>,
    pub table: String,
}

pub async fn describe_table(
    State(state): State<AppState>,
    Json(req): Json<DescribeRequest>,
) -> Response {
    let (info, handle) = {
        let g = state.handles.read();
        match g.get(&req.session_id).cloned() {
            Some(v) => v,
            None => return err(QfError::SessionNotFound(req.session_id.clone())).into_response(),
        }
    };
    let driver = match state.registry.get(&info.driver) {
        Ok(d) => d,
        Err(e) => return err(e).into_response(),
    };
    match driver
        .describe_table(&handle, req.schema.as_deref(), &req.table)
        .await
    {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(e).into_response(),
    }
}

pub async fn preview_table(
    State(state): State<AppState>,
    Json(req): Json<TablePreviewRequest>,
) -> Response {
    let (info, handle) = {
        let g = state.handles.read();
        match g.get(&req.session_id).cloned() {
            Some(v) => v,
            None => return err(QfError::SessionNotFound(req.session_id.clone())).into_response(),
        }
    };
    let driver = match state.registry.get(&info.driver) {
        Ok(d) => d,
        Err(e) => return err(e).into_response(),
    };
    match driver.preview_table(&handle, &req).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(e).into_response(),
    }
}

// ---------------------------------------------------------------------------
// History / export / import
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct HistoryQuery {
    pub limit: Option<usize>,
}

pub async fn list_history(
    State(state): State<AppState>,
    Query(q): Query<HistoryQuery>,
) -> Response {
    match state.storage.list_history(q.limit.unwrap_or(200)) {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(e).into_response(),
    }
}

pub async fn clear_history(State(state): State<AppState>) -> Response {
    match state.storage.clear_history() {
        Ok(_) => Json(serde_json::json!({"ok": true})).into_response(),
        Err(e) => err(e).into_response(),
    }
}

pub async fn export_query(
    State(state): State<AppState>,
    Json(req): Json<ExportRequest>,
) -> Response {
    let (info, handle) = {
        let g = state.handles.read();
        match g.get(&req.session_id).cloned() {
            Some(v) => v,
            None => return err(QfError::SessionNotFound(req.session_id.clone())).into_response(),
        }
    };
    let driver = match state.registry.get(&info.driver) {
        Ok(d) => d,
        Err(e) => return err(e).into_response(),
    };
    let result = match driver
        .query(
            &handle,
            &QueryRequest {
                session_id: req.session_id.clone(),
                sql: req.sql.clone(),
                params: vec![],
                limit: 100000,
                offset: 0,
            },
        )
        .await
    {
        Ok(r) => r,
        Err(e) => return err(e).into_response(),
    };
    let format = req.format.to_lowercase();
    let body = match format.as_str() {
        "json" => serde_json::to_string_pretty(&result.rows).unwrap_or_else(|_| "[]".into()),
        "csv" => to_csv(&result),
        "sql" => to_sql_inserts(&result),
        _ => {
            return err(QfError::InvalidInput(
                "format must be csv, json, or sql".into(),
            ))
            .into_response()
        }
    };
    Json(serde_json::json!({
        "format": format,
        "fileName": req.file_name.unwrap_or_else(|| format!("export.{}", format)),
        "content": body
    }))
    .into_response()
}

fn to_csv(result: &QueryResult) -> String {
    let mut out = String::new();
    let headers: Vec<String> = result.columns.iter().map(|c| c.name.clone()).collect();
    if headers.is_empty() && !result.rows.is_empty() {
        let h: Vec<String> = result.rows[0].keys().cloned().collect();
        out.push_str(
            &h.iter()
                .map(|s| csv_escape(s))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
        for row in &result.rows {
            out.push_str(
                &h.iter()
                    .map(|k| csv_escape(&val_to_string(row.get(k))))
                    .collect::<Vec<_>>()
                    .join(","),
            );
            out.push('\n');
        }
        return out;
    }
    out.push_str(
        &headers
            .iter()
            .map(|s| csv_escape(s))
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push('\n');
    for row in &result.rows {
        out.push_str(
            &headers
                .iter()
                .map(|k| csv_escape(&val_to_string(row.get(k))))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    out
}

fn val_to_string(v: Option<&serde_json::Value>) -> String {
    match v {
        None | Some(serde_json::Value::Null) => "".into(),
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn to_sql_inserts(result: &QueryResult) -> String {
    let mut out = String::new();
    let headers: Vec<String> = result.columns.iter().map(|c| c.name.clone()).collect();
    for row in &result.rows {
        let cols = if headers.is_empty() {
            row.keys().cloned().collect::<Vec<_>>()
        } else {
            headers.clone()
        };
        let vals: Vec<String> = cols.iter().map(|k| sql_literal(row.get(k))).collect();
        out.push_str(&format!(
            "INSERT INTO table_name ({}) VALUES ({});\n",
            cols.join(", "),
            vals.join(", ")
        ));
    }
    out
}

fn sql_literal(v: Option<&serde_json::Value>) -> String {
    match v {
        None | Some(serde_json::Value::Null) => "NULL".into(),
        Some(serde_json::Value::Bool(b)) => {
            if *b {
                "TRUE".into()
            } else {
                "FALSE".into()
            }
        }
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::String(s)) => format!("'{}'", s.replace('\'', "''")),
        Some(other) => format!("'{}'", other.to_string().replace('\'', "''")),
    }
}

pub async fn import_data(
    State(state): State<AppState>,
    Json(req): Json<ImportRequest>,
) -> Response {
    let (info, handle) = {
        let g = state.handles.read();
        match g.get(&req.session_id).cloned() {
            Some(v) => v,
            None => return err(QfError::SessionNotFound(req.session_id.clone())).into_response(),
        }
    };
    let driver = match state.registry.get(&info.driver) {
        Ok(d) => d,
        Err(e) => return err(e).into_response(),
    };

    if !info.driver.is_sql() {
        return err(QfError::InvalidInput(
            "Import is currently supported for SQL databases (Postgres/MySQL/MariaDB/SQLite)"
                .into(),
        ))
        .into_response();
    }

    let rows: Vec<BTreeMap<String, serde_json::Value>> = match req.format.to_lowercase().as_str() {
        "json" => match serde_json::from_str(&req.content) {
            Ok(v) => v,
            Err(e) => {
                return err(QfError::InvalidInput(format!("Invalid JSON: {}", e))).into_response()
            }
        },
        "csv" => match parse_csv(&req.content) {
            Ok(v) => v,
            Err(e) => return err(QfError::InvalidInput(e)).into_response(),
        },
        _ => {
            return err(QfError::InvalidInput("format must be csv or json".into())).into_response()
        }
    };
    if rows.is_empty() {
        return Json(serde_json::json!({"ok": true, "inserted": 0})).into_response();
    }

    let mut inserted = 0u64;
    if req.truncate_first.unwrap_or(false) {
        let sql = match info.driver {
            DriverKind::Mysql | DriverKind::Mariadb => {
                format!("DELETE FROM `{}`", req.table.replace('`', "``"))
            }
            _ => format!("DELETE FROM \"{}\"", req.table.replace('"', "\"\"")),
        };
        let _ = driver
            .query(
                &handle,
                &QueryRequest {
                    session_id: req.session_id.clone(),
                    sql,
                    params: vec![],
                    limit: 0,
                    offset: 0,
                },
            )
            .await;
    }
    for row in &rows {
        let cols: Vec<String> = row.keys().cloned().collect();
        let vals: Vec<String> = cols.iter().map(|k| sql_literal(row.get(k))).collect();
        let sql = match info.driver {
            DriverKind::Mysql | DriverKind::Mariadb => {
                let c = cols
                    .iter()
                    .map(|k| format!("`{}`", k.replace('`', "``")))
                    .collect::<Vec<_>>()
                    .join(", ");
                let table = req.table.replace('`', "``");
                format!(
                    "INSERT INTO `{}` ({}) VALUES ({})",
                    table,
                    c,
                    vals.join(", ")
                )
            }
            DriverKind::Postgres | DriverKind::Sqlite => {
                let c = cols
                    .iter()
                    .map(|k| format!("\"{}\"", k.replace('"', "\"\"")))
                    .collect::<Vec<_>>()
                    .join(", ");
                let table = req.table.replace('"', "\"\"");
                let schema_prefix = req
                    .schema
                    .as_ref()
                    .map(|s| format!("\"{}\".", s.replace('"', "\"\"")))
                    .unwrap_or_default();
                format!(
                    "INSERT INTO {}\"{}\" ({}) VALUES ({})",
                    schema_prefix,
                    table,
                    c,
                    vals.join(", ")
                )
            }
            _ => {
                return err(QfError::InvalidInput(
                    "Import not supported for this driver".into(),
                ))
                .into_response();
            }
        };
        let res = driver
            .query(
                &handle,
                &QueryRequest {
                    session_id: req.session_id.clone(),
                    sql,
                    params: vec![],
                    limit: 0,
                    offset: 0,
                },
            )
            .await;
        match res {
            Ok(_) => inserted += 1,
            Err(e) => return err(e).into_response(),
        }
    }

    Json(serde_json::json!({ "ok": true, "inserted": inserted })).into_response()
}

fn parse_csv(content: &str) -> Result<Vec<BTreeMap<String, serde_json::Value>>, String> {
    let mut rows: Vec<BTreeMap<String, serde_json::Value>> = Vec::new();
    let mut lines = content.lines();
    let header_line = lines.next().ok_or_else(|| "CSV is empty".to_string())?;
    let headers = parse_csv_line(header_line);
    if headers.is_empty() {
        return Err("CSV header is empty".into());
    }
    for (idx, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let cols = parse_csv_line(line);
        let mut map = BTreeMap::new();
        for (i, h) in headers.iter().enumerate() {
            let raw = cols.get(i).cloned().unwrap_or_default();
            let v = if raw.is_empty() {
                serde_json::Value::Null
            } else if let Ok(n) = raw.parse::<i64>() {
                serde_json::Value::Number(n.into())
            } else if let Ok(f) = raw.parse::<f64>() {
                serde_json::Number::from_f64(f)
                    .map(serde_json::Value::Number)
                    .unwrap_or_else(|| serde_json::Value::String(raw.clone()))
            } else if raw.eq_ignore_ascii_case("true") {
                serde_json::Value::Bool(true)
            } else if raw.eq_ignore_ascii_case("false") {
                serde_json::Value::Bool(false)
            } else {
                serde_json::Value::String(raw)
            };
            map.insert(h.clone(), v);
        }
        if map.is_empty() {
            return Err(format!("Invalid CSV row at {}", idx + 2));
        }
        rows.push(map);
    }
    Ok(rows)
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' if in_quotes => {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = false;
                }
            }
            '"' => in_quotes = true,
            ',' if !in_quotes => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    out.push(cur.trim().to_string());
    out
}
