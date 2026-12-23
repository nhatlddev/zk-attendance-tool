//! Typed errors for the store. Callers match on the variant; no SQL or
//! rusqlite types leak past this module except inside `source()`.

use std::fmt;

/// Failures a [`crate::Store`] operation can produce.
#[derive(Debug)]
pub enum StoreError {
    /// A uniqueness constraint was violated (e.g. duplicate username).
    /// Carries a human-readable description of what conflicted.
    Conflict(String),
    /// The database file could not be opened/created.
    Open(String),
    /// Caller-supplied data failed validation (e.g. an uploaded backup
    /// file that is not a usable zk-attendance database). The current
    /// database is untouched when this is returned.
    Invalid(String),
    /// Any other SQLite failure.
    Database(rusqlite::Error),
    /// The internal connection lock was poisoned by a panicking thread.
    Poisoned,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict(message) => f.write_str(message),
            Self::Open(message) => write!(f, "cannot open database: {message}"),
            Self::Invalid(message) => f.write_str(message),
            Self::Database(err) => write!(f, "database error: {err}"),
            Self::Poisoned => f.write_str("database lock poisoned"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(err) => Some(err),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Database(err)
    }
}

/// Convenience alias used across the crate.
pub type StoreResult<T> = Result<T, StoreError>;

/// Map a rusqlite error to [`StoreError::Conflict`] when it is a
/// uniqueness/primary-key violation, with `what` naming the entity.
pub(crate) fn conflict_or(err: rusqlite::Error, what: &str) -> StoreError {
    if let rusqlite::Error::SqliteFailure(ref ffi, _) = err {
        if ffi.code == rusqlite::ErrorCode::ConstraintViolation {
            return StoreError::Conflict(format!("{what} already exists"));
        }
    }
    StoreError::Database(err)
}
