//! Route dispatch: authentication, then method/path → handler.
//!
//! [`route`] is pure (no socket I/O), so the full HTTP contract can be
//! tested with a stub gateway through the public library API.

use super::auth::authorize;
use super::handlers;
use super::request::Request;
use super::response::Response;
use crate::application::DeviceService;
use crate::error::ApiError;
use crate::ports::DeviceGateway;

/// Route one request to an endpoint and render the response.
pub fn route<G: DeviceGateway>(
    request: &Request,
    token: Option<&str>,
    service: &DeviceService<G>,
) -> Response {
    match dispatch(request, token, service) {
        Ok(response) => response,
        Err(err) => Response::from_error(&err),
    }
}

fn dispatch<G: DeviceGateway>(
    request: &Request,
    token: Option<&str>,
    service: &DeviceService<G>,
) -> Result<Response, ApiError> {
    authorize(request, token)?;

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

fn require_method(request: &Request, allowed: &'static str) -> Result<(), ApiError> {
    if request.method == allowed {
        Ok(())
    } else {
        Err(ApiError::MethodNotAllowed(allowed))
    }
}
