//! HTTP response value type, rendered through axum's `IntoResponse`.
//!
//! API responses are JSON; the embedded docs page and OpenAPI spec are
//! served as raw bytes with their own content types. The JSON body
//! bytes are produced exactly as before (`serde_json::to_value` then
//! `to_vec`), so existing clients see identical payloads.

use axum::http::{header, HeaderName, HeaderValue, StatusCode};
use axum::response::IntoResponse;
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
        Self::with_status(200, body)
    }

    /// `201 Created` with a JSON-serializable body.
    pub fn created<T: Serialize>(body: T) -> Self {
        Self::with_status(201, body)
    }

    /// JSON response with an explicit status code.
    pub fn with_status<T: Serialize>(status: u16, body: T) -> Self {
        let value = serde_json::to_value(body).unwrap_or_else(|_| json!({}));
        Self::json_value(status, &value)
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
}

impl From<ApiError> for Response {
    fn from(err: ApiError) -> Self {
        Self::from_error(&err)
    }
}

impl IntoResponse for Response {
    fn into_response(self) -> axum::response::Response {
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut builder = axum::response::Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, self.content_type);
        for (name, value) in &self.headers {
            if let (Ok(name), Ok(value)) = (
                HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(value),
            ) {
                builder = builder.header(name, value);
            }
        }
        builder
            .body(axum::body::Body::from(self.body))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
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
    }

    #[test]
    fn raw_and_redirect_responses_carry_headers() {
        let html = Response::raw("text/html; charset=utf-8", "<p>hi</p>")
            .with_header("X-Content-Type-Options", "nosniff");
        assert_eq!(html.status, 200);
        assert_eq!(html.body_text(), "<p>hi</p>");

        let redirect = Response::redirect("/docs");
        assert_eq!(redirect.status, 302);
        assert_eq!(
            redirect.headers,
            vec![("Location".to_string(), "/docs".to_string())]
        );
    }
}
