//! Use-cases behind the API endpoints.
//!
//! [`DeviceService`] owns input validation and business rules; device
//! access goes through the [`DeviceGateway`] port, so every use-case is
//! testable with a stub gateway and no HTTP involved.

use std::net::Ipv4Addr;

use zk_core::net::{self, DEFAULT_PORT};

use super::dto::{
    AttendanceResponse, HealthResponse, ProbeRequest, ProbeResponse, ScanResponse, UserDto,
};
use crate::error::ApiError;
use crate::ports::DeviceGateway;

/// Largest range one synchronous scan request may cover. The `zk-core`
/// parser itself allows up to `net::MAX_HOSTS` (65 536), which is far too
/// slow to wait for inside a single HTTP request.
pub const MAX_SCAN_HOSTS: usize = 4_096;

/// The API use-cases, generic over the device gateway adapter.
#[derive(Debug)]
pub struct DeviceService<G> {
    gateway: G,
    default_range: String,
}

impl<G: DeviceGateway> DeviceService<G> {
    pub fn new(gateway: G, default_range: String) -> Self {
        Self {
            gateway,
            default_range,
        }
    }

    /// Liveness probe; never touches a device.
    pub fn health(&self) -> HealthResponse {
        HealthResponse {
            status: "ok",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    /// Probe one terminal: device info plus its user list.
    pub fn probe(&self, request: ProbeRequest) -> Result<ProbeResponse, ApiError> {
        let ip = parse_ip(&request.ip)?;
        let port = parse_port(request.port)?;
        let outcome = self.gateway.probe(&ip, port)?;
        Ok(ProbeResponse {
            device: outcome.device,
            users: outcome
                .users
                .into_iter()
                .map(|(user_id, name)| UserDto { user_id, name })
                .collect(),
        })
    }

    /// Scan a range of addresses for answering terminals.
    ///
    /// `range` falls back to the configured default range; `port` is the
    /// raw query value, parsed and validated here.
    pub fn scan(&self, range: Option<&str>, port: Option<&str>) -> Result<ScanResponse, ApiError> {
        let range = range.unwrap_or(&self.default_range);
        let port = match port {
            Some(raw) => parse_port_str(raw)?,
            None => DEFAULT_PORT,
        };
        let targets = net::parse_targets(range, port)
            .map_err(|err| ApiError::bad_request(err.to_string()))?;
        if targets.len() > MAX_SCAN_HOSTS {
            return Err(ApiError::bad_request(format!(
                "range covers {} hosts, limit is {MAX_SCAN_HOSTS}",
                targets.len()
            )));
        }
        let outcome = self.gateway.scan(targets)?;
        Ok(ScanResponse {
            range: range.to_string(),
            found: outcome.found,
            elapsed_ms: outcome.elapsed_ms,
            stopped: outcome.stopped,
            devices: outcome.devices,
        })
    }

    /// Download one terminal's attendance history, filtered by date.
    ///
    /// `from`/`to` accept `YYYY-MM-DD` (whole day) or a full timestamp;
    /// see [`normalize_bound`].
    pub fn attendance(
        &self,
        ip: Option<&str>,
        port: Option<&str>,
        from: Option<&str>,
        to: Option<&str>,
    ) -> Result<AttendanceResponse, ApiError> {
        let ip_raw = ip.ok_or_else(|| ApiError::bad_request("missing required parameter: ip"))?;
        let ip = parse_ip(ip_raw)?;
        let port = match port {
            Some(raw) => parse_port_str(raw)?,
            None => DEFAULT_PORT,
        };
        let from = from.map(|raw| normalize_bound(raw, false)).transpose()?;
        let to = to.map(|raw| normalize_bound(raw, true)).transpose()?;
        if let (Some(from), Some(to)) = (&from, &to) {
            if from > to {
                return Err(ApiError::bad_request("from must not be after to"));
            }
        }

        let outcome = self.gateway.attendance(&ip, port)?;
        // Record timestamps use "YYYY-MM-DD HH:MM:SS", so string
        // comparison against the normalized bounds is chronological.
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
        Ok(AttendanceResponse {
            device: ip,
            port,
            count: records.len(),
            truncated: outcome.truncated,
            records,
        })
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_bound_covers_whole_days() {
        assert_eq!(
            normalize_bound("2026-12-15", false).unwrap(),
            "2026-12-15 00:00:00"
        );
        assert_eq!(
            normalize_bound("2026-12-15", true).unwrap(),
            "2026-12-15 23:59:59"
        );
        assert_eq!(
            normalize_bound("2026-12-15T08:30:00", false).unwrap(),
            "2026-12-15 08:30:00"
        );
        assert!(normalize_bound("15-12-2026", false).is_err());
    }

    #[test]
    fn parse_ip_and_port_validate() {
        assert_eq!(parse_ip(" 192.168.1.201 ").unwrap(), "192.168.1.201");
        assert!(parse_ip("300.1.1.1").is_err());
        assert_eq!(parse_port(None).unwrap(), DEFAULT_PORT);
        assert!(parse_port(Some(0)).is_err());
        assert!(parse_port_str("99999").is_err());
    }
}
