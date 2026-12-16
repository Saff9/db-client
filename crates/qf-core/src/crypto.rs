use crate::error::{QfError, QfResult};
use aes_gcm::aead::{Aead, KeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

const NONCE_LEN: usize = 12;

/// Manages encryption for secrets at rest.
/// Key is stored in the app data dir with 0600 permissions. For a stronger model,
/// this can be replaced with OS keychain integration per-platform.
pub struct Crypto {
    cipher: Aes256Gcm,
}

impl Crypto {
    pub fn load_or_create(data_dir: &Path) -> QfResult<Self> {
        fs::create_dir_all(data_dir)?;
        let key_path = data_dir.join(".master.key");
        let key_bytes = if key_path.exists() {
            let b = fs::read(&key_path)?;
            if b.len() != 32 {
                return Err(QfError::Crypto("invalid master key length".into()));
            }
            let mut k = [0u8; 32];
            k.copy_from_slice(&b);
            k
        } else {
            let mut k = [0u8; 32];
            OsRng.fill_bytes(&mut k);
            fs::write(&key_path, &k)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600));
            }
            k
        };
        let cipher =
            Aes256Gcm::new_from_slice(&key_bytes).map_err(|e| QfError::Crypto(e.to_string()))?;
        Ok(Self { cipher })
    }

    /// Derive a deterministic key from a passphrase (alternative mode; not default).
    pub fn from_passphrase(passphrase: &str) -> QfResult<Self> {
        let mut hasher = Sha256::new();
        hasher.update(passphrase.as_bytes());
        hasher.update(b"queryforge-v1");
        let key = hasher.finalize();
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| QfError::Crypto(e.to_string()))?;
        Ok(Self { cipher })
    }

    pub fn encrypt_string(&self, plaintext: &str) -> QfResult<String> {
        let mut nonce_bytes = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ct = self
            .cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|e| QfError::Crypto(format!("encrypt: {e}")))?;
        let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ct);
        Ok(B64.encode(out))
    }

    pub fn decrypt_string(&self, encoded: &str) -> QfResult<String> {
        let data = B64
            .decode(encoded)
            .map_err(|e| QfError::Crypto(format!("base64: {e}")))?;
        if data.len() < NONCE_LEN + 1 {
            return Err(QfError::Crypto("ciphertext too short".into()));
        }
        let (nonce_bytes, ct) = data.split_at(NONCE_LEN);
        let nonce = Nonce::from_slice(nonce_bytes);
        let pt = self
            .cipher
            .decrypt(nonce, ct)
            .map_err(|_| QfError::Crypto("decrypt failed (wrong key or corrupted data)".into()))?;
        String::from_utf8(pt).map_err(|e| QfError::Crypto(e.to_string()))
    }

    pub fn encrypt_opt(&self, v: &Option<String>) -> QfResult<Option<String>> {
        match v {
            Some(s) if !s.is_empty() => Ok(Some(self.encrypt_string(s)?)),
            _ => Ok(None),
        }
    }
    pub fn decrypt_opt(&self, v: &Option<String>) -> QfResult<Option<String>> {
        match v {
            Some(s) if !s.is_empty() => Ok(Some(self.decrypt_string(s)?)),
            _ => Ok(None),
        }
    }
}

pub fn default_data_dir() -> PathBuf {
    if let Ok(p) = std::env::var("QUERYFORGE_DATA_DIR") {
        return PathBuf::from(p);
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
        .join("queryforge")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let c = Crypto::from_passphrase("test-pass").unwrap();
        let enc = c.encrypt_string("super-secret").unwrap();
        assert_ne!(enc, "super-secret");
        let dec = c.decrypt_string(&enc).unwrap();
        assert_eq!(dec, "super-secret");
    }
}
