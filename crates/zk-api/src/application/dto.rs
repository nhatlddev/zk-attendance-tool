//! Request/response DTOs of the API v1 contract.
//!
//! Field names here are the wire format; changing them is a breaking API
//! change. Device and record payloads reuse the `zk-core` model types,
//! which already define the JSON shape clients consume.

use serde::{Deserialize, Serialize};
use zk_core::model::{AttendanceRecord, DeviceInfo};

/// `GET /health` response.
#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub version: &'static str,
}

/// `POST /api/v1/devices/probe` request body.
#[derive(Debug, Deserialize)]
pub struct ProbeRequest {
    pub ip: String,
    pub port: Option<u16>,
}

/// One user stored on a device.
#[derive(Debug, Serialize)]
pub struct UserDto {
    pub user_id: String,
    pub name: String,
}

/// `POST /api/v1/devices/probe` response.
#[derive(Debug, Serialize)]
pub struct ProbeResponse {
    pub device: DeviceInfo,
    pub users: Vec<UserDto>,
}

/// `GET /api/v1/devices` response.
#[derive(Debug, Serialize)]
pub struct ScanResponse {
    pub range: String,
    pub found: usize,
    pub elapsed_ms: u128,
    pub stopped: bool,
    pub devices: Vec<DeviceInfo>,
}

/// `GET /api/v1/attendance` response.
#[derive(Debug, Serialize)]
pub struct AttendanceResponse {
    /// IP of the device the records came from.
    pub device: String,
    pub port: u16,
    /// Number of records after date filtering.
    pub count: usize,
    pub truncated: bool,
    pub records: Vec<AttendanceRecord>,
}
