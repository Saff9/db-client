use crate::DatabaseDriver;
use async_trait::async_trait;
use parking_lot::RwLock;
use qf_core::error::{QfError, QfResult};
use qf_core::models::*;
use serde_json::Value;
use sqlx::mysql::{MySqlPoolOptions, MySqlRow};
use sqlx::postgres::{PgPoolOptions, PgRow};
use sqlx::sqlite::{SqlitePoolOptions, SqliteRow};
use sqlx::{Column, Row, TypeInfo};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone)]
enum SqlPool {
    Postgres(sqlx::Pool<sqlx::Postgres>),
    MySql(sqlx::Pool<sqlx::MySql>),
    Sqlite(sqlx::Pool<sqlx::Sqlite>),
}

pub struct SqlDriver {
    pools: Arc<RwLock<HashMap<String, (DriverKind, SqlPool)>>>,
}

impl SqlDriver {
    pub fn new() -> Self {
        Self {
            pools: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}

impl Default for SqlDriver {
    fn default() -> Self {
        Self::new()
    }
}

fn redact_err(e: impl std::fmt::Display) -> String {
    // Avoid leaking credentials that may appear in connection errors.
    let s = e.to_string();
    // crude redaction of password=... patterns
    let mut out = s.clone();
    for key in ["password=", "pwd=", "://"] {
        if let Some(i) = out.to_lowercase().find(key) {
            // don't over-redact scheme; only redact ://user:pass@
            if key == "://" {
                if let Some(at) = out[i + 3..].find('@') {
                    let before = &out[..i + 3];
                    let after = &out[i + 3 + at..]; // includes @
                                                    // keep scheme, drop creds
                    if let Some(_colon) = before[i + 3..].find(':') {
                        // not reliable; skip
                    }
                    // simpler: replace user:pass@ with ***@
                    let cred_part = &out[i + 3..i + 3 + at];
                    if cred_part.contains(':') {
                        out = format!("{}***{}", before, after);
                    }
                }
            }
        }
    }
    out
}

fn build_postgres_url(p: &ConnectionProfile, s: &ConnectionSecret) -> String {
    if let Some(uri) = s.uri.as_ref().or(p.uri.as_ref()) {
        return uri.clone();
    }
    let user = p.username.clone().unwrap_or_else(|| "postgres".into());
    let pass = s.password.clone().unwrap_or_default();
    let host = p.host.clone().unwrap_or_else(|| "127.0.0.1".into());
    let port = p.port.unwrap_or(5432);
    let db = p.database.clone().unwrap_or_else(|| "postgres".into());
    let mut url = format!(
        "postgres://{}:{}@{}:{}/{}",
        urlencoding(&user),
        urlencoding(&pass),
        host,
        port,
        urlencoding(&db)
    );
    if p.ssl {
        url.push_str("?sslmode=require");
    } else {
        url.push_str("?sslmode=prefer");
    }
    url
}

fn build_mysql_url(p: &ConnectionProfile, s: &ConnectionSecret, mariadb: bool) -> String {
    if let Some(uri) = s.uri.as_ref().or(p.uri.as_ref()) {
        return uri.clone();
    }
    let user = p.username.clone().unwrap_or_else(|| "root".into());
    let pass = s.password.clone().unwrap_or_default();
    let host = p.host.clone().unwrap_or_else(|| "127.0.0.1".into());
    let port = p.port.unwrap_or(3306);
    let db = p.database.clone().unwrap_or_default();
    let scheme = if mariadb { "mysql" } else { "mysql" }; // sqlx uses mysql scheme for both
    let mut url = format!(
        "{}://{}:{}@{}:{}/{}",
        scheme,
        urlencoding(&user),
        urlencoding(&pass),
        host,
        port,
        urlencoding(&db)
    );
    if p.ssl {
        url.push_str("?ssl-mode=REQUIRED");
    }
    url
}

fn build_sqlite_url(p: &ConnectionProfile, s: &ConnectionSecret) -> QfResult<String> {
    if let Some(uri) = s.uri.as_ref().or(p.uri.as_ref()) {
        let lower = uri.to_ascii_lowercase();
        if lower.contains(":memory:") || lower.contains("mode=") {
            return Ok(uri.clone());
        }
        let sep = if uri.contains('?') { '&' } else { '?' };
        return Ok(format!("{uri}{sep}mode=rwc"));
    }
    let path = p
        .file_path
        .clone()
        .or(p.database.clone())
        .ok_or_else(|| QfError::InvalidInput("SQLite requires file_path".into()))?;
    if path == ":memory:" {
        return Ok("sqlite::memory:".into());
    }
    // ensure prefix
    if path.starts_with("sqlite:") {
        Ok(path)
    } else {
        Ok(format!("sqlite://{}?mode=rwc", path))
    }
}

fn urlencoding(s: &str) -> String {
    // minimal percent-encoding for credentials/path components
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn json_from_pg(row: &PgRow, i: usize, type_name: &str) -> Value {
    // Try common types; fall back to string.
    macro_rules! try_decode {
        ($ty:ty) => {
            if let Ok(v) = row.try_get::<$ty, _>(i) {
                return serde_json::json!(v);
            }
        };
        (opt $ty:ty) => {
            match row.try_get::<Option<$ty>, _>(i) {
                Ok(Some(v)) => return serde_json::json!(v),
                Ok(None) => return Value::Null,
                Err(_) => {}
            }
        };
    }
    let tn = type_name.to_uppercase();
    match tn.as_str() {
        "BOOL" => {
            try_decode!(opt bool);
        }
        "INT2" | "INT4" => {
            try_decode!(opt i32);
        }
        "INT8" => {
            try_decode!(opt i64);
        }
        "FLOAT4" => {
            try_decode!(opt f32);
        }
        "FLOAT8" | "NUMERIC" => {
            try_decode!(opt f64);
            if let Ok(Some(v)) = row.try_get::<Option<String>, _>(i) {
                return Value::String(v);
            }
        }
        "UUID" => {
            if let Ok(Some(v)) = row.try_get::<Option<uuid::Uuid>, _>(i) {
                return Value::String(v.to_string());
            }
        }
        "JSON" | "JSONB" => {
            if let Ok(Some(v)) = row.try_get::<Option<serde_json::Value>, _>(i) {
                return v;
            }
        }
        "TIMESTAMP" | "TIMESTAMPTZ" => {
            if let Ok(Some(v)) = row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>(i) {
                return Value::String(v.to_rfc3339());
            }
            if let Ok(Some(v)) = row.try_get::<Option<chrono::NaiveDateTime>, _>(i) {
                return Value::String(v.to_string());
            }
        }
        "DATE" => {
            if let Ok(Some(v)) = row.try_get::<Option<chrono::NaiveDate>, _>(i) {
                return Value::String(v.to_string());
            }
        }
        _ => {}
    }
    // generic fallbacks
    if let Ok(Some(v)) = row.try_get::<Option<String>, _>(i) {
        return Value::String(v);
    }
    if let Ok(Some(v)) = row.try_get::<Option<i64>, _>(i) {
        return serde_json::json!(v);
    }
    if let Ok(Some(v)) = row.try_get::<Option<f64>, _>(i) {
        return serde_json::json!(v);
    }
    if let Ok(Some(v)) = row.try_get::<Option<bool>, _>(i) {
        return Value::Bool(v);
    }
    // last resort: bytes as hex-ish string marker
    if let Ok(Some(v)) = row.try_get::<Option<Vec<u8>>, _>(i) {
        return Value::String(format!("[{} bytes]", v.len()));
    }
    Value::Null
}

fn json_from_mysql(row: &MySqlRow, i: usize, type_name: &str) -> Value {
    let tn = type_name.to_uppercase();
    match tn.as_str() {
        "BOOLEAN" | "BOOL" | "TINYINT(1)" => {
            if let Ok(Some(v)) = row.try_get::<Option<bool>, _>(i) {
                return Value::Bool(v);
            }
        }
        "TINYINT" | "SMALLINT" | "INT" | "MEDIUMINT" => {
            if let Ok(Some(v)) = row.try_get::<Option<i32>, _>(i) {
                return serde_json::json!(v);
            }
        }
        "BIGINT" => {
            if let Ok(Some(v)) = row.try_get::<Option<i64>, _>(i) {
                return serde_json::json!(v);
            }
        }
        "FLOAT" => {
            if let Ok(Some(v)) = row.try_get::<Option<f32>, _>(i) {
                return serde_json::json!(v);
            }
        }
        "DOUBLE" | "DECIMAL" => {
            if let Ok(Some(v)) = row.try_get::<Option<f64>, _>(i) {
                return serde_json::json!(v);
            }
        }
        "JSON" => {
            if let Ok(Some(v)) = row.try_get::<Option<serde_json::Value>, _>(i) {
                return v;
            }
        }
        "TIMESTAMP" | "DATETIME" => {
            if let Ok(Some(v)) = row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>(i) {
                return Value::String(v.to_rfc3339());
            }
            if let Ok(Some(v)) = row.try_get::<Option<chrono::NaiveDateTime>, _>(i) {
                return Value::String(v.to_string());
            }
        }
        "DATE" => {
            if let Ok(Some(v)) = row.try_get::<Option<chrono::NaiveDate>, _>(i) {
                return Value::String(v.to_string());
            }
        }
        _ => {}
    }
    if let Ok(Some(v)) = row.try_get::<Option<String>, _>(i) {
        return Value::String(v);
    }
    if let Ok(Some(v)) = row.try_get::<Option<i64>, _>(i) {
        return serde_json::json!(v);
    }
    if let Ok(Some(v)) = row.try_get::<Option<f64>, _>(i) {
        return serde_json::json!(v);
    }
    if let Ok(Some(v)) = row.try_get::<Option<bool>, _>(i) {
        return Value::Bool(v);
    }
    if let Ok(Some(v)) = row.try_get::<Option<Vec<u8>>, _>(i) {
        // MySQL marks information_schema string columns as BINARY (VARBINARY);
        // decode printable UTF-8 text instead of showing a byte-count placeholder.
        if let Ok(text) = std::str::from_utf8(&v) {
            if !text.contains('\0') {
                return Value::String(text.to_string());
            }
        }
        return Value::String(format!("[{} bytes]", v.len()));
    }
    Value::Null
}

fn json_from_sqlite(row: &SqliteRow, i: usize, type_name: &str) -> Value {
    let tn = type_name.to_uppercase();
    match tn.as_str() {
        "INTEGER" => {
            if let Ok(Some(v)) = row.try_get::<Option<i64>, _>(i) {
                return serde_json::json!(v);
            }
        }
        "REAL" => {
            if let Ok(Some(v)) = row.try_get::<Option<f64>, _>(i) {
                return serde_json::json!(v);
            }
        }
        "BOOLEAN" => {
            if let Ok(Some(v)) = row.try_get::<Option<bool>, _>(i) {
                return Value::Bool(v);
            }
        }
        _ => {}
    }
    if let Ok(Some(v)) = row.try_get::<Option<String>, _>(i) {
        return Value::String(v);
    }
    if let Ok(Some(v)) = row.try_get::<Option<i64>, _>(i) {
        return serde_json::json!(v);
    }
    if let Ok(Some(v)) = row.try_get::<Option<f64>, _>(i) {
        return serde_json::json!(v);
    }
    if let Ok(Some(v)) = row.try_get::<Option<bool>, _>(i) {
        return Value::Bool(v);
    }
    if let Ok(Some(v)) = row.try_get::<Option<Vec<u8>>, _>(i) {
        return Value::String(format!("[{} bytes]", v.len()));
    }
    Value::Null
}

fn is_select_like(sql: &str) -> bool {
    let t = sql.trim_start().to_lowercase();
    t.starts_with("select")
        || t.starts_with("with")
        || t.starts_with("show")
        || t.starts_with("describe")
        || t.starts_with("explain")
        || t.starts_with("pragma")
        || t.starts_with("values")
}

fn qualify(schema: Option<&str>, table: &str) -> String {
    match schema {
        Some(s) if !s.is_empty() => format!(
            "\"{}\".\"{}\"",
            s.replace('"', "\"\""),
            table.replace('"', "\"\"")
        ),
        _ => format!("\"{}\"", table.replace('"', "\"\"")),
    }
}
fn qualify_mysql(schema: Option<&str>, table: &str) -> String {
    match schema {
        Some(s) if !s.is_empty() => {
            format!("`{}`.`{}`", s.replace('`', "``"), table.replace('`', "``"))
        }
        _ => format!("`{}`", table.replace('`', "``")),
    }
}

#[async_trait]
impl DatabaseDriver for SqlDriver {
    async fn test(&self, req: &TestConnectionRequest) -> QfResult<TestConnectionResult> {
        let kind = DriverKind::from_str(&req.driver)
            .ok_or_else(|| QfError::UnsupportedDriver(req.driver.clone()))?;
        let profile = ConnectionProfile {
            id: "test".into(),
            name: "test".into(),
            driver: kind.clone(),
            host: req.host.clone(),
            port: req.port,
            username: req.username.clone(),
            database: req.database.clone(),
            file_path: req.file_path.clone(),
            uri: req.uri.clone(),
            ssl: req.ssl.unwrap_or(false),
            tls: req.tls.clone(),
            ssh: req.ssh.clone(),
            color: None,
            read_only: false,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            secret: None,
        };
        let secret = ConnectionSecret {
            password: req.password.clone(),
            uri: req.uri.clone(),
            ssh_password: None,
        };
        let start = Instant::now();
        let res = match kind {
            DriverKind::Postgres => {
                let url = build_postgres_url(&profile, &secret);
                let pool = PgPoolOptions::new()
                    .max_connections(1)
                    .acquire_timeout(std::time::Duration::from_secs(5))
                    .connect(&url)
                    .await
                    .map_err(|e| QfError::Database(redact_err(e)))?;
                let row: (String,) = sqlx::query_as("SELECT version()")
                    .fetch_one(&pool)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                pool.close().await;
                Ok::<_, QfError>((Some(row.0), ()))
            }
            DriverKind::Mysql | DriverKind::Mariadb => {
                let url = build_mysql_url(&profile, &secret, kind == DriverKind::Mariadb);
                let pool = MySqlPoolOptions::new()
                    .max_connections(1)
                    .acquire_timeout(std::time::Duration::from_secs(5))
                    .connect(&url)
                    .await
                    .map_err(|e| QfError::Database(redact_err(e)))?;
                let row: (String,) = sqlx::query_as("SELECT VERSION()")
                    .fetch_one(&pool)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                pool.close().await;
                Ok((Some(row.0), ()))
            }
            DriverKind::Sqlite => {
                let url = build_sqlite_url(&profile, &secret)?;
                let pool = SqlitePoolOptions::new()
                    .max_connections(1)
                    .acquire_timeout(std::time::Duration::from_secs(5))
                    .connect(&url)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                let row: (String,) = sqlx::query_as("SELECT sqlite_version()")
                    .fetch_one(&pool)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                pool.close().await;
                Ok((Some(format!("SQLite {}", row.0)), ()))
            }
            _ => Err(QfError::UnsupportedDriver(kind.as_str().into())),
        };
        match res {
            Ok((version, _)) => Ok(TestConnectionResult {
                ok: true,
                message: "Connection successful".into(),
                latency_ms: Some(start.elapsed().as_millis() as u64),
                server_version: version,
            }),
            Err(e) => Ok(TestConnectionResult {
                ok: false,
                message: e.to_string(),
                latency_ms: Some(start.elapsed().as_millis() as u64),
                server_version: None,
            }),
        }
    }

    async fn connect(
        &self,
        profile: &ConnectionProfile,
        secret: &ConnectionSecret,
    ) -> QfResult<String> {
        let handle = new_id("h");
        let pool = match profile.driver {
            DriverKind::Postgres => {
                let url = build_postgres_url(profile, secret);
                let p = PgPoolOptions::new()
                    .max_connections(5)
                    .acquire_timeout(std::time::Duration::from_secs(10))
                    .connect(&url)
                    .await
                    .map_err(|e| QfError::Database(redact_err(e)))?;
                SqlPool::Postgres(p)
            }
            DriverKind::Mysql | DriverKind::Mariadb => {
                let url = build_mysql_url(profile, secret, profile.driver == DriverKind::Mariadb);
                let p = MySqlPoolOptions::new()
                    .max_connections(5)
                    .acquire_timeout(std::time::Duration::from_secs(10))
                    .connect(&url)
                    .await
                    .map_err(|e| QfError::Database(redact_err(e)))?;
                SqlPool::MySql(p)
            }
            DriverKind::Sqlite => {
                let url = build_sqlite_url(profile, secret)?;
                let p = SqlitePoolOptions::new()
                    .max_connections(5)
                    .acquire_timeout(std::time::Duration::from_secs(10))
                    .connect(&url)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                SqlPool::Sqlite(p)
            }
            _ => return Err(QfError::UnsupportedDriver(profile.driver.as_str().into())),
        };
        self.pools
            .write()
            .insert(handle.clone(), (profile.driver.clone(), pool));
        Ok(handle)
    }

    async fn disconnect(&self, handle: &str) -> QfResult<()> {
        let pool = self.pools.write().remove(handle);
        if let Some((_, p)) = pool {
            match p {
                SqlPool::Postgres(p) => p.close().await,
                SqlPool::MySql(p) => p.close().await,
                SqlPool::Sqlite(p) => p.close().await,
            }
        }
        Ok(())
    }

    async fn query(&self, handle: &str, req: &QueryRequest) -> QfResult<QueryResult> {
        let (_kind, pool) = {
            let g = self.pools.read();
            g.get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        let start = Instant::now();
        let sql = req.sql.trim();
        if sql.is_empty() {
            return Err(QfError::InvalidInput("SQL is empty".into()));
        }

        match pool {
            SqlPool::Postgres(pool) => {
                if is_select_like(sql) {
                    let rows = sqlx::query(sql)
                        .fetch_all(&pool)
                        .await
                        .map_err(|e| QfError::Database(e.to_string()))?;
                    let mut columns: Vec<ColumnInfo> = Vec::new();
                    let mut out_rows: Vec<BTreeMap<String, Value>> = Vec::new();
                    let limit = req.limit as usize;
                    for (idx, row) in rows.iter().enumerate() {
                        if idx == 0 {
                            for col in row.columns() {
                                columns.push(ColumnInfo {
                                    name: col.name().to_string(),
                                    data_type: col.type_info().name().to_string(),
                                    nullable: None,
                                });
                            }
                        }
                        if idx >= limit {
                            break;
                        }
                        let mut map = BTreeMap::new();
                        for (i, col) in row.columns().iter().enumerate() {
                            map.insert(
                                col.name().to_string(),
                                json_from_pg(row, i, col.type_info().name()),
                            );
                        }
                        out_rows.push(map);
                    }
                    let truncated = rows.len() > limit;
                    Ok(QueryResult {
                        columns,
                        rows: out_rows,
                        rows_affected: None,
                        execution_ms: start.elapsed().as_millis(),
                        truncated,
                        total_rows: Some(rows.len() as u64),
                        message: None,
                    })
                } else {
                    let res = sqlx::query(sql)
                        .execute(&pool)
                        .await
                        .map_err(|e| QfError::Database(e.to_string()))?;
                    Ok(QueryResult {
                        columns: vec![],
                        rows: vec![],
                        rows_affected: Some(res.rows_affected()),
                        execution_ms: start.elapsed().as_millis(),
                        truncated: false,
                        total_rows: None,
                        message: Some(format!("{} row(s) affected", res.rows_affected())),
                    })
                }
            }
            SqlPool::MySql(pool) => {
                if is_select_like(sql) {
                    let rows = sqlx::query(sql)
                        .fetch_all(&pool)
                        .await
                        .map_err(|e| QfError::Database(e.to_string()))?;
                    let mut columns: Vec<ColumnInfo> = Vec::new();
                    let mut out_rows: Vec<BTreeMap<String, Value>> = Vec::new();
                    let limit = req.limit as usize;
                    for (idx, row) in rows.iter().enumerate() {
                        if idx == 0 {
                            for col in row.columns() {
                                columns.push(ColumnInfo {
                                    name: col.name().to_string(),
                                    data_type: col.type_info().name().to_string(),
                                    nullable: None,
                                });
                            }
                        }
                        if idx >= limit {
                            break;
                        }
                        let mut map = BTreeMap::new();
                        for (i, col) in row.columns().iter().enumerate() {
                            map.insert(
                                col.name().to_string(),
                                json_from_mysql(row, i, col.type_info().name()),
                            );
                        }
                        out_rows.push(map);
                    }
                    let truncated = rows.len() > limit;
                    Ok(QueryResult {
                        columns,
                        rows: out_rows,
                        rows_affected: None,
                        execution_ms: start.elapsed().as_millis(),
                        truncated,
                        total_rows: Some(rows.len() as u64),
                        message: None,
                    })
                } else {
                    let res = sqlx::query(sql)
                        .execute(&pool)
                        .await
                        .map_err(|e| QfError::Database(e.to_string()))?;
                    Ok(QueryResult {
                        columns: vec![],
                        rows: vec![],
                        rows_affected: Some(res.rows_affected()),
                        execution_ms: start.elapsed().as_millis(),
                        truncated: false,
                        total_rows: None,
                        message: Some(format!("{} row(s) affected", res.rows_affected())),
                    })
                }
            }
            SqlPool::Sqlite(pool) => {
                if is_select_like(sql) {
                    let rows = sqlx::query(sql)
                        .fetch_all(&pool)
                        .await
                        .map_err(|e| QfError::Database(e.to_string()))?;
                    let mut columns: Vec<ColumnInfo> = Vec::new();
                    let mut out_rows: Vec<BTreeMap<String, Value>> = Vec::new();
                    let limit = req.limit as usize;
                    for (idx, row) in rows.iter().enumerate() {
                        if idx == 0 {
                            for col in row.columns() {
                                columns.push(ColumnInfo {
                                    name: col.name().to_string(),
                                    data_type: col.type_info().name().to_string(),
                                    nullable: None,
                                });
                            }
                        }
                        if idx >= limit {
                            break;
                        }
                        let mut map = BTreeMap::new();
                        for (i, col) in row.columns().iter().enumerate() {
                            map.insert(
                                col.name().to_string(),
                                json_from_sqlite(row, i, col.type_info().name()),
                            );
                        }
                        out_rows.push(map);
                    }
                    let truncated = rows.len() > limit;
                    Ok(QueryResult {
                        columns,
                        rows: out_rows,
                        rows_affected: None,
                        execution_ms: start.elapsed().as_millis(),
                        truncated,
                        total_rows: Some(rows.len() as u64),
                        message: None,
                    })
                } else {
                    let res = sqlx::query(sql)
                        .execute(&pool)
                        .await
                        .map_err(|e| QfError::Database(e.to_string()))?;
                    Ok(QueryResult {
                        columns: vec![],
                        rows: vec![],
                        rows_affected: Some(res.rows_affected()),
                        execution_ms: start.elapsed().as_millis(),
                        truncated: false,
                        total_rows: None,
                        message: Some(format!("{} row(s) affected", res.rows_affected())),
                    })
                }
            }
        }
    }

    async fn list_schemas(&self, handle: &str) -> QfResult<Vec<SchemaInfo>> {
        let (_, pool) = {
            self.pools
                .read()
                .get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        match pool {
            SqlPool::Postgres(pool) => {
                let rows = sqlx::query("SELECT schema_name FROM information_schema.schemata WHERE schema_name NOT IN ('pg_catalog','information_schema') ORDER BY schema_name")
                    .fetch_all(&pool).await.map_err(|e| QfError::Database(e.to_string()))?;
                Ok(rows
                    .iter()
                    .map(|r| SchemaInfo {
                        name: r.try_get::<String, _>(0).unwrap_or_default(),
                    })
                    .collect())
            }
            SqlPool::MySql(pool) => {
                let rows = sqlx::query(
                    "SELECT CAST(schema_name AS CHAR) AS schema_name FROM information_schema.schemata ORDER BY schema_name",
                )
                .fetch_all(&pool)
                .await
                .map_err(|e| QfError::Database(e.to_string()))?;
                Ok(rows
                    .iter()
                    .map(|r| SchemaInfo {
                        name: r.try_get::<String, _>(0).unwrap_or_default(),
                    })
                    .collect())
            }
            SqlPool::Sqlite(_pool) => Ok(vec![SchemaInfo {
                name: "main".into(),
            }]),
        }
    }

    async fn list_tables(&self, handle: &str, schema: Option<&str>) -> QfResult<Vec<TableInfo>> {
        let (_, pool) = {
            self.pools
                .read()
                .get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        match pool {
            SqlPool::Postgres(pool) => {
                let schema = schema.unwrap_or("public");
                let rows = sqlx::query(
                    "SELECT table_schema, table_name, table_type FROM information_schema.tables WHERE table_schema = $1 ORDER BY table_type, table_name"
                ).bind(schema).fetch_all(&pool).await.map_err(|e| QfError::Database(e.to_string()))?;
                Ok(rows
                    .iter()
                    .map(|r| TableInfo {
                        schema: r.try_get::<String, _>(0).ok(),
                        name: r.try_get::<String, _>(1).unwrap_or_default(),
                        table_type: r
                            .try_get::<String, _>(2)
                            .unwrap_or_else(|_| "table".into())
                            .to_lowercase(),
                        row_count_estimate: None,
                    })
                    .collect())
            }
            SqlPool::MySql(pool) => {
                let schema = schema.unwrap_or("mysql");
                let rows = sqlx::query(
                    "SELECT CAST(table_schema AS CHAR) AS table_schema, CAST(table_name AS CHAR) AS table_name, CAST(table_type AS CHAR) AS table_type FROM information_schema.tables WHERE table_schema = ? ORDER BY table_type, table_name"
                ).bind(schema).fetch_all(&pool).await.map_err(|e| QfError::Database(e.to_string()))?;
                Ok(rows
                    .iter()
                    .map(|r| TableInfo {
                        schema: r.try_get::<String, _>(0).ok(),
                        name: r.try_get::<String, _>(1).unwrap_or_default(),
                        table_type: r
                            .try_get::<String, _>(2)
                            .unwrap_or_else(|_| "table".into())
                            .to_lowercase(),
                        row_count_estimate: None,
                    })
                    .collect())
            }
            SqlPool::Sqlite(pool) => {
                let rows = sqlx::query("SELECT name, type FROM sqlite_master WHERE type IN ('table','view') AND name NOT LIKE 'sqlite_%' ORDER BY type, name")
                    .fetch_all(&pool).await.map_err(|e| QfError::Database(e.to_string()))?;
                Ok(rows
                    .iter()
                    .map(|r| TableInfo {
                        schema: Some("main".into()),
                        name: r.try_get::<String, _>(0).unwrap_or_default(),
                        table_type: r.try_get::<String, _>(1).unwrap_or_else(|_| "table".into()),
                        row_count_estimate: None,
                    })
                    .collect())
            }
        }
    }

    async fn describe_table(
        &self,
        handle: &str,
        schema: Option<&str>,
        table: &str,
    ) -> QfResult<Vec<TableColumn>> {
        let (_, pool) = {
            self.pools
                .read()
                .get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        match pool {
            SqlPool::Postgres(pool) => {
                let schema = schema.unwrap_or("public");
                let rows = sqlx::query(r#"
                    SELECT c.column_name, c.data_type, c.is_nullable, c.column_default, c.ordinal_position,
                           EXISTS (
                             SELECT 1 FROM information_schema.table_constraints tc
                             JOIN information_schema.key_column_usage kcu ON tc.constraint_name = kcu.constraint_name AND tc.table_schema = kcu.table_schema
                             WHERE tc.constraint_type='PRIMARY KEY' AND tc.table_schema=c.table_schema AND tc.table_name=c.table_name AND kcu.column_name=c.column_name
                           ) as is_pk
                    FROM information_schema.columns c
                    WHERE c.table_schema=$1 AND c.table_name=$2
                    ORDER BY c.ordinal_position
                "#).bind(schema).bind(table).fetch_all(&pool).await.map_err(|e| QfError::Database(e.to_string()))?;
                Ok(rows
                    .iter()
                    .map(|r| TableColumn {
                        name: r.try_get::<String, _>(0).unwrap_or_default(),
                        data_type: r.try_get::<String, _>(1).unwrap_or_default(),
                        nullable: r.try_get::<String, _>(2).unwrap_or_default() == "YES",
                        default_value: r.try_get::<Option<String>, _>(3).unwrap_or(None),
                        ordinal: r.try_get::<i32, _>(4).unwrap_or(0),
                        is_primary_key: r.try_get::<bool, _>(5).unwrap_or(false),
                    })
                    .collect())
            }
            SqlPool::MySql(pool) => {
                let schema = schema.unwrap_or("mysql");
                let rows = sqlx::query(r#"
                    SELECT CAST(COLUMN_NAME AS CHAR) AS COLUMN_NAME, CAST(COLUMN_TYPE AS CHAR) AS COLUMN_TYPE, CAST(IS_NULLABLE AS CHAR) AS IS_NULLABLE, CAST(COLUMN_DEFAULT AS CHAR) AS COLUMN_DEFAULT, ORDINAL_POSITION, CAST(COLUMN_KEY AS CHAR) AS COLUMN_KEY
                    FROM information_schema.columns
                    WHERE TABLE_SCHEMA=? AND TABLE_NAME=?
                    ORDER BY ORDINAL_POSITION
                "#).bind(schema).bind(table).fetch_all(&pool).await.map_err(|e| QfError::Database(e.to_string()))?;
                Ok(rows
                    .iter()
                    .map(|r| TableColumn {
                        name: r.try_get::<String, _>(0).unwrap_or_default(),
                        data_type: r.try_get::<String, _>(1).unwrap_or_default(),
                        nullable: r.try_get::<String, _>(2).unwrap_or_default() == "YES",
                        default_value: r.try_get::<Option<String>, _>(3).unwrap_or(None),
                        ordinal: r.try_get::<u32, _>(4).unwrap_or(0) as i32,
                        is_primary_key: r.try_get::<String, _>(5).unwrap_or_default() == "PRI",
                    })
                    .collect())
            }
            SqlPool::Sqlite(pool) => {
                // PRAGMA doesn't like quoted identifiers the usual way; use simple sanitize
                let safe = table.replace('\'', "''");
                let sql = format!("PRAGMA table_info('{}')", safe);
                let rows = sqlx::query(&sql)
                    .fetch_all(&pool)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                Ok(rows
                    .iter()
                    .map(|r| TableColumn {
                        ordinal: r.try_get::<i32, _>(0).unwrap_or(0),
                        name: r.try_get::<String, _>(1).unwrap_or_default(),
                        data_type: r.try_get::<String, _>(2).unwrap_or_default(),
                        nullable: r.try_get::<i32, _>(3).unwrap_or(0) == 0,
                        default_value: r.try_get::<Option<String>, _>(4).unwrap_or(None),
                        is_primary_key: r.try_get::<i32, _>(5).unwrap_or(0) > 0,
                    })
                    .collect())
            }
        }
    }

    async fn preview_table(
        &self,
        handle: &str,
        req: &TablePreviewRequest,
    ) -> QfResult<QueryResult> {
        let (kind, _pool) = {
            self.pools
                .read()
                .get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        let limit = req.limit.unwrap_or(200).min(2000);
        let offset = req.offset.unwrap_or(0);
        // very basic identifier validation
        let is_safe = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '$')
        };
        if !is_safe(&req.table) {
            return Err(QfError::InvalidInput("invalid table name".into()));
        }
        if let Some(s) = req.schema.as_deref() {
            if !is_safe(s) {
                return Err(QfError::InvalidInput("invalid schema name".into()));
            }
        }
        let order = match req.order_by.as_deref() {
            Some(col) if is_safe(col) => {
                let dir = if req.order_dir.as_deref() == Some("desc") {
                    "DESC"
                } else {
                    "ASC"
                };
                format!(
                    " ORDER BY {} {}",
                    if matches!(kind, DriverKind::Mysql | DriverKind::Mariadb) {
                        format!("`{}`", col)
                    } else {
                        format!("\"{}\"", col)
                    },
                    dir
                )
            }
            _ => String::new(),
        };
        let where_clause = match req.filter.as_deref() {
            Some(f) if !f.trim().is_empty() => {
                // Safety: only allow a conservative subset (no ; -- /*)
                let lower = f.to_lowercase();
                if lower.contains(';')
                    || lower.contains("--")
                    || lower.contains("/*")
                    || lower.contains("*/")
                {
                    return Err(QfError::InvalidInput(
                        "filter contains disallowed tokens".into(),
                    ));
                }
                format!(" WHERE {}", f)
            }
            _ => String::new(),
        };
        let table_ref = match kind {
            DriverKind::Mysql | DriverKind::Mariadb => {
                qualify_mysql(req.schema.as_deref(), &req.table)
            }
            DriverKind::Sqlite => format!("\"{}\"", req.table.replace('"', "\"\"")),
            _ => qualify(req.schema.as_deref(), &req.table),
        };
        let sql = format!(
            "SELECT * FROM {}{}{} LIMIT {} OFFSET {}",
            table_ref, where_clause, order, limit, offset
        );
        self.query(
            handle,
            &QueryRequest {
                session_id: String::new(),
                sql,
                params: vec![],
                limit,
                offset,
            },
        )
        .await
    }
}
