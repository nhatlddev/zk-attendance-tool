//! Schema migrations via [refinery](https://github.com/rust-db/refinery)
//! (Flyway-style): versioned SQL files under
//! `crates/zk-store/migrations/{sqlite,postgres}/V<n>__<name>.sql`,
//! embedded into the binary, applied on open, and recorded with
//! checksums in `refinery_schema_history`. Editing an applied
//! migration fails checksum verification on the next open — always
//! append a new `V<n+1>__….sql` to **both** backend folders instead.
//!
//! Databases created before refinery (schema v1–v3 tracked by
//! SQLite's `PRAGMA user_version` / PostgreSQL's
//! `zk_schema_migrations`) are baselined on first open: refinery's
//! `Target::FakeVersion` records the already-applied versions in
//! the history table (with the real names/checksums) without
//! re-running their SQL, then normal migration continues. The old
//! markers are kept in sync afterwards so older binaries and
//! backup validation still read the right version.
//!
//! All pending migrations run grouped in a single transaction
//! (both backends have transactional DDL), so a crash mid-upgrade
//! cannot leave a half-applied schema or history rows without the
//! schema they describe. Callers must run this on a blocking
//! thread / at startup — the drivers are synchronous.

use postgres::Client as PgClient;
use refinery::{Runner, Target};
use rusqlite::Connection;

use crate::error::{StoreError, StoreResult};

mod sqlite_migrations {
    use refinery::embed_migrations;
    embed_migrations!("migrations/sqlite");
}

mod postgres_migrations {
    use refinery::embed_migrations;
    embed_migrations!("migrations/postgres");
}

/// Current schema version this build expects (highest embedded
/// migration; both backends share the numbering).
pub fn latest_version() -> i64 {
    let sqlite = sqlite_migrations::migrations::runner()
        .get_migrations()
        .iter()
        .map(|migration| migration.version() as i64)
        .max()
        .unwrap_or(0);
    let postgres = postgres_migrations::migrations::runner()
        .get_migrations()
        .iter()
        .map(|migration| migration.version() as i64)
        .max()
        .unwrap_or(0);
    debug_assert_eq!(sqlite, postgres, "backend migration numbering diverged");
    sqlite.max(postgres)
}

fn runner_sqlite() -> Runner {
    sqlite_migrations::migrations::runner().set_grouped(true)
}

fn runner_postgres() -> Runner {
    postgres_migrations::migrations::runner().set_grouped(true)
}

fn map_err(err: refinery::Error) -> StoreError {
    StoreError::Open(format!("database migration failed: {err}"))
}

fn guard_not_newer(old_version: i64) -> StoreResult<()> {
    let latest = latest_version();
    if old_version > latest {
        return Err(StoreError::Open(format!(
            "database schema version {old_version} is newer than this \
             build supports ({latest}); upgrade the server"
        )));
    }
    Ok(())
}

/// Apply every pending SQLite migration. Safe to call on every open.
pub fn migrate_sqlite(conn: &mut Connection) -> StoreResult<()> {
    let old_version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    guard_not_newer(old_version)?;
    if old_version > 0 && sqlite_history_count(conn)? == 0 {
        // Pre-refinery database: baseline V1..=old_version into the
        // history table without re-running their SQL.
        runner_sqlite()
            .set_target(Target::FakeVersion(old_version as i32))
            .run(conn)
            .map_err(map_err)?;
    }
    runner_sqlite().run(conn).map_err(map_err)?;
    // Keep the legacy marker in sync (older binaries, backup checks).
    let version = sqlite_schema_version(conn)?;
    conn.execute_batch(&format!("PRAGMA user_version = {version}"))?;
    Ok(())
}

/// Highest applied migration version, from refinery history when
/// present, else the legacy `user_version` marker.
pub fn sqlite_schema_version(conn: &Connection) -> StoreResult<i64> {
    if table_exists_sqlite(conn, "refinery_schema_history")? {
        let version: i64 = conn.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM refinery_schema_history",
            [],
            |row| row.get(0),
        )?;
        if version > 0 {
            return Ok(version);
        }
    }
    Ok(conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

fn sqlite_history_count(conn: &Connection) -> StoreResult<i64> {
    if !table_exists_sqlite(conn, "refinery_schema_history")? {
        return Ok(0);
    }
    Ok(
        conn.query_row("SELECT COUNT(*) FROM refinery_schema_history", [], |row| {
            row.get(0)
        })?,
    )
}

fn table_exists_sqlite(conn: &Connection, name: &str) -> StoreResult<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [name],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

/// Apply every pending PostgreSQL migration. Concurrent first
/// starts serialize on an advisory lock held for the whole run.
pub fn migrate_postgres(client: &mut PgClient) -> StoreResult<()> {
    client.batch_execute(
        "CREATE TABLE IF NOT EXISTS zk_schema_migrations (
             version BIGINT PRIMARY KEY,
             applied_at TEXT NOT NULL
         )",
    )?;
    client.execute("SELECT pg_advisory_lock(727272)", &[])?;
    let result = migrate_postgres_locked(client);
    let _ = client.execute("SELECT pg_advisory_unlock(727272)", &[]);
    result
}

fn migrate_postgres_locked(client: &mut PgClient) -> StoreResult<()> {
    let old_version: i64 = client
        .query_one(
            "SELECT COALESCE(MAX(version), 0) FROM zk_schema_migrations",
            &[],
        )?
        .get(0);
    guard_not_newer(old_version)?;
    if old_version > 0 && postgres_history_count(client)? == 0 {
        runner_postgres()
            .set_target(Target::FakeVersion(old_version as i32))
            .run(client)
            .map_err(map_err)?;
    }
    runner_postgres().run(client).map_err(map_err)?;
    // Keep the legacy marker in sync (older binaries).
    let version = postgres_schema_version(client)?;
    for applied in 1..=version {
        client.execute(
            "INSERT INTO zk_schema_migrations (version, applied_at) \
             VALUES ($1, $2) ON CONFLICT (version) DO NOTHING",
            &[
                &applied,
                &crate::now_utc() as &(dyn postgres::types::ToSql + Sync),
            ],
        )?;
    }
    Ok(())
}

/// Highest applied migration version, from refinery history when
/// present, else the legacy `zk_schema_migrations` marker.
pub fn postgres_schema_version(client: &mut PgClient) -> StoreResult<i64> {
    // Existence check first, in its own query: PostgreSQL resolves
    // table names at parse time, so a CASE/to_regclass guard around
    // a subquery still fails when the table is absent.
    if postgres_table_exists(client, "refinery_schema_history")? {
        let version: i64 = client
            .query_one(
                "SELECT COALESCE(MAX(version), 0)::bigint \
                 FROM refinery_schema_history",
                &[],
            )?
            .get(0);
        if version > 0 {
            return Ok(version);
        }
    }
    let legacy_exists: bool = client
        .query_one(
            "SELECT to_regclass('zk_schema_migrations') IS NOT NULL",
            &[],
        )?
        .get(0);
    if !legacy_exists {
        return Ok(0);
    }
    Ok(client
        .query_one(
            "SELECT COALESCE(MAX(version), 0) FROM zk_schema_migrations",
            &[],
        )?
        .get(0))
}

fn postgres_history_count(client: &mut PgClient) -> StoreResult<i64> {
    if !postgres_table_exists(client, "refinery_schema_history")? {
        return Ok(0);
    }
    Ok(client
        .query_one("SELECT COUNT(*) FROM refinery_schema_history", &[])?
        .get(0))
}

fn postgres_table_exists(client: &mut PgClient, name: &str) -> StoreResult<bool> {
    Ok(client
        .query_one("SELECT to_regclass($1) IS NOT NULL", &[&name])?
        .get(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_migration_numbering_matches() {
        let versions = |runner: Runner| {
            let mut versions: Vec<i64> = runner
                .get_migrations()
                .iter()
                .map(|migration| migration.version() as i64)
                .collect();
            versions.sort_unstable();
            versions
        };
        assert_eq!(versions(runner_sqlite()), versions(runner_postgres()));
        assert_eq!(latest_version(), 4);
    }
}
