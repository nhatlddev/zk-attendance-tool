//! Typed errors for the store. Callers match on the variant; no SQL or
//! driver types leak past this module.

use std::fmt;

/// Failures a [`crate::Store`] operation can produce.
#[derive(Debug)]
pub enum StoreError {
    /// A uniqueness constraint was violated (e.g. duplicate username).
    Conflict(String),
    /// The database could not be opened/connected. Messages never
    /// contain credentials (connection URLs are redacted by callers).
    Open(String),
    /// Caller-supplied data failed validation (e.g. an uploaded backup
    /// file that is not a usable zk-attendance database).
    Invalid(String),
    /// The operation is not supported by the active backend (e.g.
    /// file backup/restore on PostgreSQL — use pg_dump/pg_restore).
    Unsupported(String),
    /// Any other database failure (message only).
    Database(String),
    /// The internal connection lock was poisoned by a panicking thread.
    Poisoned,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Conflict(message) => f.write_str(message),
            Self::Open(message) => write!(f, "cannot open database: {message}"),
            Self::Invalid(message) | Self::Unsupported(message) => f.write_str(message),
            Self::Database(message) => write!(f, "database error: {message}"),
            Self::Poisoned => f.write_str("database lock poisoned"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Database(err.to_string())
    }
}

impl From<postgres::Error> for StoreError {
    fn from(err: postgres::Error) -> Self {
        // postgres::Error's Display is just "db error"; surface the
        // server message + SQLSTATE (never credentials) so failures
        // are diagnosable from logs.
        match err.as_db_error() {
            Some(db) => Self::Database(format!("{} (SQLSTATE {})", db.message(), db.code().code())),
            None => Self::Database(err.to_string()),
        }
    }
}

/// Convenience alias used across the crate.
pub type StoreResult<T> = Result<T, StoreError>;

/// Map a rusqlite error to [`StoreError::Conflict`] on uniqueness
/// violations, with `what` naming the entity.
pub(crate) fn conflict_or(err: rusqlite::Error, what: &str) -> StoreError {
    if let rusqlite::Error::SqliteFailure(ref ffi, _) = err {
        if ffi.code == rusqlite::ErrorCode::ConstraintViolation {
            return StoreError::Conflict(format!("{what} already exists"));
        }
    }
    StoreError::Database(err.to_string())
}

/// PostgreSQL twin of [`conflict_or`] (SQLSTATE 23505).
pub(crate) fn pg_conflict_or(err: postgres::Error, what: &str) -> StoreError {
    if err.code() == Some(&postgres::error::SqlState::UNIQUE_VIOLATION) {
        return StoreError::Conflict(format!("{what} already exists"));
    }
    StoreError::from(err)
}
