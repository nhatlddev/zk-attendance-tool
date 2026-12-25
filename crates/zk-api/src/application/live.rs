//! Realtime trace hub: one live capture per device, shared by every
//! SSE subscriber (and optionally kept alive in the background when
//! `ZK_AUTO_LIVE=on`).
//!
//! The first subscriber for a device starts the capture (through the
//! [`DeviceGateway`] port); later subscribers join the same
//! `tokio::sync::broadcast` channel. When the last subscriber goes
//! away the capture is stopped and the hub entry dropped, so an idle
//! server holds no device sessions. Punches are persisted
//! (`source = "live"`, deduplicated against history) and fired to the
//! webhook notifier exactly once, no matter how many clients watch.
//! Sync/backfill calls [`LiveHub::pause_device`] so live capture yields
//! the ZKTeco socket and resumes automatically when done.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::broadcast;
use zk_store::{AttendanceInsert, DeviceStatus, Store, SYSTEM_ACTOR};

use super::webhook::WebhookNotifier;
use crate::ports::{DeviceGateway, LiveEvent};

/// Broadcast backlog per device; slow subscribers lag and get an
/// `error` event instead of blocking the capture.
const CHANNEL_CAPACITY: usize = 256;
const PUMP_POLL_MS: u64 = 500;
const PAUSE_WAIT_STEP_MS: u64 = 50;
const PAUSE_WAIT_TIMEOUT_MS: u64 = 2_000;
const AUTO_LIVE_RECONCILE_SECS: u64 = 60;

/// One event fanned out to SSE subscribers: SSE `event:` name + JSON
/// `data:` payload.
#[derive(Debug, Clone, Serialize)]
pub struct LiveStreamEvent {
    pub event: &'static str,
    pub data: Value,
}

struct ChannelEntry {
    sender: broadcast::Sender<LiveStreamEvent>,
    stop: Arc<AtomicBool>,
}

type DeviceKey = (String, u16);
type ChannelMap = Arc<Mutex<HashMap<DeviceKey, ChannelEntry>>>;
type BackgroundMap = Arc<Mutex<HashMap<DeviceKey, broadcast::Receiver<LiveStreamEvent>>>>;
type PausedMap = Arc<Mutex<HashMap<DeviceKey, usize>>>;

/// RAII guard that keeps a device's live capture paused while held and
/// resumes background capture (when `auto_live` is enabled) on drop.
pub struct LivePauseGuard {
    hub: Arc<LiveHub>,
    key: DeviceKey,
}

impl Drop for LivePauseGuard {
    fn drop(&mut self) {
        let still_paused = {
            let mut paused = self
                .hub
                .paused
                .lock()
                .unwrap_or_else(|err| err.into_inner());
            if let Some(count) = paused.get_mut(&self.key) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    paused.remove(&self.key);
                    false
                } else {
                    true
                }
            } else {
                false
            }
        };
        if !still_paused && self.hub.auto_live_enabled() {
            self.hub.ensure_background(&self.key.0, self.key.1);
        }
    }
}

/// Shared live-capture hub (see module docs).
pub struct LiveHub {
    gateway: Arc<dyn DeviceGateway>,
    store: Arc<Store>,
    webhook: WebhookNotifier,
    user_id_width: usize,
    auto_live: AtomicBool,
    reconcile_started: AtomicBool,
    channels: ChannelMap,
    background: BackgroundMap,
    paused: PausedMap,
}

impl LiveHub {
    pub fn new(
        gateway: Arc<dyn DeviceGateway>,
        store: Arc<Store>,
        webhook: WebhookNotifier,
        user_id_width: usize,
        auto_live: bool,
    ) -> Self {
        Self {
            gateway,
            store,
            webhook,
            user_id_width,
            auto_live: AtomicBool::new(auto_live),
            reconcile_started: AtomicBool::new(false),
            channels: Arc::new(Mutex::new(HashMap::new())),
            background: Arc::new(Mutex::new(HashMap::new())),
            paused: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn auto_live_enabled(&self) -> bool {
        self.auto_live.load(Ordering::SeqCst)
    }

    /// Enable or disable background live capture at runtime without restart.
    pub fn set_auto_live(self: &Arc<Self>, enabled: bool) {
        self.auto_live.store(enabled, Ordering::SeqCst);
        if enabled {
            self.start_background();
            self.reconcile_now();
        } else {
            self.background
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .clear();
        }
    }

    /// Start background reconciliation for all known devices when
    /// `auto_live` is enabled (idempotent; call inside tokio runtime).
    pub fn start_background(self: &Arc<Self>) {
        if !self.auto_live_enabled()
            || tokio::runtime::Handle::try_current().is_err()
            || self.reconcile_started.swap(true, Ordering::SeqCst)
        {
            return;
        }
        let hub = Arc::clone(self);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_secs(AUTO_LIVE_RECONCILE_SECS));
            loop {
                ticker.tick().await;
                if !hub.auto_live_enabled() {
                    continue;
                }
                hub.reconcile_once().await;
            }
        });
    }

    fn reconcile_now(self: &Arc<Self>) {
        if tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        let hub = Arc::clone(self);
        tokio::spawn(async move {
            hub.reconcile_once().await;
        });
    }

    async fn reconcile_once(&self) {
        let store = Arc::clone(&self.store);
        let devices = tokio::task::spawn_blocking(move || store.list_devices())
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
        for device in devices {
            self.ensure_background(&device.ip, device.port);
        }
    }

    /// Ensure a background capture holder exists for one device when
    /// `auto_live` is enabled and the device is not paused.
    pub fn ensure_background(&self, ip: &str, port: u16) {
        if !self.auto_live_enabled() || tokio::runtime::Handle::try_current().is_err() {
            return;
        }
        let key = (ip.to_string(), port);
        if self
            .paused
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .contains_key(&key)
        {
            return;
        }
        if self
            .background
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .contains_key(&key)
        {
            return;
        }
        let receiver = self.subscribe(SYSTEM_ACTOR, ip, port);
        self.background
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .insert(key, receiver);
    }

    /// Pause live capture for one device (e.g. during sync/backfill)
    /// and wait briefly until its TCP session closes cleanly.
    pub fn pause_device(self: &Arc<Self>, ip: &str, port: u16) -> LivePauseGuard {
        let key = (ip.to_string(), port);
        {
            let mut paused = self.paused.lock().unwrap_or_else(|err| err.into_inner());
            *paused.entry(key.clone()).or_insert(0) += 1;
        }
        // Drop the background holder and signal any active pump to exit.
        self.background
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .remove(&key);
        if let Some(entry) = self
            .channels
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .get(&key)
        {
            entry.stop.store(true, Ordering::SeqCst);
        }
        let deadline = Instant::now() + Duration::from_millis(PAUSE_WAIT_TIMEOUT_MS);
        while Instant::now() < deadline {
            if !self
                .channels
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .contains_key(&key)
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(PAUSE_WAIT_STEP_MS));
        }
        LivePauseGuard {
            hub: Arc::clone(self),
            key,
        }
    }

    /// Subscribe to one device's live stream, starting the shared
    /// capture if this is the first subscriber. Must be called from
    /// within a tokio runtime (the capture pump is a blocking task).
    pub fn subscribe(
        &self,
        actor: &str,
        ip: &str,
        port: u16,
    ) -> broadcast::Receiver<LiveStreamEvent> {
        let key = (ip.to_string(), port);
        let mut channels = self.channels.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(entry) = channels.get(&key) {
            let receiver = entry.sender.subscribe();
            // A fresh subscriber immediately learns the stream is live.
            let _ = entry
                .sender
                .send(state_event(ip, port, "connecting", "joined shared capture"));
            return receiver;
        }
        let (sender, receiver) = broadcast::channel(CHANNEL_CAPACITY);
        let stop = Arc::new(AtomicBool::new(false));
        channels.insert(
            key.clone(),
            ChannelEntry {
                sender: sender.clone(),
                stop: Arc::clone(&stop),
            },
        );
        drop(channels);

        // No synthetic "connecting" here: the capture emits its own.
        // Store writes (ensure_device/audit) happen inside the
        // blocking pump, never on the caller's async thread: the
        // sync PostgreSQL client panics if used from a tokio worker.
        let gateway = Arc::clone(&self.gateway);
        let store = Arc::clone(&self.store);
        let webhook = self.webhook.clone();
        let user_id_width = self.user_id_width;
        let hub_channels = Arc::clone(&self.channels);
        let actor = actor.to_string();
        tokio::task::spawn_blocking(move || {
            let _ = store.ensure_device(&key.0, key.1, &actor);
            if let Err(err) = store.audit(&actor, "live_start", &format!("{}:{}", key.0, key.1)) {
                eprintln!("zk-api: audit log write failed (live_start): {err}");
            }
            pump(
                gateway,
                store,
                webhook,
                user_id_width,
                hub_channels,
                sender,
                stop,
                key,
                actor,
            );
        });
        receiver
    }

    /// Number of devices with an active shared capture (diagnostics).
    pub fn active_captures(&self) -> usize {
        self.channels
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .len()
    }
}

fn state_event(ip: &str, port: u16, state: &str, detail: &str) -> LiveStreamEvent {
    LiveStreamEvent {
        event: "state",
        data: json!({ "device": { "ip": ip, "port": port }, "state": state, "detail": detail }),
    }
}

/// Capture pump: runs on a blocking thread for the life of one shared
/// capture. Persists punches, updates device status, fans events out,
/// and stops when no subscriber remains or `stop` is signaled.
#[allow(clippy::too_many_arguments)]
fn pump(
    gateway: Arc<dyn DeviceGateway>,
    store: Arc<Store>,
    webhook: WebhookNotifier,
    user_id_width: usize,
    channels: ChannelMap,
    sender: broadcast::Sender<LiveStreamEvent>,
    stop: Arc<AtomicBool>,
    key: DeviceKey,
    actor: String,
) {
    let (ip, port) = &key;
    let subscription = gateway.live(ip, *port);
    loop {
        if stop.load(Ordering::SeqCst) || sender.receiver_count() == 0 {
            break;
        }
        let (event, ended) = subscription.recv_timeout(Duration::from_millis(PUMP_POLL_MS));
        if ended {
            break;
        }
        match event {
            Some(LiveEvent::State { state, detail }) => {
                match state.as_str() {
                    "active" => {
                        let _ = store.set_device_status(
                            ip,
                            *port,
                            DeviceStatus::Online,
                            "live capture active",
                            SYSTEM_ACTOR,
                        );
                    }
                    "reconnecting" => {
                        let _ = store.set_device_status(
                            ip,
                            *port,
                            DeviceStatus::Offline,
                            &format!("live capture reconnecting {detail}"),
                            SYSTEM_ACTOR,
                        );
                    }
                    _ => {}
                }
                let _ = sender.send(state_event(ip, *port, &state, &detail));
                if state == "stopped" {
                    break;
                }
            }
            Some(LiveEvent::Users(users)) => {
                // Directory read on (re)connect: persist names so
                // live-only use still populates employees.
                let users = super::user_id::normalize_users(users, user_id_width);
                if let Err(err) = store.upsert_employees(ip, *port, &users, SYSTEM_ACTOR) {
                    eprintln!("zk-api: live employee upsert failed ({ip}:{port}): {err}");
                }
            }
            Some(LiveEvent::Punch(mut record)) => {
                record.user_id = super::user_id::normalize_user_id(&record.user_id, user_id_width);
                let inserted = store
                    .insert_attendance(
                        &[AttendanceInsert {
                            device_ip: ip.clone(),
                            device_port: *port,
                            user_id_on_device: record.user_id.clone(),
                            timestamp: record.timestamp.clone(),
                            status: record.status,
                            punch: record.punch,
                            source: "live".to_string(),
                        }],
                        SYSTEM_ACTOR,
                    )
                    .unwrap_or(0);
                if inserted > 0 {
                    webhook.punch(ip, *port, &record);
                }
                let _ = sender.send(LiveStreamEvent {
                    event: "punch",
                    data: json!({
                        "device": { "ip": ip, "port": port },
                        "record": record,
                        "recorded_at": zk_store::now_utc(),
                        "stored": inserted > 0,
                    }),
                });
            }
            Some(LiveEvent::Error(message)) => {
                let _ = store.set_device_status(
                    ip,
                    *port,
                    DeviceStatus::Offline,
                    &message,
                    SYSTEM_ACTOR,
                );
                let _ = sender.send(LiveStreamEvent {
                    event: "error",
                    data: json!({ "device": { "ip": ip, "port": port }, "error": message }),
                });
            }
            None => {}
        }
    }
    subscription.stop();
    if let Ok(mut map) = channels.lock() {
        map.remove(&key);
    }
    let _ = store.audit(&actor, "live_stop", &format!("{ip}:{port}"));
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use zk_core::model::{AttendanceRecord, RecordSource};

    use super::*;
    use crate::ports::{
        AttendanceOutcome, GatewayError, LiveSubscription, ProbeOutcome, ProgressReporter,
        ScanOutcome,
    };

    struct FakeLiveGateway {
        send_punch: bool,
    }

    impl DeviceGateway for FakeLiveGateway {
        fn probe(
            &self,
            _: &str,
            _: u16,
            _: &ProgressReporter,
        ) -> Result<ProbeOutcome, GatewayError> {
            Err(GatewayError::Device("unused".into()))
        }

        fn scan(
            &self,
            _: Vec<(String, u16)>,
            _: &ProgressReporter,
        ) -> Result<ScanOutcome, GatewayError> {
            Err(GatewayError::Device("unused".into()))
        }

        fn attendance(
            &self,
            _: &str,
            _: u16,
            _: &ProgressReporter,
        ) -> Result<AttendanceOutcome, GatewayError> {
            Err(GatewayError::Device("unused".into()))
        }

        fn live(&self, ip: &str, _: u16) -> LiveSubscription {
            let (tx, rx) = mpsc::channel();
            let _ = tx.send(LiveEvent::State {
                state: "active".to_string(),
                detail: String::new(),
            });
            if self.send_punch {
                let _ = tx.send(LiveEvent::Punch(AttendanceRecord {
                    device: ip.to_string(),
                    user_id: "123456".to_string(),
                    user_name: "An".to_string(),
                    timestamp: "2026-12-25 08:00:00".to_string(),
                    status: 1,
                    punch: 0,
                    source: RecordSource::Live,
                    fetched_at: String::new(),
                }));
            }
            let stop = Arc::new(AtomicBool::new(false));
            let stop_flag = Arc::clone(&stop);
            std::thread::spawn(move || {
                while !stop_flag.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                drop(tx);
            });
            LiveSubscription::new(rx, stop)
        }
    }

    #[tokio::test]
    async fn auto_live_persists_punches_and_pause_resumes() {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let webhook = WebhookNotifier::new(None, Arc::clone(&store));
        let hub = Arc::new(LiveHub::new(
            Arc::new(FakeLiveGateway { send_punch: true }),
            Arc::clone(&store),
            webhook,
            8,
            true,
        ));

        hub.ensure_background("10.0.0.1", 4370);
        hub.ensure_background("10.0.0.1", 4370);
        let mut stored = 0;
        for _ in 0..40 {
            if store.attendance_count().unwrap() >= 1 {
                stored = store.attendance_count().unwrap();
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!(stored, 1);
        assert_eq!(hub.active_captures(), 1);

        let guard = hub.pause_device("10.0.0.1", 4370);
        assert_eq!(hub.active_captures(), 0);

        drop(guard);
        let mut resumed = false;
        for _ in 0..40 {
            if hub.active_captures() == 1 {
                resumed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(resumed);

        hub.set_auto_live(false);
        assert!(!hub.auto_live_enabled());
        let mut stopped = false;
        for _ in 0..40 {
            if hub.active_captures() == 0 {
                stopped = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(stopped);

        hub.set_auto_live(true);
        assert!(hub.auto_live_enabled());
        let mut restarted = false;
        for _ in 0..40 {
            if hub.active_captures() == 1 {
                restarted = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert!(restarted);
    }
}
