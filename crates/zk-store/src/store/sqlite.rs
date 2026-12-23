//! SQLite backend: one connection behind a `Mutex` (WAL for files).
//! Repository methods live in the sibling modules (`users`, `devices`,
//! `attendance`, `reports`, `audit`, `backup`) as `impl SqliteStore`.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use rusqlite::Connection;

use crate::error::{StoreError, StoreResult};
use crate::migrations;

#[derive(Debug)]
pub struct SqliteStore {
    conn: Mutex<Connection>,
    /// Database file path, `None` for in-memory stores.
    pub(crate) path: Option<PathBuf>,
}

impl SqliteStore {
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

    pub fn open_in_memory() -> StoreResult<Self> {
        let mut conn = Connection::open_in_memory()?;
        Self::configure(&mut conn, false)?;
        Ok(Self {
            conn: Mutex::new(conn),
            path: None,
        })
    }

    pub(crate) fn configure(conn: &mut Connection, wal: bool) -> StoreResult<()> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        if wal {
            conn.execute_batch("PRAGMA journal_mode = WAL;")?;
        }
        migrations::migrate(conn)
    }

    pub(crate) fn lock(&self) -> StoreResult<MutexGuard<'_, Connection>> {
        self.conn.lock().map_err(|_| StoreError::Poisoned)
    }

    pub fn schema_version(&self) -> StoreResult<i64> {
        let conn = self.lock()?;
        Ok(conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
    }

    pub fn describe(&self) -> String {
        match &self.path {
            Some(path) => format!("sqlite {}", path.display()),
            None => "sqlite :memory:".to_string(),
        }
    }
}
