use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum QfError {
    #[error("connection not found: {0}")]
    ConnectionNotFound(String),
    #[error("session not found: {0}")]
    SessionNotFound(String),
    #[error("unsupported driver: {0}")]
    UnsupportedDriver(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("authentication error: {0}")]
    Auth(String),
    #[error("database error: {0}")]
    Database(String),
    #[error("crypto error: {0}")]
    Crypto(String),
    #[error("io error: {0}")]
    Io(String),
    #[error("internal error: {0}")]
    Internal(String),
}

pub type QfResult<T> = Result<T, QfError>;

impl From<std::io::Error> for QfError {
    fn from(e: std::io::Error) -> Self {
        QfError::Io(e.to_string())
    }
}
impl From<serde_json::Error> for QfError {
    fn from(e: serde_json::Error) -> Self {
        QfError::Internal(e.to_string())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub error: String,
    pub code: String,
}

impl QfError {
    pub fn code(&self) -> &'static str {
        match self {
            QfError::ConnectionNotFound(_) => "CONNECTION_NOT_FOUND",
            QfError::SessionNotFound(_) => "SESSION_NOT_FOUND",
            QfError::UnsupportedDriver(_) => "UNSUPPORTED_DRIVER",
            QfError::InvalidInput(_) => "INVALID_INPUT",
            QfError::Auth(_) => "AUTH_ERROR",
            QfError::Database(_) => "DATABASE_ERROR",
            QfError::Crypto(_) => "CRYPTO_ERROR",
            QfError::Io(_) => "IO_ERROR",
            QfError::Internal(_) => "INTERNAL_ERROR",
        }
    }
    pub fn to_response(&self) -> ErrorResponse {
        ErrorResponse {
            error: self.to_string(),
            code: self.code().to_string(),
        }
    }
}
