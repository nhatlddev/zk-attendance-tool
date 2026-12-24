//! `zk-store`: SQLite/PostgreSQL persistence for zk-attendance-tool.
//!
//! This crate is the persistence adapter of the workspace: it owns the
//! schema, migrations and every SQL statement, and exposes a small
//! repository-style API ([`Store`]) so callers (`zk-api` today, the
//! desktop app later) never write SQL themselves.
//!
//! - SQLite is bundled via `rusqlite`'s `bundled` feature, so the
//!   single-binary deployment story holds: no system SQLite needed.
//! - File databases run in WAL mode with foreign keys on.
//! - Schema upgrades are Flyway-style refinery migrations
//!   (`migrations/{sqlite,postgres}/V<n>__<name>.sql`, embedded,
//!   checksum-verified), applied idempotently on open; see
//!   [`migrations`].
//! - Secrets are never stored in plaintext: password hashes are Argon2
//!   PHC strings produced by the caller, session/API-key rows hold only
//!   SHA-256 hashes.

#![forbid(unsafe_code)]

pub mod error;
pub mod migrations;
pub mod model;
mod store;

pub use error::{StoreError, StoreResult};
pub use model::{
    ApiKeyRecord, AttendanceFilter, AttendanceInsert, AuditEntry, BackendKind, DeviceStatus,
    DeviceStatusEvent, DeviceUpsert, Employee, MonthlyDayRow, MonthlySummaryRow, OverviewStats,
    Role, Session, StoredAttendance, StoredDevice, User, SYSTEM_ACTOR,
};
pub use store::{parse_postgres_url, test_postgres_connection, RestoreInfo, Store};

/// Current UTC time formatted as `YYYY-MM-DDTHH:MM:SSZ`, the timestamp
/// format used for `created_at`-style columns in this crate.
pub fn now_utc() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}
