//! PostgreSQL backend: r2d2 pool of synchronous `postgres` clients.
//!
//! The schema mirrors SQLite (same tables/columns, timestamps kept as
//! `TEXT` in the same formats so API JSON is byte-identical), with
//! native types where they matter (`BIGSERIAL` ids, `BOOLEAN` flags).
//! Migrations are versioned in `zk_schema_migrations` and applied
//! idempotently on open, one transaction per version — the same
//! contract as SQLite's `user_version` migrations, and version numbers
//! line up across backends.
//!
//! TLS uses rustls (ring provider, webpki roots): `sslmode=require`
//! in the URL enforces it, `prefer` (default) uses it when the server
//! offers it, `disable` turns it off for local/trusted networks.
//! Self-signed server certificates are not accepted; use a real
//! certificate or `sslmode=disable` on a trusted LAN.

mod attendance;
mod audit;
mod devices;
mod reports;
mod users;

use std::str::FromStr;
use std::time::Duration;

use postgres::config::SslMode;
use postgres::{Client, Config};
use r2d2_postgres::PostgresConnectionManager;
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::error::{StoreError, StoreResult};

type Pool = r2d2_postgres::r2d2::Pool<PostgresConnectionManager<MakeRustlsConnect>>;
pub(crate) type PooledClient =
    r2d2_postgres::r2d2::PooledConnection<PostgresConnectionManager<MakeRustlsConnect>>;

/// Ordered PostgreSQL migrations; index + 1 is the schema version,
/// matching the SQLite migration numbering.
const MIGRATIONS: &[&str] = &[
    // v1: Phase 1 server schema.
    "
    CREATE TABLE users (
        id BIGSERIAL PRIMARY KEY,
        username TEXT NOT NULL UNIQUE,
        password_hash TEXT NOT NULL,
        role TEXT NOT NULL CHECK (role IN ('admin', 'viewer')),
        created_at TEXT NOT NULL,
        disabled BOOLEAN NOT NULL DEFAULT FALSE
    );
    CREATE TABLE sessions (
        token_hash TEXT PRIMARY KEY,
        user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        expires_at TEXT NOT NULL,
        created_at TEXT NOT NULL
    );
    CREATE INDEX idx_sessions_user ON sessions(user_id);
    CREATE TABLE api_keys (
        id BIGSERIAL PRIMARY KEY,
        name TEXT NOT NULL,
        key_hash TEXT NOT NULL UNIQUE,
        role TEXT NOT NULL CHECK (role IN ('admin', 'viewer')),
        created_at TEXT NOT NULL,
        last_used_at TEXT,
        revoked BOOLEAN NOT NULL DEFAULT FALSE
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
        id BIGSERIAL PRIMARY KEY,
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
        id BIGSERIAL PRIMARY KEY,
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
        id BIGSERIAL PRIMARY KEY,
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

/// Parsed, validated PostgreSQL connection settings. The raw URL
/// (with password) is kept only inside `config`; `describe` is the
/// credential-free form safe for logs.
pub struct PgSettings {
    config: Config,
    describe: String,
}

impl PgSettings {
    /// Credential-free `postgres host:port/database` description.
    pub fn describe(&self) -> &str {
        &self.describe
    }
}

impl std::fmt::Debug for PgSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PgSettings")
            .field("describe", &self.describe)
            .finish_non_exhaustive()
    }
}

/// Validate a `postgres://` / `postgresql://` URL without ever
/// echoing it (or its password) in error messages.
pub fn parse_url(url: &str) -> StoreResult<PgSettings> {
    let invalid = |message: &str| {
        StoreError::Open(format!(
            "invalid PostgreSQL connection URL: {message} \
             (expected postgres://user:password@host:5432/database)"
        ))
    };
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| invalid("missing scheme"))?;
    if scheme != "postgres" && scheme != "postgresql" {
        return Err(invalid("scheme must be postgres:// or postgresql://"));
    }
    if rest.contains('#') {
        return Err(invalid("fragments are not supported"));
    }
    let (authority, path_and_query) = rest
        .split_once('/')
        .ok_or_else(|| invalid("missing database name"))?;
    let host_port = authority.rsplit('@').next().unwrap_or_default();
    if host_port.is_empty() {
        return Err(invalid("missing host"));
    }
    let (dbname, query) = match path_and_query.split_once('?') {
        Some((db, query)) => (db, Some(query)),
        None => (path_and_query, None),
    };
    if dbname.is_empty() || dbname.contains('/') {
        return Err(invalid("missing database name"));
    }
    let mut ssl_mode = SslMode::Prefer;
    if let Some(query) = query {
        for pair in query.split('&').filter(|pair| !pair.is_empty()) {
            if let Some(value) = pair.strip_prefix("sslmode=") {
                ssl_mode = match value {
                    "disable" => SslMode::Disable,
                    "prefer" => SslMode::Prefer,
                    "require" => SslMode::Require,
                    _ => return Err(invalid("sslmode must be disable, prefer or require")),
                };
            }
        }
    }
    let mut config =
        Config::from_str(url).map_err(|_| invalid("could not parse user/host/port/database"))?;
    config
        .ssl_mode(ssl_mode)
        .connect_timeout(Duration::from_secs(10))
        .application_name("zk-attendance-tool");
    // Credential-free description for logs: host:port/database only.
    let host = config
        .get_hosts()
        .first()
        .map(|host| match host {
            postgres::config::Host::Tcp(name) => name.clone(),
            #[cfg(unix)]
            postgres::config::Host::Unix(path) => path.display().to_string(),
        })
        .unwrap_or_else(|| host_port.to_string());
    let port = config.get_ports().first().copied().unwrap_or(5432);
    let describe = format!("postgres {host}:{port}/{dbname}");
    Ok(PgSettings { config, describe })
}

fn tls_connector() -> MakeRustlsConnect {
    // ring provider, matching the webhook client; ignore "already
    // installed" when both run in one process.
    #[allow(deprecated)] // ring provider: no aws-lc toolchain needed
    let _ = rustls::crypto::ring::default_provider().install_default();
    MakeRustlsConnect::with_webpki_roots()
}

/// Connect once and verify the server answers and the account can
/// create tables (the wizard's "Test connection"). Creates nothing
/// persistent: the probe table is temporary and rolled back.
pub fn test_connection(url: &str) -> StoreResult<String> {
    let settings = parse_url(url)?;
    let mut client = settings.config.connect(tls_connector()).map_err(|err| {
        StoreError::Open(format!("cannot connect to {}: {err}", settings.describe))
    })?;
    client
        .batch_execute("BEGIN; CREATE TEMP TABLE zk_setup_probe (id INTEGER); ROLLBACK;")
        .map_err(|err| {
            StoreError::Open(format!(
                "connected to {} but the account cannot create tables: {err}",
                settings.describe
            ))
        })?;
    Ok(settings.describe)
}

pub struct PgStore {
    pool: Pool,
    describe: String,
}

impl std::fmt::Debug for PgStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PgStore")
            .field("describe", &self.describe)
            .finish_non_exhaustive()
    }
}

impl PgStore {
    pub fn open(url: &str) -> StoreResult<Self> {
        let settings = parse_url(url)?;
        let manager = PostgresConnectionManager::new(settings.config.clone(), tls_connector());
        let pool = r2d2_postgres::r2d2::Pool::builder()
            .max_size(8)
            .min_idle(Some(1))
            .connection_timeout(Duration::from_secs(10))
            .build(manager)
            .map_err(|err| {
                StoreError::Open(format!("cannot connect to {}: {err}", settings.describe))
            })?;
        let store = Self {
            pool,
            describe: settings.describe,
        };
        // Fail fast at startup (bad host/credentials/permissions) and
        // bring the schema up to date before serving traffic.
        let mut client = store.client()?;
        migrate(&mut client)?;
        Ok(store)
    }

    pub(crate) fn client(&self) -> StoreResult<PooledClient> {
        self.pool
            .get()
            .map_err(|err| StoreError::Database(format!("cannot get a database connection: {err}")))
    }

    pub fn schema_version(&self) -> StoreResult<i64> {
        let mut client = self.client()?;
        let row = client.query_one(
            "SELECT COALESCE(MAX(version), 0) FROM zk_schema_migrations",
            &[],
        )?;
        Ok(row.get::<_, i64>(0))
    }

    pub fn describe(&self) -> String {
        self.describe.clone()
    }
}

/// Apply pending migrations idempotently, one transaction each.
/// Concurrent first starts serialize on an advisory lock.
fn migrate(client: &mut Client) -> StoreResult<()> {
    client.batch_execute(
        "CREATE TABLE IF NOT EXISTS zk_schema_migrations (
             version BIGINT PRIMARY KEY,
             applied_at TEXT NOT NULL
         )",
    )?;
    // Serialize concurrent migrators (two servers, first start).
    client.execute("SELECT pg_advisory_lock(727272)", &[])?;
    let result = (|| -> StoreResult<()> {
        let current: i64 = client
            .query_one(
                "SELECT COALESCE(MAX(version), 0) FROM zk_schema_migrations",
                &[],
            )?
            .get(0);
        for (index, sql) in MIGRATIONS.iter().enumerate() {
            let target = index as i64 + 1;
            if current >= target {
                continue;
            }
            let mut tx = client.transaction()?;
            tx.batch_execute(sql)?;
            tx.execute(
                "INSERT INTO zk_schema_migrations (version, applied_at) VALUES ($1, $2)",
                &[&target, &crate::now_utc()],
            )?;
            tx.commit()?;
        }
        Ok(())
    })();
    let _ = client.execute("SELECT pg_advisory_unlock(727272)", &[]);
    result
}
