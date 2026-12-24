//! Realtime trace hub: one live capture per device, shared by every
//! SSE subscriber.
//!
//! The first subscriber for a device starts the capture (through the
//! [`DeviceGateway`] port); later subscribers join the same
//! `tokio::sync::broadcast` channel. When the last subscriber goes
//! away the capture is stopped and the hub entry dropped, so an idle
//! server holds no device sessions. Punches are persisted
//! (`source = "live"`, deduplicated against history) and fired to the
//! webhook notifier exactly once, no matter how many clients watch.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::broadcast;
use zk_store::{AttendanceInsert, DeviceStatus, Store, SYSTEM_ACTOR};

use super::webhook::WebhookNotifier;
use crate::ports::{DeviceGateway, LiveEvent};

/// Broadcast backlog per device; slow subscribers lag and get an
/// `error` event instead of blocking the capture.
const CHANNEL_CAPACITY: usize = 256;

/// One event fanned out to SSE subscribers: SSE `event:` name + JSON
/// `data:` payload.
#[derive(Debug, Clone, Serialize)]
pub struct LiveStreamEvent {
    pub event: &'static str,
    pub data: Value,
}

type ChannelMap = Arc<Mutex<HashMap<(String, u16), broadcast::Sender<LiveStreamEvent>>>>;

/// Shared live-capture hub (see module docs).
pub struct LiveHub {
    gateway: Arc<dyn DeviceGateway>,
    store: Arc<Store>,
    webhook: WebhookNotifier,
    user_id_width: usize,
    channels: ChannelMap,
}

impl LiveHub {
    pub fn new(
        gateway: Arc<dyn DeviceGateway>,
        store: Arc<Store>,
        webhook: WebhookNotifier,
        user_id_width: usize,
    ) -> Self {
        Self {
            gateway,
            store,
            webhook,
            user_id_width,
            channels: Arc::new(Mutex::new(HashMap::new())),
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
        if let Some(sender) = channels.get(&key) {
            let receiver = sender.subscribe();
            // A fresh subscriber immediately learns the stream is live.
            let _ = sender.send(state_event(ip, port, "connecting", "joined shared capture"));
            return receiver;
        }
        let (sender, receiver) = broadcast::channel(CHANNEL_CAPACITY);
        channels.insert(key.clone(), sender.clone());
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
/// and stops when no subscriber remains.
#[allow(clippy::too_many_arguments)]
fn pump(
    gateway: Arc<dyn DeviceGateway>,
    store: Arc<Store>,
    webhook: WebhookNotifier,
    user_id_width: usize,
    channels: ChannelMap,
    sender: broadcast::Sender<LiveStreamEvent>,
    key: (String, u16),
    actor: String,
) {
    let (ip, port) = &key;
    let subscription = gateway.live(ip, *port);
    loop {
        if sender.receiver_count() == 0 {
            break;
        }
        let (event, ended) = subscription.recv_timeout(Duration::from_millis(500));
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
