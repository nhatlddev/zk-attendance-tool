//! Embedded API documentation: interactive test page + OpenAPI spec.
//!
//! Both assets are compiled into the binary with `include_str!`, so the
//! docs work offline with no CDN or extra files to deploy. The page and
//! spec contain no data, so these routes are exempt from authentication
//! (the page must load before the user can enter credentials); the API
//! endpoints it calls still enforce auth. Set `ZK_API_DOCS=off` to
//! disable both routes entirely.

use super::response::Response;

/// Self-contained docs/test page (vanilla HTML/CSS/JS, no external assets).
const DOCS_HTML: &str = include_str!("../../assets/docs.html");

/// Hand-written OpenAPI 3.0 description of the v1 contract.
const OPENAPI_JSON: &str = include_str!("../../assets/openapi.json");

/// `GET /docs` — interactive documentation page with security headers.
pub fn docs_page() -> Response {
    Response::raw("text/html; charset=utf-8", DOCS_HTML)
        .with_header("X-Content-Type-Options", "nosniff")
        .with_header("X-Frame-Options", "DENY")
        .with_header(
            "Content-Security-Policy",
            "default-src 'none'; script-src 'unsafe-inline'; \
             style-src 'unsafe-inline'; connect-src 'self'; \
             img-src 'self' data:; base-uri 'none'; form-action 'none'; \
             frame-ancestors 'none'",
        )
        .with_header("Referrer-Policy", "no-referrer")
        .with_header("Cache-Control", "no-store")
}

/// `GET /openapi.json` — machine-readable API description.
pub fn openapi_spec() -> Response {
    Response::raw("application/json", OPENAPI_JSON)
        .with_header("X-Content-Type-Options", "nosniff")
        .with_header("Referrer-Policy", "no-referrer")
        .with_header("Cache-Control", "no-store")
}
