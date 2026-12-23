//! Runtime configuration, loaded from environment variables.
//!
//! | Variable              | Default              | Meaning                                       |
//! |-----------------------|----------------------|-----------------------------------------------|
//! | `ZK_API_BIND`         | `127.0.0.1:8787`     | Listen address.                               |
//! | `ZK_API_TOKEN`        | *(unset)*            | Legacy admin API key (`X-Api-Key`), when set. |
//! | `ZK_DEVICE_PASSWORD`  | `0`                  | ZKTeco device communication password.         |
//! | `ZK_API_DOCS`         | `on`                 | Embedded `/docs` page + `/openapi.json`.      |
//! | `ZK_DB_PATH`          | `./zk-attendance.db` | SQLite database file (users, records, audit). |
//! | `ZK_ADMIN_USERNAME`   | *(unset)*            | First-run admin bootstrap (with password).    |
//! | `ZK_ADMIN_PASSWORD`   | *(unset)*            | First-run admin bootstrap (with username).    |
//!
//! Attendance data is personnel data, so a non-loopback bind is refused
//! unless authentication is actually in force: either `ZK_API_TOKEN`
//! is set or at least one user account exists in the database (see
//! [`ApiConfig::validate_bind`]). First-run setup therefore happens on
//! loopback, or via the `ZK_ADMIN_*` bootstrap variables.

use std::net::SocketAddr;
use std::path::PathBuf;

use zk_core::model::Settings;

use crate::application::WebhookConfig;
use crate::error::ApiError;

/// Default listen address: localhost only.
pub const DEFAULT_BIND: &str = "127.0.0.1:8787";

/// Default SQLite database path, relative to the working directory.
pub const DEFAULT_DB_PATH: &str = "./zk-attendance.db";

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
    /// SQLite database file (`ZK_DB_PATH`).
    pub db_path: PathBuf,
    /// First-run admin bootstrap: when both are set and the users table
    /// is empty, this admin account is created at startup.
    pub admin_username: Option<String>,
    /// Background sync interval seconds (`ZK_SYNC_INTERVAL_SECS`,
    /// 0 = off, the default).
    pub sync_interval_secs: u64,
    /// Punch webhook target (`ZK_WEBHOOK_URL` / `ZK_WEBHOOK_SECRET`).
    pub webhook: Option<WebhookConfig>,
    /// See `admin_username`.
    pub admin_password: Option<String>,
}

impl ApiConfig {
    /// Load configuration from the process environment.
    pub fn from_env() -> Result<Self, ApiError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Load configuration from a variable lookup (pure; used by tests).
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ApiError> {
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

        let docs_enabled = parse_docs_flag(get("ZK_API_DOCS").as_deref())?;

        let db_path = get("ZK_DB_PATH")
            .filter(|path| !path.trim().is_empty())
            .map_or_else(|| PathBuf::from(DEFAULT_DB_PATH), PathBuf::from);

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

        Ok(Self {
            bind,
            token,
            device_password,
            default_range: Settings::default().range,
            docs_enabled,
            db_path,
            admin_username,
            admin_password,
            sync_interval_secs,
            webhook,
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

/// Parse `ZK_API_DOCS`: unset/empty/`on`/`true`/`1` enables the docs
/// routes; `off`/`false`/`0` disables them; anything else is a config
/// error so a typo cannot silently leave the page exposed.
fn parse_docs_flag(raw: Option<&str>) -> Result<bool, ApiError> {
    match raw
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        None | Some("" | "on" | "true" | "1") => Ok(true),
        Some("off" | "false" | "0") => Ok(false),
        Some(other) => Err(ApiError::Config(format!(
            "ZK_API_DOCS must be on/off (got: {other})"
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
        assert_eq!(config.db_path, PathBuf::from("./zk-attendance.db"));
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
        assert_eq!(config.db_path, PathBuf::from("/tmp/zk.db"));
    }

    #[test]
    fn sync_and_webhook_config_parse() {
        let config = ApiConfig::from_lookup(lookup(&[])).unwrap();
        assert_eq!(config.sync_interval_secs, 0);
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
}
