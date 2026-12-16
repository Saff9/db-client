// Integration tests that use a real SQLite in-memory/database file via the Rust driver.
// Run with: cargo test -p qf-server

use qf_core::models::*;
use qf_drivers::registry::DriverRegistry;

#[tokio::test]
async fn sqlite_query_and_schema_flow() {
    let registry = DriverRegistry::new();
    let driver = registry.get(&DriverKind::Sqlite).unwrap();

    let profile = ConnectionProfile {
        id: "test-sqlite".into(),
        name: "Test".into(),
        driver: DriverKind::Sqlite,
        host: None,
        port: None,
        username: None,
        database: None,
        file_path: Some(":memory:".into()),
        uri: Some("sqlite::memory:".into()),
        ssl: false,
        tls: None,
        ssh: None,
        color: None,
        read_only: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        secret: None,
    };
    let handle = driver
        .connect(&profile, &ConnectionSecret::default())
        .await
        .unwrap();

    let create = driver
        .query(
            &handle,
            &QueryRequest {
                session_id: String::new(),
                sql: "CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT NOT NULL, active BOOLEAN)".into(),
                params: vec![],
                limit: 0,
                offset: 0,
            },
        )
        .await
        .unwrap();
    assert!(create.message.is_some());

    let insert = driver
        .query(
            &handle,
            &QueryRequest {
                session_id: String::new(),
                sql: "INSERT INTO users (id, name, active) VALUES (1, 'Ada', 1), (2, 'Grace', 0)"
                    .into(),
                params: vec![],
                limit: 0,
                offset: 0,
            },
        )
        .await
        .unwrap();
    assert_eq!(insert.rows_affected, Some(2));

    let result = driver
        .query(
            &handle,
            &QueryRequest {
                session_id: String::new(),
                sql: "SELECT id, name, active FROM users ORDER BY id".into(),
                params: vec![],
                limit: 100,
                offset: 0,
            },
        )
        .await
        .unwrap();
    assert_eq!(result.rows.len(), 2);
    assert_eq!(result.columns.len(), 3);
    assert_eq!(result.rows[0].get("name").unwrap().as_str(), Some("Ada"));

    let schemas = driver.list_schemas(&handle).await.unwrap();
    assert_eq!(schemas[0].name, "main");

    let tables = driver.list_tables(&handle, Some("main")).await.unwrap();
    assert!(tables.iter().any(|t| t.name == "users"));

    let cols = driver
        .describe_table(&handle, Some("main"), "users")
        .await
        .unwrap();
    assert!(cols.iter().any(|c| c.name == "id" && c.is_primary_key));

    let preview = driver
        .preview_table(
            &handle,
            &TablePreviewRequest {
                session_id: String::new(),
                schema: Some("main".into()),
                table: "users".into(),
                limit: Some(10),
                offset: None,
                order_by: Some("id".into()),
                order_dir: Some("asc".into()),
                filter: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(preview.rows.len(), 2);

    driver.disconnect(&handle).await.unwrap();
}

#[tokio::test]
async fn unsupported_driver_returns_error() {
    let registry = DriverRegistry::new();
    assert!(registry.get_by_name("oracle").is_err());
}
