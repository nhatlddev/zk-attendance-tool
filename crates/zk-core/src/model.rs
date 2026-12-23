//! Shared domain data types (do not depend on the UI).

use serde::{Deserialize, Serialize};

/// UI language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    #[default]
    Vi,
    En,
    ZhCn,
    ZhTw,
}

impl Language {
    pub const ALL: [Language; 4] = [
        Language::Vi,
        Language::En,
        Language::ZhCn,
        Language::ZhTw,
    ];

    /// Language code (used for file names / logs).
    pub fn code(self) -> &'static str {
        match self {
            Language::Vi => "vi",
            Language::En => "en",
            Language::ZhCn => "zh-cn",
            Language::ZhTw => "zh-tw",
        }
    }
}

/// Light/dark UI mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeMode {
    Dark,
    Light,
    #[default]
    System,
}

/// Severity of a log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum LogLevel {
    Trace,
    Info,
    Warn,
    Error,
}

impl LogLevel {
    pub fn label(self) -> &'static str {
        match self {
            LogLevel::Trace => "TRACE",
            LogLevel::Info => "INFO",
            LogLevel::Warn => "WARN",
            LogLevel::Error => "ERROR",
        }
    }
}

/// Kind of log event (the text is translated in the UI layer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogKind {
    AppStarted,
    LocalIp,
    CacheLoaded,
    DataSaved,
    DataSaveFailed,
    RecordsCleared,
    LogsCleared,
    DevicesCleared,
    RecordsTrimmed,
    RangeInvalid,
    ScanStart,
    ScanDone,
    ScanStopped,
    PortOpen,
    HostNotZk,
    UdpNoReply,
    DeviceFound,
    ConnectStart,
    ConnectOk,
    ConnectFail,
    InfoRead,
    UsersRead,
    UsersFail,
    HistoryStart,
    HistoryDone,
    HistoryTruncated,
    PreloadStart,
    PreloadDone,
    PreloadFail,
    TraceStart,
    TraceActive,
    TracePunch,
    TraceError,
    TraceReconnect,
    TraceStopped,
    RequestInfo,
    RequestHistory,
    ExportCsvDone,
    ExportCsvFail,
    ExportLogsDone,
    ExportLogsFail,
    TaskFailed,
}

/// One log line: text = template for `kind` + raw `detail`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub ts: String,
    pub level: LogLevel,
    /// Scope: device IP or module name ("app", "scan").
    pub scope: String,
    pub kind: LogKind,
    /// Raw parameters (numbers, device name, error message...).
    pub detail: String,
}

impl LogEntry {
    pub fn new(
        level: LogLevel,
        scope: impl Into<String>,
        kind: LogKind,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            ts: now_string(),
            level,
            scope: scope.into(),
            kind,
            detail: detail.into(),
        }
    }
}

/// Current time on the local machine, formatted as `YYYY-MM-DD HH:MM:SS`.
pub fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// Information about an attendance device found on the local network.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceInfo {
    pub ip: String,
    pub port: u16,
    /// The device only replies over UDP (old firmware does not open TCP 4370).
    pub udp: bool,
    pub name: String,
    pub serial: String,
    pub firmware: String,
    pub platform: String,
    pub mac: String,
    pub device_time: String,
    pub users: u32,
    pub records: u32,
    pub fingers: u32,
    pub faces: u32,
    pub first_seen: String,
    pub last_seen: String,
    pub online: bool,
}

impl DeviceInfo {
    /// Device identity key: `ip:port`.
    pub fn key(&self) -> String {
        format!("{}:{}", self.ip, self.port)
    }
}

/// Origin of an attendance record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecordSource {
    /// Read from the device memory (get_attendance).
    History,
    /// Captured directly when someone punches (live capture).
    Live,
}

/// A single attendance punch.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceRecord {
    /// IP of the attendance device.
    pub device: String,
    /// Employee ID (PIN) on the device.
    pub user_id: String,
    /// Employee name (if stored on the device).
    pub user_name: String,
    /// Punch time by the device clock, `YYYY-MM-DD HH:MM:SS`.
    pub timestamp: String,
    /// Raw firmware verification-method code.
    pub status: u8,
    /// Raw firmware in/out status code.
    pub punch: u8,
    pub source: RecordSource,
    /// When the application obtained the record.
    pub fetched_at: String,
}

impl AttendanceRecord {
    /// De-duplication key (64-bit hash) between history and realtime data.
    pub fn dedupe_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.device.hash(&mut hasher);
        self.user_id.hash(&mut hasher);
        self.timestamp.hash(&mut hasher);
        self.punch.hash(&mut hasher);
        hasher.finish()
    }
}

/// State of a realtime trace session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveState {
    Connecting,
    Active,
    Reconnecting,
    Stopped,
}

impl LiveState {
    pub fn is_running(self) -> bool {
        self != LiveState::Stopped
    }
}

/// Whole-application configuration, persisted between runs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // --- UI ---
    pub language: Language,
    pub theme: ThemeMode,
    /// UI zoom factor (0.80 - 1.60).
    pub ui_scale: f32,
    // --- network ---
    /// IP range to scan (CIDR / interval / list).
    pub range: String,
    /// ZKTeco protocol port.
    pub port: u16,
    /// Device connection password (0 = none).
    pub password: u32,
    /// Socket read timeout (ms).
    pub timeout_ms: u64,
    /// Port probe timeout during scanning (ms).
    pub probe_timeout_ms: u64,
    /// Number of parallel scan threads.
    pub scan_threads: usize,
    /// ZKTeco handshake while scanning (off = only probe for an open port).
    pub verify_zk: bool,
    /// Try UDP when TCP 4370 is not open.
    pub try_udp: bool,
    /// Load old logs automatically before tracing.
    pub preload_history: bool,
    /// Reconnect automatically when the trace session fails.
    pub auto_reconnect: bool,
    /// Tick period of the live capture (seconds).
    pub poll_secs: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            theme: ThemeMode::default(),
            ui_scale: 1.0,
            range: "172.16.1.0/24".to_string(),
            port: 4370,
            password: 0,
            timeout_ms: 20_000,
            probe_timeout_ms: 600,
            scan_threads: 48,
            verify_zk: true,
            try_udp: true,
            preload_history: true,
            auto_reconnect: true,
            poll_secs: 1,
        }
    }
}

impl Settings {
    pub fn timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.timeout_ms.clamp(200, 600_000))
    }

    pub fn probe_timeout(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.probe_timeout_ms.clamp(50, 60_000))
    }

    pub fn poll_interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.poll_secs.max(1))
    }

    /// Normalize values that may be off when reading an old config file.
    pub fn sanitized(mut self) -> Self {
        if self.port == 0 {
            self.port = 4370;
        }
        if self.scan_threads == 0 {
            self.scan_threads = 48;
        }
        if self.poll_secs == 0 {
            self.poll_secs = 1;
        }
        if !(0.8..=1.6).contains(&self.ui_scale) {
            self.ui_scale = 1.0;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_match_documented_values() {
        // The README documents these defaults; keep code and docs in sync.
        let settings = Settings::default();
        assert_eq!(settings.range, "172.16.1.0/24");
        assert_eq!(settings.port, 4370);
    }
}
