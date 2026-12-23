//! Embedded web assets: the dashboard (`GET /`), the API
//! documentation/test page (`GET /docs`) and the OpenAPI spec.
//!
//! All assets are compiled into the binary with `include_str!`, so the
//! UI works offline with no CDN or extra files to deploy. The pages
//! contain no data, so these routes are exempt from authentication
//! (they must load before the user can enter credentials); the API
//! endpoints they call still enforce auth. `ZK_API_DOCS=off` disables
//! only `/docs` + `/openapi.json`; the dashboard is the product UI and
//! always stays on.

use super::response::Response;

/// Self-contained docs/test page (vanilla HTML/CSS/JS, no external assets).
const DOCS_HTML: &str = include_str!("../../assets/docs.html");

/// Self-contained dashboard SPA (vanilla HTML/CSS/JS, no external assets).
const APP_HTML: &str = include_str!("../../assets/app.html");

/// Hand-written OpenAPI 3.0 description of the v1 contract.
const OPENAPI_JSON: &str = include_str!("../../assets/openapi.json");

/// `GET /` — dashboard application with security headers.
pub fn dashboard_page() -> Response {
    html_page(APP_HTML)
}

/// `GET /docs` — interactive documentation page with security headers.
pub fn docs_page() -> Response {
    html_page(DOCS_HTML)
}

fn html_page(html: &'static str) -> Response {
    Response::raw("text/html; charset=utf-8", html)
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
