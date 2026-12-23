//! Pure HTTP routing for the zk-api v1 endpoints.
//!
//! [`route`] takes a parsed [`Request`] and returns a [`Response`]; it does
//! no socket I/O itself, so it can be unit-tested with a stub backend.
//! Device access goes through the [`Backend`] trait.

use std::net::Ipv4Addr;

use serde::Deserialize;
use serde_json::{json, Value};
use zk_core::net::{self, DEFAULT_PORT};

use crate::backend::Backend;

/// Largest range one synchronous scan request may cover. The `zk-core`
/// parser itself allows up to `net::MAX_HOSTS` (65 536), which is far too
/// slow to wait for inside a single HTTP request.
pub const MAX_SCAN_HOSTS: usize = 4_096;

/// A parsed HTTP request (method, path and query already split apart).
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    /// Case-insensitive header lookup.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// A JSON HTTP response.
pub struct Response {
    pub status: u16,
    pub body: Value,
    pub headers: Vec<(String, String)>,
}

impl Response {
    fn ok(body: Value) -> Self {
        Self {
            status: 200,
            body,
            headers: Vec::new(),
        }
    }
}

/// An error that maps onto `{"error": "..."}` with an HTTP status code.
#[derive(Debug)]
pub struct ApiError {
    pub status: u16,
    pub message: String,
    pub allow: Option<&'static str>,
}

impl ApiError {
    fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
            allow: None,
        }
    }

    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(400, message)
    }

    pub fn unauthorized() -> Self {
        Self::new(401, "missing or invalid X-Api-Key header")
    }

    pub fn not_found(path: &str) -> Self {
        Self::new(404, format!("unknown path: {path}"))
    }

    pub fn method_not_allowed(allow: &'static str) -> Self {
        let mut err = Self::new(405, format!("method not allowed, use {allow}"));
        err.allow = Some(allow);
        err
    }

    pub fn bad_gateway(message: impl Into<String>) -> Self {
        Self::new(502, message)
    }

    pub fn timeout(message: impl Into<String>) -> Self {
        Self::new(504, message)
    }

    fn into_response(self) -> Response {
        let mut headers = Vec::new();
        if let Some(allow) = self.allow {
            headers.push(("Allow".to_string(), allow.to_string()));
        }
        Response {
            status: self.status,
            body: json!({ "error": self.message }),
            headers,
        }
    }
}

/// Runtime configuration the router needs.
pub struct ApiConfig {
    /// When set, every request must carry a matching `X-Api-Key` header.
    pub token: Option<String>,
    /// Scan range used by `GET /api/v1/devices` without a `range` parameter.
    pub default_range: String,
}

/// Route one request to an endpoint.
pub fn route(request: &Request, config: &ApiConfig, backend: &dyn Backend) -> Response {
    match handle(request, config, backend) {
        Ok(response) => response,
        Err(err) => err.into_response(),
    }
}

fn handle(
    request: &Request,
    config: &ApiConfig,
    backend: &dyn Backend,
) -> Result<Response, ApiError> {
    if let Some(token) = &config.token {
        let provided = request.header("x-api-key").unwrap_or_default();
        if !constant_time_eq(provided.as_bytes(), token.as_bytes()) {
            return Err(ApiError::unauthorized());
        }
    }

    match request.path.as_str() {
        "/health" => {
            require_method(request, "GET")?;
            Ok(Response::ok(json!({
                "status": "ok",
                "version": env!("CARGO_PKG_VERSION"),
            })))
        }
        "/api/v1/devices/probe" => {
            require_method(request, "POST")?;
            probe(request, backend)
        }
        "/api/v1/devices" => {
            require_method(request, "GET")?;
            devices(request, config, backend)
        }
        "/api/v1/attendance" => {
            require_method(request, "GET")?;
            attendance(request, backend)
        }
        path => Err(ApiError::not_found(path)),
    }
}

fn require_method(request: &Request, allowed: &'static str) -> Result<(), ApiError> {
    if request.method == allowed {
        Ok(())
    } else {
        Err(ApiError::method_not_allowed(allowed))
    }
}

#[derive(Deserialize)]
struct ProbeRequest {
    ip: String,
    port: Option<u16>,
}

fn probe(request: &Request, backend: &dyn Backend) -> Result<Response, ApiError> {
    let body: ProbeRequest = serde_json::from_slice(&request.body)
        .map_err(|err| ApiError::bad_request(format!("invalid JSON body: {err}")))?;
    let ip = parse_ip(&body.ip)?;
    let port = parse_port(body.port)?;
    let outcome = backend.probe(&ip, port)?;
    let users: Vec<Value> = outcome
        .users
        .into_iter()
        .map(|(user_id, name)| json!({ "user_id": user_id, "name": name }))
        .collect();
    Ok(Response::ok(json!({
        "device": outcome.device,
        "users": users,
    })))
}

fn devices(
    request: &Request,
    config: &ApiConfig,
    backend: &dyn Backend,
) -> Result<Response, ApiError> {
    let params = parse_query(&request.query)?;
    let range = param(&params, "range").unwrap_or(&config.default_range);
    let port = match param(&params, "port") {
        Some(raw) => parse_port_str(raw)?,
        None => DEFAULT_PORT,
    };
    let targets =
        net::parse_targets(range, port).map_err(|err| ApiError::bad_request(err.to_string()))?;
    if targets.len() > MAX_SCAN_HOSTS {
        return Err(ApiError::bad_request(format!(
            "range covers {} hosts, limit is {MAX_SCAN_HOSTS}",
            targets.len()
        )));
    }
    let outcome = backend.scan(targets)?;
    Ok(Response::ok(json!({
        "range": range,
        "found": outcome.found,
        "elapsed_ms": outcome.elapsed_ms,
        "stopped": outcome.stopped,
        "devices": outcome.devices,
    })))
}

fn attendance(request: &Request, backend: &dyn Backend) -> Result<Response, ApiError> {
    let params = parse_query(&request.query)?;
    let ip_raw = param(&params, "ip")
        .ok_or_else(|| ApiError::bad_request("missing required parameter: ip"))?;
    let ip = parse_ip(ip_raw)?;
    let port = match param(&params, "port") {
        Some(raw) => parse_port_str(raw)?,
        None => DEFAULT_PORT,
    };
    let from = param(&params, "from")
        .map(|raw| normalize_bound(raw, false))
        .transpose()?;
    let to = param(&params, "to")
        .map(|raw| normalize_bound(raw, true))
        .transpose()?;
    if let (Some(from), Some(to)) = (&from, &to) {
        if from > to {
            return Err(ApiError::bad_request("from must not be after to"));
        }
    }

    let outcome = backend.attendance(&ip, port)?;
    // Record timestamps use "YYYY-MM-DD HH:MM:SS", so string comparison
    // against the normalized bounds is chronological comparison.
    let records: Vec<_> = outcome
        .records
        .into_iter()
        .filter(|record| {
            from.as_deref()
                .is_none_or(|from| record.timestamp.as_str() >= from)
                && to
                    .as_deref()
                    .is_none_or(|to| record.timestamp.as_str() <= to)
        })
        .collect();
    Ok(Response::ok(json!({
        "device": ip,
        "port": port,
        "count": records.len(),
        "truncated": outcome.truncated,
        "records": records,
    })))
}

/// Validate an IPv4 address and return its canonical text form.
fn parse_ip(raw: &str) -> Result<String, ApiError> {
    raw.trim()
        .parse::<Ipv4Addr>()
        .map(|ip| ip.to_string())
        .map_err(|_| ApiError::bad_request(format!("invalid IPv4 address: {raw}")))
}

fn parse_port(port: Option<u16>) -> Result<u16, ApiError> {
    match port {
        None => Ok(DEFAULT_PORT),
        Some(0) => Err(ApiError::bad_request("port must be between 1 and 65535")),
        Some(port) => Ok(port),
    }
}

fn parse_port_str(raw: &str) -> Result<u16, ApiError> {
    let port: u16 = raw
        .trim()
        .parse()
        .map_err(|_| ApiError::bad_request(format!("invalid port: {raw}")))?;
    parse_port(Some(port))
}

/// Normalize a `from`/`to` bound to `YYYY-MM-DD HH:MM:SS`.
///
/// Accepts a full timestamp (`YYYY-MM-DD HH:MM:SS` or with a `T`
/// separator) or a bare date; a bare date means start of day for `from`
/// and end of day for `to`, so `from=2026-12-01&to=2026-12-23` covers
/// both days in full.
fn normalize_bound(raw: &str, end_of_day: bool) -> Result<String, ApiError> {
    let raw = raw.trim();
    for format in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(value) = chrono::NaiveDateTime::parse_from_str(raw, format) {
            return Ok(value.format("%Y-%m-%d %H:%M:%S").to_string());
        }
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        let time = if end_of_day { "23:59:59" } else { "00:00:00" };
        return Ok(format!("{} {time}", date.format("%Y-%m-%d")));
    }
    Err(ApiError::bad_request(format!(
        "invalid date/time: {raw} (expected YYYY-MM-DD or YYYY-MM-DD HH:MM:SS)"
    )))
}

/// Parse a query string into `(name, value)` pairs, percent-decoding both.
pub fn parse_query(query: &str) -> Result<Vec<(String, String)>, ApiError> {
    let mut params = Vec::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        params.push((percent_decode(name)?, percent_decode(value)?));
    }
    Ok(params)
}

fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
        .filter(|value| !value.is_empty())
}

fn percent_decode(raw: &str) -> Result<String, ApiError> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                let hex = raw
                    .get(i + 1..i + 3)
                    .ok_or_else(|| ApiError::bad_request("invalid percent-encoding in query"))?;
                let byte = u8::from_str_radix(hex, 16)
                    .map_err(|_| ApiError::bad_request("invalid percent-encoding in query"))?;
                out.push(byte);
                i += 3;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| ApiError::bad_request("query is not valid UTF-8"))
}

/// Compare two byte strings without leaking the match position via timing.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use zk_core::model::{AttendanceRecord, DeviceInfo, RecordSource};

    use super::*;
    use crate::backend::{AttendanceOutcome, ProbeOutcome, ScanOutcome};

    /// Backend stub: returns canned data and records the scan targets.
    #[derive(Default)]
    struct StubBackend {
        scanned: Mutex<Vec<(String, u16)>>,
        fail_with: Option<u16>,
    }

    impl StubBackend {
        fn check(&self) -> Result<(), ApiError> {
            match self.fail_with {
                Some(504) => Err(ApiError::timeout("stub timeout")),
                Some(_) => Err(ApiError::bad_gateway("stub device failure")),
                None => Ok(()),
            }
        }
    }

    fn record(timestamp: &str) -> AttendanceRecord {
        AttendanceRecord {
            device: "192.168.1.201".to_string(),
            user_id: "1".to_string(),
            user_name: "An".to_string(),
            timestamp: timestamp.to_string(),
            status: 1,
            punch: 0,
            source: RecordSource::History,
            fetched_at: "2026-12-23 09:00:00".to_string(),
        }
    }

    impl Backend for StubBackend {
        fn probe(&self, ip: &str, port: u16) -> Result<ProbeOutcome, ApiError> {
            self.check()?;
            Ok(ProbeOutcome {
                device: DeviceInfo {
                    ip: ip.to_string(),
                    port,
                    name: "Stub".to_string(),
                    online: true,
                    ..Default::default()
                },
                users: vec![("1".to_string(), "An".to_string())],
            })
        }

        fn scan(&self, targets: Vec<(String, u16)>) -> Result<ScanOutcome, ApiError> {
            self.check()?;
            *self.scanned.lock().unwrap() = targets;
            Ok(ScanOutcome {
                devices: Vec::new(),
                found: 0,
                elapsed_ms: 12,
                stopped: false,
            })
        }

        fn attendance(&self, _ip: &str, _port: u16) -> Result<AttendanceOutcome, ApiError> {
            self.check()?;
            Ok(AttendanceOutcome {
                records: vec![
                    record("2026-12-01 07:59:00"),
                    record("2026-12-15 08:01:00"),
                    record("2026-12-23 17:30:00"),
                ],
                truncated: false,
            })
        }
    }

    fn config(token: Option<&str>) -> ApiConfig {
        ApiConfig {
            token: token.map(str::to_string),
            default_range: "172.16.1.0/24".to_string(),
        }
    }

    fn request(method: &str, target: &str, body: &str) -> Request {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        Request {
            method: method.to_string(),
            path: path.to_string(),
            query: query.to_string(),
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
        }
    }

    #[test]
    fn health_returns_200() {
        let response = route(
            &request("GET", "/health", ""),
            &config(None),
            &StubBackend::default(),
        );
        assert_eq!(response.status, 200);
        assert_eq!(response.body["status"], "ok");
        assert!(response.body["version"].is_string());
    }

    #[test]
    fn unknown_path_returns_404() {
        let response = route(
            &request("GET", "/nope", ""),
            &config(None),
            &StubBackend::default(),
        );
        assert_eq!(response.status, 404);
        assert!(response.body["error"].is_string());
    }

    #[test]
    fn wrong_method_returns_405() {
        let response = route(
            &request("POST", "/health", ""),
            &config(None),
            &StubBackend::default(),
        );
        assert_eq!(response.status, 405);
        assert_eq!(
            response.headers,
            vec![("Allow".to_string(), "GET".to_string())]
        );
    }

    #[test]
    fn probe_rejects_bad_ip() {
        let response = route(
            &request("POST", "/api/v1/devices/probe", r#"{"ip":"300.1.1.1"}"#),
            &config(None),
            &StubBackend::default(),
        );
        assert_eq!(response.status, 400);
    }

    #[test]
    fn probe_rejects_invalid_json_and_missing_ip() {
        for body in ["not json", "{}", r#"{"ip":"192.168.1.201","port":0}"#] {
            let response = route(
                &request("POST", "/api/v1/devices/probe", body),
                &config(None),
                &StubBackend::default(),
            );
            assert_eq!(response.status, 400, "body: {body}");
        }
    }

    #[test]
    fn probe_returns_device_and_users() {
        let response = route(
            &request("POST", "/api/v1/devices/probe", r#"{"ip":"192.168.1.201"}"#),
            &config(None),
            &StubBackend::default(),
        );
        assert_eq!(response.status, 200);
        assert_eq!(response.body["device"]["ip"], "192.168.1.201");
        assert_eq!(response.body["device"]["port"], 4370);
        assert_eq!(response.body["users"][0]["user_id"], "1");
    }

    #[test]
    fn token_is_required_when_configured() {
        let cfg = config(Some("s3cret"));
        let backend = StubBackend::default();

        let missing = route(&request("GET", "/health", ""), &cfg, &backend);
        assert_eq!(missing.status, 401);

        let mut wrong = request("GET", "/health", "");
        wrong
            .headers
            .push(("X-Api-Key".to_string(), "wrong".to_string()));
        assert_eq!(route(&wrong, &cfg, &backend).status, 401);

        let mut right = request("GET", "/health", "");
        right
            .headers
            .push(("x-api-key".to_string(), "s3cret".to_string()));
        assert_eq!(route(&right, &cfg, &backend).status, 200);
    }

    #[test]
    fn parses_query_string() {
        let params =
            parse_query("range=192.168.1.0%2F24&from=2026-12-01+08%3A00%3A00&empty=").unwrap();
        assert_eq!(param(&params, "range"), Some("192.168.1.0/24"));
        assert_eq!(param(&params, "from"), Some("2026-12-01 08:00:00"));
        assert_eq!(param(&params, "empty"), None);
        assert_eq!(param(&params, "missing"), None);
        assert!(parse_query("range=%zz").is_err());
    }

    #[test]
    fn scan_range_is_capped() {
        let backend = StubBackend::default();
        // /16 is inside the zk-core parser limit but over the API cap.
        let response = route(
            &request("GET", "/api/v1/devices?range=10.0.0.0%2F16", ""),
            &config(None),
            &backend,
        );
        assert_eq!(response.status, 400);
        assert!(backend.scanned.lock().unwrap().is_empty());
    }

    #[test]
    fn scan_uses_default_range() {
        let backend = StubBackend::default();
        let response = route(
            &request("GET", "/api/v1/devices", ""),
            &config(None),
            &backend,
        );
        assert_eq!(response.status, 200);
        assert_eq!(response.body["range"], "172.16.1.0/24");
        // /24 without network/broadcast addresses.
        assert_eq!(backend.scanned.lock().unwrap().len(), 254);
    }

    #[test]
    fn scan_rejects_bad_range() {
        let response = route(
            &request("GET", "/api/v1/devices?range=banana", ""),
            &config(None),
            &StubBackend::default(),
        );
        assert_eq!(response.status, 400);
    }

    #[test]
    fn attendance_filters_by_date() {
        let response = route(
            &request(
                "GET",
                "/api/v1/attendance?ip=192.168.1.201&from=2026-12-15&to=2026-12-23",
                "",
            ),
            &config(None),
            &StubBackend::default(),
        );
        assert_eq!(response.status, 200);
        // Bare dates cover both days in full: 15th and 23rd records stay.
        assert_eq!(response.body["count"], 2);
        assert_eq!(
            response.body["records"][0]["timestamp"],
            "2026-12-15 08:01:00"
        );
    }

    #[test]
    fn attendance_validates_parameters() {
        let backend = StubBackend::default();
        for target in [
            "/api/v1/attendance",
            "/api/v1/attendance?ip=banana",
            "/api/v1/attendance?ip=192.168.1.201&from=15-12-2026",
            "/api/v1/attendance?ip=192.168.1.201&from=2026-12-23&to=2026-12-01",
            "/api/v1/attendance?ip=192.168.1.201&port=99999",
        ] {
            let response = route(&request("GET", target, ""), &config(None), &backend);
            assert_eq!(response.status, 400, "target: {target}");
        }
    }

    #[test]
    fn backend_errors_map_to_502_and_504() {
        for (fail_with, expected) in [(502, 502), (504, 504)] {
            let backend = StubBackend {
                fail_with: Some(fail_with),
                ..Default::default()
            };
            let response = route(
                &request("POST", "/api/v1/devices/probe", r#"{"ip":"192.168.1.201"}"#),
                &config(None),
                &backend,
            );
            assert_eq!(response.status, expected);
            assert!(response.body["error"].is_string());
        }
    }
}
