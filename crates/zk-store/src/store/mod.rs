//! The [`Store`] handle: one repository API over two backends.
//!
//! - **SQLite** (default): single file, zero config — see [`sqlite`]
//!   plus the aggregate modules (`users`, `devices`, `attendance`,
//!   `reports`, `audit`, `backup`) implemented on `SqliteStore`.
//! - **PostgreSQL**: r2d2 pool, chosen in the first-run setup wizard
//!   or via `ZK_DATABASE_URL` — see [`postgres`].
//!
//! The active backend sits behind an `RwLock<Arc<Backend>>` so the
//! setup wizard can switch databases live (connect + migrate the new
//! backend, then swap) without restarting the server. Every method
//! snapshots the current backend and delegates; in-flight calls keep
//! using the backend they started on.

mod attendance;
mod audit;
mod backup;
mod devices;
pub mod postgres;
mod reports;
pub mod sqlite;
mod users;

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};

use postgres::PgStore;
use sqlite::SqliteStore;

use crate::error::{StoreError, StoreResult};
use crate::model::{
    ApiKeyRecord, AttendanceFilter, AttendanceInsert, AuditEntry, BackendKind, DeviceStatus,
    DeviceStatusEvent, DeviceUpsert, Employee, MonthlySummaryRow, OverviewStats, Role, Session,
    StoredAttendance, StoredDevice, User,
};

pub use backup::RestoreInfo;
pub use postgres::{parse_url as parse_postgres_url, test_connection as test_postgres_connection};

/// Raw `(user_id, timestamp)` punches paired with deduplicated employee names.
pub type DailyPunches = (Vec<(String, String)>, HashMap<String, String>);

/// Escape a user search term for a `LIKE ... ESCAPE '\'` pattern and
/// wrap it in `%…%` for substring matching. Shared by both backends
/// (PostgreSQL uses `ILIKE` for the same case-insensitive semantics).
pub(crate) fn like_pattern(search: &str) -> String {
    let mut pattern = String::with_capacity(search.len() + 2);
    pattern.push('%');
    for ch in search.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('%');
    pattern
}

enum Backend {
    Sqlite(SqliteStore),
    Postgres(PgStore),
}

impl std::fmt::Debug for Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sqlite(store) => f.debug_tuple("Sqlite").field(store).finish(),
            Self::Postgres(store) => f.debug_tuple("Postgres").field(store).finish(),
        }
    }
}

/// Handle to the database. Cheap to share via `Arc<Store>`; the
/// backend can be swapped live during first-run setup.
///
/// **Threading contract:** every method is blocking. On PostgreSQL
/// the sync client internally `block_on`s its own tokio runtime, so
/// methods (and dropping the pooled clients they check out) must
/// never run on a tokio async worker thread — that panics with
/// "Cannot start a runtime from within a runtime". Callers in async
/// code must use `spawn_blocking` (the zk-api http layer does this
/// for every store-touching handler).
#[derive(Debug)]
pub struct Store {
    backend: RwLock<Arc<Backend>>,
}

macro_rules! delegate {
    ($name:ident, $ret:ty, $($arg:ident : $ty:ty),*) => {
        pub fn $name(&self, $($arg: $ty),*) -> StoreResult<$ret> {
            match &*self.snapshot()? {
                Backend::Sqlite(store) => store.$name($($arg),*),
                Backend::Postgres(store) => store.$name($($arg),*),
            }
        }
    };
}

impl Store {
    fn wrap(backend: Backend) -> Self {
        Self {
            backend: RwLock::new(Arc::new(backend)),
        }
    }

    /// Open (creating if needed) a SQLite database file.
    pub fn open(path: impl AsRef<Path>) -> StoreResult<Self> {
        Ok(Self::wrap(Backend::Sqlite(SqliteStore::open(path)?)))
    }

    /// Open a private in-memory SQLite database (tests).
    pub fn open_in_memory() -> StoreResult<Self> {
        Ok(Self::wrap(Backend::Sqlite(SqliteStore::open_in_memory()?)))
    }

    /// Connect to PostgreSQL (`postgres://…` URL), running migrations.
    pub fn open_postgres(url: &str) -> StoreResult<Self> {
        Ok(Self::wrap(Backend::Postgres(PgStore::open(url)?)))
    }

    fn snapshot(&self) -> StoreResult<Arc<Backend>> {
        self.backend
            .read()
            .map(|guard| Arc::clone(&guard))
            .map_err(|_| StoreError::Poisoned)
    }

    /// Which engine is active right now.
    pub fn backend_kind(&self) -> BackendKind {
        match self.snapshot() {
            Ok(backend) => match &*backend {
                Backend::Sqlite(_) => BackendKind::Sqlite,
                Backend::Postgres(_) => BackendKind::Postgres,
            },
            Err(_) => BackendKind::Sqlite,
        }
    }

    /// Credential-free description for logs, e.g.
    /// `sqlite ./zk-attendance.db` or `postgres db.example.com:5432/zk`.
    pub fn describe(&self) -> String {
        match self.snapshot() {
            Ok(backend) => match &*backend {
                Backend::Sqlite(store) => store.describe(),
                Backend::Postgres(store) => store.describe(),
            },
            Err(_) => "unknown".to_string(),
        }
    }

    /// Switch the live backend to a SQLite file (setup wizard). The
    /// new database is opened and migrated first; on failure the
    /// current backend keeps serving.
    pub fn switch_to_sqlite(&self, path: impl AsRef<Path>) -> StoreResult<()> {
        let backend = Backend::Sqlite(SqliteStore::open(path)?);
        self.swap(backend)
    }

    /// Switch the live backend to PostgreSQL (setup wizard).
    pub fn switch_to_postgres(&self, url: &str) -> StoreResult<()> {
        let backend = Backend::Postgres(PgStore::open(url)?);
        self.swap(backend)
    }

    fn swap(&self, backend: Backend) -> StoreResult<()> {
        let mut guard = self.backend.write().map_err(|_| StoreError::Poisoned)?;
        *guard = Arc::new(backend);
        Ok(())
    }

    pub fn schema_version(&self) -> StoreResult<i64> {
        match &*self.snapshot()? {
            Backend::Sqlite(store) => store.schema_version(),
            Backend::Postgres(store) => store.schema_version(),
        }
    }

    /// Whole-database backup bytes. SQLite only; PostgreSQL returns
    /// [`StoreError::Unsupported`] (use pg_dump).
    pub fn backup_bytes(&self) -> StoreResult<Vec<u8>> {
        match &*self.snapshot()? {
            Backend::Sqlite(store) => store.backup_bytes(),
            Backend::Postgres(_) => Err(StoreError::Unsupported(
                "database backup download is not available on PostgreSQL; \
                 use pg_dump (see docs/deployment.md)"
                    .to_string(),
            )),
        }
    }

    /// Restore an uploaded SQLite backup. PostgreSQL returns
    /// [`StoreError::Unsupported`] (use pg_restore).
    pub fn restore_bytes(&self, bytes: &[u8]) -> StoreResult<RestoreInfo> {
        match &*self.snapshot()? {
            Backend::Sqlite(store) => store.restore_bytes(bytes),
            Backend::Postgres(_) => Err(StoreError::Unsupported(
                "database restore upload is not available on PostgreSQL; \
                 use pg_restore (see docs/deployment.md)"
                    .to_string(),
            )),
        }
    }

    // ---- delegated repository API (identical on both backends) ----

    delegate!(user_count, i64,);
    delegate!(create_user, User, username: &str, password_hash: &str, role: Role, actor: &str);
    delegate!(user_by_id, Option<User>, id: i64);
    delegate!(user_by_username, Option<User>, username: &str);
    delegate!(list_users, Vec<User>,);
    delegate!(delete_user, bool, id: i64);
    delegate!(create_session, (), token_hash: &str, user_id: i64, expires_at: &str, actor: &str);
    delegate!(session_user, Option<(Session, User)>, token_hash: &str);
    delegate!(delete_session, bool, token_hash: &str);
    delegate!(delete_expired_sessions, usize, now: &str);
    delegate!(create_api_key, ApiKeyRecord, name: &str, key_hash: &str, role: Role, actor: &str);
    delegate!(api_key_by_id, Option<ApiKeyRecord>, id: i64);
    delegate!(api_key_by_hash, Option<ApiKeyRecord>, key_hash: &str);
    delegate!(list_api_keys, Vec<ApiKeyRecord>,);
    delegate!(touch_api_key, (), id: i64, actor: &str);
    delegate!(revoke_api_key, bool, id: i64, actor: &str);
    delegate!(upsert_device, (), device: &DeviceUpsert, actor: &str);
    delegate!(ensure_device, (), ip: &str, port: u16, actor: &str);
    delegate!(set_device_status, bool, ip: &str, port: u16, status: DeviceStatus, detail: &str, actor: &str);
    delegate!(record_sync, (), ip: &str, port: u16, error: Option<&str>, actor: &str);
    delegate!(device_status_history, (Vec<DeviceStatusEvent>, i64), ip: &str, port: u16, limit: u32, offset: u32);
    delegate!(list_devices, Vec<StoredDevice>,);
    delegate!(upsert_employees, usize, device_ip: &str, device_port: u16, employees: &[(String, String)], actor: &str);
    delegate!(list_employees, Vec<Employee>, device_ip: &str, device_port: u16);
    delegate!(insert_attendance, usize, records: &[AttendanceInsert], actor: &str);
    delegate!(list_attendance, (Vec<StoredAttendance>, i64), filter: &AttendanceFilter);
    delegate!(daily_punches, DailyPunches, from: &str, to: &str, device_ip: Option<&str>, user_id: Option<&str>, search: Option<&str>);
    delegate!(attendance_count, i64,);
    delegate!(audit, (), actor: &str, action: &str, detail: &str);
    delegate!(list_audit, (Vec<AuditEntry>, i64), limit: u32, offset: u32);
    delegate!(overview_stats, OverviewStats, today: &str, month: &str);
    delegate!(search_employees, (Vec<Employee>, i64), search: Option<&str>, limit: u32, offset: u32);
    delegate!(monthly_summary, Vec<MonthlySummaryRow>, from: &str, to: &str, user_id: Option<&str>, search: Option<&str>);
}
