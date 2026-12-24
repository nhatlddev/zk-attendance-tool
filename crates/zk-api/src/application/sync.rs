//! Scheduled/manual device sync: download recent attendance history
//! per known device, persist deduplicated, track last-sync state.
//!
//! Background sync is off by default (`ZK_SYNC_INTERVAL_SECS=0`) so a
//! fresh install generates no surprise LAN traffic; set an interval
//! (e.g. 300) to enable it. Manual sync via
//! `POST /api/v1/devices/sync` always works. Each sync downloads the
//! full history (the device protocol has no incremental read) but
//! only persists the last [`SYNC_WINDOW_DAYS`] days; older backfill is
//! the explicit attendance-download endpoint's job. One sync per
//! device at a time; failures are recorded, never fatal.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use zk_store::{AttendanceInsert, Store};

use crate::error::ApiError;
use crate::ports::DeviceGateway;

/// How many days back each sync persists.
pub const SYNC_WINDOW_DAYS: i64 = 7;

/// Outcome of syncing one device.
#[derive(Debug, Clone, Serialize)]
pub struct SyncDeviceResult {
    pub ip: String,
    pub port: u16,
    pub ok: bool,
    pub downloaded: usize,
    pub stored: usize,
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
    last_error: Option<String>,
}

/// Sync use-cases over the gateway port + store.
pub struct SyncService {
    gateway: Arc<dyn DeviceGateway>,
    store: Arc<Store>,
    interval_secs: u64,
    user_id_width: usize,
    state: Mutex<HashMap<(String, u16), DeviceSyncState>>,
}

impl SyncService {
    pub fn new(
        gateway: Arc<dyn DeviceGateway>,
        store: Arc<Store>,
        interval_secs: u64,
        user_id_width: usize,
    ) -> Self {
        Self {
            gateway,
            store,
            interval_secs,
            user_id_width,
            state: Mutex::new(HashMap::new()),
        }
    }

    pub fn interval_secs(&self) -> u64 {
        self.interval_secs
    }

    /// Sync one device now (blocking). `409` if already syncing.
    pub fn sync_one(&self, actor: &str, ip: &str, port: u16) -> Result<SyncDeviceResult, ApiError> {
        {
            let mut state = self.lock_state();
            let entry = state.entry((ip.to_string(), port)).or_default();
            if entry.running {
                return Err(ApiError::Conflict(format!(
                    "sync already running for {ip}:{port}"
                )));
            }
            entry.running = true;
            entry.last_started_at = Some(zk_store::now_utc());
        }
        let result = self.run_sync(actor, ip, port);
        {
            let mut state = self.lock_state();
            let entry = state.entry((ip.to_string(), port)).or_default();
            entry.running = false;
            entry.last_finished_at = Some(zk_store::now_utc());
            entry.last_downloaded = Some(result.downloaded);
            entry.last_stored = Some(result.stored);
            entry.last_error = result.error.clone();
        }
        self.audit(
            actor,
            "sync",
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
        Ok(result)
    }

    /// Sync every known device (or one, when `only` is set), collecting
    /// per-device results instead of failing the whole batch.
    pub fn sync_all(
        &self,
        actor: &str,
        only: Option<(&str, u16)>,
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
        let mut results = Vec::new();
        for (ip, port) in targets {
            match self.sync_one(actor, &ip, port) {
                Ok(result) => results.push(result),
                Err(ApiError::Conflict(message)) => results.push(SyncDeviceResult {
                    ip,
                    port,
                    ok: false,
                    downloaded: 0,
                    stored: 0,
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
                    last_error: entry.last_error.or(device.last_error),
                }
            })
            .collect();
        devices.sort_by(|a, b| (&a.ip, a.port).cmp(&(&b.ip, b.port)));
        Ok(SyncStatusResponse {
            background_enabled: self.interval_secs > 0,
            interval_secs: self.interval_secs,
            window_days: SYNC_WINDOW_DAYS,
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
        println!(
            "zk-api: background sync every {}s (last {} days per device)",
            self.interval_secs, SYNC_WINDOW_DAYS
        );
    }

    fn run_sync(&self, actor: &str, ip: &str, port: u16) -> SyncDeviceResult {
        let fail = |message: String| {
            let _ = self.store.record_sync(ip, port, Some(&message), actor);
            SyncDeviceResult {
                ip: ip.to_string(),
                port,
                ok: false,
                downloaded: 0,
                stored: 0,
                error: Some(message),
            }
        };
        let outcome = match self.gateway.attendance(ip, port) {
            Ok(outcome) => outcome,
            Err(err) => return fail(err.to_string()),
        };
        // Persist employee names from the directory read with the
        // history, so sync alone (no probe) populates the directory.
        let users = super::user_id::normalize_users(outcome.users.clone(), self.user_id_width);
        if let Err(err) = self.store.upsert_employees(ip, port, &users, actor) {
            return fail(err.to_string());
        }
        let cutoff = (chrono::Local::now() - chrono::Duration::days(SYNC_WINDOW_DAYS))
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
        let inserts: Vec<AttendanceInsert> = outcome
            .records
            .iter()
            .filter(|record| record.timestamp >= cutoff)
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
        match self.store.insert_attendance(&inserts, actor) {
            Ok(stored) => {
                let _ = self.store.record_sync(ip, port, None, actor);
                SyncDeviceResult {
                    ip: ip.to_string(),
                    port,
                    ok: true,
                    downloaded: outcome.records.len(),
                    stored,
                    error: None,
                }
            }
            Err(err) => fail(err.to_string()),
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
