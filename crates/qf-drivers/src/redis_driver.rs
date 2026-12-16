use crate::DatabaseDriver;
use async_trait::async_trait;
use parking_lot::RwLock;
use qf_core::error::{QfError, QfResult};
use qf_core::models::*;
use redis::aio::MultiplexedConnection;
use redis::Client;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Instant;

pub struct RedisDriver {
    conns: Arc<RwLock<HashMap<String, MultiplexedConnection>>>,
}

impl RedisDriver {
    pub fn new() -> Self {
        Self {
            conns: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}
impl Default for RedisDriver {
    fn default() -> Self {
        Self::new()
    }
}

fn build_redis_url(p: &ConnectionProfile, s: &ConnectionSecret) -> String {
    if let Some(uri) = s.uri.as_ref().or(p.uri.as_ref()) {
        return uri.clone();
    }
    let host = p.host.clone().unwrap_or_else(|| "127.0.0.1".into());
    let port = p.port.unwrap_or(6379);
    let db = p.database.clone().unwrap_or_else(|| "0".into());
    let auth = match (&p.username, &s.password) {
        (Some(u), Some(pw)) if !u.is_empty() => format!("{}:{}@", u, pw),
        (None, Some(pw)) if !pw.is_empty() => format!(":{}@", pw),
        _ => String::new(),
    };
    let scheme = if p.ssl { "rediss" } else { "redis" };
    format!("{}://{}{}:{}/{}", scheme, auth, host, port, db)
}

fn rv_to_json(v: redis::Value) -> Value {
    match v {
        redis::Value::Nil => Value::Null,
        redis::Value::Int(i) => serde_json::json!(i),
        redis::Value::BulkString(bytes) => match String::from_utf8(bytes.clone()) {
            Ok(s) => Value::String(s),
            Err(_) => Value::String(format!("[{} bytes]", bytes.len())),
        },
        redis::Value::Array(arr) => Value::Array(arr.into_iter().map(rv_to_json).collect()),
        redis::Value::SimpleString(s) => Value::String(s),
        redis::Value::Okay => Value::String("OK".into()),
        redis::Value::Map(map) => {
            let mut m = serde_json::Map::new();
            for (k, v) in map {
                let key = match rv_to_json(k) {
                    Value::String(s) => s,
                    other => other.to_string(),
                };
                m.insert(key, rv_to_json(v));
            }
            Value::Object(m)
        }
        redis::Value::Set(items) => Value::Array(items.into_iter().map(rv_to_json).collect()),
        redis::Value::Double(d) => serde_json::json!(d),
        redis::Value::Boolean(b) => Value::Bool(b),
        redis::Value::VerbatimString { text, .. } => Value::String(text),
        redis::Value::BigNumber(n) => Value::String(n.to_string()),
        redis::Value::Push { kind, data } => serde_json::json!({
            "push": format!("{:?}", kind),
            "data": rv_to_json(redis::Value::Array(data))
        }),
        redis::Value::ServerError(e) => Value::String(format!("ServerError: {:?}", e)),
        _ => Value::String(format!("{:?}", v)),
    }
}

fn shellish_split(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = s.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;
    while let Some(c) = chars.next() {
        match c {
            '\'' if !in_double => {
                in_single = !in_single;
            }
            '"' if !in_single => {
                in_double = !in_double;
            }
            ' ' | '\t' | '\n' | '\r' if !in_single && !in_double => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            '\\' if !in_single => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[async_trait]
impl DatabaseDriver for RedisDriver {
    async fn test(&self, req: &TestConnectionRequest) -> QfResult<TestConnectionResult> {
        let profile = ConnectionProfile {
            id: "t".into(),
            name: "t".into(),
            driver: DriverKind::Redis,
            host: req.host.clone(),
            port: req.port,
            username: req.username.clone(),
            database: req.database.clone(),
            file_path: None,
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
        let url = build_redis_url(&profile, &secret);
        let start = Instant::now();
        let res: QfResult<String> = async {
            let client = Client::open(url).map_err(|e| QfError::Database(e.to_string()))?;
            let mut conn = client
                .get_multiplexed_async_connection()
                .await
                .map_err(|e| QfError::Database(e.to_string()))?;
            let pong: String = redis::cmd("PING")
                .query_async(&mut conn)
                .await
                .map_err(|e| QfError::Database(e.to_string()))?;
            let info: String = redis::cmd("INFO")
                .arg("server")
                .query_async(&mut conn)
                .await
                .unwrap_or_default();
            let version = info
                .lines()
                .find(|l| l.starts_with("redis_version:"))
                .map(|l| l.trim_start_matches("redis_version:").trim().to_string())
                .unwrap_or(pong);
            Ok(version)
        }
        .await;
        match res {
            Ok(v) => Ok(TestConnectionResult {
                ok: true,
                message: "Connection successful".into(),
                latency_ms: Some(start.elapsed().as_millis() as u64),
                server_version: Some(format!("Redis {}", v)),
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
        let url = build_redis_url(profile, secret);
        let client = Client::open(url).map_err(|e| QfError::Database(e.to_string()))?;
        let mut conn = client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| QfError::Database(e.to_string()))?;
        let _: String = redis::cmd("PING")
            .query_async(&mut conn)
            .await
            .map_err(|e| QfError::Database(e.to_string()))?;
        let handle = new_id("h");
        self.conns.write().insert(handle.clone(), conn);
        Ok(handle)
    }

    async fn disconnect(&self, handle: &str) -> QfResult<()> {
        self.conns.write().remove(handle);
        Ok(())
    }

    async fn query(&self, handle: &str, req: &QueryRequest) -> QfResult<QueryResult> {
        let mut conn = {
            self.conns
                .read()
                .get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        let start = Instant::now();
        let input = req.sql.trim();
        if input.is_empty() {
            return Err(QfError::InvalidInput("Command is empty".into()));
        }
        let parts = shellish_split(input);
        if parts.is_empty() {
            return Err(QfError::InvalidInput("Empty command".into()));
        }
        let mut cmd = redis::cmd(&parts[0]);
        for p in parts.iter().skip(1) {
            cmd.arg(p);
        }
        let v: redis::Value = cmd
            .query_async(&mut conn)
            .await
            .map_err(|e| QfError::Database(e.to_string()))?;
        let json = rv_to_json(v);
        let (columns, rows) = match &json {
            Value::Array(arr) => {
                let rows = arr
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let mut m = BTreeMap::new();
                        m.insert("index".into(), serde_json::json!(i));
                        m.insert("value".into(), v.clone());
                        m
                    })
                    .collect();
                (
                    vec![
                        ColumnInfo {
                            name: "index".into(),
                            data_type: "int".into(),
                            nullable: Some(false),
                        },
                        ColumnInfo {
                            name: "value".into(),
                            data_type: "any".into(),
                            nullable: Some(true),
                        },
                    ],
                    rows,
                )
            }
            Value::Object(_) => {
                let mut m = BTreeMap::new();
                m.insert("result".into(), json.clone());
                (
                    vec![ColumnInfo {
                        name: "result".into(),
                        data_type: "object".into(),
                        nullable: Some(true),
                    }],
                    vec![m],
                )
            }
            _ => {
                let mut m = BTreeMap::new();
                m.insert("result".into(), json.clone());
                (
                    vec![ColumnInfo {
                        name: "result".into(),
                        data_type: "scalar".into(),
                        nullable: Some(true),
                    }],
                    vec![m],
                )
            }
        };
        Ok(QueryResult {
            columns,
            rows,
            rows_affected: None,
            execution_ms: start.elapsed().as_millis(),
            truncated: false,
            total_rows: None,
            message: None,
        })
    }

    async fn list_schemas(&self, _handle: &str) -> QfResult<Vec<SchemaInfo>> {
        Ok((0..16)
            .map(|i| SchemaInfo {
                name: format!("db{}", i),
            })
            .collect())
    }

    async fn list_tables(&self, handle: &str, _schema: Option<&str>) -> QfResult<Vec<TableInfo>> {
        let mut conn = {
            self.conns
                .read()
                .get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        // SCAN a limited set of keys for browsing
        let scan: redis::Value = redis::cmd("SCAN")
            .arg(0)
            .arg("COUNT")
            .arg(200)
            .query_async(&mut conn)
            .await
            .map_err(|e| QfError::Database(e.to_string()))?;
        let keys: Vec<String> = match scan {
            redis::Value::Array(arr) if arr.len() >= 2 => match &arr[1] {
                redis::Value::Array(keys) => keys
                    .iter()
                    .filter_map(|k| match rv_to_json(k.clone()) {
                        Value::String(s) => Some(s),
                        _ => None,
                    })
                    .collect(),
                _ => vec![],
            },
            _ => vec![],
        };
        Ok(keys
            .into_iter()
            .map(|k| TableInfo {
                schema: Some("db0".into()),
                name: k,
                table_type: "key".into(),
                row_count_estimate: None,
            })
            .collect())
    }

    async fn describe_table(
        &self,
        handle: &str,
        _schema: Option<&str>,
        table: &str,
    ) -> QfResult<Vec<TableColumn>> {
        let mut conn = {
            self.conns
                .read()
                .get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        let t: String = redis::cmd("TYPE")
            .arg(table)
            .query_async(&mut conn)
            .await
            .map_err(|e| QfError::Database(e.to_string()))?;
        let ttl: i64 = redis::cmd("TTL")
            .arg(table)
            .query_async(&mut conn)
            .await
            .unwrap_or(-2);
        Ok(vec![
            TableColumn {
                name: "key".into(),
                data_type: "string".into(),
                nullable: false,
                is_primary_key: true,
                default_value: Some(table.to_string()),
                ordinal: 0,
            },
            TableColumn {
                name: "type".into(),
                data_type: t,
                nullable: false,
                is_primary_key: false,
                default_value: None,
                ordinal: 1,
            },
            TableColumn {
                name: "ttl".into(),
                data_type: "int".into(),
                nullable: false,
                is_primary_key: false,
                default_value: Some(ttl.to_string()),
                ordinal: 2,
            },
        ])
    }

    async fn preview_table(
        &self,
        handle: &str,
        req: &TablePreviewRequest,
    ) -> QfResult<QueryResult> {
        let mut conn = {
            self.conns
                .read()
                .get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        let key = &req.table;
        let t: String = redis::cmd("TYPE")
            .arg(key)
            .query_async(&mut conn)
            .await
            .map_err(|e| QfError::Database(e.to_string()))?;
        let start = Instant::now();
        let (columns, rows) = match t.as_str() {
            "string" => {
                let v: redis::Value = redis::cmd("GET")
                    .arg(key)
                    .query_async(&mut conn)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                let mut m = BTreeMap::new();
                m.insert("key".into(), Value::String(key.clone()));
                m.insert("type".into(), Value::String(t));
                m.insert("value".into(), rv_to_json(v));
                (
                    vec![
                        ColumnInfo {
                            name: "key".into(),
                            data_type: "string".into(),
                            nullable: Some(false),
                        },
                        ColumnInfo {
                            name: "type".into(),
                            data_type: "string".into(),
                            nullable: Some(false),
                        },
                        ColumnInfo {
                            name: "value".into(),
                            data_type: "string".into(),
                            nullable: Some(true),
                        },
                    ],
                    vec![m],
                )
            }
            "hash" => {
                let v: redis::Value = redis::cmd("HGETALL")
                    .arg(key)
                    .query_async(&mut conn)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                let mut rows = Vec::new();
                if let redis::Value::Map(map) = v {
                    for (k, val) in map {
                        let mut m = BTreeMap::new();
                        m.insert("field".into(), rv_to_json(k));
                        m.insert("value".into(), rv_to_json(val));
                        rows.push(m);
                    }
                }
                (
                    vec![
                        ColumnInfo {
                            name: "field".into(),
                            data_type: "string".into(),
                            nullable: Some(false),
                        },
                        ColumnInfo {
                            name: "value".into(),
                            data_type: "string".into(),
                            nullable: Some(true),
                        },
                    ],
                    rows,
                )
            }
            "list" => {
                let v: redis::Value = redis::cmd("LRANGE")
                    .arg(key)
                    .arg(0)
                    .arg(199)
                    .query_async(&mut conn)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                let mut rows = Vec::new();
                if let redis::Value::Array(arr) = v {
                    for (i, val) in arr.into_iter().enumerate() {
                        let mut m = BTreeMap::new();
                        m.insert("index".into(), serde_json::json!(i));
                        m.insert("value".into(), rv_to_json(val));
                        rows.push(m);
                    }
                }
                (
                    vec![
                        ColumnInfo {
                            name: "index".into(),
                            data_type: "int".into(),
                            nullable: Some(false),
                        },
                        ColumnInfo {
                            name: "value".into(),
                            data_type: "string".into(),
                            nullable: Some(true),
                        },
                    ],
                    rows,
                )
            }
            "set" => {
                let v: redis::Value = redis::cmd("SMEMBERS")
                    .arg(key)
                    .query_async(&mut conn)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                let mut rows = Vec::new();
                let items = match v {
                    redis::Value::Array(a) => a,
                    redis::Value::Set(a) => a,
                    _ => vec![],
                };
                for (i, val) in items.into_iter().enumerate() {
                    let mut m = BTreeMap::new();
                    m.insert("index".into(), serde_json::json!(i));
                    m.insert("member".into(), rv_to_json(val));
                    rows.push(m);
                }
                (
                    vec![
                        ColumnInfo {
                            name: "index".into(),
                            data_type: "int".into(),
                            nullable: Some(false),
                        },
                        ColumnInfo {
                            name: "member".into(),
                            data_type: "string".into(),
                            nullable: Some(true),
                        },
                    ],
                    rows,
                )
            }
            "zset" => {
                let v: redis::Value = redis::cmd("ZRANGE")
                    .arg(key)
                    .arg(0)
                    .arg(199)
                    .arg("WITHSCORES")
                    .query_async(&mut conn)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                let mut rows = Vec::new();
                if let redis::Value::Array(arr) = v {
                    let mut it = arr.into_iter();
                    let mut i = 0usize;
                    while let Some(member) = it.next() {
                        let score = it.next().unwrap_or(redis::Value::Nil);
                        let mut m = BTreeMap::new();
                        m.insert("index".into(), serde_json::json!(i));
                        m.insert("member".into(), rv_to_json(member));
                        m.insert("score".into(), rv_to_json(score));
                        rows.push(m);
                        i += 1;
                    }
                }
                (
                    vec![
                        ColumnInfo {
                            name: "index".into(),
                            data_type: "int".into(),
                            nullable: Some(false),
                        },
                        ColumnInfo {
                            name: "member".into(),
                            data_type: "string".into(),
                            nullable: Some(true),
                        },
                        ColumnInfo {
                            name: "score".into(),
                            data_type: "string".into(),
                            nullable: Some(true),
                        },
                    ],
                    rows,
                )
            }
            _ => {
                let mut m = BTreeMap::new();
                m.insert("key".into(), Value::String(key.clone()));
                m.insert("type".into(), Value::String(t));
                m.insert("value".into(), Value::Null);
                (
                    vec![
                        ColumnInfo {
                            name: "key".into(),
                            data_type: "string".into(),
                            nullable: Some(false),
                        },
                        ColumnInfo {
                            name: "type".into(),
                            data_type: "string".into(),
                            nullable: Some(false),
                        },
                        ColumnInfo {
                            name: "value".into(),
                            data_type: "string".into(),
                            nullable: Some(true),
                        },
                    ],
                    vec![m],
                )
            }
        };
        Ok(QueryResult {
            columns,
            rows,
            rows_affected: None,
            execution_ms: start.elapsed().as_millis(),
            truncated: false,
            total_rows: None,
            message: None,
        })
    }
}
