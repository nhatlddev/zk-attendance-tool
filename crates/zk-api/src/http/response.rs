//! JSON HTTP response value type and its wire serialization.

use serde::Serialize;
use serde_json::{json, Value};

use crate::error::ApiError;

/// A JSON HTTP response.
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub body: Value,
    pub headers: Vec<(String, String)>,
}

impl Response {
    /// `200 OK` with a JSON-serializable body.
    pub fn ok<T: Serialize>(body: T) -> Self {
        Self {
            status: 200,
            body: serde_json::to_value(body).unwrap_or_else(|_| json!({})),
            headers: Vec::new(),
        }
    }

    /// Error response: `{"error": "..."}` plus `Allow` when applicable.
    pub fn from_error(err: &ApiError) -> Self {
        let mut headers = Vec::new();
        if let Some(allow) = err.allow() {
            headers.push(("Allow".to_string(), allow.to_string()));
        }
        Self {
            status: err.status_code(),
            body: json!({ "error": err.to_string() }),
            headers,
        }
    }

    /// Serialize the full HTTP/1.1 response (head + body) for the wire.
    pub fn to_wire(&self) -> Vec<u8> {
        let body = serde_json::to_vec(&self.body).unwrap_or_else(|_| b"{}".to_vec());
        let mut head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            self.status,
            reason_phrase(self.status),
            body.len()
        );
        for (name, value) in &self.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        let mut wire = head.into_bytes();
        wire.extend_from_slice(&body);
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
        assert_eq!(response.body["error"], "method not allowed, use GET");
        assert_eq!(
            response.headers,
            vec![("Allow".to_string(), "GET".to_string())]
        );
        let wire = String::from_utf8(response.to_wire()).unwrap();
        assert!(wire.starts_with("HTTP/1.1 405 Method Not Allowed\r\n"));
        assert!(wire.contains("Allow: GET\r\n"));
    }
}
