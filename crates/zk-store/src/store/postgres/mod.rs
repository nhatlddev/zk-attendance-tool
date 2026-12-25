//! PostgreSQL backend: r2d2 pool of synchronous `postgres` clients.
//!
//! The schema mirrors SQLite (same tables/columns, timestamps kept as
//! `TEXT` in the same formats so API JSON is byte-identical), with
//! native types where they matter (`BIGSERIAL` ids, `BOOLEAN` flags).
//! Migrations are Flyway-style refinery files
//! (`migrations/postgres/V<n>__<name>.sql`, see [`crate::migrations`]),
//! applied idempotently on open; version numbers line up with the
//! SQLite backend.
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
use postgres::Config;
use r2d2_postgres::PostgresConnectionManager;
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::error::{StoreError, StoreResult};
use crate::migrations;

type Pool = r2d2_postgres::r2d2::Pool<PostgresConnectionManager<MakeRustlsConnect>>;
pub(crate) type PooledClient =
    r2d2_postgres::r2d2::PooledConnection<PostgresConnectionManager<MakeRustlsConnect>>;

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
            .max_size(16)
            .min_idle(Some(2))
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
        migrations::migrate_postgres(&mut client)?;
        Ok(store)
    }

    pub(crate) fn client(&self) -> StoreResult<PooledClient> {
        self.pool
            .get()
            .map_err(|err| StoreError::Database(format!("cannot get a database connection: {err}")))
    }

    pub fn schema_version(&self) -> StoreResult<i64> {
        let mut client = self.client()?;
        migrations::postgres_schema_version(&mut client)
    }

    pub fn describe(&self) -> String {
        self.describe.clone()
    }
}
