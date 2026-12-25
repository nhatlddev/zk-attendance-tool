//! Client timezone handling: UTC storage, local presentation.
//!
//! Every system/audit timestamp (`created_at`, `modified_at`,
//! `last_sync_at`, audit `ts`, …) is stored in the database as UTC
//! RFC 3339 text (`2026-12-24T01:30:00Z`) — the same convention as a
//! JPA `BaseEntity` audit column. Clients may send
//! `X-Timezone: Asia/Bangkok` (any IANA name, or a fixed offset like
//! `+07:00`); JSON responses then carry those instants converted to
//! that zone with an explicit offset (`2026-12-24T08:30:00+07:00`).
//! Without the header, responses stay in UTC (`Z`).
//!
//! Conversion happens here, at the HTTP boundary, over an allowlist
//! of timestamp field names. The attendance punch `timestamp` is
//! deliberately NOT in the list: it is wall-clock time at the
//! terminal, not an instant we recorded, so converting it would
//! corrupt payroll data. Its audit `created_at` (when we recorded
//! the punch) does convert.

use std::str::FromStr;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::IntoResponse;
use chrono::{DateTime, FixedOffset, TimeZone, Utc};
use serde_json::Value;

use crate::error::ApiError;

/// Header clients use to request local-time presentation.
pub const TIMEZONE_HEADER: &str = "x-timezone";

/// JSON field names whose string values are UTC instants and convert
/// to the client timezone. Everything else (notably the device-local
/// punch `timestamp`, `first_punch`, `last_punch`) passes through.
const CONVERTED_FIELDS: &[&str] = &[
    "created_at",
    "modified_at",
    "last_used_at",
    "last_sync_at",
    "last_started_at",
    "last_finished_at",
    "first_seen",
    "last_seen",
    "expires_at",
    "recorded_at",
    "ts",
];

/// A validated client timezone: an IANA zone or a fixed offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientTimezone {
    Utc,
    Iana(chrono_tz::Tz),
    Fixed(FixedOffset),
}

impl ClientTimezone {
    /// Parse the `X-Timezone` header. Absent means UTC; an unknown
    /// IANA name or malformed offset is a `400`, never a silent
    /// fallback (a wrong timezone shown confidently is worse than
    /// an error).
    pub fn from_headers(headers: &HeaderMap) -> Result<Self, ApiError> {
        let Some(raw) = headers.get(TIMEZONE_HEADER) else {
            return Ok(Self::Utc);
        };
        let raw = raw
            .to_str()
            .map_err(|_| ApiError::bad_request("invalid X-Timezone header"))?
            .trim();
        Self::parse(raw)
    }

    pub fn parse(raw: &str) -> Result<Self, ApiError> {
        if raw.is_empty() || raw.eq_ignore_ascii_case("utc") || raw == "Z" {
            return Ok(Self::Utc);
        }
        if let Ok(tz) = chrono_tz::Tz::from_str(raw) {
            return Ok(if tz == chrono_tz::UTC {
                Self::Utc
            } else {
                Self::Iana(tz)
            });
        }
        // Fixed-offset form: +07:00, -05:30, +0700, +07.
        if let Some(offset) = parse_fixed_offset(raw) {
            return Ok(Self::Fixed(offset));
        }
        Err(ApiError::bad_request(format!(
            "invalid X-Timezone '{raw}': expected an IANA name like Asia/Bangkok or an offset like +07:00"
        )))
    }

    /// Convert one stored UTC RFC 3339 instant to this zone,
    /// formatted RFC 3339 with offset. Unparseable values (legacy
    /// rows) pass through unchanged rather than failing the request.
    pub fn convert(&self, stored: &str) -> String {
        if *self == Self::Utc {
            return stored.to_string();
        }
        let Ok(instant) = DateTime::parse_from_rfc3339(stored) else {
            return stored.to_string();
        };
        let utc: DateTime<Utc> = instant.with_timezone(&Utc);
        match self {
            Self::Utc => stored.to_string(),
            Self::Iana(tz) => tz
                .from_utc_datetime(&utc.naive_utc())
                .format("%Y-%m-%dT%H:%M:%S%:z")
                .to_string(),
            Self::Fixed(offset) => utc
                .with_timezone(offset)
                .format("%Y-%m-%dT%H:%M:%S%:z")
                .to_string(),
        }
    }

    /// Recursively convert allowlisted timestamp fields in a JSON
    /// payload (objects inside arrays inside objects).
    pub fn convert_value(&self, value: &mut Value) {
        if *self == Self::Utc {
            return;
        }
        match value {
            Value::Object(map) => {
                for (key, entry) in map.iter_mut() {
                    if CONVERTED_FIELDS.contains(&key.as_str()) {
                        if let Value::String(text) = entry {
                            *text = self.convert(text);
                            continue;
                        }
                    }
                    self.convert_value(entry);
                }
            }
            Value::Array(items) => {
                for item in items {
                    self.convert_value(item);
                }
            }
            _ => {}
        }
    }
}

fn parse_fixed_offset(raw: &str) -> Option<FixedOffset> {
    let (sign, rest) = match raw.as_bytes().first()? {
        b'+' => (1i32, &raw[1..]),
        b'-' => (-1i32, &raw[1..]),
        _ => return None,
    };
    let (hours, minutes) = match rest.split_once(':') {
        Some((h, m)) => (h.parse::<i32>().ok()?, m.parse::<i32>().ok()?),
        None if rest.len() == 4 => (
            rest[..2].parse::<i32>().ok()?,
            rest[2..].parse::<i32>().ok()?,
        ),
        None => (rest.parse::<i32>().ok()?, 0),
    };
    if !(0..=14).contains(&hours) || !(0..60).contains(&minutes) {
        return None;
    }
    FixedOffset::east_opt(sign * (hours * 3600 + minutes * 60))
}

/// Fast-path scan: skip parsing/re-serializing the JSON DOM when the
/// payload contains none of the UTC audit field keys.
fn has_converted_field(bytes: &[u8]) -> bool {
    const QUOTED_FIELDS: &[&[u8]] = &[
        b"\"created_at\"",
        b"\"modified_at\"",
        b"\"last_used_at\"",
        b"\"last_sync_at\"",
        b"\"last_started_at\"",
        b"\"last_finished_at\"",
        b"\"first_seen\"",
        b"\"last_seen\"",
        b"\"expires_at\"",
        b"\"recorded_at\"",
        b"\"ts\"",
    ];
    QUOTED_FIELDS
        .iter()
        .any(|needle| bytes.windows(needle.len()).any(|w| w == *needle))
}

/// Middleware: validate `X-Timezone` on API routes and convert
/// timestamp fields in JSON responses. Non-JSON bodies (dashboard
/// assets, CSV/XLSX export, SSE) pass through untouched; the live
/// handler converts its events itself.
pub async fn timezone_middleware(request: Request, next: Next) -> axum::response::Response {
    let path = request.uri().path();
    if !path.starts_with("/api/") && path != "/health" {
        return next.run(request).await;
    }
    let timezone = match ClientTimezone::from_headers(request.headers()) {
        Ok(timezone) => timezone,
        Err(err) => return super::Response::from_error(&err).into_response(),
    };
    let response = next.run(request).await;
    if timezone == ClientTimezone::Utc {
        return response;
    }
    let is_json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("application/json"));
    if !is_json {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, usize::MAX).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if !has_converted_field(&bytes) {
        return axum::response::Response::from_parts(parts, Body::from(bytes));
    }
    let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) else {
        return axum::response::Response::from_parts(parts, Body::from(bytes));
    };
    timezone.convert_value(&mut value);
    let bytes = serde_json::to_vec(&value).unwrap_or_default();
    parts.headers.remove(header::CONTENT_LENGTH);
    axum::response::Response::from_parts(parts, Body::from(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn bangkok_conversion_and_utc_default() {
        let tz = ClientTimezone::parse("Asia/Bangkok").unwrap();
        assert_eq!(
            tz.convert("2026-12-24T01:30:00Z"),
            "2026-12-24T08:30:00+07:00"
        );
        assert_eq!(
            ClientTimezone::Utc.convert("2026-12-24T01:30:00Z"),
            "2026-12-24T01:30:00Z"
        );
        // DST-aware: New York is EST (-05) in December, EDT (-04) in July.
        let ny = ClientTimezone::parse("America/New_York").unwrap();
        assert_eq!(
            ny.convert("2026-12-24T01:30:00Z"),
            "2026-12-23T20:30:00-05:00"
        );
        assert_eq!(
            ny.convert("2026-07-24T01:30:00Z"),
            "2026-07-23T21:30:00-04:00"
        );
    }

    #[test]
    fn fixed_offset_and_invalid() {
        let tz = ClientTimezone::parse("+07:00").unwrap();
        assert_eq!(
            tz.convert("2026-12-24T01:30:00Z"),
            "2026-12-24T08:30:00+07:00"
        );
        assert!(ClientTimezone::parse("Mars/Olympus").is_err());
        assert!(ClientTimezone::parse("+99:00").is_err());
        assert_eq!(ClientTimezone::parse("UTC").unwrap(), ClientTimezone::Utc);
    }

    #[test]
    fn punch_timestamp_is_never_converted() {
        let tz = ClientTimezone::parse("Asia/Bangkok").unwrap();
        let mut value = json!({
            "records": [{
                "timestamp": "2026-12-24 08:01:00",
                "created_at": "2026-12-24T01:01:00Z",
                "first_punch": "2026-12-24 08:01:00"
            }]
        });
        tz.convert_value(&mut value);
        assert_eq!(value["records"][0]["timestamp"], "2026-12-24 08:01:00");
        assert_eq!(value["records"][0]["first_punch"], "2026-12-24 08:01:00");
        assert_eq!(
            value["records"][0]["created_at"],
            "2026-12-24T08:01:00+07:00"
        );
    }
}
