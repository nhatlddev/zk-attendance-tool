//! The device-access port: probe one terminal, scan a range, or download
//! attendance history, as blocking calls with adapter-owned deadlines.

use std::fmt;

use zk_core::model::{AttendanceRecord, DeviceInfo};

use crate::error::ApiError;

/// Result of probing one device: its info plus the user list, if readable.
#[derive(Debug)]
pub struct ProbeOutcome {
    pub device: DeviceInfo,
    /// `(user_id, name)` pairs stored on the device.
    pub users: Vec<(String, String)>,
}

/// Result of scanning a range of addresses.
#[derive(Debug)]
pub struct ScanOutcome {
    pub devices: Vec<DeviceInfo>,
    pub found: usize,
    pub elapsed_ms: u128,
    pub stopped: bool,
}

/// Result of downloading the attendance history of one device.
#[derive(Debug)]
pub struct AttendanceOutcome {
    pub records: Vec<AttendanceRecord>,
    pub truncated: bool,
}

/// Failure modes of a device operation, before HTTP mapping.
#[derive(Debug)]
pub enum GatewayError {
    /// The device refused, errored, or its worker stopped (→ 502).
    Device(String),
    /// The operation exceeded its deadline (→ 504).
    Timeout(String),
}

impl fmt::Display for GatewayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Device(message) | Self::Timeout(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for GatewayError {}

impl From<GatewayError> for ApiError {
    fn from(err: GatewayError) -> Self {
        match err {
            GatewayError::Device(message) => ApiError::BadGateway(message),
            GatewayError::Timeout(message) => ApiError::GatewayTimeout(message),
        }
    }
}

/// Blocking access to ZKTeco attendance terminals.
///
/// Implementations own their deadlines and must be safe to call from
/// several HTTP worker threads at once.
pub trait DeviceGateway: Send + Sync {
    /// Read device info and the user list of one terminal.
    fn probe(&self, ip: &str, port: u16) -> Result<ProbeOutcome, GatewayError>;

    /// Probe every `(ip, port)` target and collect answering terminals.
    fn scan(&self, targets: Vec<(String, u16)>) -> Result<ScanOutcome, GatewayError>;

    /// Download the full attendance history of one terminal.
    fn attendance(&self, ip: &str, port: u16) -> Result<AttendanceOutcome, GatewayError>;
}
