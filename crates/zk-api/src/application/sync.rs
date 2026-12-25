//! Scheduled/manual device sync: download recent attendance history
//! per known device, persist deduplicated, track last-sync state.
//!
//! Background sync is off by default (`ZK_SYNC_INTERVAL_SECS=0`) so a
//! fresh install generates no surprise LAN traffic; set an interval
//! (e.g. 300) to enable it. Manual sync via
//! `POST /api/v1/devices/sync` always works. Each sync downloads the
//! full history (the device protocol has no incremental read) but
//! only persists the last `ZK_SYNC_DAYS` days (default
//! [`DEFAULT_SYNC_DAYS`], `0` = all history). Loading older records
//! on demand is the explicit backfill endpoint's job
//! (`POST /api/v1/devices/backfill`), which persists the device's
//! entire history regardless of the sync window. One sync/backfill
//! per device at a time; failures are recorded, never fatal.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use zk_store::{AttendanceInsert, Store};

use super::live::LiveHub;
use crate::error::ApiError;
use crate::ports::{DeviceGateway, ProgressReporter, ProgressUpdate};

/// Default days of history each sync persists (`ZK_SYNC_DAYS`).
pub const DEFAULT_SYNC_DAYS: i64 = 7;

/// Whether a run persists the configured window or the full history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMode {
    /// Scheduled/manual sync: last `ZK_SYNC_DAYS` days.
    Window,
    /// Explicit backfill: every record on the device.
    Backfill,
}

impl SyncMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Window => "sync",
            Self::Backfill => "backfill",
        }
    }
}

/// Outcome of syncing one device.
#[derive(Debug, Clone, Serialize)]
pub struct SyncDeviceResult {
    pub ip: String,
    pub port: u16,
    pub ok: bool,
    /// `"sync"` (configured window) or `"backfill"` (full history).
    pub mode: String,
    /// Window applied in days; `None` for backfill / all history.
    pub window_days: Option<i64>,
    pub downloaded: usize,
    pub stored: usize,
    pub duration_ms: u64,
    pub error: Option<String>,
}

/// `POST /api/v1/devices/sync` response.
#[derive(Debug, Serialize)]
pub struct SyncResponse {
    pub results: Vec<SyncDeviceResult>,
}

/// Per-device sync state for the status endpoint.
#[derive(Debug, Clone, Serialize)]
pub struct SyncDeviceStatus {
    pub ip: String,
    pub port: u16,
    pub running: bool,
    pub last_started_at: Option<String>,
    pub last_finished_at: Option<String>,
    pub last_downloaded: Option<usize>,
    pub last_stored: Option<usize>,
    /// `"sync"` or `"backfill"` for the most recent run.
    pub last_mode: Option<String>,
    /// Window of the most recent run; `None` = full history.
    pub last_window_days: Option<i64>,
    pub last_duration_ms: Option<u64>,
    pub last_error: Option<String>,
}

/// `GET /api/v1/devices/sync/status` response.
#[derive(Debug, Serialize)]
pub struct SyncStatusResponse {
    pub background_enabled: bool,
    pub interval_secs: u64,
    pub window_days: i64,
    pub devices: Vec<SyncDeviceStatus>,
}

#[derive(Default, Clone)]
struct DeviceSyncState {
    running: bool,
    last_started_at: Option<String>,
    last_finished_at: Option<String>,
    last_downloaded: Option<usize>,
    last_stored: Option<usize>,
    last_mode: Option<String>,
    last_window_days: Option<i64>,
    last_duration_ms: Option<u64>,
    last_error: Option<String>,
}

/// Sync use-cases over the gateway port + store.
pub struct SyncService {
    gateway: Arc<dyn DeviceGateway>,
    store: Arc<Store>,
    interval_secs: u64,
    /// Days persisted per sync; 0 = all history.
    window_days: i64,
    user_id_width: usize,
    live: Option<Arc<LiveHub>>,
    state: Mutex<HashMap<(String, u16), DeviceSyncState>>,
}

impl SyncService {
    pub fn new(
        gateway: Arc<dyn DeviceGateway>,
        store: Arc<Store>,
        interval_secs: u64,
        window_days: i64,
        user_id_width: usize,
        live: Option<Arc<LiveHub>>,
    ) -> Self {
        Self {
            gateway,
            store,
            interval_secs,
            window_days,
            user_id_width,
            live,
            state: Mutex::new(HashMap::new()),
        }
    }

    pub fn interval_secs(&self) -> u64 {
        self.interval_secs
    }

    /// Sync one device now within the configured window (blocking).
    /// `409` if a sync/backfill is already running for it.
    pub fn sync_one(&self, actor: &str, ip: &str, port: u16) -> Result<SyncDeviceResult, ApiError> {
        self.run_one(actor, ip, port, SyncMode::Window, &ProgressReporter::noop())
    }

    /// [`Self::sync_one`] reporting progress (job registry).
    pub fn sync_one_progress(
        &self,
        actor: &str,
        ip: &str,
        port: u16,
        progress: &ProgressReporter,
    ) -> Result<SyncDeviceResult, ApiError> {
        self.run_one(actor, ip, port, SyncMode::Window, progress)
    }

    /// Backfill one device now: persist its entire attendance
    /// history, ignoring the sync window (blocking). `409` if a
    /// sync/backfill is already running for it.
    pub fn backfill_one(
        &self,
        actor: &str,
        ip: &str,
        port: u16,
    ) -> Result<SyncDeviceResult, ApiError> {
        self.run_one(
            actor,
            ip,
            port,
            SyncMode::Backfill,
            &ProgressReporter::noop(),
        )
    }

    /// [`Self::backfill_one`] reporting progress (job registry).
    pub fn backfill_one_progress(
        &self,
        actor: &str,
        ip: &str,
        port: u16,
        progress: &ProgressReporter,
    ) -> Result<SyncDeviceResult, ApiError> {
        self.run_one(actor, ip, port, SyncMode::Backfill, progress)
    }

    /// Reserve a device for sync/backfill without running it, so
    /// async job starters can surface `409` synchronously. The
    /// reservation must be consumed by
    /// [`Self::run_reserved`] or released with
    /// [`Self::release_reservation`].
    pub fn reserve(&self, ip: &str, port: u16, mode: SyncMode) -> Result<(), ApiError> {
        let mut state = self.lock_state();
        let entry = state.entry((ip.to_string(), port)).or_default();
        if entry.running {
            return Err(ApiError::Conflict(format!(
                "sync already running for {ip}:{port}"
            )));
        }
        entry.running = true;
        entry.last_started_at = Some(zk_store::now_utc());
        entry.last_mode = Some(mode.label().to_string());
        entry.last_window_days = self.effective_window(mode);
        Ok(())
    }

    /// Release a reservation whose run never started.
    pub fn release_reservation(&self, ip: &str, port: u16) {
        let mut state = self.lock_state();
        if let Some(entry) = state.get_mut(&(ip.to_string(), port)) {
            entry.running = false;
        }
    }

    /// Run a previously [`Self::reserve`]d sync/backfill.
    pub fn run_reserved(
        &self,
        actor: &str,
        ip: &str,
        port: u16,
        mode: SyncMode,
        progress: &ProgressReporter,
    ) -> SyncDeviceResult {
        let started = std::time::Instant::now();
        let mut result = self.run_sync(actor, ip, port, mode, progress);
        result.duration_ms = started.elapsed().as_millis() as u64;
        {
            let mut state = self.lock_state();
            let entry = state.entry((ip.to_string(), port)).or_default();
            entry.running = false;
            entry.last_finished_at = Some(zk_store::now_utc());
            entry.last_downloaded = Some(result.downloaded);
            entry.last_stored = Some(result.stored);
            entry.last_mode = Some(result.mode.clone());
            entry.last_window_days = result.window_days;
            entry.last_duration_ms = Some(result.duration_ms);
            entry.last_error = result.error.clone();
        }
        self.audit(
            actor,
            mode.label(),
            &format!(
                "{ip}:{port}: {}",
                match &result.error {
                    None => format!(
                        "{} downloaded, {} new stored",
                        result.downloaded, result.stored
                    ),
                    Some(err) => format!("failed: {err}"),
                }
            ),
        );
        result
    }

    fn run_one(
        &self,
        actor: &str,
        ip: &str,
        port: u16,
        mode: SyncMode,
        progress: &ProgressReporter,
    ) -> Result<SyncDeviceResult, ApiError> {
        self.reserve(ip, port, mode)?;
        Ok(self.run_reserved(actor, ip, port, mode, progress))
    }

    /// Window actually applied: `None` means persist everything
    /// (backfill, or `ZK_SYNC_DAYS=0`).
    fn effective_window(&self, mode: SyncMode) -> Option<i64> {
        match mode {
            SyncMode::Backfill => None,
            SyncMode::Window if self.window_days <= 0 => None,
            SyncMode::Window => Some(self.window_days),
        }
    }

    /// Sync every known device (or one, when `only` is set), collecting
    /// per-device results instead of failing the whole batch.
    pub fn sync_all(
        &self,
        actor: &str,
        only: Option<(&str, u16)>,
    ) -> Result<SyncResponse, ApiError> {
        self.sync_all_progress(actor, only, &ProgressReporter::noop())
    }

    /// [`Self::sync_all`] reporting progress: per-record counts for
    /// a single target, devices-done counts for sync-all.
    pub fn sync_all_progress(
        &self,
        actor: &str,
        only: Option<(&str, u16)>,
        progress: &ProgressReporter,
    ) -> Result<SyncResponse, ApiError> {
        let targets: Vec<(String, u16)> = match only {
            Some((ip, port)) => vec![(ip.to_string(), port)],
            None => self
                .store
                .list_devices()?
                .into_iter()
                .map(|device| (device.ip, device.port))
                .collect(),
        };
        let total = targets.len() as u64;
        let single = only.is_some();
        let mut results = Vec::new();
        for (index, (ip, port)) in targets.into_iter().enumerate() {
            if !single {
                let mut update = ProgressUpdate::counts("syncing", index as u64, Some(total));
                update.message = Some(format!("{ip}:{port}"));
                progress.report(update);
            }
            let run = if single {
                self.sync_one_progress(actor, &ip, port, progress)
            } else {
                self.sync_one(actor, &ip, port)
            };
            match run {
                Ok(result) => results.push(result),
                Err(ApiError::Conflict(message)) => results.push(SyncDeviceResult {
                    ip,
                    port,
                    ok: false,
                    mode: SyncMode::Window.label().to_string(),
                    window_days: self.effective_window(SyncMode::Window),
                    downloaded: 0,
                    stored: 0,
                    duration_ms: 0,
                    error: Some(message),
                }),
                Err(err) => return Err(err),
            }
        }
        Ok(SyncResponse { results })
    }

    /// Current sync configuration + per-device state (merged with the
    /// known-device list so never-synced devices still appear).
    pub fn status(&self) -> Result<SyncStatusResponse, ApiError> {
        let state = self.lock_state().clone();
        let mut devices: Vec<SyncDeviceStatus> = self
            .store
            .list_devices()?
            .into_iter()
            .map(|device| {
                let entry = state
                    .get(&(device.ip.clone(), device.port))
                    .cloned()
                    .unwrap_or_default();
                SyncDeviceStatus {
                    ip: device.ip,
                    port: device.port,
                    running: entry.running,
                    last_started_at: entry.last_started_at,
                    last_finished_at: entry.last_finished_at,
                    last_downloaded: entry.last_downloaded,
                    // Fall back to the persisted last-sync stamp after restart.
                    last_stored: entry.last_stored,
                    last_mode: entry.last_mode,
                    last_window_days: entry.last_window_days,
                    last_duration_ms: entry.last_duration_ms,
                    last_error: entry.last_error.or(device.last_error),
                }
            })
            .collect();
        devices.sort_by(|a, b| (&a.ip, a.port).cmp(&(&b.ip, b.port)));
        Ok(SyncStatusResponse {
            background_enabled: self.interval_secs > 0,
            interval_secs: self.interval_secs,
            window_days: self.window_days,
            devices,
        })
    }

    /// Spawn the background loop (no-op when the interval is 0).
    /// Must be called from within a tokio runtime.
    pub fn start_background(self: &Arc<Self>) {
        if self.interval_secs == 0 {
            return;
        }
        let service = Arc::clone(self);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(service.interval_secs));
            ticker.tick().await; // first tick is immediate; skip it
            loop {
                ticker.tick().await;
                let service = Arc::clone(&service);
                let _ = tokio::task::spawn_blocking(move || {
                    if let Err(err) = service.sync_all("system", None) {
                        eprintln!("zk-api: background sync failed: {err}");
                    }
                })
                .await;
            }
        });
        if self.window_days > 0 {
            println!(
                "zk-api: background sync every {}s (last {} days per device)",
                self.interval_secs, self.window_days
            );
        } else {
            println!(
                "zk-api: background sync every {}s (full history per device)",
                self.interval_secs
            );
        }
    }

    fn run_sync(
        &self,
        actor: &str,
        ip: &str,
        port: u16,
        mode: SyncMode,
        progress: &ProgressReporter,
    ) -> SyncDeviceResult {
        // Pause background live capture for this device while syncing so
        // ZKTeco terminals limited to 1-2 TCP sessions don't contend.
        let _live_pause = self.live.as_ref().map(|hub| hub.pause_device(ip, port));
        let fail = |message: String| {
            let _ = self.store.record_sync(ip, port, Some(&message), actor);
            SyncDeviceResult {
                ip: ip.to_string(),
                port,
                ok: false,
                mode: mode.label().to_string(),
                window_days: self.effective_window(mode),
                downloaded: 0,
                stored: 0,
                duration_ms: 0,
                error: Some(message),
            }
        };
        let outcome = match self.gateway.attendance(ip, port, progress) {
            Ok(outcome) => outcome,
            Err(err) => return fail(err.to_string()),
        };
        // Persist employee names from the directory read with the
        // history, so sync alone (no probe) populates the directory.
        let users = super::user_id::normalize_users(outcome.users.clone(), self.user_id_width);
        if let Err(err) = self.store.upsert_employees(ip, port, &users, actor) {
            return fail(err.to_string());
        }
        let cutoff = self.effective_window(mode).map(|days| {
            (chrono::Local::now() - chrono::Duration::days(days))
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        });
        let inserts: Vec<AttendanceInsert> = outcome
            .records
            .iter()
            .filter(|record| {
                cutoff
                    .as_deref()
                    .is_none_or(|cutoff| record.timestamp.as_str() >= cutoff)
            })
            .map(|record| AttendanceInsert {
                device_ip: ip.to_string(),
                device_port: port,
                user_id_on_device: super::user_id::normalize_user_id(
                    &record.user_id,
                    self.user_id_width,
                ),
                timestamp: record.timestamp.clone(),
                status: record.status,
                punch: record.punch,
                source: "history".to_string(),
            })
            .collect();
        // Persist in batches so the job bar moves during the
        // (potentially 150k-row) insert, not only at the end.
        let total_inserts = inserts.len() as u64;
        let mut stored_total = 0usize;
        let mut insert_error = None;
        for (index, batch) in inserts.chunks(5_000).enumerate() {
            match self.store.insert_attendance(batch, actor) {
                Ok(stored) => {
                    stored_total += stored;
                    let mut update = ProgressUpdate::counts(
                        "persisting",
                        ((index + 1) * 5_000).min(inserts.len()) as u64,
                        Some(total_inserts),
                    );
                    update.stored = Some(stored_total as u64);
                    progress.report(update);
                }
                Err(err) => {
                    insert_error = Some(err);
                    break;
                }
            }
        }
        if inserts.is_empty() {
            let mut update = ProgressUpdate::counts("persisting", 0, Some(0));
            update.stored = Some(0);
            progress.report(update);
        }
        match insert_error {
            None => {
                let stored = stored_total;
                let _ = self.store.record_sync(ip, port, None, actor);
                SyncDeviceResult {
                    ip: ip.to_string(),
                    port,
                    ok: true,
                    mode: mode.label().to_string(),
                    window_days: self.effective_window(mode),
                    downloaded: outcome.records.len(),
                    stored,
                    duration_ms: 0,
                    error: None,
                }
            }
            Some(err) => fail(err.to_string()),
        }
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, HashMap<(String, u16), DeviceSyncState>> {
        self.state.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn audit(&self, actor: &str, action: &str, detail: &str) {
        if let Err(err) = self.store.audit(actor, action, detail) {
            eprintln!("zk-api: audit log write failed ({action}): {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{
        AttendanceOutcome, GatewayError, LiveSubscription, ProbeOutcome, ScanOutcome,
    };
    use std::sync::atomic::{AtomicBool, Ordering};
    use zk_core::model::{AttendanceRecord, RecordSource};

    /// Fake gateway: records at fixed ages relative to now, or blocks
    /// inside `attendance` until released (overlap test).
    struct FakeGateway {
        ages_days: Vec<i64>,
        block: Option<(Arc<AtomicBool>, Arc<AtomicBool>)>, // (entered, release)
    }

    impl DeviceGateway for FakeGateway {
        fn probe(
            &self,
            _ip: &str,
            _port: u16,
            _progress: &ProgressReporter,
        ) -> Result<ProbeOutcome, GatewayError> {
            Err(GatewayError::Device("unused".into()))
        }
        fn scan(
            &self,
            _targets: Vec<(String, u16)>,
            _progress: &ProgressReporter,
        ) -> Result<ScanOutcome, GatewayError> {
            Err(GatewayError::Device("unused".into()))
        }
        fn live(&self, _ip: &str, _port: u16) -> LiveSubscription {
            let (_tx, rx) = std::sync::mpsc::channel();
            LiveSubscription::new(rx, Arc::new(AtomicBool::new(false)))
        }
        fn attendance(
            &self,
            ip: &str,
            _port: u16,
            progress: &ProgressReporter,
        ) -> Result<AttendanceOutcome, GatewayError> {
            progress.report(ProgressUpdate::counts(
                "downloading",
                self.ages_days.len() as u64,
                Some(self.ages_days.len() as u64),
            ));
            if let Some((entered, release)) = &self.block {
                entered.store(true, Ordering::SeqCst);
                while !release.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
            let now = chrono::Local::now();
            let records = self
                .ages_days
                .iter()
                .map(|age| AttendanceRecord {
                    device: ip.to_string(),
                    user_id: "123456".to_string(),
                    user_name: "An".to_string(),
                    timestamp: (now - chrono::Duration::days(*age))
                        .format("%Y-%m-%d %H:%M:%S")
                        .to_string(),
                    status: 1,
                    punch: 0,
                    source: RecordSource::History,
                    fetched_at: String::new(),
                })
                .collect();
            Ok(AttendanceOutcome {
                records,
                users: vec![("123456".to_string(), "An".to_string())],
                truncated: false,
            })
        }
    }

    fn service(window_days: i64, gateway: FakeGateway) -> SyncService {
        SyncService {
            gateway: Arc::new(gateway),
            store: Arc::new(Store::open_in_memory().unwrap()),
            interval_secs: 0,
            window_days,
            user_id_width: 8,
            live: None,
            state: Mutex::new(HashMap::new()),
        }
    }

    fn ages() -> FakeGateway {
        FakeGateway {
            ages_days: vec![0, 10, 40],
            block: None,
        }
    }

    #[test]
    fn window_modes() {
        assert_eq!(
            service(7, ages()).effective_window(SyncMode::Window),
            Some(7)
        );
        assert_eq!(
            service(30, ages()).effective_window(SyncMode::Window),
            Some(30)
        );
        // ZK_SYNC_DAYS=0 persists the full history on every sync.
        assert_eq!(service(0, ages()).effective_window(SyncMode::Window), None);
        // Backfill always ignores the configured window.
        assert_eq!(
            service(7, ages()).effective_window(SyncMode::Backfill),
            None
        );
        assert_eq!(SyncMode::Window.label(), "sync");
        assert_eq!(SyncMode::Backfill.label(), "backfill");
    }

    #[test]
    fn sync_persists_only_window_backfill_persists_all() {
        // Default 7-day window: only today's record is stored.
        let svc = service(7, ages());
        let result = svc.sync_one("admin", "192.168.1.201", 4370).unwrap();
        assert!(result.ok);
        assert_eq!(result.mode, "sync");
        assert_eq!(result.window_days, Some(7));
        assert_eq!(result.downloaded, 3);
        assert_eq!(result.stored, 1);

        // Backfill on the same store adds the two older records.
        let result = svc.backfill_one("admin", "192.168.1.201", 4370).unwrap();
        assert!(result.ok);
        assert_eq!(result.mode, "backfill");
        assert_eq!(result.window_days, None);
        assert_eq!(result.stored, 2);

        // Wider window covers the 10-day-old record too.
        let svc = service(30, ages());
        assert_eq!(
            svc.sync_one("admin", "192.168.1.201", 4370).unwrap().stored,
            2
        );
        // ZK_SYNC_DAYS=0: sync itself loads everything.
        let svc = service(0, ages());
        assert_eq!(
            svc.sync_one("admin", "192.168.1.201", 4370).unwrap().stored,
            3
        );
    }

    #[test]
    fn backfill_conflicts_with_running_sync() {
        let entered = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let svc = Arc::new(service(
            7,
            FakeGateway {
                ages_days: vec![0],
                block: Some((Arc::clone(&entered), Arc::clone(&release))),
            },
        ));
        let worker = {
            let svc = Arc::clone(&svc);
            std::thread::spawn(move || svc.sync_one("admin", "192.168.1.201", 4370))
        };
        while !entered.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let err = svc
            .backfill_one("admin", "192.168.1.201", 4370)
            .unwrap_err();
        assert!(matches!(err, ApiError::Conflict(_)), "{err}");
        release.store(true, Ordering::SeqCst);
        assert!(worker.join().unwrap().unwrap().ok);
        // Status remembers the last run's mode/window.
        let status = svc.status().unwrap();
        assert_eq!(status.window_days, 7);
    }
}
