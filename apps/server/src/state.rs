use crate::storage::Storage;
use qf_core::crypto::{default_data_dir, Crypto};
use qf_core::models::SessionInfo;
use qf_core::SessionManager;
use qf_drivers::registry::DriverRegistry;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub registry: Arc<DriverRegistry>,
    pub sessions: Arc<SessionManager>,
    pub storage: Arc<Storage>,
    pub crypto: Arc<Crypto>,
    /// maps session_id -> driver handle
    pub handles: Arc<parking_lot::RwLock<std::collections::HashMap<String, (SessionInfo, String)>>>,
}

impl AppState {
    pub fn new() -> anyhow::Result<Self> {
        let data_dir = default_data_dir();
        let crypto = Arc::new(Crypto::load_or_create(&data_dir)?);
        let storage = Arc::new(Storage::new(data_dir.clone(), crypto.clone())?);
        Ok(Self {
            registry: Arc::new(DriverRegistry::new()),
            sessions: SessionManager::new(),
            storage,
            crypto,
            handles: Arc::new(parking_lot::RwLock::new(std::collections::HashMap::new())),
        })
    }
}
