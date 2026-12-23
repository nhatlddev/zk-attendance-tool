//! HTTP response value type and its wire serialization.
//!
//! API responses are JSON; the embedded docs page and OpenAPI spec are
//! served as raw bytes with their own content types. The JSON body bytes
//! are produced exactly as before (`serde_json::to_value` then
//! `to_vec`), so existing clients see identical payloads.

use serde::Serialize;
use serde_json::{json, Value};

use crate::error::ApiError;

/// An HTTP response: status, content type, raw body bytes, extra headers.
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    pub headers: Vec<(String, String)>,
}

impl Response {
    /// `200 OK` with a JSON-serializable body.
    pub fn ok<T: Serialize>(body: T) -> Self {
        let value = serde_json::to_value(body).unwrap_or_else(|_| json!({}));
        Self::json_value(200, &value)
    }

    /// Error response: `{"error": "..."}` plus `Allow` when applicable.
    pub fn from_error(err: &ApiError) -> Self {
        let mut response =
            Self::json_value(err.status_code(), &json!({ "error": err.to_string() }));
        if let Some(allow) = err.allow() {
            response = response.with_header("Allow", allow);
        }
        response
    }

    /// `200 OK` with a raw body and an explicit content type
    /// (embedded docs page, OpenAPI spec).
    pub fn raw(content_type: &'static str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status: 200,
            content_type,
            body: body.into(),
            headers: Vec::new(),
        }
    }

    /// `302 Found` redirect to `location`, empty body.
    pub fn redirect(location: &str) -> Self {
        Self {
            status: 302,
            content_type: "text/plain; charset=utf-8",
            body: Vec::new(),
            headers: vec![("Location".to_string(), location.to_string())],
        }
    }

    /// Add one extra response header (builder style).
    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    /// Parse the body as JSON (test helper; `Null` for non-JSON bodies).
    pub fn json_body(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    /// Body as text (lossy), for HTML/text responses and tests.
    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn json_value(status: u16, value: &Value) -> Self {
        Self {
            status,
            content_type: "application/json",
            body: serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec()),
            headers: Vec::new(),
        }
    }

    /// Serialize the full HTTP/1.1 response (head + body) for the wire.
    pub fn to_wire(&self) -> Vec<u8> {
        let mut head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
            self.status,
            reason_phrase(self.status),
            self.content_type,
            self.body.len()
        );
        for (name, value) in &self.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        let mut wire = head.into_bytes();
        wire.extend_from_slice(&self.body);
        wire
    }
}

impl From<ApiError> for Response {
    fn from(err: ApiError) -> Self {
        Self::from_error(&err)
    }
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        302 => "Found",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        502 => "Bad Gateway",
        504 => "Gateway Timeout",
        _ => "Unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_response_carries_status_body_and_allow() {
        let response = Response::from_error(&ApiError::MethodNotAllowed("GET"));
        assert_eq!(response.status, 405);
        assert_eq!(response.content_type, "application/json");
        assert_eq!(response.json_body()["error"], "method not allowed, use GET");
        assert_eq!(
            response.headers,
            vec![("Allow".to_string(), "GET".to_string())]
        );
        let wire = String::from_utf8(response.to_wire()).unwrap();
        assert!(wire.starts_with("HTTP/1.1 405 Method Not Allowed\r\n"));
        assert!(wire.contains("Content-Type: application/json\r\n"));
        assert!(wire.contains("Allow: GET\r\n"));
    }

    #[test]
    fn raw_and_redirect_responses_serialize() {
        let html = Response::raw("text/html; charset=utf-8", "<p>hi</p>")
            .with_header("X-Content-Type-Options", "nosniff");
        let wire = String::from_utf8(html.to_wire()).unwrap();
        assert!(wire.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(wire.contains("Content-Type: text/html; charset=utf-8\r\n"));
        assert!(wire.contains("X-Content-Type-Options: nosniff\r\n"));
        assert!(wire.ends_with("<p>hi</p>"));

        let redirect = Response::redirect("/docs");
        assert_eq!(redirect.status, 302);
        let wire = String::from_utf8(redirect.to_wire()).unwrap();
        assert!(wire.starts_with("HTTP/1.1 302 Found\r\n"));
        assert!(wire.contains("Location: /docs\r\n"));
        assert!(wire.contains("Content-Length: 0\r\n"));
    }
}
