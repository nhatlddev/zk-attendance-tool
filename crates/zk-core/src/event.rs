//! Events sent from background threads to the UI layer.

use std::sync::mpsc::Sender;

use crate::model::{AttendanceRecord, DeviceInfo, LiveState, LogEntry, LogKind, LogLevel};

/// Kind of device task (used to clear the "busy" state in the UI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    Probe,
    History,
}

/// Events emitted by background threads.
pub enum WorkerEvent {
    Log(LogEntry),
    ScanProgress {
        checked: usize,
        total: usize,
    },
    /// Progress of a probe/history operation. `processed`/`total`
    /// are `None` while the count is not knowable (e.g. the device
    /// is still streaming the history block).
    Progress {
        device: String,
        phase: &'static str,
        processed: Option<usize>,
        total: Option<usize>,
    },
    ScanHostOpen {
        ip: String,
        port: u16,
        detail: String,
    },
    ScanDone {
        found: usize,
        elapsed_ms: u128,
        stopped: bool,
    },
    DeviceInfo(DeviceInfo),
    Users {
        device: String,
        users: Vec<(String, String)>,
    },
    Attendance {
        device: String,
        records: Vec<AttendanceRecord>,
        truncated: bool,
    },
    LiveState {
        device: String,
        state: LiveState,
        detail: String,
    },
    Punch(AttendanceRecord),
    TaskDone {
        device: String,
        task: TaskKind,
    },
    TaskFailed {
        device: String,
        task: TaskKind,
        message: String,
    },
}

/// Send one log line (skipped if the receiving side is closed).
pub fn log(
    tx: &Sender<WorkerEvent>,
    level: LogLevel,
    scope: impl Into<String>,
    kind: LogKind,
    detail: impl Into<String>,
) {
    let _ = tx.send(WorkerEvent::Log(LogEntry::new(level, scope, kind, detail)));
}
