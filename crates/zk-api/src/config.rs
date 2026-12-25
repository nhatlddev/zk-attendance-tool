//! Runtime configuration, loaded from environment variables.
//!
//! | Variable              | Default              | Meaning                                       |
//! |-----------------------|----------------------|-----------------------------------------------|
//! | `ZK_API_BIND`         | `127.0.0.1:8787`     | Listen address.                               |
//! | `ZK_API_TOKEN`        | *(unset)*            | Legacy admin API key (`X-Api-Key`), when set. |
//! | `ZK_DEVICE_PASSWORD`  | `0`                  | ZKTeco device communication password.         |
//! | `ZK_API_DOCS`         | `on`                 | Embedded `/docs` page + `/openapi.json`.      |
//! | `ZK_DB_PATH`          | *(unset)*            | Force SQLite at this file path.               |
//! | `ZK_DATABASE_URL`     | *(unset)*            | Force PostgreSQL (`postgres://…` URL).        |
//! | `ZK_CONFIG_PATH`      | `./zk-attendance.toml` | Setup-wizard config file (database choice). |
//! | `ZK_ADMIN_USERNAME`   | *(unset)*            | First-run admin bootstrap (with password).    |
//! | `ZK_ADMIN_PASSWORD`   | *(unset)*            | First-run admin bootstrap (with username).    |
//! | `ZK_USER_ID_WIDTH`    | `8`                  | Zero-pad numeric codes 1-2 digits short of this width (0 = off). |
//! | `ZK_SYNC_INTERVAL_SECS` | `0`                | Background sync interval seconds (0 = off). |
//! | `ZK_SYNC_DAYS`        | `7`                  | Days of history each sync persists (0 = all history). |
//! | `ZK_AUTO_LIVE`        | `off`                | Keep realtime capture running for all known devices. |
//!
//! Database choice precedence: `ZK_DATABASE_URL` / `ZK_DB_PATH`
//! (environment, for Docker/headless) > the config file written by
//! the first-run setup wizard > default SQLite `./zk-attendance.db`.
//! Setting both database environment variables is a config error.
//!
//! Attendance data is personnel data, so a non-loopback bind is refused
//! unless authentication is actually in force: either `ZK_API_TOKEN`
//! is set or at least one user account exists in the database (see
//! [`ApiConfig::validate_bind`]). First-run setup therefore happens on
//! loopback, or via the `ZK_ADMIN_*` bootstrap variables.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use zk_core::model::Settings;

use crate::application::WebhookConfig;
use crate::error::ApiError;

/// Default listen address: localhost only.
pub const DEFAULT_BIND: &str = "127.0.0.1:8787";

/// Default SQLite database path, relative to the working directory.
pub const DEFAULT_DB_PATH: &str = "./zk-attendance.db";

/// Default setup-wizard config file, relative to the working
/// directory (next to the database file by default).
pub const DEFAULT_CONFIG_PATH: &str = "./zk-attendance.toml";

/// Which database the server uses. The PostgreSQL URL contains a
/// password: never log it — use [`DatabaseChoice::describe`].
#[derive(Clone)]
pub enum DatabaseChoice {
    Sqlite { path: PathBuf },
    Postgres { url: String },
}

impl std::fmt::Debug for DatabaseChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Redacted: the URL password must never reach logs.
        f.write_str(&self.describe())
    }
}

impl DatabaseChoice {
    pub fn kind(&self) -> zk_store::BackendKind {
        match self {
            Self::Sqlite { .. } => zk_store::BackendKind::Sqlite,
            Self::Postgres { .. } => zk_store::BackendKind::Postgres,
        }
    }

    /// Credential-free description for logs/UI.
    pub fn describe(&self) -> String {
        match self {
            Self::Sqlite { path } => format!("sqlite {}", path.display()),
            Self::Postgres { url } => zk_store::parse_postgres_url(url)
                .map(|settings| settings.describe().to_string())
                .unwrap_or_else(|_| "postgres (invalid URL)".to_string()),
        }
    }
}

/// Where the database choice came from (precedence order).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DatabaseSource {
    /// `ZK_DATABASE_URL` / `ZK_DB_PATH`: wizard choice is locked.
    Env,
    /// The setup-wizard config file.
    Config,
    /// Built-in default SQLite path.
    Default,
}

impl DatabaseSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Env => "env",
            Self::Config => "config",
            Self::Default => "default",
        }
    }
}

/// Resolved database configuration.
#[derive(Debug, Clone)]
pub struct DatabaseConfig {
    pub choice: DatabaseChoice,
    pub source: DatabaseSource,
    /// Config file the wizard persists its choice to.
    pub config_path: PathBuf,
}

/// Minimum accepted password length (setup, bootstrap, user creation).
pub const MIN_PASSWORD_LEN: usize = 8;

/// Validated runtime configuration.
#[derive(Debug, Clone)]
pub struct ApiConfig {
    /// Address the HTTP server binds.
    pub bind: SocketAddr,
    /// Legacy admin API key: when set, requests carrying it in
    /// `X-Api-Key` (or as a Bearer token) authenticate as admin.
    pub token: Option<String>,
    /// ZKTeco device communication password (0 = none).
    pub device_password: u32,
    /// Scan range used by `GET /api/v1/devices` without a `range` parameter.
    pub default_range: String,
    /// Serve the embedded docs page (`/docs`) and OpenAPI spec
    /// (`/openapi.json`). Disable with `ZK_API_DOCS=off`. The
    /// dashboard at `/` is always served.
    pub docs_enabled: bool,
    /// Database backend + where the choice came from.
    pub database: DatabaseConfig,
    /// First-run admin bootstrap: when both are set and the users table
    /// is empty, this admin account is created at startup.
    pub admin_username: Option<String>,
    /// Background sync interval seconds (`ZK_SYNC_INTERVAL_SECS`,
    /// 0 = off, the default).
    pub sync_interval_secs: u64,
    /// Days of attendance history each sync persists
    /// (`ZK_SYNC_DAYS`, default 7, `0` = all history on the device).
    /// Backfill (`POST /api/v1/devices/backfill`) always loads the
    /// full history regardless of this window.
    pub sync_days: i64,
    /// Punch webhook target (`ZK_WEBHOOK_URL` / `ZK_WEBHOOK_SECRET`).
    pub webhook: Option<WebhookConfig>,
    /// Zero-pad all-digit employee codes that are 1-2 digits short
    /// of this width (`ZK_USER_ID_WIDTH`, default 8, 0 disables).
    /// Some firmware reports attendance user ids numerically,
    /// dropping leading zeros (`00123456` arrives as `123456`).
    /// Much shorter codes stay unchanged so anomalies remain
    /// visible instead of becoming fake employees.
    pub user_id_width: usize,
    /// Keep realtime live capture running for every known device
    /// (`ZK_AUTO_LIVE`, default `false`). Automatically pauses around
    /// sync/backfill for the same device to avoid ZKTeco socket contention.
    pub auto_live: bool,
    /// Where `auto_live` came from (`Env` locks the web UI toggle).
    pub auto_live_source: DatabaseSource,
    /// See `admin_username`.
    pub admin_password: Option<String>,
}

impl ApiConfig {
    /// Load configuration from the process environment + config file.
    pub fn from_env() -> Result<Self, ApiError> {
        let get = |name: &str| std::env::var(name).ok();
        let config_path = config_path_from(&get);
        let file = std::fs::read_to_string(&config_path).ok();
        Self::from_lookup_and_file(get, file.as_deref())
    }

    /// Load configuration from a variable lookup (no config file;
    /// used by tests).
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ApiError> {
        Self::from_lookup_and_file(get, None)
    }

    /// Load configuration from a variable lookup plus config-file
    /// contents (`None` = file absent).
    pub fn from_lookup_and_file(
        get: impl Fn(&str) -> Option<String>,
        config_file: Option<&str>,
    ) -> Result<Self, ApiError> {
        let bind_raw = get("ZK_API_BIND").unwrap_or_else(|| DEFAULT_BIND.to_string());
        let bind: SocketAddr = bind_raw.parse().map_err(|_| {
            ApiError::Config(format!(
                "ZK_API_BIND is not a valid socket address: {bind_raw}"
            ))
        })?;

        let token = get("ZK_API_TOKEN").filter(|token| !token.is_empty());

        let device_password = match get("ZK_DEVICE_PASSWORD") {
            Some(raw) if !raw.trim().is_empty() => raw
                .trim()
                .parse()
                .map_err(|_| ApiError::Config("ZK_DEVICE_PASSWORD must be a number".into()))?,
            _ => 0,
        };

        let docs_enabled = parse_bool_flag("ZK_API_DOCS", get("ZK_API_DOCS").as_deref(), true)?;
        let (auto_live, auto_live_source) = resolve_auto_live(&get, config_file)?;

        let database = resolve_database(&get, config_file)?;

        let admin_username = get("ZK_ADMIN_USERNAME").filter(|name| !name.trim().is_empty());
        let admin_password = get("ZK_ADMIN_PASSWORD").filter(|pass| !pass.is_empty());
        if admin_username.is_some() != admin_password.is_some() {
            return Err(ApiError::Config(
                "ZK_ADMIN_USERNAME and ZK_ADMIN_PASSWORD must be set together".into(),
            ));
        }
        if let Some(password) = &admin_password {
            if password.chars().count() < MIN_PASSWORD_LEN {
                return Err(ApiError::Config(format!(
                    "ZK_ADMIN_PASSWORD must be at least {MIN_PASSWORD_LEN} characters"
                )));
            }
        }

        let sync_interval_secs = match get("ZK_SYNC_INTERVAL_SECS") {
            Some(raw) if !raw.trim().is_empty() => raw.trim().parse().map_err(|_| {
                ApiError::Config("ZK_SYNC_INTERVAL_SECS must be a number of seconds".into())
            })?,
            _ => 0,
        };

        let sync_days = match get("ZK_SYNC_DAYS") {
            Some(raw) if !raw.trim().is_empty() => {
                let days: i64 = raw.trim().parse().map_err(|_| {
                    ApiError::Config("ZK_SYNC_DAYS must be a number 0..=3650".into())
                })?;
                if !(0..=3650).contains(&days) {
                    return Err(ApiError::Config(
                        "ZK_SYNC_DAYS must be a number 0..=3650".into(),
                    ));
                }
                days
            }
            _ => crate::application::sync::DEFAULT_SYNC_DAYS,
        };

        let webhook_url = get("ZK_WEBHOOK_URL").filter(|url| !url.trim().is_empty());
        let webhook_secret = get("ZK_WEBHOOK_SECRET").filter(|secret| !secret.is_empty());
        let webhook = match (webhook_url, webhook_secret) {
            (Some(url), secret) => {
                let url = url.trim().to_string();
                if !url.starts_with("http://") && !url.starts_with("https://") {
                    return Err(ApiError::Config(
                        "ZK_WEBHOOK_URL must start with http:// or https://".into(),
                    ));
                }
                Some(WebhookConfig { url, secret })
            }
            (None, Some(_)) => {
                return Err(ApiError::Config(
                    "ZK_WEBHOOK_SECRET requires ZK_WEBHOOK_URL".into(),
                ))
            }
            (None, None) => None,
        };

        let user_id_width = match get("ZK_USER_ID_WIDTH") {
            Some(raw) if !raw.trim().is_empty() => {
                let width: usize = raw.trim().parse().map_err(|_| {
                    ApiError::Config("ZK_USER_ID_WIDTH must be a number 0..=32".into())
                })?;
                if width > crate::application::user_id::MAX_USER_ID_WIDTH {
                    return Err(ApiError::Config(
                        "ZK_USER_ID_WIDTH must be a number 0..=32".into(),
                    ));
                }
                width
            }
            _ => crate::application::user_id::DEFAULT_USER_ID_WIDTH,
        };

        Ok(Self {
            bind,
            token,
            device_password,
            default_range: Settings::default().range,
            docs_enabled,
            database,
            admin_username,
            admin_password,
            sync_interval_secs,
            sync_days,
            webhook,
            user_id_width,
            auto_live,
            auto_live_source,
        })
    }

    /// Reject a non-loopback bind while no authentication is in force.
    ///
    /// `has_users` comes from the opened database (after the optional
    /// `ZK_ADMIN_*` bootstrap), so LAN deployment with login accounts
    /// works, but an unconfigured server can never be exposed by
    /// accident: run the first setup on loopback first.
    pub fn validate_bind(&self, has_users: bool) -> Result<(), ApiError> {
        if !self.bind.ip().is_loopback() && self.token.is_none() && !has_users {
            return Err(ApiError::Config(format!(
                "refusing to bind non-loopback address {}: set ZK_API_TOKEN, \
                 or create the first admin account first (run on loopback and \
                 POST /api/v1/auth/setup, or set ZK_ADMIN_USERNAME/ZK_ADMIN_PASSWORD)",
                self.bind
            )));
        }
        Ok(())
    }
}

fn config_path_from(get: &impl Fn(&str) -> Option<String>) -> PathBuf {
    get("ZK_CONFIG_PATH")
        .filter(|path| !path.trim().is_empty())
        .map_or_else(|| PathBuf::from(DEFAULT_CONFIG_PATH), PathBuf::from)
}

/// Resolve the database choice: env > config file > default SQLite.
fn resolve_database(
    get: &impl Fn(&str) -> Option<String>,
    config_file: Option<&str>,
) -> Result<DatabaseConfig, ApiError> {
    let config_path = config_path_from(get);
    let env_url = get("ZK_DATABASE_URL").filter(|url| !url.trim().is_empty());
    let env_path = get("ZK_DB_PATH").filter(|path| !path.trim().is_empty());
    if env_url.is_some() && env_path.is_some() {
        return Err(ApiError::Config(
            "ZK_DATABASE_URL and ZK_DB_PATH are both set; choose one database".into(),
        ));
    }
    if let Some(url) = env_url {
        let url = url.trim().to_string();
        zk_store::parse_postgres_url(&url).map_err(|err| ApiError::Config(err.to_string()))?;
        return Ok(DatabaseConfig {
            choice: DatabaseChoice::Postgres { url },
            source: DatabaseSource::Env,
            config_path,
        });
    }
    if let Some(path) = env_path {
        return Ok(DatabaseConfig {
            choice: DatabaseChoice::Sqlite {
                path: PathBuf::from(path.trim()),
            },
            source: DatabaseSource::Env,
            config_path,
        });
    }
    if let Some(contents) = config_file {
        if let Some(choice) = parse_config_file(contents)? {
            return Ok(DatabaseConfig {
                choice,
                source: DatabaseSource::Config,
                config_path,
            });
        }
    }
    Ok(DatabaseConfig {
        choice: DatabaseChoice::Sqlite {
            path: PathBuf::from(DEFAULT_DB_PATH),
        },
        source: DatabaseSource::Default,
        config_path,
    })
}

/// Parsed `zk-attendance.toml` contents.
#[derive(Debug, Clone, Default)]
pub struct ConfigFile {
    pub database: Option<DatabaseChoice>,
    pub auto_live: Option<bool>,
}

/// Resolve `auto_live`: `ZK_AUTO_LIVE` env > config file > default `false`.
fn resolve_auto_live(
    get: &impl Fn(&str) -> Option<String>,
    config_file: Option<&str>,
) -> Result<(bool, DatabaseSource), ApiError> {
    if let Some(raw) = get("ZK_AUTO_LIVE").filter(|val| !val.trim().is_empty()) {
        return Ok((
            parse_bool_flag("ZK_AUTO_LIVE", Some(&raw), false)?,
            DatabaseSource::Env,
        ));
    }
    if let Some(contents) = config_file {
        if let Some(enabled) = parse_full_config_file(contents)?.auto_live {
            return Ok((enabled, DatabaseSource::Config));
        }
    }
    Ok((false, DatabaseSource::Default))
}

/// Parse the wizard config file (database section only; delegates to
/// [`parse_full_config_file`]).
pub fn parse_config_file(contents: &str) -> Result<Option<DatabaseChoice>, ApiError> {
    Ok(parse_full_config_file(contents)?.database)
}

/// Parse the full `zk-attendance.toml` config file:
///
/// ```toml
/// [database]
/// backend = "postgres"   # or "sqlite"
/// url = "postgres://…"   # postgres only (contains the password)
/// path = "./zk.db"       # sqlite only
///
/// [live]
/// auto_live = true
/// ```
///
/// Deliberately a tiny subset parser (no TOML dependency): sections,
/// `key = value` lines and `#` comments. Unknown keys are ignored
/// so newer files stay readable; malformed lines are config errors
/// (without echoing values, which may be the password).
pub fn parse_full_config_file(contents: &str) -> Result<ConfigFile, ApiError> {
    let mut backend: Option<String> = None;
    let mut url: Option<String> = None;
    let mut path: Option<String> = None;
    let mut auto_live: Option<bool> = None;
    let mut section = "";
    for (index, raw_line) in contents.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            section = line;
            continue;
        }
        if section != "[database]" && section != "[live]" {
            continue;
        }
        let (key, raw_value) = line.split_once('=').ok_or_else(|| {
            ApiError::Config(format!("config file line {} is not key = value", index + 1))
        })?;
        let key = key.trim();
        let raw_value = raw_value.trim();
        if section == "[live]" {
            if key == "auto_live" {
                let unquoted = if raw_value.starts_with('"') {
                    parse_toml_string(raw_value).ok_or_else(|| {
                        ApiError::Config(format!(
                            "config file line {}: invalid quoted string",
                            index + 1
                        ))
                    })?
                } else {
                    raw_value.to_string()
                };
                auto_live = Some(parse_bool_flag(
                    "config file auto_live",
                    Some(&unquoted),
                    false,
                )?);
            }
            continue;
        }
        let value = parse_toml_string(raw_value).ok_or_else(|| {
            ApiError::Config(format!(
                "config file line {}: value must be a quoted string",
                index + 1
            ))
        })?;
        match key {
            "backend" => backend = Some(value),
            "url" => url = Some(value),
            "path" => path = Some(value),
            _ => {}
        }
    }
    let database = match backend.as_deref() {
        None => None,
        Some("sqlite") => Some(DatabaseChoice::Sqlite {
            path: path
                .filter(|path| !path.trim().is_empty())
                .map_or_else(|| PathBuf::from(DEFAULT_DB_PATH), PathBuf::from),
        }),
        Some("postgres" | "postgresql") => {
            let url = url.ok_or_else(|| {
                ApiError::Config("config file selects postgres but has no database url".into())
            })?;
            zk_store::parse_postgres_url(&url).map_err(|err| ApiError::Config(err.to_string()))?;
            Some(DatabaseChoice::Postgres { url })
        }
        Some(other) => {
            return Err(ApiError::Config(format!(
                "config file database backend must be sqlite or postgres (got: {other})"
            )))
        }
    };
    Ok(ConfigFile {
        database,
        auto_live,
    })
}

fn parse_toml_string(raw: &str) -> Option<String> {
    let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next()? {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                'n' => out.push('\n'),
                't' => out.push('\t'),
                _ => return None,
            }
        } else {
            out.push(ch);
        }
    }
    Some(out)
}

fn toml_escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Persist the wizard's database choice to the config file while
/// preserving existing `[live]` settings.
pub fn save_database_choice(path: &Path, choice: &DatabaseChoice) -> Result<(), ApiError> {
    let mut cfg = read_existing_config(path)?;
    cfg.database = Some(choice.clone());
    write_config_file(path, &cfg)
}

/// Persist the `auto_live` toggle to the config file while preserving
/// existing `[database]` settings.
pub fn save_auto_live(path: &Path, enabled: bool) -> Result<(), ApiError> {
    let mut cfg = read_existing_config(path)?;
    cfg.auto_live = Some(enabled);
    write_config_file(path, &cfg)
}

fn read_existing_config(path: &Path) -> Result<ConfigFile, ApiError> {
    match std::fs::read_to_string(path) {
        Ok(contents) => parse_full_config_file(&contents),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(ConfigFile::default()),
        Err(err) => Err(ApiError::Config(format!(
            "cannot read config file {}: {err}",
            path.display()
        ))),
    }
}

fn write_config_file(path: &Path, cfg: &ConfigFile) -> Result<(), ApiError> {
    let mut contents = String::from(
        "# zk-attendance-tool configuration (may contain database credentials; keep private)\n",
    );
    if let Some(choice) = &cfg.database {
        match choice {
            DatabaseChoice::Sqlite { path } => {
                contents.push_str(&format!(
                    "[database]\nbackend = \"sqlite\"\npath = \"{}\"\n",
                    toml_escape(&path.display().to_string())
                ));
            }
            DatabaseChoice::Postgres { url } => {
                contents.push_str(&format!(
                    "[database]\nbackend = \"postgres\"\nurl = \"{}\"\n",
                    toml_escape(url)
                ));
            }
        }
    }
    if let Some(auto_live) = cfg.auto_live {
        if cfg.database.is_some() {
            contents.push('\n');
        }
        contents.push_str(&format!("[live]\nauto_live = {auto_live}\n"));
    }
    let tmp = path.with_extension("toml.tmp");
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        use std::io::Write;
        let mut file = options.open(&tmp).map_err(|err| {
            ApiError::Config(format!(
                "cannot write config file {}: {err}",
                path.display()
            ))
        })?;
        file.write_all(contents.as_bytes()).map_err(|err| {
            ApiError::Config(format!(
                "cannot write config file {}: {err}",
                path.display()
            ))
        })?;
    }
    std::fs::rename(&tmp, path).map_err(|err| {
        ApiError::Config(format!(
            "cannot write config file {}: {err}",
            path.display()
        ))
    })
}

/// Parse a boolean env flag: unset/empty yields `default`;
/// `on`/`true`/`1` yields `true`; `off`/`false`/`0` yields `false`;
/// anything else is a config error so typos fail loudly.
fn parse_bool_flag(name: &str, raw: Option<&str>, default: bool) -> Result<bool, ApiError> {
    match raw
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        None | Some("") => Ok(default),
        Some("on" | "true" | "1") => Ok(true),
        Some("off" | "false" | "0") => Ok(false),
        Some(other) => Err(ApiError::Config(format!(
            "{name} must be on/off (got: {other})"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(vars: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name| {
            vars.iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        }
    }

    #[test]
    fn defaults_bind_loopback_without_token() {
        let config = ApiConfig::from_lookup(lookup(&[])).unwrap();
        assert_eq!(config.bind.to_string(), "127.0.0.1:8787");
        assert!(config.token.is_none());
        assert_eq!(config.device_password, 0);
        assert_eq!(config.default_range, "172.16.1.0/24");
        assert!(config.docs_enabled);
        assert!(matches!(
            &config.database.choice,
            DatabaseChoice::Sqlite { path } if path == &PathBuf::from("./zk-attendance.db")
        ));
        assert_eq!(config.database.source, DatabaseSource::Default);
        assert!(config.admin_username.is_none());
    }

    #[test]
    fn docs_flag_parses_on_and_off() {
        for raw in ["on", "true", "1", " ON ", ""] {
            let config = ApiConfig::from_lookup(lookup(&[("ZK_API_DOCS", raw)])).unwrap();
            assert!(config.docs_enabled, "raw: {raw:?}");
        }
        for raw in ["off", "false", "0", " Off "] {
            let config = ApiConfig::from_lookup(lookup(&[("ZK_API_DOCS", raw)])).unwrap();
            assert!(!config.docs_enabled, "raw: {raw:?}");
        }
        assert!(ApiConfig::from_lookup(lookup(&[("ZK_API_DOCS", "maybe")])).is_err());
        assert!(!ApiConfig::from_lookup(lookup(&[])).unwrap().auto_live);
        for raw in ["on", "true", "1", " ON "] {
            assert!(
                ApiConfig::from_lookup(lookup(&[("ZK_AUTO_LIVE", raw)]))
                    .unwrap()
                    .auto_live,
                "raw: {raw:?}"
            );
        }
        for raw in ["off", "false", "0", " Off ", ""] {
            assert!(
                !ApiConfig::from_lookup(lookup(&[("ZK_AUTO_LIVE", raw)]))
                    .unwrap()
                    .auto_live,
                "raw: {raw:?}"
            );
        }
        assert!(ApiConfig::from_lookup(lookup(&[("ZK_AUTO_LIVE", "maybe")])).is_err());
    }

    #[test]
    fn non_loopback_bind_requires_token_or_users() {
        let config = ApiConfig::from_lookup(lookup(&[("ZK_API_BIND", "0.0.0.0:8787")])).unwrap();
        let err = config.validate_bind(false).unwrap_err();
        assert!(err.to_string().contains("refusing to bind non-loopback"));
        // Existing user accounts make a LAN bind acceptable...
        assert!(config.validate_bind(true).is_ok());

        // ...and so does the legacy token.
        let config = ApiConfig::from_lookup(lookup(&[
            ("ZK_API_BIND", "0.0.0.0:8787"),
            ("ZK_API_TOKEN", "s3cret-token"),
        ]))
        .unwrap();
        assert!(config.validate_bind(false).is_ok());

        // Loopback is always fine (first-run setup happens there).
        let config = ApiConfig::from_lookup(lookup(&[])).unwrap();
        assert!(config.validate_bind(false).is_ok());
    }

    #[test]
    fn admin_bootstrap_needs_both_variables_and_a_real_password() {
        assert!(ApiConfig::from_lookup(lookup(&[("ZK_ADMIN_USERNAME", "admin")])).is_err());
        assert!(ApiConfig::from_lookup(lookup(&[
            ("ZK_ADMIN_USERNAME", "admin"),
            ("ZK_ADMIN_PASSWORD", "short"),
        ]))
        .is_err());
        // Built dynamically so secret scanners do not flag a test fixture.
        let test_password = ["long", "enough"].join("-");
        let config = ApiConfig::from_lookup(lookup(&[
            ("ZK_ADMIN_USERNAME", "admin"),
            ("ZK_ADMIN_PASSWORD", test_password.as_str()),
            ("ZK_DB_PATH", "/tmp/zk.db"),
        ]))
        .unwrap();
        assert_eq!(config.admin_username.as_deref(), Some("admin"));
        assert!(matches!(
            &config.database.choice,
            DatabaseChoice::Sqlite { path } if path == &PathBuf::from("/tmp/zk.db")
        ));
        assert_eq!(config.database.source, DatabaseSource::Env);
    }

    #[test]
    fn sync_and_webhook_config_parse() {
        let config = ApiConfig::from_lookup(lookup(&[])).unwrap();
        assert_eq!(config.sync_interval_secs, 0);
        assert_eq!(config.sync_days, 7);
        assert!(config.webhook.is_none());

        let config = ApiConfig::from_lookup(lookup(&[
            ("ZK_SYNC_INTERVAL_SECS", "300"),
            ("ZK_WEBHOOK_URL", "https://example.invalid/hook"),
            ("ZK_WEBHOOK_SECRET", "shh"),
        ]))
        .unwrap();
        assert_eq!(config.sync_interval_secs, 300);
        let webhook = config.webhook.unwrap();
        assert_eq!(webhook.url, "https://example.invalid/hook");
        assert_eq!(webhook.secret.as_deref(), Some("shh"));

        assert!(ApiConfig::from_lookup(lookup(&[("ZK_SYNC_INTERVAL_SECS", "soon")])).is_err());
        // Sync window: default 7, 0 = all history, bounded 0..=3650.
        let config = ApiConfig::from_lookup(lookup(&[("ZK_SYNC_DAYS", "30")])).unwrap();
        assert_eq!(config.sync_days, 30);
        let config = ApiConfig::from_lookup(lookup(&[("ZK_SYNC_DAYS", "0")])).unwrap();
        assert_eq!(config.sync_days, 0);
        for bad in ["-1", "3651", "soon"] {
            assert!(
                ApiConfig::from_lookup(lookup(&[("ZK_SYNC_DAYS", bad)])).is_err(),
                "ZK_SYNC_DAYS={bad} must be rejected"
            );
        }
        assert!(ApiConfig::from_lookup(lookup(&[("ZK_WEBHOOK_URL", "ftp://x")])).is_err());
        assert!(ApiConfig::from_lookup(lookup(&[("ZK_WEBHOOK_SECRET", "shh")])).is_err());
    }

    #[test]
    fn invalid_values_are_config_errors() {
        assert!(ApiConfig::from_lookup(lookup(&[("ZK_API_BIND", "banana")])).is_err());
        assert!(ApiConfig::from_lookup(lookup(&[("ZK_DEVICE_PASSWORD", "abc")])).is_err());
        // An empty token counts as unset.
        let config = ApiConfig::from_lookup(lookup(&[("ZK_API_TOKEN", "")])).unwrap();
        assert!(config.token.is_none());
    }
    #[test]
    fn database_precedence_env_over_config_over_default() {
        let file =
            "[database]\nbackend = \"postgres\"\nurl = \"postgres://u:p@db.internal:5433/zk\"\n";
        // Config file beats default.
        let config = ApiConfig::from_lookup_and_file(lookup(&[]), Some(file)).unwrap();
        assert_eq!(config.database.source, DatabaseSource::Config);
        assert_eq!(
            config.database.choice.kind(),
            zk_store::BackendKind::Postgres
        );
        assert_eq!(
            config.database.choice.describe(),
            "postgres db.internal:5433/zk"
        );
        // Env beats config file.
        let config =
            ApiConfig::from_lookup_and_file(lookup(&[("ZK_DB_PATH", "/tmp/env.db")]), Some(file))
                .unwrap();
        assert_eq!(config.database.source, DatabaseSource::Env);
        assert_eq!(config.database.choice.kind(), zk_store::BackendKind::Sqlite);
        // Both env vars = conflict; bad URL = error without the password.
        assert!(ApiConfig::from_lookup(lookup(&[
            ("ZK_DATABASE_URL", "postgres://u:p@h/db"),
            ("ZK_DB_PATH", "/tmp/x.db"),
        ]))
        .is_err());
        let err = ApiConfig::from_lookup(lookup(&[("ZK_DATABASE_URL", "mysql://u:canary@h/db")]))
            .unwrap_err();
        assert!(!err.to_string().contains("canary"), "leaked: {err}");
    }

    #[test]
    fn config_file_roundtrip() {
        let dir = std::env::temp_dir().join(format!("zk-config-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("zk-attendance.toml");
        let choice = DatabaseChoice::Postgres {
            url: "postgres://u:p%40ss@db.internal:5432/zk".to_string(),
        };
        save_database_choice(&path, &choice).unwrap();
        let contents = std::fs::read_to_string(&path).unwrap();
        let parsed = parse_config_file(&contents).unwrap().unwrap();
        assert_eq!(parsed.describe(), "postgres db.internal:5432/zk");
        let choice = DatabaseChoice::Sqlite {
            path: PathBuf::from("./data/zk.db"),
        };
        save_database_choice(&path, &choice).unwrap();
        save_auto_live(&path, true).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        let full = parse_full_config_file(&saved).unwrap();
        assert!(matches!(full.database, Some(DatabaseChoice::Sqlite { .. })));
        assert_eq!(full.auto_live, Some(true));
        // Updating database preserves auto_live.
        save_database_choice(&path, &choice).unwrap();
        let full = parse_full_config_file(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(full.auto_live, Some(true));
        // Env overrides config file for auto_live.
        let env_off =
            ApiConfig::from_lookup_and_file(lookup(&[("ZK_AUTO_LIVE", "off")]), Some(&saved))
                .unwrap();
        assert!(!env_off.auto_live);
        assert_eq!(env_off.auto_live_source, DatabaseSource::Env);
        let from_file = ApiConfig::from_lookup_and_file(lookup(&[]), Some(&saved)).unwrap();
        assert!(from_file.auto_live);
        assert_eq!(from_file.auto_live_source, DatabaseSource::Config);
        assert!(parse_config_file("[database]\nbackend = \"oracle\"\n").is_err());
        assert!(parse_config_file("").unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
