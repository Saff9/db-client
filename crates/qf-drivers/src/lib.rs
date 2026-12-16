pub mod mongodb_driver;
pub mod redis_driver;
pub mod registry;
pub mod sql;

use async_trait::async_trait;
use qf_core::models::*;
use qf_core::QfResult;

#[async_trait]
pub trait DatabaseDriver: Send + Sync {
    async fn test(&self, req: &TestConnectionRequest) -> QfResult<TestConnectionResult>;
    async fn connect(
        &self,
        profile: &ConnectionProfile,
        secret: &ConnectionSecret,
    ) -> QfResult<String>; // returns handle id
    async fn disconnect(&self, handle: &str) -> QfResult<()>;
    async fn query(&self, handle: &str, req: &QueryRequest) -> QfResult<QueryResult>;
    async fn list_schemas(&self, handle: &str) -> QfResult<Vec<SchemaInfo>>;
    async fn list_tables(&self, handle: &str, schema: Option<&str>) -> QfResult<Vec<TableInfo>>;
    async fn describe_table(
        &self,
        handle: &str,
        schema: Option<&str>,
        table: &str,
    ) -> QfResult<Vec<TableColumn>>;
    async fn preview_table(&self, handle: &str, req: &TablePreviewRequest)
        -> QfResult<QueryResult>;
}
