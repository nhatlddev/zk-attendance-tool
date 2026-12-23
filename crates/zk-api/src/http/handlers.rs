//! Thin endpoint handlers: parse HTTP input into DTOs, call the
//! application service, map the result onto a [`Response`].
//! Validation and business rules live in the service, not here.

use super::query::{param, parse_query};
use super::request::Request;
use super::response::Response;
use crate::application::dto::ProbeRequest;
use crate::application::DeviceService;
use crate::error::ApiError;
use crate::ports::DeviceGateway;

pub fn health<G: DeviceGateway>(service: &DeviceService<G>) -> Result<Response, ApiError> {
    Ok(Response::ok(service.health()))
}

pub fn probe<G: DeviceGateway>(
    request: &Request,
    service: &DeviceService<G>,
) -> Result<Response, ApiError> {
    let body: ProbeRequest = serde_json::from_slice(&request.body)
        .map_err(|err| ApiError::bad_request(format!("invalid JSON body: {err}")))?;
    Ok(Response::ok(service.probe(body)?))
}

pub fn devices<G: DeviceGateway>(
    request: &Request,
    service: &DeviceService<G>,
) -> Result<Response, ApiError> {
    let params = parse_query(&request.query)?;
    let result = service.scan(param(&params, "range"), param(&params, "port"))?;
    Ok(Response::ok(result))
}

pub fn attendance<G: DeviceGateway>(
    request: &Request,
    service: &DeviceService<G>,
) -> Result<Response, ApiError> {
    let params = parse_query(&request.query)?;
    let result = service.attendance(
        param(&params, "ip"),
        param(&params, "port"),
        param(&params, "from"),
        param(&params, "to"),
    )?;
    Ok(Response::ok(result))
}
