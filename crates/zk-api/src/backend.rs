//! Device operations behind the HTTP router.
//!
//! The router talks to a [`Backend`] so its tests can run without a real
//! device. [`RealBackend`] wraps the `zk-core` worker threads
//! (`spawn_probe`, `scan::spawn`, `spawn_history`) and turns their
//! `WorkerEvent` stream into one blocking result with a deadline.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use zk_core::event::{TaskKind, WorkerEvent};
use zk_core::model::{AttendanceRecord, DeviceInfo, Settings};
use zk_core::scan::{self, ScanConfig};
use zk_core::session::{self, DeviceConfig};

use crate::router::ApiError;

/// Result of probing one device: its info plus the user list, if readable.
pub struct ProbeOutcome {
    pub device: DeviceInfo,
    pub users: Vec<(String, String)>,
}

/// Result of scanning a range of addresses.
pub struct ScanOutcome {
    pub devices: Vec<DeviceInfo>,
    pub found: usize,
    pub elapsed_ms: u128,
    pub stopped: bool,
}

/// Result of downloading the attendance history of one device.
pub struct AttendanceOutcome {
    pub records: Vec<AttendanceRecord>,
    pub truncated: bool,
}

/// The device operations the API exposes.
pub trait Backend: Send + Sync {
    fn probe(&self, ip: &str, port: u16) -> Result<ProbeOutcome, ApiError>;
    fn scan(&self, targets: Vec<(String, u16)>) -> Result<ScanOutcome, ApiError>;
    fn attendance(&self, ip: &str, port: u16) -> Result<AttendanceOutcome, ApiError>;
}

/// Backend backed by real `zk-core` device sessions.
pub struct RealBackend {
    settings: Settings,
    probe_timeout: Duration,
    attendance_timeout: Duration,
}

impl RealBackend {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            // Device socket timeout is 20 s by default; leave room for the
            // user-list read that follows the info read.
            probe_timeout: Duration::from_secs(45),
            // A full history download from a busy terminal can take a while.
            attendance_timeout: Duration::from_secs(180),
        }
    }

    fn device_config(&self, ip: &str, port: u16) -> DeviceConfig {
        DeviceConfig::from_settings(&self.settings, ip, port, false)
    }

    /// Synchronous scans get a deadline that grows with the range size:
    /// each batch of `scan_threads` hosts costs roughly one probe timeout
    /// (plus handshake time for hosts that answer).
    fn scan_timeout(&self, targets: usize) -> Duration {
        let threads = self.settings.scan_threads.clamp(1, 256);
        let batches = targets.div_ceil(threads).max(1) as u64;
        Duration::from_secs((15 + batches * 3).min(600))
    }
}

/// Receive the next event, or fail with 504 once `deadline` passes.
/// On timeout the worker is asked to stop via `stop`.
fn next_event(
    rx: &Receiver<WorkerEvent>,
    deadline: Instant,
    stop: &AtomicBool,
    what: &str,
) -> Result<WorkerEvent, ApiError> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    match rx.recv_timeout(remaining) {
        Ok(event) => Ok(event),
        Err(RecvTimeoutError::Timeout) => {
            stop.store(true, Ordering::SeqCst);
            Err(ApiError::timeout(format!("{what} timed out")))
        }
        Err(RecvTimeoutError::Disconnected) => Err(ApiError::bad_gateway(format!(
            "{what} worker stopped unexpectedly"
        ))),
    }
}

impl Backend for RealBackend {
    fn probe(&self, ip: &str, port: u16) -> Result<ProbeOutcome, ApiError> {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        session::spawn_probe(self.device_config(ip, port), tx, Arc::clone(&stop));
        let deadline = Instant::now() + self.probe_timeout;

        let mut device = None;
        let mut users = Vec::new();
        let mut failure = None;
        loop {
            match next_event(&rx, deadline, &stop, "device probe")? {
                WorkerEvent::DeviceInfo(info) => device = Some(info),
                WorkerEvent::Users { users: list, .. } => users = list,
                WorkerEvent::TaskFailed {
                    task: TaskKind::Probe,
                    message,
                    ..
                } => failure = Some(message),
                // spawn_probe always sends TaskDone, even after TaskFailed.
                WorkerEvent::TaskDone {
                    task: TaskKind::Probe,
                    ..
                } => break,
                _ => {}
            }
        }

        match device {
            Some(device) => Ok(ProbeOutcome { device, users }),
            None => {
                Err(ApiError::bad_gateway(failure.unwrap_or_else(|| {
                    "device did not return any info".to_string()
                })))
            }
        }
    }

    fn scan(&self, targets: Vec<(String, u16)>) -> Result<ScanOutcome, ApiError> {
        let timeout = self.scan_timeout(targets.len());
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let config = ScanConfig::new(targets, &self.settings);
        scan::spawn(config, tx, Arc::clone(&stop));
        let deadline = Instant::now() + timeout;

        let mut devices = Vec::new();
        loop {
            match next_event(&rx, deadline, &stop, "device scan")? {
                WorkerEvent::DeviceInfo(info) => devices.push(info),
                WorkerEvent::ScanDone {
                    found,
                    elapsed_ms,
                    stopped,
                } => {
                    devices.sort_by(|a, b| {
                        let key = |d: &DeviceInfo| {
                            (
                                d.ip.parse::<std::net::Ipv4Addr>()
                                    .map(u32::from)
                                    .unwrap_or(u32::MAX),
                                d.port,
                            )
                        };
                        key(a).cmp(&key(b))
                    });
                    return Ok(ScanOutcome {
                        devices,
                        found,
                        elapsed_ms,
                        stopped,
                    });
                }
                _ => {}
            }
        }
    }

    fn attendance(&self, ip: &str, port: u16) -> Result<AttendanceOutcome, ApiError> {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        // max_records = 0 downloads the full history; the router filters
        // by date afterwards, so truncating here could drop wanted rows.
        session::spawn_history(self.device_config(ip, port), tx, Arc::clone(&stop), 0);
        let deadline = Instant::now() + self.attendance_timeout;

        let mut records = Vec::new();
        let mut truncated = false;
        let mut failure = None;
        loop {
            match next_event(&rx, deadline, &stop, "attendance download")? {
                WorkerEvent::Attendance {
                    records: chunk,
                    truncated: chunk_truncated,
                    ..
                } => {
                    records.extend(chunk);
                    truncated |= chunk_truncated;
                }
                WorkerEvent::TaskFailed {
                    task: TaskKind::History,
                    message,
                    ..
                } => failure = Some(message),
                // spawn_history always sends TaskDone, even after TaskFailed.
                WorkerEvent::TaskDone {
                    task: TaskKind::History,
                    ..
                } => break,
                _ => {}
            }
        }

        match failure {
            Some(message) => Err(ApiError::bad_gateway(message)),
            None => Ok(AttendanceOutcome { records, truncated }),
        }
    }
}
