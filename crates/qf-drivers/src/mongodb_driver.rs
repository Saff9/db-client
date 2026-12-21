use futures::stream::TryStreamExt;

use crate::DatabaseDriver;
use async_trait::async_trait;
use mongodb::{
    bson::{doc, Bson, Document},
    options::ClientOptions,
    Client,
};
use parking_lot::RwLock;
use qf_core::error::{QfError, QfResult};
use qf_core::models::*;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone)]
struct MongoHandle {
    client: Client,
    default_db: Option<String>,
}

pub struct MongoDriver {
    clients: Arc<RwLock<HashMap<String, MongoHandle>>>,
}

impl MongoDriver {
    pub fn new() -> Self {
        Self {
            clients: Arc::new(RwLock::new(HashMap::new())),
        }
    }
}
impl Default for MongoDriver {
    fn default() -> Self {
        Self::new()
    }
}

fn mongo_is_unauthorized(msg: &str) -> bool {
    let m = msg.to_lowercase();
    m.contains("not authorized") || m.contains("unauthorized") || m.contains("code 13")
}

fn bson_to_json(b: Bson) -> Value {
    match b {
        Bson::Double(v) => serde_json::json!(v),
        Bson::String(v) => Value::String(v),
        Bson::Boolean(v) => Value::Bool(v),
        Bson::Null => Value::Null,
        Bson::Int32(v) => serde_json::json!(v),
        Bson::Int64(v) => serde_json::json!(v),
        Bson::ObjectId(v) => Value::String(v.to_hex()),
        Bson::DateTime(v) => Value::String(v.to_string()),
        Bson::Array(arr) => Value::Array(arr.into_iter().map(bson_to_json).collect()),
        Bson::Document(doc) => {
            let mut m = serde_json::Map::new();
            for (k, v) in doc {
                m.insert(k, bson_to_json(v));
            }
            Value::Object(m)
        }
        other => Value::String(other.to_string()),
    }
}

fn doc_to_map(doc: Document) -> BTreeMap<String, Value> {
    let mut m = BTreeMap::new();
    for (k, v) in doc {
        m.insert(k, bson_to_json(v));
    }
    m
}

fn friendly_mongo_err(e: mongodb::error::Error) -> QfError {
    let msg = e.to_string();
    // mongodb 2.x works with 3.6+ (wire v6) but gives an opaque compat message for very old servers.
    if msg.contains("wire version") || msg.contains("compatible") {
        return QfError::Database(format!(
            "{msg}. Tip: this server is too old for the bundled MongoDB driver; upgrade the MongoDB server (recommended 4.2+) or connect through a compatible endpoint."
        ));
    }
    QfError::Database(msg)
}

fn mongo_db_from_uri(uri: &str) -> Option<String> {
    // mongodb://.../dbname?opts  or mongodb+srv://.../dbname?opts
    let without_scheme = uri.splitn(2, "://").nth(1)?;
    let after_slash = without_scheme.splitn(2, '/').nth(1)?;
    let db = after_slash.split('?').next().unwrap_or("").trim();
    if db.is_empty() { None } else { Some(db.to_string()) }
}

fn build_mongo_uri(p: &ConnectionProfile, s: &ConnectionSecret) -> String {
    if let Some(uri) = s.uri.as_ref().or(p.uri.as_ref()) {
        return uri.clone();
    }
    let host = p.host.clone().unwrap_or_else(|| "127.0.0.1".into());
    let port = p.port.unwrap_or(27017);
    let db = p.database.clone().unwrap_or_default();
    let db_path = if db.is_empty() { "".to_string() } else { format!("/{}", db) };
    match (&p.username, &s.password) {
        (Some(u), Some(pw)) if !u.is_empty() => {
            let auth_source = if db.is_empty() { "?authSource=admin".to_string() } else { String::new() };
            format!("mongodb://{}:{}@{}:{}{}{}", u, pw, host, port, db_path, auth_source)
        }
        _ => format!("mongodb://{}:{}{}", host, port, db_path),
    }
}

fn resolve_default_db(profile: &ConnectionProfile, secret: &ConnectionSecret) -> Option<String> {
    profile.database.clone().filter(|s| !s.trim().is_empty())
        .or_else(|| secret.uri.as_ref().and_then(|u| mongo_db_from_uri(u)))
        .or_else(|| profile.uri.as_ref().and_then(|u| mongo_db_from_uri(u)))
}

#[async_trait]
impl DatabaseDriver for MongoDriver {
    async fn test(&self, req: &TestConnectionRequest) -> QfResult<TestConnectionResult> {
        let profile = ConnectionProfile {
            id: "t".into(),
            name: "t".into(),
            driver: DriverKind::Mongodb,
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
        let uri = build_mongo_uri(&profile, &secret);
        let start = Instant::now();
        let res = async {
            let opts = ClientOptions::parse(&uri)
                .await
                .map_err(|e| QfError::Database(e.to_string()))?;
            let client =
                Client::with_options(opts).map_err(|e| QfError::Database(e.to_string()))?;

            let default_db = resolve_default_db(&profile, &secret);
            let ping_db = default_db.clone().unwrap_or_else(|| "admin".into());
            let ping = client.database(&ping_db).run_command(doc! {"ping": 1}, None).await;
            if let Err(e) = ping {
                let msg = e.to_string();
                if mongo_is_unauthorized(&msg) {
                    // Role-limited managed user: try admin ping, but don't fail the test only
                    // because ping command is not authorized.
                    if ping_db != "admin" {
                        let admin_ping = client.database("admin").run_command(doc! {"ping": 1}, None).await;
                        if let Err(e2) = admin_ping {
                            let msg2 = e2.to_string();
                            if !mongo_is_unauthorized(&msg2) {
                                return Err(friendly_mongo_err(e2));
                            }
                        }
                    }
                } else if ping_db != "admin" {
                    client
                        .database("admin")
                        .run_command(doc! {"ping": 1}, None)
                        .await
                        .map_err(|e2| friendly_mongo_err(e2))?;
                } else {
                    return Err(friendly_mongo_err(e));
                }
            }

            // server version (best effort, never fail connection test because of this)
            let build = client
                .database("admin")
                .run_command(doc! {"buildInfo": 1}, None)
                .await
                .ok();
            let version = build.and_then(|d| d.get_str("version").ok().map(|s| s.to_string()));
            Ok::<_, QfError>(version)
        }
        .await;
        match res {
            Ok(v) => Ok(TestConnectionResult {
                ok: true,
                message: "Connection successful".into(),
                latency_ms: Some(start.elapsed().as_millis() as u64),
                server_version: v,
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
        let uri = build_mongo_uri(profile, secret);
        let opts = ClientOptions::parse(&uri)
            .await
            .map_err(|e| QfError::Database(e.to_string()))?;
        let client = Client::with_options(opts).map_err(|e| QfError::Database(e.to_string()))?;

        // Ping. Managed/shared MongoDB users often lack admin privileges; fall back to the
        // configured database or a lightweight server command.
        let default_db = resolve_default_db(profile, secret);
        let ping_db = default_db.clone().unwrap_or_else(|| "admin".into());
        let ping = client.database(&ping_db).run_command(doc! {"ping": 1}, None).await;
        if let Err(e) = ping {
            let msg = e.to_string();
            if !mongo_is_unauthorized(&msg) {
                // Try admin as a secondary probe when a custom db ping failed for non-auth reasons.
                if ping_db != "admin" {
                    client
                        .database("admin")
                        .run_command(doc! {"ping": 1}, None)
                        .await
                        .map_err(|e2| friendly_mongo_err(e2))?;
                } else {
                    return Err(friendly_mongo_err(e));
                }
            }
            // Unauthorized ping means credentials may still be valid but role-limited; continue.
        }

        let handle = new_id("h");
        self.clients.write().insert(
            handle.clone(),
            MongoHandle {
                client,
                default_db,
            },
        );
        Ok(handle)
    }

    async fn disconnect(&self, handle: &str) -> QfResult<()> {
        self.clients.write().remove(handle);
        Ok(())
    }

    async fn query(&self, handle: &str, req: &QueryRequest) -> QfResult<QueryResult> {
        let h = {
            self.clients
                .read()
                .get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        let client = h.client.clone();
        let start = Instant::now();
        let input = req.sql.trim();
        if input.is_empty() {
            return Err(QfError::InvalidInput("Query is empty".into()));
        }
        // Supported formats:
        // 1. JSON: {"db":"mydb","collection":"users","op":"find","filter":{},"limit":50}
        // 2. "show dbs" / "show collections <db>" / "show collections"
        let lower = input.to_lowercase();
        if lower == "show dbs" || lower == "show databases" {
            let dbs = match client.list_database_names(None, None).await {
                Ok(dbs) => dbs,
                Err(e) => {
                    let msg = e.to_string();
                    if mongo_is_unauthorized(&msg) {
                        if let Some(db) = h.default_db.clone() {
                            vec![db]
                        } else {
                            return Err(QfError::Database(format!(
                                "{msg}. This user cannot list databases; set a default database in the connection and use 'show collections' or a JSON query with \"db\"."
                            )));
                        }
                    } else {
                        return Err(QfError::Database(msg));
                    }
                }
            };
            let rows: Vec<BTreeMap<String, Value>> = dbs
                .into_iter()
                .map(|n| {
                    let mut m = BTreeMap::new();
                    m.insert("database".into(), Value::String(n));
                    m
                })
                .collect();
            return Ok(QueryResult {
                columns: vec![ColumnInfo {
                    name: "database".into(),
                    data_type: "string".into(),
                    nullable: Some(false),
                }],
                rows,
                rows_affected: None,
                execution_ms: start.elapsed().as_millis(),
                truncated: false,
                total_rows: None,
                message: None,
            });
        }
        if lower.starts_with("show collections") {
            let parts: Vec<&str> = input.split_whitespace().collect();
            let dbname = parts
                .get(2)
                .map(|s| s.to_string())
                .or_else(|| h.default_db.clone())
                .ok_or_else(|| QfError::InvalidInput("Usage: show collections <db> (or set a default database on the connection)".into()))?;
            let cols = client
                .database(&dbname)
                .list_collection_names(None)
                .await
                .map_err(|e| QfError::Database(e.to_string()))?;
            let rows: Vec<BTreeMap<String, Value>> = cols
                .into_iter()
                .map(|n| {
                    let mut m = BTreeMap::new();
                    m.insert("collection".into(), Value::String(n));
                    m
                })
                .collect();
            return Ok(QueryResult {
                columns: vec![ColumnInfo {
                    name: "collection".into(),
                    data_type: "string".into(),
                    nullable: Some(false),
                }],
                rows,
                rows_affected: None,
                execution_ms: start.elapsed().as_millis(),
                truncated: false,
                total_rows: None,
                message: None,
            });
        }

        // Try JSON command
        let parsed: Value = serde_json::from_str(input).map_err(|_| QfError::InvalidInput(
            "MongoDB query must be JSON like {\"db\":\"mydb\",\"collection\":\"users\",\"op\":\"find\",\"filter\":{},\"limit\":50} or 'show dbs'".into()
        ))?;
        let dbname = parsed
            .get("db")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| h.default_db.clone())
            .ok_or_else(|| QfError::InvalidInput("missing 'db' (set a default database on the connection or include \"db\")".into()))?;
        let coll = parsed
            .get("collection")
            .and_then(|v| v.as_str())
            .ok_or_else(|| QfError::InvalidInput("missing 'collection'".into()))?;
        let op = parsed.get("op").and_then(|v| v.as_str()).unwrap_or("find");
        let database = client.database(&dbname);
        let collection = database.collection::<Document>(coll);

        match op {
            "find" => {
                let filter: Document = parsed
                    .get("filter")
                    .and_then(|v| mongodb::bson::to_document(v).ok())
                    .unwrap_or_default();
                let limit = parsed
                    .get("limit")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(req.limit as i64);
                let mut opts = mongodb::options::FindOptions::default();
                opts.limit = Some(limit);
                let mut cursor = collection
                    .find(filter, opts)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                let mut rows = Vec::new();
                let mut cols_set: Vec<String> = Vec::new();
                while let Some(doc) = cursor
                    .try_next()
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?
                {
                    for k in doc.keys() {
                        if !cols_set.contains(k) {
                            cols_set.push(k.clone());
                        }
                    }
                    rows.push(doc_to_map(doc));
                }
                let columns = cols_set
                    .into_iter()
                    .map(|n| ColumnInfo {
                        name: n,
                        data_type: "bson".into(),
                        nullable: Some(true),
                    })
                    .collect();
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
            "aggregate" => {
                let pipeline_val = parsed
                    .get("pipeline")
                    .cloned()
                    .unwrap_or(Value::Array(vec![]));
                let stages: Vec<Document> = match pipeline_val {
                    Value::Array(arr) => arr
                        .into_iter()
                        .filter_map(|v| mongodb::bson::to_document(&v).ok())
                        .collect(),
                    _ => return Err(QfError::InvalidInput("pipeline must be an array".into())),
                };
                let mut cursor = collection
                    .aggregate(stages, None)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                let mut rows = Vec::new();
                let mut cols_set: Vec<String> = Vec::new();
                while let Some(doc) = cursor
                    .try_next()
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?
                {
                    for k in doc.keys() {
                        if !cols_set.contains(k) {
                            cols_set.push(k.clone());
                        }
                    }
                    rows.push(doc_to_map(doc));
                }
                let columns = cols_set
                    .into_iter()
                    .map(|n| ColumnInfo {
                        name: n,
                        data_type: "bson".into(),
                        nullable: Some(true),
                    })
                    .collect();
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
            "insertOne" => {
                let doc_v = parsed
                    .get("document")
                    .cloned()
                    .ok_or_else(|| QfError::InvalidInput("missing 'document'".into()))?;
                let doc = mongodb::bson::to_document(&doc_v)
                    .map_err(|e| QfError::InvalidInput(e.to_string()))?;
                let res = collection
                    .insert_one(doc, None)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                Ok(QueryResult {
                    columns: vec![],
                    rows: vec![],
                    rows_affected: Some(1),
                    execution_ms: start.elapsed().as_millis(),
                    truncated: false,
                    total_rows: None,
                    message: Some(format!("Inserted id={}", bson_to_json(res.inserted_id))),
                })
            }
            "deleteMany" => {
                let filter: Document = parsed
                    .get("filter")
                    .and_then(|v| mongodb::bson::to_document(v).ok())
                    .unwrap_or_default();
                let res = collection
                    .delete_many(filter, None)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                Ok(QueryResult {
                    columns: vec![],
                    rows: vec![],
                    rows_affected: Some(res.deleted_count),
                    execution_ms: start.elapsed().as_millis(),
                    truncated: false,
                    total_rows: None,
                    message: Some(format!("Deleted {} document(s)", res.deleted_count)),
                })
            }
            "updateMany" => {
                let filter: Document = parsed
                    .get("filter")
                    .and_then(|v| mongodb::bson::to_document(v).ok())
                    .unwrap_or_default();
                let update: Document = parsed
                    .get("update")
                    .and_then(|v| mongodb::bson::to_document(v).ok())
                    .ok_or_else(|| QfError::InvalidInput("missing 'update'".into()))?;
                let res = collection
                    .update_many(filter, update, None)
                    .await
                    .map_err(|e| QfError::Database(e.to_string()))?;
                Ok(QueryResult {
                    columns: vec![],
                    rows: vec![],
                    rows_affected: Some(res.modified_count),
                    execution_ms: start.elapsed().as_millis(),
                    truncated: false,
                    total_rows: None,
                    message: Some(format!(
                        "Matched {}, modified {}",
                        res.matched_count, res.modified_count
                    )),
                })
            }
            _ => Err(QfError::InvalidInput(format!(
                "unsupported mongo op '{}'. Use find|aggregate|insertOne|updateMany|deleteMany",
                op
            ))),
        }
    }

    async fn list_schemas(&self, handle: &str) -> QfResult<Vec<SchemaInfo>> {
        let h = {
            self.clients
                .read()
                .get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        let mut dbs = match h.client.list_database_names(None, None).await {
            Ok(dbs) => dbs,
            Err(e) => {
                let msg = e.to_string();
                if mongo_is_unauthorized(&msg) {
                    // Managed hosts (Atlas/Clever Cloud/etc.) often disallow listDatabases.
                    // Fall back to the configured database so the user can still browse collections.
                    let mut fallback = Vec::new();
                    if let Some(db) = h.default_db.clone().filter(|s| !s.trim().is_empty()) {
                        fallback.push(db);
                    }
                    if fallback.is_empty() {
                        return Err(QfError::Database(format!(
                            "{msg}. This MongoDB user cannot list databases. Add a default database in the connection settings."
                        )));
                    }
                    fallback
                } else {
                    return Err(QfError::Database(msg));
                }
            }
        };

        // Prefer configured default DB first.
        if let Some(def) = h.default_db.as_ref().filter(|s| !s.trim().is_empty()) {
            if let Some(pos) = dbs.iter().position(|d| d == def) {
                let v = dbs.remove(pos);
                dbs.insert(0, v);
            } else {
                dbs.insert(0, def.clone());
            }
        }
        // De-prioritize system DBs; keep them only if they are the only options.
        let has_non_system = dbs.iter().any(|d| !matches!(d.as_str(), "admin" | "local" | "config"));
        if has_non_system {
            dbs.retain(|d| !matches!(d.as_str(), "admin" | "local" | "config"));
        }

        Ok(dbs.into_iter().map(|n| SchemaInfo { name: n }).collect())
    }

    async fn list_tables(&self, handle: &str, schema: Option<&str>) -> QfResult<Vec<TableInfo>> {
        let h = {
            self.clients
                .read()
                .get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        let db = schema
            .map(|s| s.to_string())
            .or_else(|| h.default_db.clone())
            .ok_or_else(|| QfError::InvalidInput("MongoDB requires a database name (set default database or select one)".into()))?;
        let cols = h
            .client
            .database(&db)
            .list_collection_names(None::<mongodb::bson::Document>)
            .await
            .map_err(|e| QfError::Database(e.to_string()))?;
        Ok(cols
            .into_iter()
            .map(|n| TableInfo {
                schema: Some(db.clone()),
                name: n,
                table_type: "collection".into(),
                row_count_estimate: None,
            })
            .collect())
    }

    async fn describe_table(
        &self,
        handle: &str,
        schema: Option<&str>,
        table: &str,
    ) -> QfResult<Vec<TableColumn>> {
        // Mongo is schemaless; sample a doc to infer fields.
        let h = {
            self.clients
                .read()
                .get(handle)
                .cloned()
                .ok_or_else(|| QfError::SessionNotFound(handle.into()))?
        };
        let db = schema
            .map(|s| s.to_string())
            .or_else(|| h.default_db.clone())
            .ok_or_else(|| QfError::InvalidInput("database required".into()))?;
        let coll = h.client.database(&db).collection::<Document>(table);
        let doc = coll
            .find_one(doc! {}, None)
            .await
            .map_err(|e| QfError::Database(e.to_string()))?;
        let mut cols = Vec::new();
        if let Some(d) = doc {
            for (i, (k, v)) in d.iter().enumerate() {
                let t = match v {
                    Bson::String(_) => "string",
                    Bson::Int32(_) | Bson::Int64(_) => "int",
                    Bson::Double(_) => "double",
                    Bson::Boolean(_) => "bool",
                    Bson::DateTime(_) => "date",
                    Bson::ObjectId(_) => "objectId",
                    Bson::Array(_) => "array",
                    Bson::Document(_) => "object",
                    Bson::Null => "null",
                    _ => "mixed",
                };
                cols.push(TableColumn {
                    name: k.clone(),
                    data_type: t.into(),
                    nullable: true,
                    is_primary_key: k == "_id",
                    default_value: None,
                    ordinal: i as i32,
                });
            }
        }
        Ok(cols)
    }

    async fn preview_table(
        &self,
        handle: &str,
        req: &TablePreviewRequest,
    ) -> QfResult<QueryResult> {
        let db = req
            .schema
            .clone()
            .ok_or_else(|| QfError::InvalidInput("database required".into()))?;
        let limit = req.limit.unwrap_or(100).min(1000);
        let query = serde_json::json!({
            "db": db, "collection": req.table, "op": "find", "filter": {}, "limit": limit
        });
        self.query(
            handle,
            &QueryRequest {
                session_id: String::new(),
                sql: query.to_string(),
                params: vec![],
                limit,
                offset: 0,
            },
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qf_core::models::{ConnectionProfile, ConnectionSecret, DriverKind};

    #[test]
    fn parses_database_from_mongo_uris() {
        assert_eq!(mongo_db_from_uri("mongodb://u:p@host:27017/app?authSource=admin"), Some("app".into()));
        assert_eq!(mongo_db_from_uri("mongodb+srv://cluster.example.com/production"), Some("production".into()));
        assert_eq!(mongo_db_from_uri("mongodb://host:27017"), None);
    }

    #[test]
    fn detects_mongo_authorization_errors() {
        assert!(mongo_is_unauthorized("not authorized on admin to execute command"));
        assert!(mongo_is_unauthorized("unauthorized"));
        assert!(!mongo_is_unauthorized("connection refused"));
    }

    #[test]
    fn resolves_explicit_database_before_uri_database() {
        let mut p = ConnectionProfile {
            id: "x".into(), name: "x".into(), driver: DriverKind::Mongodb,
            host: Some("localhost".into()), port: Some(27017), username: None,
            database: Some("explicit".into()), file_path: None, uri: Some("mongodb://localhost/uri-db".into()),
            ssl: false, tls: None, ssh: None, color: None, read_only: false,
            created_at: chrono::Utc::now(), updated_at: chrono::Utc::now(), secret: None,
        };
        let s = ConnectionSecret { password: None, uri: None, ssh_password: None };
        assert_eq!(resolve_default_db(&p, &s), Some("explicit".into()));
        p.database = None;
        assert_eq!(resolve_default_db(&p, &s), Some("uri-db".into()));
    }

    #[test]
    fn converts_nested_bson_to_json() {
        let doc = doc! { "ok": true, "n": 1_i32, "nested": { "s": "x" }, "arr": [1_i32, 2_i32] };
        let map = doc_to_map(doc);
        assert_eq!(map["ok"], Value::Bool(true));
        assert_eq!(map["n"], serde_json::json!(1));
        assert_eq!(map["nested"], serde_json::json!({ "s": "x" }));
        assert_eq!(map["arr"], serde_json::json!([1, 2]));
    }
}
