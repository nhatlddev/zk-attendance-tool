//! Embedded React frontend (dashboard at `/`, guide at `/docs`)
//! and the OpenAPI spec.
//!
//! The Vite build output in `assets/web` is compiled into the
//! binary by `build.rs` (see `web/README.md` for the frontend
//! source), so the UI works offline with no CDN. Pages contain no
//! data, so these routes are exempt from authentication; the API
//! endpoints they call still enforce auth. `ZK_API_DOCS=off`
//! disables only `/docs` + `/openapi.json`; the dashboard is the
//! product UI and always stays on.

use sha2::{Digest, Sha256};

use super::response::Response;

include!(concat!(env!("OUT_DIR"), "/web_assets.rs"));

/// Hand-written OpenAPI 3.0 description of the v1 contract.
const OPENAPI_JSON: &str = include_str!("../../assets/openapi.json");

fn asset(path: &str) -> Option<&'static [u8]> {
    WEB_ASSETS.iter().find(|(p, _)| *p == path).map(|(_, b)| *b)
}

/// SPA entry (`GET /` and `GET /docs` both serve the React app;
/// the client router picks dashboard vs guide by pathname).
pub fn spa_index() -> Response {
    html_page(asset("index.html").expect("index.html embedded by build.rs"))
}

/// Strong ETag for an embedded asset: quoted SHA-256 prefix. Asset
/// filenames are stable (unhashed) so rebuilds overwrite the same
/// files; the ETag is what makes caches pick up new content.
fn etag(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let hex: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
    format!("\"{hex}\"")
}

fn etag_matches(if_none_match: Option<&str>, etag: &str) -> bool {
    let Some(header) = if_none_match else {
        return false;
    };
    header.split(',').any(|candidate| {
        let candidate = candidate
            .trim()
            .strip_prefix("W/")
            .unwrap_or(candidate.trim());
        candidate == "*" || candidate == etag
    })
}

/// `GET /assets/<file>` — Vite build assets with stable filenames.
/// `Cache-Control: no-cache` forces revalidation; a matching
/// `If-None-Match` gets a bodyless `304`, so unchanged assets cost
/// one tiny round-trip and changed ones are never served stale.
pub fn web_asset(path: &str, if_none_match: Option<&str>) -> Option<Response> {
    let bytes = asset(&format!("assets/{path}"))?;
    let content_type = if path.ends_with(".js") {
        "text/javascript; charset=utf-8"
    } else if path.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else if path.ends_with(".png") {
        "image/png"
    } else if path.ends_with(".woff2") {
        "font/woff2"
    } else {
        "application/octet-stream"
    };
    let etag = etag(bytes);
    if etag_matches(if_none_match, &etag) {
        let mut response = Response::raw(content_type, Vec::new())
            .with_header("X-Content-Type-Options", "nosniff")
            .with_header("Cache-Control", "no-cache")
            .with_header("ETag", &etag);
        response.status = 304;
        return Some(response);
    }
    Some(
        Response::raw(content_type, bytes.to_vec())
            .with_header("X-Content-Type-Options", "nosniff")
            .with_header("Cache-Control", "no-cache")
            .with_header("ETag", &etag),
    )
}

fn html_page(html: &'static [u8]) -> Response {
    Response::raw("text/html; charset=utf-8", html.to_vec())
        .with_header("X-Content-Type-Options", "nosniff")
        .with_header("X-Frame-Options", "DENY")
        .with_header(
            "Content-Security-Policy",
            "default-src 'none'; script-src 'self'; \
             style-src 'self' 'unsafe-inline'; connect-src 'self'; \
             img-src 'self' data:; font-src 'self' data:; \
             base-uri 'none'; form-action 'none'; \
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
