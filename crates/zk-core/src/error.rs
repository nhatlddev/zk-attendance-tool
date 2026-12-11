//! Shared errors of the domain layer.

use std::fmt;

/// Result of every operation in `zk-core`.
pub type Result<T> = std::result::Result<T, CoreError>;

/// Domain error (does not depend on the UI).
#[derive(Debug, Clone)]
pub enum CoreError {
    /// Cannot connect / lost connection to the device.
    Network(String),
    /// The device returned unexpected data or an unexpected error code.
    Protocol(String),
    /// File read/write error.
    Io(String),
    /// Invalid configuration data or user input.
    InvalidInput(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::Network(message) => write!(f, "{message}"),
            CoreError::Protocol(message) => write!(f, "{message}"),
            CoreError::Io(message) => write!(f, "{message}"),
            CoreError::InvalidInput(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<std::io::Error> for CoreError {
    fn from(err: std::io::Error) -> Self {
        CoreError::Io(err.to_string())
    }
}

impl From<zkteco::ZkError> for CoreError {
    fn from(err: zkteco::ZkError) -> Self {
        match err {
            zkteco::ZkError::Network(io) => CoreError::Network(io.to_string()),
            other => CoreError::Protocol(other.to_string()),
        }
    }
}

impl From<serde_json::Error> for CoreError {
    fn from(err: serde_json::Error) -> Self {
        CoreError::Io(format!("JSON: {err}"))
    }
}
