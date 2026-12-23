//! Credential extraction from HTTP headers.
//!
//! The rules for what the credentials *mean* live in
//! [`crate::application::auth`]; this module only reads
//! `Authorization: Bearer …`, `X-Api-Key: …` and the `zk_session`
//! cookie, and renders the session `Set-Cookie` header.

use axum::http::HeaderMap;

use crate::application::auth::SESSION_TTL;
use crate::application::Credentials;

/// Session cookie name (login/setup set it, logout clears it).
pub const SESSION_COOKIE: &str = "zk_session";

/// Read all credential forms a request may carry.
pub fn extract_credentials(headers: &HeaderMap) -> Credentials {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    let bearer = header("authorization").and_then(|value| {
        let (scheme, token) = value.split_once(' ')?;
        scheme
            .eq_ignore_ascii_case("bearer")
            .then(|| token.trim().to_string())
            .filter(|token| !token.is_empty())
    });
    Credentials {
        bearer,
        api_key: header("x-api-key"),
        cookie_token: header("cookie").and_then(|cookies| {
            cookies.split(';').find_map(|pair| {
                let (name, value) = pair.trim().split_once('=')?;
                (name == SESSION_COOKIE && !value.is_empty()).then(|| value.to_string())
            })
        }),
    }
}

/// `Set-Cookie` value establishing a browser session. `HttpOnly` +
/// `SameSite=Lax`; add `Secure` at the reverse proxy when serving over
/// HTTPS (the server itself speaks plain HTTP on the LAN).
pub fn session_cookie(token: &str) -> String {
    format!(
        "{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={}",
        SESSION_TTL.as_secs()
    )
}

/// `Set-Cookie` value clearing the browser session (logout).
pub fn cleared_session_cookie() -> String {
    format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0")
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{HeaderName, HeaderValue};

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(
                HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        map
    }

    #[test]
    fn extracts_bearer_api_key_and_cookie() {
        let credentials = extract_credentials(&headers(&[
            ("Authorization", "Bearer session-token"),
            ("X-Api-Key", "zk_key"),
            ("Cookie", "theme=dark; zk_session=cookie-token; other=1"),
        ]));
        assert_eq!(credentials.bearer.as_deref(), Some("session-token"));
        assert_eq!(credentials.api_key.as_deref(), Some("zk_key"));
        assert_eq!(credentials.cookie_token.as_deref(), Some("cookie-token"));

        // Non-Bearer schemes and empty values count as no credential.
        let credentials = extract_credentials(&headers(&[("Authorization", "Basic abc")]));
        assert!(credentials.bearer.is_none());
        let credentials = extract_credentials(&headers(&[]));
        assert!(credentials.bearer.is_none());
        assert!(credentials.api_key.is_none());
        assert!(credentials.cookie_token.is_none());
    }

    #[test]
    fn session_cookie_is_httponly() {
        let cookie = session_cookie("abc");
        assert!(cookie.starts_with("zk_session=abc;"));
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("SameSite=Lax"));
        assert!(cleared_session_cookie().contains("Max-Age=0"));
    }
}
