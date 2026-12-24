//! Application state: data, events from background threads and operations.

use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use zk_core::event::TaskKind;
use zk_core::store::{self, Persisted, MAX_STORED_LOGS, MAX_STORED_RECORDS, TRIM_CHUNK};
use zk_core::{
    scan, session, AttendanceRecord, DeviceInfo, Language, LiveState, LogEntry, LogKind, LogLevel,
    RecordSource, Settings, WorkerEvent,
};

use crate::i18n::{self, Strings};
use crate::theme;

/// Version shown in the Settings tab.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Main content tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Devices,
    Attendance,
    Live,
    Logs,
    Settings,
}

/// Filter by data source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFilter {
    All,
    History,
    Live,
}

impl SourceFilter {
    pub fn matches(self, source: RecordSource) -> bool {
        match self {
            SourceFilter::All => true,
            SourceFilter::History => source == RecordSource::History,
            SourceFilter::Live => source == RecordSource::Live,
        }
    }
}

/// Runtime state of a trace session.
pub struct TraceRuntime {
    pub stop: Arc<AtomicBool>,
    pub state: LiveState,
    pub detail: String,
    pub started_at: String,
    pub punches: u64,
}

/// Whole application state.
pub struct AppState {
    // --- configuration & language ---
    pub settings: Settings,
    pub strings: &'static Strings,
    // --- data ---
    pub devices: BTreeMap<String, DeviceInfo>,
    pub records: Vec<AttendanceRecord>,
    record_ids: HashSet<u64>,
    pub record_counts: BTreeMap<String, usize>,
    pub user_names: BTreeMap<String, BTreeMap<String, String>>,
    pub logs: Vec<LogEntry>,
    pub live_feed: Vec<AttendanceRecord>,
    pub traces: BTreeMap<String, TraceRuntime>,
    pub probe_busy: BTreeSet<String>,
    pub hist_busy: BTreeSet<String>,
    // --- attendance log table ---
    pub view: Vec<usize>,
    view_dirty: bool,
    last_view_rebuild: Instant,
    pub filter_text: String,
    pub filter_device: Option<String>,
    pub filter_from: String,
    pub filter_to: String,
    pub filter_source: SourceFilter,
    // --- UI ---
    pub tab: Tab,
    pub selected: Option<String>,
    pub log_level_filter: Option<LogLevel>,
    pub log_search: String,
    pub auto_scroll_logs: bool,
    pub confirm_reset: bool,
    // --- scanning ---
    pub scanning: bool,
    scan_stop: Arc<AtomicBool>,
    pub scan_checked: usize,
    pub scan_total: usize,
    // --- infrastructure ---
    tx: Sender<WorkerEvent>,
    rx: Receiver<WorkerEvent>,
    pending: VecDeque<WorkerEvent>,
    save_in_flight: Arc<AtomicBool>,
    pub data_dir: PathBuf,
    pub local_ip: String,
    /// Whether there are unsaved changes (reset after each save).
    pub dirty: bool,
    last_save: Instant,
}

impl AppState {
    /// Initialize: load fonts, theme, configuration and saved data.
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::fonts::install(&cc.egui_ctx);

        let data_dir = store::data_dir();
        let persisted = store::load(&data_dir);
        let settings = persisted
            .as_ref()
            .map(|data| data.settings.clone())
            .unwrap_or_default()
            .sanitized();

        theme::apply(&cc.egui_ctx, settings.theme, settings.ui_scale);

        let (tx, rx) = channel();
        let local_ip = zk_core::net::local_ipv4()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| "?".to_string());

        let mut app = AppState {
            strings: i18n::strings(settings.language),
            settings,
            devices: BTreeMap::new(),
            records: Vec::new(),
            record_ids: HashSet::new(),
            record_counts: BTreeMap::new(),
            user_names: BTreeMap::new(),
            logs: Vec::new(),
            live_feed: Vec::new(),
            traces: BTreeMap::new(),
            probe_busy: BTreeSet::new(),
            hist_busy: BTreeSet::new(),
            view: Vec::new(),
            view_dirty: true,
            last_view_rebuild: Instant::now(),
            filter_text: String::new(),
            filter_device: None,
            filter_from: String::new(),
            filter_to: String::new(),
            filter_source: SourceFilter::All,
            tab: Tab::Devices,
            selected: None,
            log_level_filter: None,
            log_search: String::new(),
            auto_scroll_logs: true,
            confirm_reset: false,
            scanning: false,
            scan_stop: Arc::new(AtomicBool::new(false)),
            scan_checked: 0,
            scan_total: 0,
            tx,
            rx,
            pending: VecDeque::new(),
            save_in_flight: Arc::new(AtomicBool::new(false)),
            data_dir,
            local_ip,
            dirty: false,
            last_save: Instant::now(),
        };

        app.push_log(
            LogLevel::Info,
            "app",
            LogKind::AppStarted,
            VERSION.to_string(),
        );
        app.push_log(
            LogLevel::Info,
            "app",
            LogKind::LocalIp,
            app.local_ip.clone(),
        );

        if let Some(data) = persisted {
            for device in data.devices {
                app.devices.insert(device.ip.clone(), device);
            }
            app.user_names = data.user_names;
            for record in data.records {
                if app.record_ids.insert(record.dedupe_hash()) {
                    if let Some(count) = app.record_counts.get_mut(&record.device) {
                        *count += 1;
                    } else {
                        app.record_counts.insert(record.device.clone(), 1);
                    }
                    app.records.push(record);
                }
            }
            for entry in data.logs {
                app.logs.push(entry);
            }
            app.view_dirty = true;
            let detail = format!(
                "{} / {} · {}",
                app.devices.len(),
                app.records.len(),
                app.data_dir.display()
            );
            app.push_log(LogLevel::Info, "app", LogKind::CacheLoaded, detail);
        }

        app
    }

    /// String bundle for the current language.
    pub fn t(&self) -> &'static Strings {
        self.strings
    }

    /// Change the UI language (applied immediately, no restart needed).
    pub fn set_language(&mut self, language: Language) {
        self.settings.language = language;
        self.strings = i18n::strings(language);
        self.dirty = true;
    }

    /// Re-apply the theme/font sizes after the user changes settings.
    pub fn apply_theme(&self, ctx: &eframe::egui::Context) {
        theme::apply(ctx, self.settings.theme, self.settings.ui_scale);
    }
}

impl AppState {
    // ------------------------------------------------------------------
    // Log & translation labels
    // ------------------------------------------------------------------

    /// Translated text of one log line.
    pub fn log_text(&self, entry: &LogEntry) -> String {
        i18n::log_text(self.settings.language, entry.kind, &entry.detail)
    }

    /// Append one log line.
    pub fn push_log(
        &mut self,
        level: LogLevel,
        scope: impl Into<String>,
        kind: LogKind,
        detail: impl Into<String>,
    ) {
        self.logs.push(LogEntry::new(level, scope, kind, detail));
        if self.logs.len() > MAX_STORED_LOGS {
            let overflow = self.logs.len() - MAX_STORED_LOGS;
            self.logs.drain(..overflow);
        }
        self.dirty = true;
    }

    /// Most recent log line (shown in the status bar).
    pub fn last_log(&self) -> Option<&LogEntry> {
        self.logs.last()
    }

    pub fn live_state_label(&self, state: LiveState) -> &'static str {
        i18n::live_state_label(self.settings.language, state)
    }

    pub fn language_name(&self, language: Language) -> &'static str {
        i18n::language_name(language)
    }

    /// Employee name for a record (prefer the name that comes with it, then the saved name table).
    pub fn user_name_for(&self, record: &AttendanceRecord) -> String {
        if !record.user_name.trim().is_empty() {
            return record.user_name.clone();
        }
        self.user_names
            .get(&record.device)
            .and_then(|map| map.get(&record.user_id))
            .cloned()
            .unwrap_or_default()
    }
}

impl AppState {
    // ------------------------------------------------------------------
    // Records
    // ------------------------------------------------------------------

    /// Add a record (skipped if duplicated). Returns `true` if it was actually added.
    fn add_record(&mut self, record: AttendanceRecord) -> bool {
        if !self.record_ids.insert(record.dedupe_hash()) {
            return false;
        }
        if let Some(count) = self.record_counts.get_mut(&record.device) {
            *count += 1;
        } else {
            self.record_counts.insert(record.device.clone(), 1);
        }
        self.records.push(record);

        // Trim in large chunks to avoid O(n²) with hundreds of thousands of records.
        if self.records.len() >= MAX_STORED_RECORDS + TRIM_CHUNK {
            let excess = self.records.len() - MAX_STORED_RECORDS;
            let removed: Vec<AttendanceRecord> = self.records.drain(..excess).collect();
            for item in removed {
                self.record_ids.remove(&item.dedupe_hash());
                if let Some(count) = self.record_counts.get_mut(&item.device) {
                    *count = count.saturating_sub(1);
                }
            }
            self.push_log(
                LogLevel::Warn,
                "app",
                LogKind::RecordsTrimmed,
                excess.to_string(),
            );
            self.view.clear();
        }

        self.view_dirty = true;
        self.dirty = true;
        true
    }

    /// Rebuild the list of displayed records (filter + sort newest first).
    fn rebuild_view(&mut self) {
        let text = self.filter_text.trim().to_lowercase();
        let from = self.filter_from.trim().to_string();
        let to = self.filter_to.trim().to_string();
        let device = self.filter_device.clone();
        let source = self.filter_source;

        let mut view: Vec<usize> = Vec::new();
        for (index, record) in self.records.iter().enumerate() {
            if let Some(wanted) = &device {
                if &record.device != wanted {
                    continue;
                }
            }
            if !source.matches(record.source) {
                continue;
            }
            if !from.is_empty() && record.timestamp.as_str() < from.as_str() {
                continue;
            }
            if !to.is_empty() {
                let day = record
                    .timestamp
                    .get(0..10)
                    .unwrap_or(record.timestamp.as_str());
                if day > to.as_str() {
                    continue;
                }
            }
            if !text.is_empty() {
                let name = self.user_name_for(record);
                let haystack = format!(
                    "{} {} {} {}",
                    record.device, record.user_id, name, record.timestamp
                )
                .to_lowercase();
                if !haystack.contains(&text) {
                    continue;
                }
            }
            view.push(index);
        }

        view.sort_by(|&a, &b| {
            let left = &self.records[a];
            let right = &self.records[b];
            right
                .timestamp
                .cmp(&left.timestamp)
                .then_with(|| left.device.cmp(&right.device))
                .then_with(|| left.user_id.cmp(&right.user_id))
        });

        self.view = view;
        self.view_dirty = false;
    }

    /// Copy of the currently displayed records (used to export CSV).
    pub fn filtered_records(&self) -> Vec<AttendanceRecord> {
        self.view
            .iter()
            .filter_map(|&index| self.records.get(index).cloned())
            .collect()
    }

    /// Clear the filters and rebuild the table immediately.
    pub fn reset_filters(&mut self) {
        self.filter_text.clear();
        self.filter_device = None;
        self.filter_from.clear();
        self.filter_to.clear();
        self.filter_source = SourceFilter::All;
        self.rebuild_view();
        self.last_view_rebuild = Instant::now();
    }

    /// Set the filter to one device (or clear it) and rebuild the table.
    pub fn set_device_filter(&mut self, device: Option<String>) {
        self.filter_device = device;
        self.refresh_view();
    }

    /// Rebuild the table immediately (after changing a filter).
    pub fn refresh_view(&mut self) {
        self.rebuild_view();
        self.last_view_rebuild = Instant::now();
    }

    /// Connection configuration for a device based on the current settings.
    pub fn device_config(&self, ip: &str) -> session::DeviceConfig {
        let device = self.devices.get(ip);
        let port = device
            .map(|device| device.port)
            .filter(|port| *port != 0)
            .unwrap_or(self.settings.port);
        session::DeviceConfig::from_settings(
            &self.settings,
            ip,
            port,
            device.map(|device| device.udp).unwrap_or(false),
        )
    }
}

impl AppState {
    // ------------------------------------------------------------------
    // Storage
    // ------------------------------------------------------------------

    fn snapshot(&self) -> Persisted {
        Persisted {
            settings: self.settings.clone(),
            devices: self.devices.values().cloned().collect(),
            records: self.records.clone(),
            user_names: self.user_names.clone(),
            logs: self.logs.clone(),
        }
    }

    /// Save the data on a background thread (avoid freezing the UI with large files).
    pub fn save_now(&mut self) {
        if self.save_in_flight.load(Ordering::SeqCst) {
            return;
        }
        let data = self.snapshot();
        let dir = self.data_dir.clone();
        let tx = self.tx.clone();
        let flag = Arc::clone(&self.save_in_flight);
        flag.store(true, Ordering::SeqCst);

        std::thread::spawn(move || {
            let result = store::save(&dir, &data);
            flag.store(false, Ordering::SeqCst);
            let entry = match result {
                Ok(()) => LogEntry::new(
                    LogLevel::Info,
                    "app",
                    LogKind::DataSaved,
                    dir.display().to_string(),
                ),
                Err(err) => LogEntry::new(
                    LogLevel::Error,
                    "app",
                    LogKind::DataSaveFailed,
                    err.to_string(),
                ),
            };
            let _ = tx.send(WorkerEvent::Log(entry));
        });

        self.dirty = false;
        self.last_save = Instant::now();
    }

    /// Auto-save periodically when there are changes and no heavy work is running.
    pub fn maybe_autosave(&mut self) {
        let busy = self.scanning || !self.hist_busy.is_empty() || !self.pending.is_empty();
        if !self.dirty || busy {
            return;
        }
        let interval = if self.records.len() > 100_000 {
            120
        } else {
            20
        };
        if self.last_save.elapsed() >= Duration::from_secs(interval) {
            self.save_now();
        }
    }

    /// Save synchronously when the application exits (wait for the background save thread if any).
    pub fn save_blocking(&mut self) {
        for _ in 0..100 {
            if !self.save_in_flight.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let data = self.snapshot();
        let _ = store::save(&self.data_dir, &data);
    }
}

impl AppState {
    // ------------------------------------------------------------------
    // Report export
    // ------------------------------------------------------------------

    /// Export the currently displayed records to CSV.
    pub fn export_csv(&mut self) {
        let records = self.filtered_records();
        let language = self.settings.language;
        let s = i18n::strings(language);
        if records.is_empty() {
            self.push_log(LogLevel::Warn, "app", LogKind::ExportCsvFail, "empty");
            return;
        }
        let file_name = format!(
            "attendance-{}.csv",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        let Some(path) = rfd::FileDialog::new()
            .set_title(s.save_csv_title)
            .set_file_name(&file_name)
            .add_filter(s.filter_csv, &["csv"])
            .save_file()
        else {
            return;
        };

        let header = [
            s.col_device,
            s.col_user_id,
            s.col_user_name,
            s.col_time,
            s.col_punch,
            s.col_verify,
            s.col_source,
            s.col_updated,
        ];
        let labels: Vec<(String, String)> = records
            .iter()
            .map(|record| {
                (
                    i18n::punch_label(language, record.punch),
                    record.status.to_string(),
                )
            })
            .collect();
        let rows: Vec<store::CsvRow<'_>> = records
            .iter()
            .zip(labels.iter())
            .map(|(record, (punch, verify))| store::CsvRow {
                device: &record.device,
                user_id: &record.user_id,
                user_name: &record.user_name,
                timestamp: &record.timestamp,
                punch: punch.as_str(),
                verify: verify.as_str(),
                source: i18n::source_label(language, record.source),
                fetched_at: &record.fetched_at,
            })
            .collect();

        let result = store::export_records_csv(&path, &header, &rows);
        let count = records.len();
        drop(rows);
        match result {
            Ok(()) => self.push_log(
                LogLevel::Info,
                "app",
                LogKind::ExportCsvDone,
                format!("{count} · {}", path.display()),
            ),
            Err(err) => self.push_log(
                LogLevel::Error,
                "app",
                LogKind::ExportCsvFail,
                err.to_string(),
            ),
        }
    }

    /// Export the (translated) log to a text file.
    pub fn export_logs(&mut self) {
        let s = i18n::strings(self.settings.language);
        if self.logs.is_empty() {
            self.push_log(LogLevel::Warn, "app", LogKind::ExportLogsFail, "empty");
            return;
        }
        let file_name = format!(
            "trace-log-{}.log",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        let Some(path) = rfd::FileDialog::new()
            .set_title(s.save_log_title)
            .set_file_name(&file_name)
            .add_filter(s.filter_log, &["log", "txt"])
            .save_file()
        else {
            return;
        };

        let lines: Vec<String> = self
            .logs
            .iter()
            .map(|entry| {
                format!(
                    "{} [{}] {}: {}",
                    entry.ts,
                    entry.level.label(),
                    entry.scope,
                    self.log_text(entry)
                )
            })
            .collect();
        let count = lines.len();
        match store::export_log_lines(&path, &lines) {
            Ok(()) => self.push_log(
                LogLevel::Info,
                "app",
                LogKind::ExportLogsDone,
                format!("{count} · {}", path.display()),
            ),
            Err(err) => self.push_log(
                LogLevel::Error,
                "app",
                LogKind::ExportLogsFail,
                err.to_string(),
            ),
        }
    }
}

impl AppState {
    // ------------------------------------------------------------------
    // Frame loop
    // ------------------------------------------------------------------

    /// Called every frame: receive events, rebuild the table (rate-limited), auto-save.
    pub fn on_frame(&mut self) {
        self.drain_events();
        if self.view_dirty
            && self.hist_busy.is_empty()
            && self.last_view_rebuild.elapsed() >= Duration::from_millis(700)
        {
            self.rebuild_view();
            self.last_view_rebuild = Instant::now();
        }
        self.maybe_autosave();
    }

    /// Receive events and process them within a budget so the UI stays smooth.
    fn drain_events(&mut self) {
        const MAX_EVENTS_PER_FRAME: usize = 512;
        const MAX_RECORDS_PER_FRAME: usize = 40_000;

        for _ in 0..MAX_EVENTS_PER_FRAME {
            match self.rx.try_recv() {
                Ok(event) => self.pending.push_back(event),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }

        let mut budget = MAX_RECORDS_PER_FRAME;
        while let Some(event) = self.pending.pop_front() {
            let weight = match &event {
                WorkerEvent::Attendance { records, .. } => records.len().max(1),
                _ => 1,
            };
            if weight > budget && budget < MAX_RECORDS_PER_FRAME {
                self.pending.push_front(event);
                break;
            }
            budget = budget.saturating_sub(weight);
            self.handle_event(event);
        }
    }

    fn handle_event(&mut self, event: WorkerEvent) {
        match event {
            WorkerEvent::Log(entry) => {
                self.logs.push(entry);
                if self.logs.len() > MAX_STORED_LOGS {
                    let overflow = self.logs.len() - MAX_STORED_LOGS;
                    self.logs.drain(..overflow);
                }
                self.dirty = true;
            }
            WorkerEvent::ScanProgress { checked, total } => {
                self.scan_checked = checked;
                self.scan_total = total;
            }
            // Desktop UI shows busy spinners; progress detail is
            // consumed by the API job registry.
            WorkerEvent::Progress { .. } => {}
            WorkerEvent::ScanHostOpen { ip, port, detail } => {
                self.push_log(
                    LogLevel::Warn,
                    ip,
                    LogKind::HostNotZk,
                    format!("{port} · {detail}"),
                );
            }
            WorkerEvent::ScanDone {
                found,
                elapsed_ms,
                stopped,
            } => {
                self.scanning = false;
                let detail = format!("{found} / {elapsed_ms} ms");
                let kind = if stopped {
                    LogKind::ScanStopped
                } else {
                    LogKind::ScanDone
                };
                self.push_log(LogLevel::Info, "scan", kind, detail);
            }
            WorkerEvent::DeviceInfo(info) => self.merge_device(info),
            WorkerEvent::Users { device, users } => {
                let map: BTreeMap<String, String> = users.into_iter().collect();
                self.user_names.insert(device, map);
                self.view_dirty = true;
                self.dirty = true;
            }
            WorkerEvent::Attendance {
                device: _,
                records,
                truncated: _,
            } => {
                for record in records {
                    self.add_record(record);
                }
            }
            WorkerEvent::LiveState {
                device,
                state,
                detail,
            } => {
                let runtime = self.traces.entry(device).or_insert_with(|| TraceRuntime {
                    stop: Arc::new(AtomicBool::new(false)),
                    state: LiveState::Stopped,
                    detail: String::new(),
                    started_at: zk_core::model::now_string(),
                    punches: 0,
                });
                runtime.state = state;
                if !detail.is_empty() {
                    runtime.detail = detail;
                }
            }
            WorkerEvent::Punch(record) => {
                let device = record.device.clone();
                if !self.add_record(record.clone()) {
                    return;
                }
                if let Some(runtime) = self.traces.get_mut(&device) {
                    runtime.punches += 1;
                }
                self.live_feed.insert(0, record);
                if self.live_feed.len() > 1000 {
                    self.live_feed.truncate(1000);
                }
            }
            WorkerEvent::TaskDone { device, task } => match task {
                TaskKind::Probe => {
                    self.probe_busy.remove(&device);
                }
                TaskKind::History => {
                    self.hist_busy.remove(&device);
                }
            },
            WorkerEvent::TaskFailed {
                device,
                task,
                message,
            } => {
                match task {
                    TaskKind::Probe => {
                        self.probe_busy.remove(&device);
                    }
                    TaskKind::History => {
                        self.hist_busy.remove(&device);
                    }
                }
                self.push_log(LogLevel::Error, device, LogKind::TaskFailed, message);
            }
        }
    }
}

impl AppState {
    /// Merge new device info into the known device list.
    fn merge_device(&mut self, info: DeviceInfo) {
        let ip = info.ip.clone();
        match self.devices.get_mut(&ip) {
            Some(existing) => {
                existing.online = info.online;
                if info.port != 0 {
                    existing.port = info.port;
                }
                for (target, value) in [
                    (&mut existing.name, info.name),
                    (&mut existing.serial, info.serial),
                    (&mut existing.firmware, info.firmware),
                    (&mut existing.platform, info.platform),
                    (&mut existing.mac, info.mac),
                    (&mut existing.device_time, info.device_time),
                    (&mut existing.last_seen, info.last_seen.clone()),
                ] {
                    if !value.is_empty() {
                        *target = value;
                    }
                }
                existing.users = info.users.max(existing.users);
                existing.records = info.records.max(existing.records);
                existing.fingers = info.fingers.max(existing.fingers);
                existing.faces = info.faces.max(existing.faces);
                if existing.first_seen.is_empty() {
                    existing.first_seen = existing.last_seen.clone();
                }
            }
            None => {
                let mut device = info;
                if device.first_seen.is_empty() {
                    device.first_seen = device.last_seen.clone();
                }
                self.devices.insert(ip, device);
            }
        }
        self.dirty = true;
    }
}

impl AppState {
    // ------------------------------------------------------------------
    // Actions
    // ------------------------------------------------------------------

    /// List of known device IPs.
    pub fn device_keys(&self) -> Vec<String> {
        self.devices.keys().cloned().collect()
    }

    /// Whether the device is in a trace session.
    pub fn is_tracing(&self, ip: &str) -> bool {
        self.traces
            .get(ip)
            .map(|runtime| runtime.state.is_running())
            .unwrap_or(false)
    }

    /// Start scanning the IP range.
    pub fn start_scan(&mut self) {
        if self.scanning {
            return;
        }
        let targets = match zk_core::net::parse_targets(&self.settings.range, self.settings.port) {
            Ok(targets) => targets,
            Err(err) => {
                self.push_log(
                    LogLevel::Error,
                    "scan",
                    LogKind::RangeInvalid,
                    err.to_string(),
                );
                return;
            }
        };
        self.scanning = true;
        self.scan_checked = 0;
        self.scan_total = targets.len();
        self.scan_stop = Arc::new(AtomicBool::new(false));
        scan::spawn(
            scan::ScanConfig::new(targets, &self.settings),
            self.tx.clone(),
            Arc::clone(&self.scan_stop),
        );
    }

    /// Stop scanning.
    pub fn stop_scan(&mut self) {
        self.scan_stop.store(true, Ordering::SeqCst);
    }

    /// Read the info + user list of one device.
    pub fn probe_device(&mut self, ip: &str) {
        if self.probe_busy.contains(ip) {
            return;
        }
        self.probe_busy.insert(ip.to_string());
        self.push_log(
            LogLevel::Info,
            ip.to_string(),
            LogKind::RequestInfo,
            ip.to_string(),
        );
        session::spawn_probe(
            self.device_config(ip),
            self.tx.clone(),
            Arc::new(AtomicBool::new(false)),
        );
    }

    /// Download the (history) attendance logs of one device.
    pub fn fetch_history(&mut self, ip: &str) {
        if self.hist_busy.contains(ip) {
            return;
        }
        self.hist_busy.insert(ip.to_string());
        self.push_log(
            LogLevel::Info,
            ip.to_string(),
            LogKind::RequestHistory,
            ip.to_string(),
        );
        session::spawn_history(
            self.device_config(ip),
            self.tx.clone(),
            Arc::new(AtomicBool::new(false)),
            MAX_STORED_RECORDS,
        );
    }

    /// Start a realtime trace (including downloading old logs if enabled in settings).
    pub fn start_trace(&mut self, ip: &str) {
        if self.is_tracing(ip) {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.traces.insert(
            ip.to_string(),
            TraceRuntime {
                stop: Arc::clone(&stop),
                state: LiveState::Connecting,
                detail: String::new(),
                started_at: zk_core::model::now_string(),
                punches: 0,
            },
        );
        session::spawn_live(
            self.device_config(ip),
            self.tx.clone(),
            stop,
            self.settings.poll_interval(),
            self.settings.auto_reconnect,
            self.settings.preload_history,
            MAX_STORED_RECORDS,
        );
    }

    /// Stop one trace session.
    pub fn stop_trace(&mut self, ip: &str) {
        if let Some(runtime) = self.traces.get(ip) {
            runtime.stop.store(true, Ordering::SeqCst);
        }
    }
}

impl AppState {
    /// Read the info of every known device.
    pub fn probe_all(&mut self) {
        for ip in self.device_keys() {
            self.probe_device(&ip);
        }
    }

    /// Download the logs of every known device.
    pub fn fetch_all(&mut self) {
        for ip in self.device_keys() {
            self.fetch_history(&ip);
        }
    }

    /// Trace every known device in realtime.
    pub fn trace_all(&mut self) {
        for ip in self.device_keys() {
            self.start_trace(&ip);
        }
    }

    /// Stop every trace session.
    pub fn stop_all_trace(&mut self) {
        for ip in self.device_keys() {
            self.stop_trace(&ip);
        }
    }

    /// Clear all attendance records in memory.
    pub fn clear_records(&mut self) {
        self.records.clear();
        self.record_ids.clear();
        self.record_counts.clear();
        self.view.clear();
        self.live_feed.clear();
        self.view_dirty = true;
        self.dirty = true;
        self.push_log(LogLevel::Warn, "app", LogKind::RecordsCleared, "");
    }

    /// Clear the log.
    pub fn clear_logs(&mut self) {
        self.logs.clear();
        self.push_log(LogLevel::Info, "app", LogKind::LogsCleared, "");
    }

    /// Clear the saved device list.
    pub fn clear_devices(&mut self) {
        self.devices.clear();
        self.probe_busy.clear();
        self.hist_busy.clear();
        self.filter_device = None;
        self.selected = None;
        self.view_dirty = true;
        self.dirty = true;
        self.push_log(LogLevel::Warn, "app", LogKind::DevicesCleared, "");
    }

    /// Clear the cache on disk and in memory (keep the configuration).
    pub fn reset_cache(&mut self) {
        self.devices.clear();
        self.records.clear();
        self.record_ids.clear();
        self.record_counts.clear();
        self.user_names.clear();
        self.live_feed.clear();
        self.view.clear();
        self.logs.clear();
        self.traces.clear();
        self.probe_busy.clear();
        self.hist_busy.clear();
        self.filter_device = None;
        self.selected = None;
        self.view_dirty = true;
        self.dirty = true;
        self.save_now();
    }

    /// Open the data directory with the operating system file manager.
    pub fn open_data_dir(&self) {
        let opener = if cfg!(target_os = "windows") {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let _ = std::process::Command::new(opener)
            .arg(&self.data_dir)
            .spawn();
    }
}
