//! Route dispatch: public docs routes, authentication, then
//! method/path → handler.
//!
//! [`route`] is pure (no socket I/O), so the full HTTP contract can be
//! tested with a stub gateway through the public library API.
//!
//! `/docs`, `/openapi.json` and the `/` redirect are exempt from
//! `X-Api-Key`: they contain no data, and the docs page must load
//! before the user can enter the key. Every API endpoint still
//! enforces auth when a token is configured. With docs disabled
//! (`ZK_API_DOCS=off`) those paths are plain 404s.

use super::auth::authorize;
use super::docs;
use super::handlers;
use super::request::Request;
use super::response::Response;
use crate::application::DeviceService;
use crate::error::ApiError;
use crate::ports::DeviceGateway;

/// HTTP-layer settings the router needs per request.
#[derive(Debug, Clone, Default)]
pub struct HttpConfig {
    /// When set, API endpoints require a matching `X-Api-Key` header.
    pub token: Option<String>,
    /// Serve `/docs` + `/openapi.json` (and redirect `/` to `/docs`).
    pub docs_enabled: bool,
}

/// Route one request to an endpoint and render the response.
pub fn route<G: DeviceGateway>(
    request: &Request,
    config: &HttpConfig,
    service: &DeviceService<G>,
) -> Response {
    match dispatch(request, config, service) {
        Ok(response) => response,
        Err(err) => Response::from_error(&err),
    }
}

fn dispatch<G: DeviceGateway>(
    request: &Request,
    config: &HttpConfig,
    service: &DeviceService<G>,
) -> Result<Response, ApiError> {
    // Public documentation routes (no auth; see module docs).
    match request.path.as_str() {
        "/" | "/docs" | "/openapi.json" => return docs_route(request, config),
        _ => {}
    }

    authorize(request, config.token.as_deref())?;

    match request.path.as_str() {
        "/health" => {
            require_method(request, "GET")?;
            handlers::health(service)
        }
        "/api/v1/devices/probe" => {
            require_method(request, "POST")?;
            handlers::probe(request, service)
        }
        "/api/v1/devices" => {
            require_method(request, "GET")?;
            handlers::devices(request, service)
        }
        "/api/v1/attendance" => {
            require_method(request, "GET")?;
            handlers::attendance(request, service)
        }
        path => Err(ApiError::NotFound(path.to_string())),
    }
}

/// `/` → redirect to `/docs`; `/docs` and `/openapi.json` serve the
/// embedded assets. All three are 404 when docs are disabled.
fn docs_route(request: &Request, config: &HttpConfig) -> Result<Response, ApiError> {
    if !config.docs_enabled {
        return Err(ApiError::NotFound(request.path.clone()));
    }
    require_method(request, "GET")?;
    Ok(match request.path.as_str() {
        "/" => Response::redirect("/docs"),
        "/docs" => docs::docs_page(),
        _ => docs::openapi_spec(),
    })
}

fn require_method(request: &Request, allowed: &'static str) -> Result<(), ApiError> {
    if request.method == allowed {
        Ok(())
    } else {
        Err(ApiError::MethodNotAllowed(allowed))
    }
}
