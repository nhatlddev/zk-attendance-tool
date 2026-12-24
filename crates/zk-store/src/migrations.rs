//! Schema migrations, tracked with SQLite's `user_version` pragma.
//!
//! Each migration runs in its own transaction and bumps `user_version`
//! to its index + 1, so opening an existing database is idempotent and
//! a crash mid-migration cannot leave a half-applied schema. Never edit
//! a shipped migration; append a new one instead.

use rusqlite::Connection;

use crate::error::StoreResult;

/// Ordered schema migrations; `MIGRATIONS[i]` upgrades version `i` to
/// `i + 1`.
const MIGRATIONS: &[&str] = &[
    // v1: Phase 1 server schema — accounts, sessions, API keys,
    // devices, employees, attendance records, audit log.
    "
    CREATE TABLE users (
        id INTEGER PRIMARY KEY,
        username TEXT NOT NULL UNIQUE,
        password_hash TEXT NOT NULL,
        role TEXT NOT NULL CHECK (role IN ('admin', 'viewer')),
        created_at TEXT NOT NULL,
        disabled INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE sessions (
        token_hash TEXT PRIMARY KEY,
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        expires_at TEXT NOT NULL,
        created_at TEXT NOT NULL
    );
    CREATE INDEX idx_sessions_user ON sessions(user_id);
    CREATE TABLE api_keys (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        key_hash TEXT NOT NULL UNIQUE,
        role TEXT NOT NULL CHECK (role IN ('admin', 'viewer')),
        created_at TEXT NOT NULL,
        last_used_at TEXT,
        revoked INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE devices (
        ip TEXT NOT NULL,
        port INTEGER NOT NULL,
        serial TEXT,
        name TEXT,
        model TEXT,
        firmware TEXT,
        users_count INTEGER,
        records_count INTEGER,
        first_seen TEXT NOT NULL,
        last_seen TEXT NOT NULL,
        PRIMARY KEY (ip, port)
    );
    CREATE TABLE employees (
        device_ip TEXT NOT NULL,
        device_port INTEGER NOT NULL,
        user_id_on_device TEXT NOT NULL,
        name TEXT NOT NULL DEFAULT '',
        privilege INTEGER NOT NULL DEFAULT 0,
        updated_at TEXT NOT NULL,
        PRIMARY KEY (device_ip, device_port, user_id_on_device)
    );
    CREATE TABLE attendance_records (
        id INTEGER PRIMARY KEY,
        device_ip TEXT NOT NULL,
        device_port INTEGER NOT NULL,
        user_id_on_device TEXT NOT NULL,
        timestamp TEXT NOT NULL,
        status INTEGER NOT NULL,
        punch INTEGER NOT NULL,
        source TEXT NOT NULL,
        created_at TEXT NOT NULL,
        UNIQUE (device_ip, device_port, user_id_on_device, timestamp, status, punch)
    );
    CREATE INDEX idx_attendance_ts ON attendance_records(timestamp);
    CREATE INDEX idx_attendance_device ON attendance_records(device_ip, device_port);
    CREATE TABLE audit_log (
        id INTEGER PRIMARY KEY,
        ts TEXT NOT NULL,
        actor TEXT NOT NULL,
        action TEXT NOT NULL,
        detail TEXT NOT NULL DEFAULT ''
    );
    CREATE INDEX idx_audit_ts ON audit_log(ts);
    ",
    // v2: Phase 2 device status tracking + sync state.
    "
    ALTER TABLE devices ADD COLUMN status TEXT NOT NULL DEFAULT 'unknown'
        CHECK (status IN ('unknown', 'online', 'offline'));
    ALTER TABLE devices ADD COLUMN last_sync_at TEXT;
    ALTER TABLE devices ADD COLUMN last_error TEXT;
    CREATE TABLE device_status_events (
        id INTEGER PRIMARY KEY,
        device_ip TEXT NOT NULL,
        device_port INTEGER NOT NULL,
        status TEXT NOT NULL CHECK (status IN ('unknown', 'online', 'offline')),
        ts TEXT NOT NULL,
        detail TEXT NOT NULL DEFAULT ''
    );
    CREATE INDEX idx_device_status_ts
        ON device_status_events(device_ip, device_port, ts);
    ",
    // v3: professional audit columns on every table (created_at /
    // modified_at / created_by / modified_by, UTC RFC3339 text), modeled
    // on a JPA BaseEntity. Existing rows backfill from their domain
    // timestamp where one exists; actor defaults to 'system'.
    "
    ALTER TABLE users ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
    ALTER TABLE users ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
    ALTER TABLE users ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
    UPDATE users SET modified_at = created_at;
    ALTER TABLE sessions ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
    ALTER TABLE sessions ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
    ALTER TABLE sessions ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
    UPDATE sessions SET modified_at = created_at;
    ALTER TABLE api_keys ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
    ALTER TABLE api_keys ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
    ALTER TABLE api_keys ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
    UPDATE api_keys SET modified_at = COALESCE(last_used_at, created_at);
    ALTER TABLE devices ADD COLUMN created_at TEXT NOT NULL DEFAULT '';
    ALTER TABLE devices ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
    ALTER TABLE devices ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
    ALTER TABLE devices ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
    UPDATE devices SET created_at = first_seen, modified_at = last_seen;
    ALTER TABLE employees RENAME COLUMN updated_at TO modified_at;
    ALTER TABLE employees ADD COLUMN created_at TEXT NOT NULL DEFAULT '';
    ALTER TABLE employees ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
    ALTER TABLE employees ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
    UPDATE employees SET created_at = modified_at;
    ALTER TABLE attendance_records ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
    ALTER TABLE attendance_records ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
    ALTER TABLE attendance_records ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
    UPDATE attendance_records SET modified_at = created_at;
    ALTER TABLE audit_log ADD COLUMN created_at TEXT NOT NULL DEFAULT '';
    ALTER TABLE audit_log ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
    ALTER TABLE audit_log ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
    ALTER TABLE audit_log ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
    UPDATE audit_log SET created_at = ts, modified_at = ts,
        created_by = actor, modified_by = actor;
    ALTER TABLE device_status_events ADD COLUMN created_at TEXT NOT NULL DEFAULT '';
    ALTER TABLE device_status_events ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
    ALTER TABLE device_status_events ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
    ALTER TABLE device_status_events ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
    UPDATE device_status_events SET created_at = ts, modified_at = ts;
    ",
];

/// Current schema version this build expects.
pub fn latest_version() -> i64 {
    MIGRATIONS.len() as i64
}

/// Apply every pending migration. Safe to call on every open.
pub fn migrate(conn: &mut Connection) -> StoreResult<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    for (index, sql) in MIGRATIONS.iter().enumerate() {
        let target = index as i64 + 1;
        if current >= target {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        // PRAGMA does not accept bound parameters; target is our own
        // integer, never user input.
        tx.execute_batch(&format!("PRAGMA user_version = {target}"))?;
        tx.commit()?;
    }
    Ok(())
}
