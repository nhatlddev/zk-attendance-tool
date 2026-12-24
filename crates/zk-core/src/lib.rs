//! `zk-core`: domain layer of the ZKTeco attendance-device scan/trace tool.
//!
//! This crate **does not depend on the UI**. It provides:
//! - [`net`]: IP range parsing and local IP probing.
//! - [`scan`]: multi-threaded IP range scanning (TCP 4370, UDP fallback).
//! - [`session`]: a session with one device (info, history log, live capture).
//! - [`store`]: state persistence and CSV/log export.
//! - [`event`]: events sent to the UI layer over an `mpsc` channel.

#![forbid(unsafe_code)]

pub mod directory;
pub mod error;
pub mod event;
pub mod model;
pub mod net;
pub mod scan;
pub mod session;
pub mod store;

pub use directory::UserDirectory;
pub use error::{CoreError, Result};
pub use event::{TaskKind, WorkerEvent};
pub use model::{
    AttendanceRecord, DeviceInfo, Language, LiveState, LogEntry, LogKind, LogLevel, RecordSource,
    Settings, ThemeMode,
};
