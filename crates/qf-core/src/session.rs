use crate::error::{QfError, QfResult};
use crate::models::{new_id, DriverKind, SessionInfo};
use chrono::Utc;
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::Arc;

/// Opaque session handle stored by the session manager. The actual connection object
/// is owned by the driver layer via a trait object; here we keep metadata + a handle key.
/// The driver layer holds its own map of session_id -> live connection.
#[derive(Clone)]
pub struct SessionMeta {
    pub info: SessionInfo,
}

#[derive(Default)]
pub struct SessionManager {
    sessions: RwLock<HashMap<String, SessionMeta>>,
}

impl SessionManager {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            sessions: RwLock::new(HashMap::new()),
        })
    }

    pub fn create(
        &self,
        connection_id: String,
        driver: DriverKind,
        database: Option<String>,
    ) -> SessionInfo {
        let info = SessionInfo {
            session_id: new_id("sess"),
            connection_id,
            driver,
            connected_at: Utc::now(),
            database,
        };
        self.sessions
            .write()
            .insert(info.session_id.clone(), SessionMeta { info: info.clone() });
        info
    }

    pub fn get(&self, session_id: &str) -> QfResult<SessionInfo> {
        self.sessions
            .read()
            .get(session_id)
            .map(|s| s.info.clone())
            .ok_or_else(|| QfError::SessionNotFound(session_id.to_string()))
    }

    pub fn remove(&self, session_id: &str) -> Option<SessionInfo> {
        self.sessions.write().remove(session_id).map(|s| s.info)
    }

    pub fn list(&self) -> Vec<SessionInfo> {
        self.sessions
            .read()
            .values()
            .map(|s| s.info.clone())
            .collect()
    }

    pub fn list_for_connection(&self, connection_id: &str) -> Vec<SessionInfo> {
        self.sessions
            .read()
            .values()
            .filter(|s| s.info.connection_id == connection_id)
            .map(|s| s.info.clone())
            .collect()
    }
}
