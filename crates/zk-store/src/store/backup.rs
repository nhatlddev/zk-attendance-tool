//! Whole-database backup and restore.
//!
//! Backup uses SQLite's online backup API, so the snapshot is a
//! consistent standalone database file even while the server keeps
//! running (WAL included — no need to copy `-wal`/`-shm` sidecars).
//!
//! Restore is deliberately paranoid, because it replaces everything
//! (accounts, sessions, attendance): the uploaded bytes are fully
//! validated in a temp file first — SQLite header, `integrity_check`,
//! schema version this build understands, and the tables every
//! zk-attendance database must have — and only then copied over the
//! live database with the same backup API. Any validation failure
//! returns [`StoreError::Invalid`] with the live database untouched.
//! A backup from an older schema is upgraded in place by the normal
//! migrations after the copy.
//!
//! Temp files hold a full copy of the database (password hashes
//! included), so they are created owner-only where the OS supports it
//! and always removed afterwards, sidecars included.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::Connection;

use super::sqlite::SqliteStore;
use crate::error::{StoreError, StoreResult};
use crate::migrations;

/// First 16 bytes of every SQLite database file.
const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

/// Tables a restorable backup must contain (present since schema v1).
const REQUIRED_TABLES: [&str; 4] = ["users", "devices", "attendance_records", "audit_log"];

/// Outcome of a successful [`Store::restore_bytes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestoreInfo {
    /// Schema version of the uploaded backup (refinery history,
    /// or the legacy `PRAGMA user_version` marker),
    /// before any upgrade migrations were applied to it.
    pub from_version: i64,
}

/// A uniquely named temp file that removes itself (and any SQLite
/// `-wal`/`-shm`/`-journal` sidecars) on drop.
struct TempDbFile {
    path: PathBuf,
}

impl TempDbFile {
    /// Create a fresh empty temp file (owner-only on Unix) with a
    /// name no other backup/restore in this process will reuse.
    fn create(tag: &str) -> StoreResult<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        for _ in 0..100 {
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "zk-attendance-{tag}-{}-{seq}-{nanos}.db",
                std::process::id()
            ));
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(file) => {
                    drop(file);
                    return Ok(Self { path });
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => {
                    return Err(StoreError::Open(format!(
                        "cannot create temp file {}: {err}",
                        path.display()
                    )));
                }
            }
        }
        Err(StoreError::Open(
            "cannot create a unique temp file for backup/restore".to_string(),
        ))
    }
}

impl Drop for TempDbFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut sidecar = self.path.clone().into_os_string();
            sidecar.push(suffix);
            let _ = std::fs::remove_file(PathBuf::from(sidecar));
        }
    }
}

impl SqliteStore {
    /// Snapshot the whole database as standalone SQLite file bytes,
    /// via the online backup API (consistent even mid-write).
    pub fn backup_bytes(&self) -> StoreResult<Vec<u8>> {
        let temp = TempDbFile::create("backup")?;
        {
            let conn = self.lock()?;
            conn.backup(rusqlite::MAIN_DB, &temp.path, None)?;
        }
        std::fs::read(&temp.path)
            .map_err(|err| StoreError::Open(format!("cannot read backup temp file: {err}")))
    }

    /// Replace the whole database with an uploaded backup.
    ///
    /// Validates `bytes` first (see module docs); invalid input
    /// returns [`StoreError::Invalid`] and leaves the current
    /// database untouched. On success the connection pragmas are
    /// re-applied and pending migrations run, so an older backup is
    /// upgraded to the current schema.
    pub fn restore_bytes(&self, bytes: &[u8]) -> StoreResult<RestoreInfo> {
        if bytes.len() < SQLITE_MAGIC.len() || &bytes[..SQLITE_MAGIC.len()] != SQLITE_MAGIC {
            return Err(StoreError::Invalid(
                "not a SQLite database file (bad header); upload a backup \
                 downloaded from this server"
                    .to_string(),
            ));
        }
        let temp = TempDbFile::create("restore")?;
        std::fs::OpenOptions::new()
            .write(true)
            .open(&temp.path)
            .and_then(|mut file| file.write_all(bytes))
            .map_err(|err| StoreError::Open(format!("cannot write restore temp file: {err}")))?;
        let from_version = validate_backup(&temp.path)?;

        let mut conn = self.lock()?;
        conn.restore(
            rusqlite::MAIN_DB,
            &temp.path,
            None::<fn(rusqlite::backup::Progress)>,
        )?;
        // The copy replaced schema + pragmas persisted in the file;
        // re-apply connection settings (and WAL for file databases)
        // and upgrade an older schema, exactly as on open.
        Self::configure(&mut conn, self.path.is_some())?;
        Ok(RestoreInfo { from_version })
    }
}

/// Open an uploaded backup read-only-ish and check it is a healthy
/// zk-attendance database this build can restore. Returns its schema
/// version. Every failure is [`StoreError::Invalid`] with a message
/// an admin can act on.
fn validate_backup(path: &std::path::Path) -> StoreResult<i64> {
    let invalid = |message: String| StoreError::Invalid(message);
    let conn = Connection::open(path)
        .map_err(|err| invalid(format!("cannot open uploaded database: {err}")))?;

    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|err| invalid(format!("uploaded database is unreadable: {err}")))?;
    if integrity != "ok" {
        return Err(invalid(format!(
            "uploaded database failed its integrity check: {integrity}"
        )));
    }

    // Accept both refinery-history backups and pre-refinery ones
    // (legacy user_version marker only); take the higher signal so
    // a newer backup is rejected whichever marker it carries.
    let version = migrations::sqlite_schema_version(&conn)
        .map_err(|err| invalid(format!("uploaded database is unreadable: {err}")))?
        .max(
            conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
                .map_err(|err| invalid(format!("uploaded database is unreadable: {err}")))?,
        );
    let latest = migrations::latest_version();
    if !(1..=latest).contains(&version) {
        return Err(invalid(format!(
            "unsupported backup schema version {version}: this build \
             restores versions 1..={latest} (a newer backup needs a \
             newer server)"
        )));
    }

    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
        .map_err(|err| invalid(format!("uploaded database is unreadable: {err}")))?;
    let tables: Vec<String> = stmt
        .query_map([], |row| row.get(0))
        .and_then(|rows| rows.collect::<Result<Vec<_>, _>>())
        .map_err(|err| invalid(format!("uploaded database is unreadable: {err}")))?;
    let missing: Vec<&str> = REQUIRED_TABLES
        .iter()
        .filter(|table| !tables.iter().any(|name| name == *table))
        .copied()
        .collect();
    if !missing.is_empty() {
        return Err(invalid(format!(
            "uploaded file is not a zk-attendance backup: missing \
             table(s) {}",
            missing.join(", ")
        )));
    }
    Ok(version)
}
