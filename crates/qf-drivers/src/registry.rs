use crate::mongodb_driver::MongoDriver;
use crate::redis_driver::RedisDriver;
use crate::sql::SqlDriver;
use crate::DatabaseDriver;
use qf_core::error::{QfError, QfResult};
use qf_core::models::DriverKind;
use std::collections::HashMap;
use std::sync::Arc;

pub struct DriverRegistry {
    drivers: HashMap<String, Arc<dyn DatabaseDriver>>,
}

impl DriverRegistry {
    pub fn new() -> Self {
        let mut drivers: HashMap<String, Arc<dyn DatabaseDriver>> = HashMap::new();
        let sql = Arc::new(SqlDriver::new());
        drivers.insert("postgres".into(), sql.clone());
        drivers.insert("mysql".into(), sql.clone());
        drivers.insert("mariadb".into(), sql.clone());
        drivers.insert("sqlite".into(), sql.clone());
        drivers.insert("mongodb".into(), Arc::new(MongoDriver::new()));
        drivers.insert("redis".into(), Arc::new(RedisDriver::new()));
        Self { drivers }
    }

    pub fn get(&self, kind: &DriverKind) -> QfResult<Arc<dyn DatabaseDriver>> {
        self.drivers
            .get(kind.as_str())
            .cloned()
            .ok_or_else(|| QfError::UnsupportedDriver(kind.as_str().to_string()))
    }

    pub fn get_by_name(&self, name: &str) -> QfResult<Arc<dyn DatabaseDriver>> {
        let kind = DriverKind::from_str(name)
            .ok_or_else(|| QfError::UnsupportedDriver(name.to_string()))?;
        self.get(&kind)
    }

    pub fn supported(&self) -> Vec<&'static str> {
        vec!["postgres", "mysql", "mariadb", "sqlite", "mongodb", "redis"]
    }
}

impl Default for DriverRegistry {
    fn default() -> Self {
        Self::new()
    }
}
