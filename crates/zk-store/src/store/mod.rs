//! The [`Store`] handle and connection setup. Repository methods live
//! in the sibling modules, one per aggregate:
//!
//! - [`users`] — accounts, sessions, API keys
//! - [`devices`] — devices and their employees
//! - [`attendance`] — attendance records
//! - [`audit`] — audit log
//! - [`reports`] — overview stats, employee search, monthly summary
//! - [`backup`] — whole-database backup download / restore upload
//!
//! All methods take `&self`; a `Mutex` serializes access to the single
//! SQLite connection, which is plenty for a LAN attendance server and
//! keeps callers free of connection-pool concerns.

mod attendance;
mod audit;
mod backup;
mod devices;
mod reports;
mod users;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use rusqlite::Connection;

use crate::error::{StoreError, StoreResult};
use crate::migrations;

pub use backup::RestoreInfo;

/// Handle to the SQLite database. Cheap to share via `Arc<Store>`.
#[derive(Debug)]
pub struct Store {
    conn: Mutex<Connection>,
    /// Database file path, `None` for in-memory stores. Restore needs
    /// it to know whether WAL should be re-enabled afterwards.
    path: Option<PathBuf>,
}

impl Store {
    /// Open (creating if needed) the database file at `path`, apply
    /// pending migrations, and enable WAL + foreign keys.
    pub fn open(path: impl AsRef<Path>) -> StoreResult<Self> {
        let path = path.as_ref();
        let mut conn = Connection::open(path)
            .map_err(|err| StoreError::Open(format!("{}: {err}", path.display())))?;
        Self::configure(&mut conn, true)?;
        Ok(Self {
            conn: Mutex::new(conn),
            path: Some(path.to_path_buf()),
        })
    }

    /// Open a private in-memory database (tests, ephemeral runs).
    pub fn open_in_memory() -> StoreResult<Self> {
        let mut conn = Connection::open_in_memory()?;
        Self::configure(&mut conn, false)?;
        Ok(Self {
            conn: Mutex::new(conn),
            path: None,
        })
    }

    fn configure(conn: &mut Connection, wal: bool) -> StoreResult<()> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        if wal {
            // WAL lets readers proceed while a sync writes; the mode is
            // persistent in the database file.
            conn.execute_batch("PRAGMA journal_mode = WAL;")?;
        }
        migrations::migrate(conn)
    }

    /// Lock the connection, mapping a poisoned mutex to a store error
    /// instead of panicking in request handlers.
    pub(crate) fn lock(&self) -> StoreResult<MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| StoreError::Poisoned)
    }

    /// Schema version of the opened database (diagnostics/tests).
    pub fn schema_version(&self) -> StoreResult<i64> {
        let conn = self.lock()?;
        Ok(conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
    }
}
