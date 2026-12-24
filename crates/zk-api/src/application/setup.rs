//! First-run setup use-cases: choosing the database in the wizard.
//!
//! Flow: the server starts on the resolved database (env > config
//! file > default SQLite). While no account exists, the wizard may
//! test a database choice and then select it: the new backend is
//! connected + migrated, the live [`Store`] swaps to it, and the
//! choice is persisted to the config file so the next boot uses it.
//! Creating the first admin (existing `POST /api/v1/auth/setup`) then
//! happens on the chosen database, which locks these endpoints
//! forever after — nobody can repoint a configured server's database
//! without filesystem access. When the environment forces the
//! database (`ZK_DATABASE_URL`/`ZK_DB_PATH`, Docker/headless), the
//! wizard shows it locked and test/select return 409.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use zk_store::{BackendKind, Store};

use super::dto::{
    DatabaseChoiceRequest, DatabaseInfoDto, SetupDatabaseResponse, SetupStatusResponse,
    SystemInfoResponse,
};
use crate::config::{save_database_choice, DatabaseChoice, DatabaseConfig, DatabaseSource};
use crate::error::ApiError;

#[derive(Debug)]
pub struct SetupService {
    store: Arc<Store>,
    config_path: PathBuf,
    /// Current choice + source; updated when the wizard selects.
    state: Mutex<(DatabaseChoice, DatabaseSource)>,
    /// Serializes test/select so two wizard tabs cannot race a switch.
    switch_lock: Mutex<()>,
}

impl SetupService {
    pub fn new(store: Arc<Store>, database: DatabaseConfig) -> Self {
        Self {
            store,
            config_path: database.config_path,
            state: Mutex::new((database.choice, database.source)),
            switch_lock: Mutex::new(()),
        }
    }

    fn database_info(&self) -> DatabaseInfoDto {
        let (choice, source) = self
            .state
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| {
                (
                    DatabaseChoice::Sqlite {
                        path: PathBuf::from(crate::config::DEFAULT_DB_PATH),
                    },
                    DatabaseSource::Default,
                )
            });
        DatabaseInfoDto {
            backend: choice.kind(),
            source,
            locked: source == DatabaseSource::Env,
        }
    }

    /// `GET /api/v1/auth/setup-status`: wizard visibility plus the
    /// current (possibly env-locked) database choice. No credentials,
    /// no host details beyond the backend kind.
    pub fn status(&self) -> Result<SetupStatusResponse, ApiError> {
        Ok(SetupStatusResponse {
            needs_setup: self.store.user_count()? == 0,
            database: self.database_info(),
        })
    }

    /// Guard shared by test/select: only during first-run setup, and
    /// never when the environment forces the database.
    fn ensure_wizard_open(&self) -> Result<(), ApiError> {
        if self.store.user_count()? > 0 {
            return Err(ApiError::Conflict(
                "setup is already complete; the database can no longer be changed here".to_string(),
            ));
        }
        if self.database_info().locked {
            return Err(ApiError::Conflict(
                "the database is fixed by environment variables \
                 (ZK_DATABASE_URL/ZK_DB_PATH) and cannot be changed in setup"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// `POST /api/v1/setup/database/test`: validate a choice without
    /// persisting or switching anything.
    pub fn test_database(
        &self,
        request: &DatabaseChoiceRequest,
    ) -> Result<SetupDatabaseResponse, ApiError> {
        let _guard = self
            .switch_lock
            .lock()
            .map_err(|_| ApiError::internal("setup lock poisoned"))?;
        self.ensure_wizard_open()?;
        let choice = choice_from_request(request)?;
        let describe = match &choice {
            DatabaseChoice::Sqlite { path } => {
                validate_sqlite_path(path)?;
                choice.describe()
            }
            DatabaseChoice::Postgres { url } => {
                zk_store::test_postgres_connection(url).map_err(|err| {
                    // StoreError::Open already carries a credential-free
                    // message; surface it as a client-actionable 400.
                    ApiError::bad_request(err.to_string())
                })?
            }
        };
        Ok(SetupDatabaseResponse {
            status: "ok",
            backend: choice.kind(),
            needs_setup: true,
            describe,
        })
    }

    /// `POST /api/v1/setup/database`: switch the live store to the
    /// chosen database and persist the choice. If the chosen
    /// database already has accounts, setup is complete there and
    /// the wizard should send the user to login instead.
    pub fn select_database(
        &self,
        request: &DatabaseChoiceRequest,
    ) -> Result<SetupDatabaseResponse, ApiError> {
        let _guard = self
            .switch_lock
            .lock()
            .map_err(|_| ApiError::internal("setup lock poisoned"))?;
        self.ensure_wizard_open()?;
        let choice = choice_from_request(request)?;
        let previous = self
            .state
            .lock()
            .map(|guard| guard.clone())
            .map_err(|_| ApiError::internal("setup lock poisoned"))?;
        // Connect + migrate + swap. On failure the old backend keeps
        // serving and nothing is persisted.
        match &choice {
            DatabaseChoice::Sqlite { path } => {
                validate_sqlite_path(path)?;
                self.store.switch_to_sqlite(path)?;
            }
            DatabaseChoice::Postgres { url } => {
                self.store
                    .switch_to_postgres(url)
                    .map_err(|err| ApiError::bad_request(err.to_string()))?;
            }
        }
        if let Err(err) = save_database_choice(&self.config_path, &choice) {
            // Roll back to the previous backend so the running server
            // and the on-disk config stay in agreement.
            let _ = match &previous.0 {
                DatabaseChoice::Sqlite { path } => self.store.switch_to_sqlite(path),
                DatabaseChoice::Postgres { url } => self.store.switch_to_postgres(url),
            };
            return Err(err);
        }
        if let Ok(mut state) = self.state.lock() {
            *state = (choice.clone(), DatabaseSource::Config);
        }
        let needs_setup = self.store.user_count()? == 0;
        let _ = self.store.audit(
            "anonymous",
            "setup_database",
            &format!("database selected in setup wizard: {}", choice.describe()),
        );
        Ok(SetupDatabaseResponse {
            status: "ok",
            backend: choice.kind(),
            needs_setup,
            describe: choice.describe(),
        })
    }

    /// `GET /api/v1/admin/system` payload (admin-only at the http
    /// layer): backend kind/source for the dashboard, no credentials.
    pub fn system_info(&self) -> Result<SystemInfoResponse, ApiError> {
        let info = self.database_info();
        Ok(SystemInfoResponse {
            version: env!("CARGO_PKG_VERSION"),
            database_backend: self.store.backend_kind(),
            database_source: info.source,
            schema_version: self.store.schema_version()?,
        })
    }
}

/// Build a validated choice from wizard fields. The PostgreSQL
/// password is only ever placed inside the URL handed to the store /
/// config file — never in errors or logs.
fn choice_from_request(request: &DatabaseChoiceRequest) -> Result<DatabaseChoice, ApiError> {
    match BackendKind::parse(&request.backend) {
        Some(BackendKind::Sqlite) => {
            let path = request
                .path
                .as_deref()
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .unwrap_or(crate::config::DEFAULT_DB_PATH);
            Ok(DatabaseChoice::Sqlite {
                path: PathBuf::from(path),
            })
        }
        Some(BackendKind::Postgres) => {
            let host = required(request.host.as_deref(), "host")?;
            let database = required(request.database.as_deref(), "database")?;
            let username = required(request.username.as_deref(), "username")?;
            let password = request.password.as_deref().unwrap_or_default();
            let port = request.port.unwrap_or(5432);
            let sslmode = match request.sslmode.as_deref().map(str::trim) {
                None | Some("") => "prefer",
                Some(mode @ ("disable" | "prefer" | "require")) => mode,
                Some(_) => {
                    return Err(ApiError::bad_request(
                        "sslmode must be disable, prefer or require",
                    ))
                }
            };
            let url = format!(
                "postgres://{}:{}@{}:{}/{}?sslmode={}",
                percent_encode(username),
                percent_encode(password),
                host,
                port,
                percent_encode(database),
                sslmode
            );
            zk_store::parse_postgres_url(&url)
                .map_err(|err| ApiError::bad_request(err.to_string()))?;
            Ok(DatabaseChoice::Postgres { url })
        }
        None => Err(ApiError::bad_request(
            "backend must be \"sqlite\" or \"postgres\"",
        )),
    }
}

fn required<'a>(value: Option<&'a str>, field: &str) -> Result<&'a str, ApiError> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| ApiError::bad_request(format!("{field} is required for PostgreSQL")))
}

fn validate_sqlite_path(path: &std::path::Path) -> Result<(), ApiError> {
    if path.is_dir() {
        return Err(ApiError::bad_request(
            "SQLite path points to a directory; choose a database file path",
        ));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.is_dir() {
            return Err(ApiError::bad_request(format!(
                "SQLite directory does not exist: {}",
                parent.display()
            )));
        }
    }
    Ok(())
}

/// Percent-encode a URL userinfo/path segment (RFC 3986 unreserved
/// set kept verbatim).
fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encoding_escapes_password_characters() {
        assert_eq!(percent_encode("p@ss:w/rd?#"), "p%40ss%3Aw%2Frd%3F%23");
        assert_eq!(percent_encode("plain-1_2.3~"), "plain-1_2.3~");
    }
}
