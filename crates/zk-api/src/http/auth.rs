//! `X-Api-Key` authentication.
//!
//! When a token is configured, every API endpoint (including
//! `/health`) requires it. The docs routes (`/docs`, `/openapi.json`)
//! are exempt; see `router`. The comparison is constant-time so the match position
//! does not leak via timing.

use super::request::Request;
use crate::error::ApiError;

/// Check the request's `X-Api-Key` header against the configured token.
/// No token configured means no authentication (localhost default).
pub fn authorize(request: &Request, token: Option<&str>) -> Result<(), ApiError> {
    let Some(token) = token else {
        return Ok(());
    };
    let provided = request.header("x-api-key").unwrap_or_default();
    if constant_time_eq(provided.as_bytes(), token.as_bytes()) {
        Ok(())
    } else {
        Err(ApiError::Unauthorized)
    }
}

/// Compare two byte strings without leaking the match position via timing.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_required_when_configured() {
        let request = Request::new("GET", "/health", "");
        assert!(authorize(&request, None).is_ok());
        assert!(authorize(&request, Some("s3cret")).is_err());

        let wrong = Request::new("GET", "/health", "").with_header("X-Api-Key", "wrong");
        assert!(authorize(&wrong, Some("s3cret")).is_err());

        // Header name lookup is case-insensitive.
        let right = Request::new("GET", "/health", "").with_header("x-api-key", "s3cret");
        assert!(authorize(&right, Some("s3cret")).is_ok());
    }
}
