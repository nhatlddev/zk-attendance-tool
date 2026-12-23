//! Runtime configuration, loaded from environment variables.
//!
//! | Variable             | Default          | Meaning                                  |
//! |----------------------|------------------|------------------------------------------|
//! | `ZK_API_BIND`        | `127.0.0.1:8787` | Listen address.                          |
//! | `ZK_API_TOKEN`       | *(unset)*        | Required `X-Api-Key` value, when set.    |
//! | `ZK_DEVICE_PASSWORD` | `0`              | ZKTeco device communication password.    |
//! | `ZK_API_DOCS`        | `on`             | Embedded `/docs` page + `/openapi.json`.  |
//!
//! Attendance data is personnel data, so a non-loopback bind without a
//! token is refused during validation.

use std::net::SocketAddr;

use zk_core::model::Settings;

use crate::error::ApiError;

/// Default listen address: localhost only.
pub const DEFAULT_BIND: &str = "127.0.0.1:8787";

/// Validated runtime configuration.
#[derive(Debug, Clone)]
pub struct ApiConfig {
    /// Address the HTTP server binds.
    pub bind: SocketAddr,
    /// When set, every request must carry a matching `X-Api-Key` header.
    pub token: Option<String>,
    /// ZKTeco device communication password (0 = none).
    pub device_password: u32,
    /// Scan range used by `GET /api/v1/devices` without a `range` parameter.
    pub default_range: String,
    /// Serve the embedded docs page (`/docs`) and OpenAPI spec
    /// (`/openapi.json`). Disable with `ZK_API_DOCS=off`.
    pub docs_enabled: bool,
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
            Some(raw) => raw
                .trim()
                .parse()
                .map_err(|_| ApiError::Config("ZK_DEVICE_PASSWORD must be a number".into()))?,
            None => 0,
        };

        let docs_enabled = parse_docs_flag(get("ZK_API_DOCS").as_deref())?;

        let config = Self {
            bind,
            token,
            device_password,
            default_range: Settings::default().range,
            docs_enabled,
        };
        config.validate()?;
        Ok(config)
    }

    /// Reject unsafe or inconsistent configuration.
    pub fn validate(&self) -> Result<(), ApiError> {
        if !self.bind.ip().is_loopback() && self.token.is_none() {
            return Err(ApiError::Config(format!(
                "refusing to bind non-loopback address {} without ZK_API_TOKEN set",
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
    fn non_loopback_bind_requires_token() {
        let err = ApiConfig::from_lookup(lookup(&[("ZK_API_BIND", "0.0.0.0:8787")])).unwrap_err();
        assert!(err.to_string().contains("refusing to bind non-loopback"));

        let config = ApiConfig::from_lookup(lookup(&[
            ("ZK_API_BIND", "0.0.0.0:8787"),
            ("ZK_API_TOKEN", "s3cret"),
        ]))
        .unwrap();
        assert_eq!(config.token.as_deref(), Some("s3cret"));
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
