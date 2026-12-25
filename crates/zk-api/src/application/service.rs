//! Device use-cases behind the API endpoints.
//!
//! [`DeviceService`] owns input validation and business rules; device
//! access goes through the [`DeviceGateway`] port, so every use-case is
//! testable with a stub gateway and no HTTP involved. Successful
//! device operations also persist what they learned (devices,
//! employees, attendance records — deduplicated by `zk-store`) and
//! append an audit-log entry naming the actor.

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::Mutex;

use chrono::Datelike;
use std::sync::Arc;

use zk_core::model::{DeviceInfo, RecordSource};
use zk_core::net::{self, DEFAULT_PORT};
use zk_store::{AttendanceFilter, AttendanceInsert, DeviceStatus, DeviceUpsert, Store};

use super::daily::{self, ScheduleType, ShiftCode};
use super::dto::{
    AttendanceResponse, AutoLiveStatusResponse, BackfillRequest, DailyReportResponse,
    DeviceUserDto, EmployeesResponse, HealthResponse, MonthlyReportResponse, OverviewResponse,
    ProbeRequest, ProbeResponse, RestoreResponse, ScanResponse, StatusHistoryResponse,
    StoredAttendanceResponse, StoredDevicesResponse, SyncRequest,
};
use super::export;
use super::jobs::{JobDevice, JobRegistry, JobSnapshot};
use super::live::{LiveHub, LiveStreamEvent};
use super::sync::{
    SyncDeviceResult, SyncMode, SyncResponse, SyncService, SyncStatusResponse, DEFAULT_SYNC_DAYS,
};
use super::user_id::{normalize_user_id, normalize_users, DEFAULT_USER_ID_WIDTH};
use super::webhook::{WebhookConfig, WebhookNotifier};
use crate::config::{save_auto_live, DatabaseSource};
use crate::error::ApiError;
use crate::ports::{DeviceGateway, ProgressReporter, ProgressUpdate};

/// Largest range one synchronous scan request may cover. The `zk-core`
/// parser itself allows up to `net::MAX_HOSTS` (65 536), which is far too
/// slow to wait for inside a single HTTP request.
pub const MAX_SCAN_HOSTS: usize = 4_096;

/// Default/max page sizes for stored-attendance queries.
pub const DEFAULT_PAGE_LIMIT: u32 = 200;
pub const MAX_PAGE_LIMIT: u32 = 5_000;
/// Hard cap for one export file; narrow the filters beyond this.
pub const MAX_EXPORT_ROWS: i64 = 100_000;

/// The device use-cases: gateway port + store + configured defaults.
/// All methods are blocking; the http layer runs them via
/// `spawn_blocking`.
pub struct DeviceService {
    gateway: Arc<dyn DeviceGateway>,
    store: Arc<Store>,
    default_range: String,
    live: Arc<LiveHub>,
    sync: Arc<SyncService>,
    jobs: Arc<JobRegistry>,
    user_id_width: usize,
    auto_live_source: Mutex<DatabaseSource>,
    config_path: Option<PathBuf>,
}

/// Validated scan inputs.
struct ScanPlan {
    range: String,
    port: u16,
    targets: Vec<(String, u16)>,
}

/// Phase 2 runtime options (background sync + webhooks).
pub struct DeviceServiceOptions {
    pub sync_interval_secs: u64,
    /// Days persisted per sync (`ZK_SYNC_DAYS`, 0 = all history).
    pub sync_days: i64,
    pub webhook: Option<WebhookConfig>,
    /// Zero-pad numeric employee codes to this width (0 = off).
    pub user_id_width: usize,
    /// Keep realtime live capture running for every known device.
    pub auto_live: bool,
    /// Where `auto_live` came from (`Env` locks the web toggle).
    pub auto_live_source: DatabaseSource,
    /// Config file path used to persist runtime toggles (`None` in tests).
    pub config_path: Option<PathBuf>,
}

impl Default for DeviceServiceOptions {
    fn default() -> Self {
        Self {
            sync_interval_secs: 0,
            sync_days: DEFAULT_SYNC_DAYS,
            webhook: None,
            user_id_width: DEFAULT_USER_ID_WIDTH,
            auto_live: false,
            auto_live_source: DatabaseSource::Default,
            config_path: None,
        }
    }
}

impl DeviceService {
    pub fn new(gateway: Arc<dyn DeviceGateway>, store: Arc<Store>, default_range: String) -> Self {
        Self::with_options(
            gateway,
            store,
            default_range,
            DeviceServiceOptions::default(),
        )
    }

    pub fn with_options(
        gateway: Arc<dyn DeviceGateway>,
        store: Arc<Store>,
        default_range: String,
        options: DeviceServiceOptions,
    ) -> Self {
        let webhook = WebhookNotifier::new(options.webhook, Arc::clone(&store));
        let live = Arc::new(LiveHub::new(
            Arc::clone(&gateway),
            Arc::clone(&store),
            webhook,
            options.user_id_width,
            options.auto_live,
        ));
        let sync = Arc::new(SyncService::new(
            Arc::clone(&gateway),
            Arc::clone(&store),
            options.sync_interval_secs,
            options.sync_days,
            options.user_id_width,
            Some(Arc::clone(&live)),
        ));
        Self {
            gateway,
            store,
            default_range,
            live,
            sync,
            jobs: Arc::new(JobRegistry::new()),
            user_id_width: options.user_id_width,
            auto_live_source: Mutex::new(options.auto_live_source),
            config_path: options.config_path,
        }
    }

    pub fn auto_live_status(&self) -> AutoLiveStatusResponse {
        let source = self
            .auto_live_source
            .lock()
            .map(|guard| *guard)
            .unwrap_or(DatabaseSource::Default);
        AutoLiveStatusResponse {
            enabled: self.live.auto_live_enabled(),
            active_captures: self.live.active_captures(),
            locked: source == DatabaseSource::Env,
            source,
        }
    }

    pub fn set_auto_live(
        &self,
        actor: &str,
        enabled: bool,
    ) -> Result<AutoLiveStatusResponse, ApiError> {
        let source = self
            .auto_live_source
            .lock()
            .map(|guard| *guard)
            .unwrap_or(DatabaseSource::Default);
        if source == DatabaseSource::Env {
            return Err(ApiError::Conflict(
                "auto_live is fixed by ZK_AUTO_LIVE environment variable".to_string(),
            ));
        }
        if let Some(path) = &self.config_path {
            save_auto_live(path, enabled)?;
            if let Ok(mut guard) = self.auto_live_source.lock() {
                *guard = DatabaseSource::Config;
            }
        }
        self.live.set_auto_live(enabled);
        self.audit(
            actor,
            "auto_live",
            if enabled { "enabled" } else { "disabled" },
        );
        Ok(self.auto_live_status())
    }

    /// Start background sync and auto-live if configured (call inside tokio runtime).
    pub fn start_background(&self) {
        self.sync.start_background();
        self.live.start_background();
    }

    /// Subscribe to a device's realtime stream (shared capture).
    /// Viewer role may watch: tracing is read-only.
    pub fn subscribe_live(
        &self,
        actor: &str,
        ip: Option<&str>,
        port: Option<&str>,
    ) -> Result<tokio::sync::broadcast::Receiver<LiveStreamEvent>, ApiError> {
        let ip_raw = ip.ok_or_else(|| ApiError::bad_request("missing required parameter: ip"))?;
        let ip = parse_ip(ip_raw)?;
        let port = match port {
            Some(raw) => parse_port_str(raw)?,
            None => DEFAULT_PORT,
        };
        Ok(self.live.subscribe(actor, &ip, port))
    }

    /// Manual sync: one device when `ip` is given, else all known.
    pub fn sync(&self, actor: &str, request: SyncRequest) -> Result<SyncResponse, ApiError> {
        match request.ip.as_deref() {
            Some(raw) => {
                let ip = parse_ip(raw)?;
                let port = parse_port(request.port)?;
                self.sync.sync_all(actor, Some((&ip, port)))
            }
            None => self.sync.sync_all(actor, None),
        }
    }

    /// Backfill one device: persist its full attendance history,
    /// ignoring the sync window. `409` while that device is syncing.
    pub fn backfill(
        &self,
        actor: &str,
        request: BackfillRequest,
    ) -> Result<SyncDeviceResult, ApiError> {
        let ip = parse_ip(&request.ip)?;
        let port = parse_port(request.port)?;
        self.sync.backfill_one(actor, &ip, port)
    }

    pub fn sync_status(&self) -> Result<SyncStatusResponse, ApiError> {
        self.sync.status()
    }
    // ---- async jobs with progress (dashboard progress bars) ----

    /// Snapshot of one job (`None` when unknown/expired).
    pub fn job(&self, id: &str) -> Option<JobSnapshot> {
        self.jobs.get(id)
    }

    /// Recent jobs, newest first.
    pub fn jobs(&self) -> Vec<JobSnapshot> {
        self.jobs.list()
    }

    fn spawn_job<T, F>(
        self: &Arc<Self>,
        kind: &str,
        device: Option<JobDevice>,
        work: F,
    ) -> JobSnapshot
    where
        T: serde::Serialize + Send + 'static,
        F: FnOnce(&Arc<Self>, &ProgressReporter) -> Result<T, ApiError> + Send + 'static,
    {
        let (id, reporter) = self.jobs.create(kind, device);
        let service = Arc::clone(self);
        let registry = Arc::clone(&self.jobs);
        let job_id = id.clone();
        std::thread::spawn(move || match work(&service, &reporter) {
            Ok(result) => registry.complete(
                &job_id,
                serde_json::to_value(result).unwrap_or(serde_json::Value::Null),
            ),
            Err(err) => registry.fail(&job_id, err.to_string()),
        });
        self.jobs.get(&id).expect("job just created")
    }

    pub fn start_probe_job(
        self: &Arc<Self>,
        actor: &str,
        request: ProbeRequest,
    ) -> Result<JobSnapshot, ApiError> {
        let ip = parse_ip(&request.ip)?;
        let port = parse_port(request.port)?;
        let actor = actor.to_string();
        Ok(self.spawn_job(
            "probe",
            Some(JobDevice { ip, port }),
            move |service, progress| service.probe_progress(&actor, request, progress),
        ))
    }

    pub fn start_scan_job(
        self: &Arc<Self>,
        actor: &str,
        range: Option<String>,
        port: Option<String>,
    ) -> Result<JobSnapshot, ApiError> {
        // Validate synchronously so bad ranges fail the POST, not the job.
        self.scan_targets(range.as_deref(), port.as_deref())?;
        let actor = actor.to_string();
        Ok(self.spawn_job("scan", None, move |service, progress| {
            service.scan_progress(&actor, range.as_deref(), port.as_deref(), progress)
        }))
    }

    pub fn start_sync_job(
        self: &Arc<Self>,
        actor: &str,
        request: SyncRequest,
    ) -> Result<JobSnapshot, ApiError> {
        let actor = actor.to_string();
        match request.ip.as_deref() {
            Some(raw) => {
                let ip = parse_ip(raw)?;
                let port = parse_port(request.port)?;
                // Reserve now so overlap is a synchronous 409.
                self.sync.reserve(&ip, port, SyncMode::Window)?;
                let device = JobDevice {
                    ip: ip.clone(),
                    port,
                };
                Ok(
                    self.spawn_job("sync", Some(device), move |service, progress| {
                        Ok::<_, ApiError>(service.sync.run_reserved(
                            &actor,
                            &ip,
                            port,
                            SyncMode::Window,
                            progress,
                        ))
                        .map(|result| SyncResponse {
                            results: vec![result],
                        })
                    }),
                )
            }
            None => Ok(self.spawn_job("sync", None, move |service, progress| {
                service.sync.sync_all_progress(&actor, None, progress)
            })),
        }
    }

    pub fn start_backfill_job(
        self: &Arc<Self>,
        actor: &str,
        request: BackfillRequest,
    ) -> Result<JobSnapshot, ApiError> {
        let ip = parse_ip(&request.ip)?;
        let port = parse_port(request.port)?;
        self.sync.reserve(&ip, port, SyncMode::Backfill)?;
        let actor = actor.to_string();
        let device = JobDevice {
            ip: ip.clone(),
            port,
        };
        Ok(
            self.spawn_job("backfill", Some(device), move |service, progress| {
                Ok::<_, ApiError>(service.sync.run_reserved(
                    &actor,
                    &ip,
                    port,
                    SyncMode::Backfill,
                    progress,
                ))
            }),
        )
    }

    pub fn start_attendance_job(
        self: &Arc<Self>,
        actor: &str,
        ip: Option<String>,
        port: Option<String>,
        from: Option<String>,
        to: Option<String>,
    ) -> Result<JobSnapshot, ApiError> {
        let ip_raw = ip
            .as_deref()
            .ok_or_else(|| ApiError::bad_request("missing required parameter: ip"))?;
        let device_ip = parse_ip(ip_raw)?;
        let device_port = match port.as_deref() {
            Some(raw) => parse_port_str(raw)?,
            None => DEFAULT_PORT,
        };
        let actor = actor.to_string();
        Ok(self.spawn_job(
            "attendance",
            Some(JobDevice {
                ip: device_ip,
                port: device_port,
            }),
            move |service, progress| {
                service.attendance_progress(
                    &actor,
                    ip.as_deref(),
                    port.as_deref(),
                    from.as_deref(),
                    to.as_deref(),
                    progress,
                )
            },
        ))
    }

    /// Online/offline transition history of one stored device.
    pub fn status_history(
        &self,
        ip: &str,
        port: Option<&str>,
        limit: Option<&str>,
        offset: Option<&str>,
    ) -> Result<StatusHistoryResponse, ApiError> {
        let ip = parse_ip(ip)?;
        let port = match port {
            Some(raw) => parse_port_str(raw)?,
            None => DEFAULT_PORT,
        };
        let limit = parse_page_value(limit, "limit", DEFAULT_PAGE_LIMIT)?;
        if limit == 0 || limit > MAX_PAGE_LIMIT {
            return Err(ApiError::bad_request(format!(
                "limit must be between 1 and {MAX_PAGE_LIMIT}"
            )));
        }
        let offset = parse_page_value(offset, "offset", 0)?;
        let (events, total) = self.store.device_status_history(&ip, port, limit, offset)?;
        Ok(StatusHistoryResponse {
            device: ip,
            port,
            total,
            count: events.len(),
            limit,
            offset,
            events,
        })
    }

    /// Liveness probe; never touches a device.
    pub fn health(&self) -> HealthResponse {
        HealthResponse {
            status: "ok",
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    /// Probe one terminal: device info plus its user list. Persists the
    /// device and its employees, and audits the operation.
    pub fn probe(&self, actor: &str, request: ProbeRequest) -> Result<ProbeResponse, ApiError> {
        self.probe_progress(actor, request, &ProgressReporter::noop())
    }

    fn probe_progress(
        &self,
        actor: &str,
        request: ProbeRequest,
        progress: &ProgressReporter,
    ) -> Result<ProbeResponse, ApiError> {
        let ip = parse_ip(&request.ip)?;
        let port = parse_port(request.port)?;
        let outcome = match self.gateway.probe(&ip, port, progress) {
            Ok(outcome) => outcome,
            Err(err) => {
                let _ = self.store.set_device_status(
                    &ip,
                    port,
                    DeviceStatus::Offline,
                    &err.to_string(),
                    actor,
                );
                return Err(err.into());
            }
        };
        let users = normalize_users(outcome.users, self.user_id_width);
        self.store
            .upsert_device(&device_upsert(&outcome.device), actor)?;
        self.store.upsert_employees(&ip, port, &users, actor)?;
        self.live.ensure_background(&ip, port);
        self.audit(
            actor,
            "probe",
            &format!("{ip}:{port} ({} users)", users.len()),
        );
        Ok(ProbeResponse {
            device: outcome.device,
            users: users
                .into_iter()
                .map(|(user_id, name)| DeviceUserDto { user_id, name })
                .collect(),
        })
    }

    /// Scan a range of addresses for answering terminals and persist
    /// every device found.
    ///
    /// `range` falls back to the configured default range; `port` is the
    /// raw query value, parsed and validated here.
    pub fn scan(
        &self,
        actor: &str,
        range: Option<&str>,
        port: Option<&str>,
    ) -> Result<ScanResponse, ApiError> {
        self.scan_progress(actor, range, port, &ProgressReporter::noop())
    }

    fn scan_targets(&self, range: Option<&str>, port: Option<&str>) -> Result<ScanPlan, ApiError> {
        let range = range.unwrap_or(&self.default_range).to_string();
        let port = match port {
            Some(raw) => parse_port_str(raw)?,
            None => DEFAULT_PORT,
        };
        let targets = net::parse_targets(&range, port)
            .map_err(|err| ApiError::bad_request(err.to_string()))?;
        if targets.len() > MAX_SCAN_HOSTS {
            return Err(ApiError::bad_request(format!(
                "range covers {} hosts, limit is {MAX_SCAN_HOSTS}",
                targets.len()
            )));
        }
        Ok(ScanPlan {
            range,
            port,
            targets,
        })
    }

    fn scan_progress(
        &self,
        actor: &str,
        range: Option<&str>,
        port: Option<&str>,
        progress: &ProgressReporter,
    ) -> Result<ScanResponse, ApiError> {
        let ScanPlan {
            range,
            port,
            targets,
        } = self.scan_targets(range, port)?;
        let outcome = self.gateway.scan(targets, progress)?;
        for device in &outcome.devices {
            self.store.upsert_device(&device_upsert(device), actor)?;
            self.live.ensure_background(&device.ip, device.port);
        }
        self.audit(
            actor,
            "scan",
            &format!("{range} port {port}: {} found", outcome.found),
        );
        Ok(ScanResponse {
            range,
            found: outcome.found,
            elapsed_ms: outcome.elapsed_ms,
            stopped: outcome.stopped,
            devices: outcome.devices,
        })
    }

    /// Download one terminal's attendance history, persist all of it
    /// (deduplicated), and return the date-filtered view.
    ///
    /// `from`/`to` accept `YYYY-MM-DD` (whole day) or a full timestamp;
    /// see [`normalize_bound`].
    pub fn attendance(
        &self,
        actor: &str,
        ip: Option<&str>,
        port: Option<&str>,
        from: Option<&str>,
        to: Option<&str>,
    ) -> Result<AttendanceResponse, ApiError> {
        self.attendance_progress(actor, ip, port, from, to, &ProgressReporter::noop())
    }

    fn attendance_progress(
        &self,
        actor: &str,
        ip: Option<&str>,
        port: Option<&str>,
        from: Option<&str>,
        to: Option<&str>,
        progress: &ProgressReporter,
    ) -> Result<AttendanceResponse, ApiError> {
        let ip_raw = ip.ok_or_else(|| ApiError::bad_request("missing required parameter: ip"))?;
        let ip = parse_ip(ip_raw)?;
        let port = match port {
            Some(raw) => parse_port_str(raw)?,
            None => DEFAULT_PORT,
        };
        let from = from.map(|raw| normalize_bound(raw, false)).transpose()?;
        let to = to.map(|raw| normalize_bound(raw, true)).transpose()?;
        if let (Some(from), Some(to)) = (&from, &to) {
            if from > to {
                return Err(ApiError::bad_request("from must not be after to"));
            }
        }

        let mut outcome = match self.gateway.attendance(&ip, port, progress) {
            Ok(outcome) => outcome,
            Err(err) => {
                let _ = self.store.set_device_status(
                    &ip,
                    port,
                    DeviceStatus::Offline,
                    &err.to_string(),
                    actor,
                );
                return Err(err.into());
            }
        };
        let _ = self.store.set_device_status(
            &ip,
            port,
            DeviceStatus::Online,
            "attendance download ok",
            actor,
        );
        for record in &mut outcome.records {
            record.user_id = normalize_user_id(&record.user_id, self.user_id_width);
        }
        // Persist the directory read with the history: scan+download
        // without a probe must still yield employee names.
        let users = normalize_users(outcome.users, self.user_id_width);
        self.store.upsert_employees(&ip, port, &users, actor)?;
        let inserts: Vec<AttendanceInsert> = outcome
            .records
            .iter()
            .map(|record| AttendanceInsert {
                device_ip: ip.clone(),
                device_port: port,
                user_id_on_device: record.user_id.clone(),
                timestamp: record.timestamp.clone(),
                status: record.status,
                punch: record.punch,
                source: match record.source {
                    RecordSource::History => "history".to_string(),
                    RecordSource::Live => "live".to_string(),
                },
            })
            .collect();
        // Batched insert so job progress moves while persisting.
        let mut stored = 0usize;
        for (index, batch) in inserts.chunks(5_000).enumerate() {
            stored += self.store.insert_attendance(batch, actor)?;
            let mut update = ProgressUpdate::counts(
                "persisting",
                ((index + 1) * 5_000).min(inserts.len()) as u64,
                Some(inserts.len() as u64),
            );
            update.stored = Some(stored as u64);
            progress.report(update);
        }
        // Record timestamps use "YYYY-MM-DD HH:MM:SS", so string
        // comparison against the normalized bounds is chronological.
        let records: Vec<_> = outcome
            .records
            .into_iter()
            .filter(|record| {
                from.as_deref()
                    .is_none_or(|from| record.timestamp.as_str() >= from)
                    && to
                        .as_deref()
                        .is_none_or(|to| record.timestamp.as_str() <= to)
            })
            .collect();
        self.audit(
            actor,
            "attendance_download",
            &format!(
                "{ip}:{port}: {} downloaded, {stored} new stored, {} returned",
                inserts.len(),
                records.len()
            ),
        );
        Ok(AttendanceResponse {
            device: ip,
            port,
            count: records.len(),
            truncated: outcome.truncated,
            records,
        })
    }

    // ---- stored data (read-only; viewer role and up) ----

    /// Devices persisted by earlier probes/scans.
    pub fn stored_devices(&self) -> Result<StoredDevicesResponse, ApiError> {
        let devices = self.store.list_devices()?;
        Ok(StoredDevicesResponse {
            count: devices.len(),
            devices,
        })
    }

    /// Persisted attendance records, filtered and paged. `search`
    /// matches employee name or on-device user id (substring).
    #[allow(clippy::too_many_arguments)]
    pub fn stored_attendance(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        ip: Option<&str>,
        user_id: Option<&str>,
        search: Option<&str>,
        limit: Option<&str>,
        offset: Option<&str>,
        skip_total: bool,
    ) -> Result<StoredAttendanceResponse, ApiError> {
        let limit = parse_page_value(limit, "limit", DEFAULT_PAGE_LIMIT)?;
        if limit == 0 || limit > MAX_PAGE_LIMIT {
            return Err(ApiError::bad_request(format!(
                "limit must be between 1 and {MAX_PAGE_LIMIT}"
            )));
        }
        let offset = parse_page_value(offset, "offset", 0)?;
        let mut filter = attendance_filter(
            from,
            to,
            ip,
            user_id,
            search,
            limit,
            offset,
            self.user_id_width,
        )?;
        filter.skip_total = skip_total;
        let (records, total) = self.store.list_attendance(&filter)?;
        Ok(StoredAttendanceResponse {
            total,
            count: records.len(),
            limit,
            offset,
            records,
        })
    }

    // ---- dashboard / reports (Phase 3; viewer role and up) ----

    /// Dashboard home counters, recent punches and device states.
    /// "Today"/"this month" use the server's local date, matching the
    /// device-clock timestamps punches carry.
    pub fn overview(&self) -> Result<OverviewResponse, ApiError> {
        let now = chrono::Local::now();
        let stats = self.store.overview_stats(
            &now.format("%Y-%m-%d").to_string(),
            &now.format("%Y-%m").to_string(),
        )?;
        let (recent_punches, _) = self.store.list_attendance(&AttendanceFilter {
            limit: 10,
            ..Default::default()
        })?;
        Ok(OverviewResponse {
            stats,
            recent_punches,
            devices: self.store.list_devices()?,
        })
    }

    /// Employee directory across devices, with free-text search.
    pub fn stored_employees(
        &self,
        search: Option<&str>,
        limit: Option<&str>,
        offset: Option<&str>,
    ) -> Result<EmployeesResponse, ApiError> {
        let limit = parse_page_value(limit, "limit", DEFAULT_PAGE_LIMIT)?;
        if limit == 0 || limit > MAX_PAGE_LIMIT {
            return Err(ApiError::bad_request(format!(
                "limit must be between 1 and {MAX_PAGE_LIMIT}"
            )));
        }
        let offset = parse_page_value(offset, "offset", 0)?;
        let search = normalize_optional_user_id(search, self.user_id_width);
        let (employees, total) = self
            .store
            .search_employees(search.as_deref(), limit, offset)?;
        Ok(EmployeesResponse {
            total,
            count: employees.len(),
            limit,
            offset,
            employees,
        })
    }

    /// Monthly summary for `month=YYYY-MM` (defaults to current month),
    /// optionally filtered by exact `user_id` (normalized) or free-text `search`.
    pub fn monthly_report(
        &self,
        month: Option<&str>,
        user_id: Option<&str>,
        search: Option<&str>,
    ) -> Result<MonthlyReportResponse, ApiError> {
        let month = match month {
            Some(raw) => raw.trim().to_string(),
            None => chrono::Local::now().format("%Y-%m").to_string(),
        };
        let (from, to) = month_bounds(&month)?;
        let user_id = normalize_optional_user_id(user_id, self.user_id_width);
        let search = normalize_optional_user_id(search, self.user_id_width);
        let rows = self
            .store
            .monthly_summary(&from, &to, user_id.as_deref(), search.as_deref())?;
        Ok(MonthlyReportResponse {
            month,
            count: rows.len(),
            rows,
        })
    }

    /// Shift-aware daily attendance summary, computed and paginated in Rust.
    #[allow(clippy::too_many_arguments)]
    pub fn daily_report(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        ip: Option<&str>,
        user_id: Option<&str>,
        search: Option<&str>,
        schedule_type: Option<&str>,
        shift_code: Option<&str>,
        override_shift: Option<&str>,
        limit: Option<&str>,
        offset: Option<&str>,
    ) -> Result<DailyReportResponse, ApiError> {
        let today = chrono::Local::now().date_naive();
        let from_date = match from {
            Some(raw) => parse_date(raw, "from")?,
            None => today.with_day(1).unwrap_or(today),
        };
        let to_date = match to {
            Some(raw) => parse_date(raw, "to")?,
            None => today,
        };
        if from_date > to_date {
            return Err(ApiError::bad_request("from must not be after to"));
        }
        let device_ip = ip.map(parse_ip).transpose()?;
        let user_id = normalize_optional_user_id(user_id, self.user_id_width);
        let search = normalize_optional_user_id(search, self.user_id_width);
        let schedule_type = schedule_type
            .map(|raw| {
                ScheduleType::parse(raw).ok_or_else(|| {
                    ApiError::bad_request(format!(
                        "invalid schedule_type: {raw} (expected OFFICE or SHIFT)"
                    ))
                })
            })
            .transpose()?;
        let shift_filter = shift_code
            .map(|raw| {
                ShiftCode::parse(raw).ok_or_else(|| {
                    ApiError::bad_request(format!(
                        "invalid shift_code: {raw} (expected OFFICE, SHIFT_1, SHIFT_2, or SHIFT_3)"
                    ))
                })
            })
            .transpose()?;
        let override_shift = override_shift
            .map(|raw| {
                ShiftCode::parse(raw).ok_or_else(|| {
                    ApiError::bad_request(format!(
                        "invalid override_shift: {raw} (expected OFFICE, SHIFT_1, SHIFT_2, or SHIFT_3)"
                    ))
                })
            })
            .transpose()?;
        let limit = parse_page_value(limit, "limit", DEFAULT_PAGE_LIMIT)?;
        if limit == 0 || limit > MAX_PAGE_LIMIT {
            return Err(ApiError::bad_request(format!(
                "limit must be between 1 and {MAX_PAGE_LIMIT}"
            )));
        }
        let offset = parse_page_value(offset, "offset", 0)?;
        let (fetch_from, fetch_to) = daily::fetch_bounds(from_date, to_date, schedule_type);
        let (punches, names) = self.store.daily_punches(
            &fetch_from,
            &fetch_to,
            device_ip.as_deref(),
            user_id.as_deref(),
            search.as_deref(),
        )?;
        let all_rows = daily::build_daily_rows(
            punches,
            &names,
            from_date,
            to_date,
            schedule_type,
            override_shift,
            shift_filter,
        );
        let total = all_rows.len() as i64;
        let start = (offset as usize).min(all_rows.len());
        let end = start.saturating_add(limit as usize).min(all_rows.len());
        let rows = all_rows[start..end].to_vec();
        Ok(DailyReportResponse {
            from: from_date.format("%Y-%m-%d").to_string(),
            to: to_date.format("%Y-%m-%d").to_string(),
            total,
            count: rows.len(),
            limit,
            offset,
            rows,
        })
    }

    /// Export stored attendance as CSV or XLSX bytes, honoring the
    /// same filters as the explorer. Viewer role may export (read);
    /// every export is audit-logged.
    #[allow(clippy::too_many_arguments)]
    pub fn export_attendance(
        &self,
        actor: &str,
        format: &str,
        from: Option<&str>,
        to: Option<&str>,
        ip: Option<&str>,
        user_id: Option<&str>,
        search: Option<&str>,
    ) -> Result<Vec<u8>, ApiError> {
        let filter = attendance_filter(
            from,
            to,
            ip,
            user_id,
            search,
            MAX_EXPORT_ROWS as u32,
            0,
            self.user_id_width,
        )?;
        let (records, total) = self.store.list_attendance(&filter)?;
        if total > MAX_EXPORT_ROWS {
            return Err(ApiError::bad_request(format!(
                "export matches {total} rows, limit is {MAX_EXPORT_ROWS}; narrow the filters"
            )));
        }
        let bytes = match format {
            "csv" => export::attendance_csv(&records),
            "xlsx" => export::attendance_xlsx(&records)?,
            other => {
                return Err(ApiError::bad_request(format!(
                    "unsupported export format: {other}"
                )))
            }
        };
        self.audit(
            actor,
            "export_attendance",
            &format!(
                "{format}: {} rows (from={} to={} ip={} search={})",
                records.len(),
                from.unwrap_or("-"),
                to.unwrap_or("-"),
                ip.unwrap_or("-"),
                search.unwrap_or("-"),
            ),
        );
        Ok(bytes)
    }

    /// Download a whole-database backup (admin only; enforced by the
    /// handler). The audit entry is written *before* the snapshot so
    /// the backup itself records that it was taken, and by whom.
    pub fn backup_database(&self, actor: &str) -> Result<Vec<u8>, ApiError> {
        self.audit(actor, "backup_download", "database backup downloaded");
        Ok(self.store.backup_bytes()?)
    }

    /// Replace the whole database with an uploaded backup (admin
    /// only; enforced by the handler). The store validates the file
    /// before touching live data; the audit entry is written *after*
    /// the restore, into the restored database, so the trail survives
    /// in the data now in place. Sessions/accounts from before the
    /// restore may no longer exist — clients must log in again.
    pub fn restore_database(&self, actor: &str, bytes: &[u8]) -> Result<RestoreResponse, ApiError> {
        let info = self.store.restore_bytes(bytes)?;
        let schema_version = self.store.schema_version()?;
        self.audit(
            actor,
            "restore_database",
            &format!(
                "database restored from backup (schema v{} -> v{schema_version}, {} bytes)",
                info.from_version,
                bytes.len()
            ),
        );
        Ok(RestoreResponse {
            status: "ok",
            schema_version,
        })
    }

    /// Best-effort audit append (see `AuthService::audit`).
    fn audit(&self, actor: &str, action: &str, detail: &str) {
        if let Err(err) = self.store.audit(actor, action, detail) {
            eprintln!("zk-api: audit log write failed ({action}): {err}");
        }
    }
}

fn normalize_optional_user_id(raw: Option<&str>, user_id_width: usize) -> Option<String> {
    raw.map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| normalize_user_id(text, user_id_width))
}

/// Validate explorer/export filter params into a store filter.
#[allow(clippy::too_many_arguments)]
fn attendance_filter(
    from: Option<&str>,
    to: Option<&str>,
    ip: Option<&str>,
    user_id: Option<&str>,
    search: Option<&str>,
    limit: u32,
    offset: u32,
    user_id_width: usize,
) -> Result<AttendanceFilter, ApiError> {
    let from = from.map(|raw| normalize_bound(raw, false)).transpose()?;
    let to = to.map(|raw| normalize_bound(raw, true)).transpose()?;
    if let (Some(from), Some(to)) = (&from, &to) {
        if from > to {
            return Err(ApiError::bad_request("from must not be after to"));
        }
    }
    Ok(AttendanceFilter {
        from,
        to,
        device_ip: ip.map(parse_ip).transpose()?,
        // Normalize so `123456` and `00123456` both match stored codes.
        user_id_on_device: normalize_optional_user_id(user_id, user_id_width),
        search: normalize_optional_user_id(search, user_id_width),
        limit,
        offset,
        skip_total: false,
    })
}

/// `YYYY-MM-DD` -> validated calendar date.
fn parse_date(raw: &str, name: &str) -> Result<chrono::NaiveDate, ApiError> {
    let trimmed = raw.trim();
    chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d").map_err(|_| {
        ApiError::bad_request(format!("invalid {name}: {trimmed} (expected YYYY-MM-DD)"))
    })
}

/// `YYYY-MM` -> inclusive normalized timestamp bounds for that month.
fn month_bounds(month: &str) -> Result<(String, String), ApiError> {
    let first = chrono::NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d")
        .map_err(|_| ApiError::bad_request(format!("invalid month: {month} (expected YYYY-MM)")))?;
    // Canonical form check rejects e.g. 2026-13 or 2026-1.
    if first.format("%Y-%m").to_string() != month {
        return Err(ApiError::bad_request(format!(
            "invalid month: {month} (expected YYYY-MM)"
        )));
    }
    let next = if first.month() == 12 {
        chrono::NaiveDate::from_ymd_opt(first.year() + 1, 1, 1)
    } else {
        chrono::NaiveDate::from_ymd_opt(first.year(), first.month() + 1, 1)
    }
    .ok_or_else(|| ApiError::bad_request(format!("invalid month: {month}")))?;
    let last = next - chrono::Duration::days(1);
    Ok((
        format!("{} 00:00:00", first.format("%Y-%m-%d")),
        format!("{} 23:59:59", last.format("%Y-%m-%d")),
    ))
}

/// Map a probed/scanned device onto its stored form. Empty strings are
/// "unknown" and do not overwrite stored values (handled in zk-store).
fn device_upsert(device: &DeviceInfo) -> DeviceUpsert {
    DeviceUpsert {
        ip: device.ip.clone(),
        port: device.port,
        serial: Some(device.serial.clone()),
        name: Some(device.name.clone()),
        model: Some(device.platform.clone()),
        firmware: Some(device.firmware.clone()),
        users_count: Some(device.users),
        records_count: Some(device.records),
    }
}

/// Validate an IPv4 address and return its canonical text form.
fn parse_ip(raw: &str) -> Result<String, ApiError> {
    raw.trim()
        .parse::<Ipv4Addr>()
        .map(|ip| ip.to_string())
        .map_err(|_| ApiError::bad_request(format!("invalid IPv4 address: {raw}")))
}

fn parse_port(port: Option<u16>) -> Result<u16, ApiError> {
    match port {
        None => Ok(DEFAULT_PORT),
        Some(0) => Err(ApiError::bad_request("port must be between 1 and 65535")),
        Some(port) => Ok(port),
    }
}

fn parse_port_str(raw: &str) -> Result<u16, ApiError> {
    let port: u16 = raw
        .trim()
        .parse()
        .map_err(|_| ApiError::bad_request(format!("invalid port: {raw}")))?;
    parse_port(Some(port))
}

fn parse_page_value(raw: Option<&str>, name: &str, default: u32) -> Result<u32, ApiError> {
    match raw {
        None => Ok(default),
        Some(raw) => raw
            .trim()
            .parse()
            .map_err(|_| ApiError::bad_request(format!("invalid {name}: {raw}"))),
    }
}

/// Normalize a `from`/`to` bound to `YYYY-MM-DD HH:MM:SS`.
///
/// Accepts a full timestamp (`YYYY-MM-DD HH:MM:SS` or with a `T`
/// separator) or a bare date; a bare date means start of day for `from`
/// and end of day for `to`, so `from=2026-12-01&to=2026-12-23` covers
/// both days in full.
fn normalize_bound(raw: &str, end_of_day: bool) -> Result<String, ApiError> {
    let raw = raw.trim();
    for format in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(value) = chrono::NaiveDateTime::parse_from_str(raw, format) {
            return Ok(value.format("%Y-%m-%d %H:%M:%S").to_string());
        }
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        let time = if end_of_day { "23:59:59" } else { "00:00:00" };
        return Ok(format!("{} {time}", date.format("%Y-%m-%d")));
    }
    Err(ApiError::bad_request(format!(
        "invalid date/time: {raw} (expected YYYY-MM-DD or YYYY-MM-DD HH:MM:SS)"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_bound_covers_whole_days() {
        assert_eq!(
            normalize_bound("2026-12-15", false).unwrap(),
            "2026-12-15 00:00:00"
        );
        assert_eq!(
            normalize_bound("2026-12-15", true).unwrap(),
            "2026-12-15 23:59:59"
        );
        assert_eq!(
            normalize_bound("2026-12-15T08:30:00", false).unwrap(),
            "2026-12-15 08:30:00"
        );
        assert!(normalize_bound("15-12-2026", false).is_err());
    }

    #[test]
    fn month_bounds_cover_calendar_months() {
        assert_eq!(
            month_bounds("2026-12").unwrap(),
            (
                "2026-12-01 00:00:00".to_string(),
                "2026-12-31 23:59:59".to_string()
            )
        );
        assert_eq!(month_bounds("2028-02").unwrap().1, "2028-02-29 23:59:59");
        assert!(month_bounds("2026-13").is_err());
        assert!(month_bounds("2026-1").is_err());
        assert!(month_bounds("banana").is_err());
    }

    #[test]
    fn parse_ip_and_port_validate() {
        assert_eq!(parse_ip(" 192.168.1.201 ").unwrap(), "192.168.1.201");
        assert!(parse_ip("300.1.1.1").is_err());
        assert_eq!(parse_port(None).unwrap(), DEFAULT_PORT);
        assert!(parse_port(Some(0)).is_err());
        assert!(parse_port_str("99999").is_err());
    }
}
