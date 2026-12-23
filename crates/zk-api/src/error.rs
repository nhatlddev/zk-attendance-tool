//! Typed error model for the API.
//!
//! Every failure the API can produce is one [`ApiError`] variant. HTTP
//! variants map onto `{"error": "..."}` with a status code via
//! [`ApiError::status_code`]; startup variants ([`ApiError::Config`],
//! [`ApiError::Bind`]) are reported on stderr by the binary instead.

use std::fmt;
use std::net::SocketAddr;

/// All errors returned by `zk-api` use-cases and startup.
#[derive(Debug)]
pub enum ApiError {
    /// Invalid client input (400).
    BadRequest(String),
    /// Missing or invalid `X-Api-Key` header (401).
    Unauthorized,
    /// Unknown path (404). Carries the requested path.
    NotFound(String),
    /// Known path, wrong method (405). Carries the allowed method.
    MethodNotAllowed(&'static str),
    /// The device or its worker failed (502).
    BadGateway(String),
    /// The device operation exceeded its deadline (504).
    GatewayTimeout(String),
    /// Invalid configuration (environment variables); startup only.
    Config(String),
    /// Could not bind the listen socket; startup only.
    Bind {
        addr: SocketAddr,
        source: std::io::Error,
    },
}

impl ApiError {
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::BadRequest(message.into())
    }

    pub fn bad_gateway(message: impl Into<String>) -> Self {
        Self::BadGateway(message.into())
    }

    pub fn timeout(message: impl Into<String>) -> Self {
        Self::GatewayTimeout(message.into())
    }

    /// HTTP status code for this error. Startup errors report 500; they
    /// never reach an HTTP response in practice.
    pub fn status_code(&self) -> u16 {
        match self {
            Self::BadRequest(_) => 400,
            Self::Unauthorized => 401,
            Self::NotFound(_) => 404,
            Self::MethodNotAllowed(_) => 405,
            Self::BadGateway(_) => 502,
            Self::GatewayTimeout(_) => 504,
            Self::Config(_) | Self::Bind { .. } => 500,
        }
    }

    /// Value for the `Allow` response header, when applicable.
    pub fn allow(&self) -> Option<&'static str> {
        match self {
            Self::MethodNotAllowed(allow) => Some(allow),
            _ => None,
        }
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadRequest(message)
            | Self::BadGateway(message)
            | Self::GatewayTimeout(message)
            | Self::Config(message) => f.write_str(message),
            Self::Unauthorized => f.write_str("missing or invalid X-Api-Key header"),
            Self::NotFound(path) => write!(f, "unknown path: {path}"),
            Self::MethodNotAllowed(allow) => write!(f, "method not allowed, use {allow}"),
            Self::Bind { addr, source } => write!(f, "cannot bind {addr}: {source}"),
        }
    }
}

impl std::error::Error for ApiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Bind { source, .. } => Some(source),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_map_to_status_codes_and_messages() {
        assert_eq!(ApiError::bad_request("x").status_code(), 400);
        assert_eq!(ApiError::Unauthorized.status_code(), 401);
        assert_eq!(
            ApiError::Unauthorized.to_string(),
            "missing or invalid X-Api-Key header"
        );
        assert_eq!(ApiError::NotFound("/nope".into()).status_code(), 404);
        assert_eq!(
            ApiError::NotFound("/nope".into()).to_string(),
            "unknown path: /nope"
        );
        let err = ApiError::MethodNotAllowed("GET");
        assert_eq!(err.status_code(), 405);
        assert_eq!(err.allow(), Some("GET"));
        assert_eq!(ApiError::bad_gateway("x").status_code(), 502);
        assert_eq!(ApiError::timeout("x").status_code(), 504);
    }
}
