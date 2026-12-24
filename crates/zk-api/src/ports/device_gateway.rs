//! The device-access port: probe one terminal, scan a range, or download
//! attendance history, as blocking calls with adapter-owned deadlines.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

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
    /// `(user_id, name)` directory read alongside the history, so
    /// callers can persist employee names without a separate probe.
    pub users: Vec<(String, String)>,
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

    /// Start a realtime capture session on one terminal. The session
    /// reconnects on failure until stopped.
    fn live(&self, ip: &str, port: u16) -> LiveSubscription;
}

/// One realtime event from a live capture session.
#[derive(Debug, Clone)]
pub enum LiveEvent {
    /// Capture state changed: `connecting` / `active` /
    /// `reconnecting` / `stopped`.
    State { state: String, detail: String },
    /// Someone punched on the device.
    Punch(AttendanceRecord),
    /// User directory read when the capture (re)connected:
    /// `(user_id, name)` pairs, for persisting employee names.
    Users(Vec<(String, String)>),
    /// Capture error (the session reconnects afterwards).
    Error(String),
}

/// A running live capture: pull events with [`Self::recv_timeout`],
/// end it with [`Self::stop`] (dropping also stops it).
pub struct LiveSubscription {
    rx: Receiver<LiveEvent>,
    stop: Arc<AtomicBool>,
}

impl LiveSubscription {
    pub fn new(rx: Receiver<LiveEvent>, stop: Arc<AtomicBool>) -> Self {
        Self { rx, stop }
    }

    /// Next event, `None` on timeout or when the capture ended.
    /// `ended` distinguishes the two: `(event, ended)`.
    pub fn recv_timeout(&self, timeout: Duration) -> (Option<LiveEvent>, bool) {
        match self.rx.recv_timeout(timeout) {
            Ok(event) => (Some(event), false),
            Err(RecvTimeoutError::Timeout) => (None, false),
            Err(RecvTimeoutError::Disconnected) => (None, true),
        }
    }

    /// Ask the capture worker to stop.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

impl Drop for LiveSubscription {
    fn drop(&mut self) {
        self.stop();
    }
}
