use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use qf_core::error::QfError;
use qf_core::models::*;
use serde::Deserialize;
use std::collections::BTreeMap;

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

pub async fn noop() -> impl IntoResponse {
    Json(serde_json::json!({"ok": true}))
}

pub async fn health() -> impl IntoResponse {
    Json(
        serde_json::json!({"ok": true, "name": "QueryForge", "version": env!("CARGO_PKG_VERSION")}),
    )
}

pub async fn workspace_info(State(state): State<AppState>) -> impl IntoResponse {
    Json(WorkspaceInfo {
        data_dir: state.storage.data_dir().to_string_lossy().to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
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

#[axum::debug_handler]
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

pub async fn run_query(State(state): State<AppState>, Json(req): Json<QueryRequest>) -> Response {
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
        Err(e) => err(e).into_response(),
    }
}

#[derive(Deserialize)]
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
                    .map(|c| format!("`{}`", c.replace('`', "``")))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "INSERT INTO `{}` ({}) VALUES ({})",
                    req.table.replace('`', "``"),
                    c,
                    vals.join(", ")
                )
            }
            _ => {
                let c = cols
                    .iter()
                    .map(|c| format!("\"{}\"", c.replace('"', "\"\"")))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "INSERT INTO \"{}\" ({}) VALUES ({})",
                    req.table.replace('"', "\"\""),
                    c,
                    vals.join(", ")
                )
            }
        };
        match driver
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
            .await
        {
            Ok(_) => inserted += 1,
            Err(e) => return err(e).into_response(),
        }
    }
    Json(serde_json::json!({"ok": true, "inserted": inserted})).into_response()
}

fn parse_csv(content: &str) -> Result<Vec<BTreeMap<String, serde_json::Value>>, String> {
    let mut lines = content.lines();
    let header_line = lines.next().ok_or("CSV is empty")?;
    let headers = parse_csv_line(header_line);
    let mut rows = Vec::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let vals = parse_csv_line(line);
        let mut map = BTreeMap::new();
        for (i, h) in headers.iter().enumerate() {
            let v = vals.get(i).cloned().unwrap_or_default();
            if v.is_empty() {
                map.insert(h.clone(), serde_json::Value::Null);
            } else if let Ok(n) = v.parse::<i64>() {
                map.insert(h.clone(), serde_json::json!(n));
            } else if let Ok(f) = v.parse::<f64>() {
                map.insert(h.clone(), serde_json::json!(f));
            } else if v.eq_ignore_ascii_case("true") {
                map.insert(h.clone(), serde_json::Value::Bool(true));
            } else if v.eq_ignore_ascii_case("false") {
                map.insert(h.clone(), serde_json::Value::Bool(false));
            } else {
                map.insert(h.clone(), serde_json::Value::String(v));
            }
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
    while let Some(c) = chars.next() {
        match c {
            '"' if in_quotes => {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            }
            '"' => in_quotes = true,
            ',' if !in_quotes => {
                out.push(cur.trim().to_string());
                cur = String::new();
            }
            _ => cur.push(c),
        }
    }
    out.push(cur.trim().to_string());
    out
}
