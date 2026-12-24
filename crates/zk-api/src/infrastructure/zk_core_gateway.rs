//! [`DeviceGateway`] adapter over `zk-core` worker threads.
//!
//! `zk-core` device operations are asynchronous: `spawn_probe`,
//! `scan::spawn` and `spawn_history` stream [`WorkerEvent`]s over a
//! channel. This adapter collects that stream into one blocking result
//! per call, bounded by a deadline.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use zk_core::event::{TaskKind, WorkerEvent};
use zk_core::model::{DeviceInfo, LiveState, LogLevel, Settings};
use zk_core::scan::{self, ScanConfig};
use zk_core::session::{self, DeviceConfig};

use crate::ports::{
    AttendanceOutcome, DeviceGateway, GatewayError, LiveEvent, LiveSubscription, ProbeOutcome,
    ProgressReporter, ProgressUpdate, ScanOutcome,
};

/// Gateway backed by real `zk-core` device sessions.
#[derive(Debug)]
pub struct ZkCoreGateway {
    settings: Settings,
    probe_timeout: Duration,
    attendance_timeout: Duration,
}

impl ZkCoreGateway {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            // Device socket timeout is 20 s by default; leave room for
            // the user-list read that follows the info read.
            probe_timeout: Duration::from_secs(45),
            // A full history download from a busy terminal can take a while.
            attendance_timeout: Duration::from_secs(180),
        }
    }

    fn device_config(&self, ip: &str, port: u16) -> DeviceConfig {
        DeviceConfig::from_settings(&self.settings, ip, port, false)
    }

    /// Synchronous scans get a deadline that grows with the range size:
    /// each batch of `scan_threads` hosts costs roughly one probe
    /// timeout (plus handshake time for hosts that answer).
    fn scan_timeout(&self, targets: usize) -> Duration {
        let threads = self.settings.scan_threads.clamp(1, 256);
        let batches = targets.div_ceil(threads).max(1) as u64;
        Duration::from_secs((15 + batches * 3).min(600))
    }
}

/// Receive the next event, or fail with a timeout once `deadline` passes.
/// On timeout the worker is asked to stop via `stop`.
fn next_event(
    rx: &Receiver<WorkerEvent>,
    deadline: Instant,
    stop: &AtomicBool,
    what: &str,
) -> Result<WorkerEvent, GatewayError> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    match rx.recv_timeout(remaining) {
        Ok(event) => Ok(event),
        Err(RecvTimeoutError::Timeout) => {
            stop.store(true, Ordering::SeqCst);
            Err(GatewayError::Timeout(format!("{what} timed out")))
        }
        Err(RecvTimeoutError::Disconnected) => Err(GatewayError::Device(format!(
            "{what} worker stopped unexpectedly"
        ))),
    }
}

impl DeviceGateway for ZkCoreGateway {
    fn probe(
        &self,
        ip: &str,
        port: u16,
        progress: &ProgressReporter,
    ) -> Result<ProbeOutcome, GatewayError> {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        session::spawn_probe(self.device_config(ip, port), tx, Arc::clone(&stop));
        let deadline = Instant::now() + self.probe_timeout;

        let mut device = None;
        let mut users = Vec::new();
        let mut failure = None;
        loop {
            match next_event(&rx, deadline, &stop, "device probe")? {
                WorkerEvent::Progress {
                    phase,
                    processed,
                    total,
                    ..
                } => progress.report(ProgressUpdate {
                    phase: phase.to_string(),
                    processed: processed.map(|n| n as u64),
                    total: total.map(|n| n as u64),
                    stored: None,
                    message: None,
                }),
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
                Err(GatewayError::Device(failure.unwrap_or_else(|| {
                    "device did not return any info".to_string()
                })))
            }
        }
    }

    fn scan(
        &self,
        targets: Vec<(String, u16)>,
        progress: &ProgressReporter,
    ) -> Result<ScanOutcome, GatewayError> {
        let timeout = self.scan_timeout(targets.len());
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let total_targets = targets.len() as u64;
        let config = ScanConfig::new(targets, &self.settings);
        scan::spawn(config, tx, Arc::clone(&stop));
        let deadline = Instant::now() + timeout;

        progress.report(ProgressUpdate::counts("scanning", 0, Some(total_targets)));
        let mut devices = Vec::new();
        loop {
            match next_event(&rx, deadline, &stop, "device scan")? {
                WorkerEvent::ScanProgress { checked, total } => {
                    let mut update =
                        ProgressUpdate::counts("scanning", checked as u64, Some(total as u64));
                    update.message = Some(format!("{} found", devices.len()));
                    progress.report(update);
                }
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

    fn attendance(
        &self,
        ip: &str,
        port: u16,
        progress: &ProgressReporter,
    ) -> Result<AttendanceOutcome, GatewayError> {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        // max_records = 0 downloads the full history; the service
        // filters by date afterwards, so truncating here could drop
        // wanted rows.
        session::spawn_history(self.device_config(ip, port), tx, Arc::clone(&stop), 0);
        let deadline = Instant::now() + self.attendance_timeout;

        let mut records = Vec::new();
        let mut users = Vec::new();
        let mut truncated = false;
        let mut failure = None;
        loop {
            match next_event(&rx, deadline, &stop, "attendance download")? {
                WorkerEvent::Progress {
                    phase,
                    processed,
                    total,
                    ..
                } => progress.report(ProgressUpdate {
                    phase: phase.to_string(),
                    processed: processed.map(|n| n as u64),
                    total: total.map(|n| n as u64),
                    stored: None,
                    message: None,
                }),
                WorkerEvent::Users { users: list, .. } => users = list,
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
            Some(message) => Err(GatewayError::Device(message)),
            None => Ok(AttendanceOutcome {
                records,
                users,
                truncated,
            }),
        }
    }

    fn live(&self, ip: &str, port: u16) -> LiveSubscription {
        let (worker_tx, worker_rx) = mpsc::channel::<WorkerEvent>();
        let (tx, rx) = mpsc::channel::<LiveEvent>();
        let stop = Arc::new(AtomicBool::new(false));
        session::spawn_live(
            self.device_config(ip, port),
            worker_tx,
            Arc::clone(&stop),
            self.settings.poll_interval(),
            true,  // reconnect with back-off inside zk-core
            false, // no history preload: sync covers backfill
            0,
        );
        // Bridge zk-core worker events onto the port's LiveEvent shape.
        std::thread::spawn(move || {
            while let Ok(event) = worker_rx.recv() {
                let mapped = match event {
                    WorkerEvent::LiveState { state, detail, .. } => Some(LiveEvent::State {
                        state: match state {
                            LiveState::Connecting => "connecting",
                            LiveState::Active => "active",
                            LiveState::Reconnecting => "reconnecting",
                            LiveState::Stopped => "stopped",
                        }
                        .to_string(),
                        detail,
                    }),
                    WorkerEvent::Punch(record) => Some(LiveEvent::Punch(record)),
                    WorkerEvent::Users { users, .. } => Some(LiveEvent::Users(users)),
                    WorkerEvent::Log(entry) if entry.level == LogLevel::Error => {
                        Some(LiveEvent::Error(entry.detail))
                    }
                    _ => None,
                };
                if let Some(event) = mapped {
                    if tx.send(event).is_err() {
                        break;
                    }
                }
            }
        });
        LiveSubscription::new(rx, stop)
    }
}
