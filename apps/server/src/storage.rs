use chrono::Utc;
use parking_lot::RwLock;
use qf_core::crypto::Crypto;
use qf_core::error::{QfError, QfResult};
use qf_core::models::{
    new_id, ConnectionProfile, ConnectionProfilePublic, ConnectionSecret, DriverKind, HistoryEntry,
    UpsertConnectionRequest,
};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

pub struct Storage {
    data_dir: PathBuf,
    connections_path: PathBuf,
    history_path: PathBuf,
    crypto: Arc<Crypto>,
    lock: RwLock<()>,
}

impl Storage {
    pub fn new(data_dir: PathBuf, crypto: Arc<Crypto>) -> QfResult<Self> {
        fs::create_dir_all(&data_dir)?;
        let connections_path = data_dir.join("connections.json");
        let history_path = data_dir.join("history.json");
        if !connections_path.exists() {
            fs::write(&connections_path, "[]")?;
        }
        if !history_path.exists() {
            fs::write(&history_path, "[]")?;
        }
        Ok(Self {
            data_dir,
            connections_path,
            history_path,
            crypto,
            lock: RwLock::new(()),
        })
    }

    pub fn data_dir(&self) -> &PathBuf {
        &self.data_dir
    }

    fn read_connections(&self) -> QfResult<Vec<ConnectionProfile>> {
        let data = fs::read_to_string(&self.connections_path)?;
        let mut list: Vec<ConnectionProfile> = serde_json::from_str(&data).unwrap_or_default();
        // Decrypt secrets in-memory
        for p in &mut list {
            if let Some(sec) = p.secret.as_mut() {
                sec.password = self.crypto.decrypt_opt(&sec.password).unwrap_or(None);
                sec.uri = self.crypto.decrypt_opt(&sec.uri).unwrap_or(None);
                sec.ssh_password = self.crypto.decrypt_opt(&sec.ssh_password).unwrap_or(None);
            }
        }
        Ok(list)
    }

    fn write_connections(&self, list: &[ConnectionProfile]) -> QfResult<()> {
        // Encrypt secrets before writing
        let mut to_store: Vec<ConnectionProfile> = list.to_vec();
        for p in &mut to_store {
            if let Some(sec) = p.secret.as_mut() {
                sec.password = self.crypto.encrypt_opt(&sec.password)?;
                sec.uri = self.crypto.encrypt_opt(&sec.uri)?;
                sec.ssh_password = self.crypto.encrypt_opt(&sec.ssh_password)?;
            }
        }
        let data = serde_json::to_string_pretty(&to_store)?;
        let tmp = self.connections_path.with_extension("json.tmp");
        fs::write(&tmp, data)?;
        fs::rename(tmp, &self.connections_path)?;
        Ok(())
    }

    pub fn list_connections(&self) -> QfResult<Vec<ConnectionProfilePublic>> {
        let _g = self.lock.read();
        let list = self.read_connections()?;
        Ok(list.iter().map(ConnectionProfilePublic::from).collect())
    }

    pub fn get_connection(&self, id: &str) -> QfResult<ConnectionProfile> {
        let _g = self.lock.read();
        let list = self.read_connections()?;
        list.into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| QfError::ConnectionNotFound(id.to_string()))
    }

    pub fn upsert_connection(
        &self,
        req: UpsertConnectionRequest,
    ) -> QfResult<ConnectionProfilePublic> {
        let _g = self.lock.write();
        let mut list = self.read_connections()?;
        let driver = DriverKind::from_str(&req.driver)
            .ok_or_else(|| QfError::UnsupportedDriver(req.driver.clone()))?;
        let now = Utc::now();
        let id = req.id.clone().unwrap_or_else(|| new_id("conn"));
        let secret = ConnectionSecret {
            password: req.password.clone(),
            uri: req.uri.clone(),
            ssh_password: req.ssh.as_ref().and_then(|s| s.password.clone()),
        };
        if let Some(existing) = list.iter_mut().find(|p| p.id == id) {
            existing.name = req.name;
            existing.driver = driver;
            existing.host = req.host;
            existing.port = req.port;
            existing.username = req.username;
            existing.database = req.database;
            existing.file_path = req.file_path;
            // Don't store plaintext uri in top-level if secret has it; keep none
            existing.uri = None;
            existing.ssl = req.ssl.unwrap_or(false);
            existing.tls = req.tls;
            existing.ssh = req.ssh.map(|mut s| {
                s.password = None;
                s
            }); // strip password from ssh config
            existing.color = req.color;
            existing.read_only = req.read_only.unwrap_or(false);
            existing.updated_at = now;
            // merge secret: if new password not provided, keep old
            let old = existing.secret.clone().unwrap_or_default();
            existing.secret = Some(ConnectionSecret {
                password: secret.password.or(old.password),
                uri: secret.uri.or(old.uri),
                ssh_password: secret.ssh_password.or(old.ssh_password),
            });
            let public = ConnectionProfilePublic::from(&*existing);
            self.write_connections(&list)?;
            return Ok(public);
        }

        let profile = ConnectionProfile {
            id: id.clone(),
            name: req.name,
            driver,
            host: req.host,
            port: req.port,
            username: req.username,
            database: req.database,
            file_path: req.file_path,
            uri: None,
            ssl: req.ssl.unwrap_or(false),
            tls: req.tls,
            ssh: req.ssh.map(|mut s| {
                s.password = None;
                s
            }),
            color: req.color,
            read_only: req.read_only.unwrap_or(false),
            created_at: now,
            updated_at: now,
            secret: Some(secret),
        };
        let public = ConnectionProfilePublic::from(&profile);
        list.push(profile);
        self.write_connections(&list)?;
        Ok(public)
    }

    pub fn delete_connection(&self, id: &str) -> QfResult<()> {
        let _g = self.lock.write();
        let mut list = self.read_connections()?;
        let before = list.len();
        list.retain(|p| p.id != id);
        if list.len() == before {
            return Err(QfError::ConnectionNotFound(id.to_string()));
        }
        self.write_connections(&list)?;
        Ok(())
    }

    // History
    pub fn list_history(&self, limit: usize) -> QfResult<Vec<HistoryEntry>> {
        let _g = self.lock.read();
        let data = fs::read_to_string(&self.history_path)?;
        let mut list: Vec<HistoryEntry> = serde_json::from_str(&data).unwrap_or_default();
        list.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        list.truncate(limit);
        Ok(list)
    }

    pub fn append_history(&self, entry: HistoryEntry) -> QfResult<()> {
        let _g = self.lock.write();
        let data = fs::read_to_string(&self.history_path)?;
        let mut list: Vec<HistoryEntry> = serde_json::from_str(&data).unwrap_or_default();
        list.push(entry);
        // cap history
        if list.len() > 2000 {
            let drain = list.len() - 2000;
            list.drain(0..drain);
        }
        let tmp = self.history_path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(&list)?)?;
        fs::rename(tmp, &self.history_path)?;
        Ok(())
    }

    pub fn clear_history(&self) -> QfResult<()> {
        let _g = self.lock.write();
        fs::write(&self.history_path, "[]")?;
        Ok(())
    }
}
