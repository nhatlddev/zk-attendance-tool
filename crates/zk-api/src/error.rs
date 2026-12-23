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
    /// Missing or invalid credentials (401): session token, API key or
    /// legacy `X-Api-Key`.
    Unauthorized,
    /// Authenticated, but the role does not allow this operation (403).
    Forbidden(String),
    /// Unknown path (404). Carries the requested path.
    NotFound(String),
    /// Known path, wrong method (405). Carries the allowed method.
    MethodNotAllowed(&'static str),
    /// The request conflicts with current state (409), e.g. setup after
    /// an admin already exists, or a duplicate username.
    Conflict(String),
    /// Too many failed login attempts (429).
    TooManyRequests(String),
    /// Unexpected server-side failure (500), e.g. database errors.
    Internal(String),
    /// The device or its worker failed (502).
    BadGateway(String),
    /// The device operation exceeded its deadline (504).
    GatewayTimeout(String),
    /// Not supported by the active configuration (501), e.g. file
    /// backup/restore while running on PostgreSQL.
    NotImplemented(String),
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

    pub fn internal(message: impl Into<String>) -> Self {
        Self::Internal(message.into())
    }

    /// HTTP status code for this error. Startup errors report 500; they
    /// never reach an HTTP response in practice.
    pub fn status_code(&self) -> u16 {
        match self {
            Self::BadRequest(_) => 400,
            Self::Unauthorized => 401,
            Self::Forbidden(_) => 403,
            Self::NotFound(_) => 404,
            Self::MethodNotAllowed(_) => 405,
            Self::Conflict(_) => 409,
            Self::TooManyRequests(_) => 429,
            Self::Internal(_) | Self::Config(_) | Self::Bind { .. } => 500,
            Self::BadGateway(_) => 502,
            Self::GatewayTimeout(_) => 504,
            Self::NotImplemented(_) => 501,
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
            | Self::Forbidden(message)
            | Self::Conflict(message)
            | Self::TooManyRequests(message)
            | Self::Internal(message)
            | Self::BadGateway(message)
            | Self::GatewayTimeout(message)
            | Self::NotImplemented(message)
            | Self::Config(message) => f.write_str(message),
            Self::Unauthorized => {
                f.write_str("missing or invalid credentials (session token or X-Api-Key)")
            }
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

impl From<zk_store::StoreError> for ApiError {
    fn from(err: zk_store::StoreError) -> Self {
        match err {
            zk_store::StoreError::Conflict(message) => Self::Conflict(message),
            zk_store::StoreError::Invalid(message) => Self::BadRequest(message),
            zk_store::StoreError::Unsupported(message) => Self::NotImplemented(message),
            other => Self::Internal(other.to_string()),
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
        assert!(ApiError::Unauthorized
            .to_string()
            .contains("missing or invalid credentials"));
        assert_eq!(ApiError::Forbidden("x".into()).status_code(), 403);
        assert_eq!(ApiError::NotFound("/nope".into()).status_code(), 404);
        assert_eq!(
            ApiError::NotFound("/nope".into()).to_string(),
            "unknown path: /nope"
        );
        let err = ApiError::MethodNotAllowed("GET");
        assert_eq!(err.status_code(), 405);
        assert_eq!(err.allow(), Some("GET"));
        assert_eq!(ApiError::Conflict("x".into()).status_code(), 409);
        assert_eq!(ApiError::TooManyRequests("x".into()).status_code(), 429);
        assert_eq!(ApiError::internal("x").status_code(), 500);
        assert_eq!(ApiError::bad_gateway("x").status_code(), 502);
        assert_eq!(ApiError::timeout("x").status_code(), 504);
    }
}
