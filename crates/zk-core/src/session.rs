//! A session with one attendance device: read info, download logs, live capture.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use zkteco::Zk;

use crate::directory::UserDirectory;
use crate::error::Result;
use crate::event::{self, TaskKind, WorkerEvent};
use crate::model::{
    now_string, AttendanceRecord, DeviceInfo, LiveState, LogKind, LogLevel, RecordSource, Settings,
};

/// Configuration for connecting to an attendance device.
#[derive(Debug, Clone)]
pub struct DeviceConfig {
    pub ip: String,
    pub port: u16,
    pub password: u32,
    pub timeout: Duration,
    /// Use UDP instead of TCP (the device only opens UDP 4370).
    pub force_udp: bool,
}

impl DeviceConfig {
    /// Build the configuration from `Settings` for a known (or new) device.
    pub fn from_settings(settings: &Settings, ip: &str, port: u16, force_udp: bool) -> Self {
        Self {
            ip: ip.to_string(),
            port,
            password: settings.password,
            timeout: settings.timeout(),
            force_udp,
        }
    }
}

/// Open a session to the attendance device (skip ICMP ping since firewalls often block it).
pub(crate) fn connect(config: &DeviceConfig) -> Result<Zk> {
    let mut zk = Zk::builder(config.ip.clone())
        .port(config.port)
        .timeout(config.timeout)
        .password(config.password)
        .omit_ping(true)
        .force_udp(config.force_udp)
        .build();
    zk.connect()?;
    Ok(zk)
}

fn progress(
    tx: &Sender<WorkerEvent>,
    device: &str,
    phase: &'static str,
    processed: Option<usize>,
    total: Option<usize>,
) {
    let _ = tx.send(WorkerEvent::Progress {
        device: device.to_string(),
        phase,
        processed,
        total,
    });
}

/// Read the device identification info and memory capacities.
pub(crate) fn read_info(
    zk: &mut Zk,
    config: &DeviceConfig,
    tx: &Sender<WorkerEvent>,
) -> DeviceInfo {
    let scope = config.ip.clone();
    let mut info = DeviceInfo {
        ip: config.ip.clone(),
        port: config.port,
        udp: config.force_udp,
        ..Default::default()
    };
    info.name = zk.get_device_name().unwrap_or_default().trim().to_string();
    info.serial = zk.get_serialnumber().unwrap_or_default().trim().to_string();
    info.firmware = zk
        .get_firmware_version()
        .unwrap_or_default()
        .trim()
        .to_string();
    info.platform = zk.get_platform().unwrap_or_default().trim().to_string();
    info.mac = zk.get_mac().unwrap_or_default().trim().to_string();
    info.device_time = zk
        .get_time()
        .map(|time| time.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default();

    match zk.read_sizes() {
        Ok(sizes) => {
            info.users = sizes.users;
            info.records = sizes.records;
            info.fingers = sizes.fingers;
            info.faces = sizes.faces;
        }
        Err(err) => event::log(
            tx,
            LogLevel::Warn,
            scope,
            LogKind::InfoRead,
            err.to_string(),
        ),
    }

    if info.name.is_empty() {
        info.name = format!("ZKTeco {}", info.serial);
    }
    info
}

/// Read device info and the user list (the "Info" button).
pub fn spawn_probe(config: DeviceConfig, tx: Sender<WorkerEvent>, stop: Arc<AtomicBool>) {
    thread::spawn(move || {
        let scope = config.ip.clone();
        let started = Instant::now();
        let result = (|| -> Result<()> {
            event::log(
                &tx,
                LogLevel::Trace,
                scope.clone(),
                LogKind::ConnectStart,
                config.ip.clone(),
            );
            progress(&tx, &scope, "connecting", Some(0), Some(3));
            let mut zk = connect(&config)?;
            progress(&tx, &scope, "reading_info", Some(1), Some(3));
            event::log(
                &tx,
                LogLevel::Trace,
                scope.clone(),
                LogKind::ConnectOk,
                format!("{} ms", started.elapsed().as_millis()),
            );
            let mut info = read_info(&mut zk, &config, &tx);
            info.online = true;
            info.last_seen = now_string();
            let _ = tx.send(WorkerEvent::DeviceInfo(info));

            if stop.load(Ordering::SeqCst) {
                let _ = zk.disconnect();
                return Ok(());
            }

            progress(&tx, &scope, "reading_users", Some(2), Some(3));
            match zk.get_users() {
                Ok(users) => {
                    let list: Vec<(String, String)> = users
                        .into_iter()
                        .map(|user| (user.user_id, user.name))
                        .collect();
                    event::log(
                        &tx,
                        LogLevel::Info,
                        scope.clone(),
                        LogKind::UsersRead,
                        list.len().to_string(),
                    );
                    let _ = tx.send(WorkerEvent::Users {
                        device: scope.clone(),
                        users: list,
                    });
                }
                Err(err) => event::log(
                    &tx,
                    LogLevel::Warn,
                    scope.clone(),
                    LogKind::UsersFail,
                    err.to_string(),
                ),
            }
            let _ = zk.disconnect();
            Ok(())
        })();

        if let Err(err) = result {
            let _ = tx.send(WorkerEvent::TaskFailed {
                device: scope.clone(),
                task: TaskKind::Probe,
                message: err.to_string(),
            });
        }
        let _ = tx.send(WorkerEvent::TaskDone {
            device: scope,
            task: TaskKind::Probe,
        });
    });
}

/// Download all attendance logs (with user names) from one device.
pub fn spawn_history(
    config: DeviceConfig,
    tx: Sender<WorkerEvent>,
    stop: Arc<AtomicBool>,
    max_records: usize,
) {
    thread::spawn(move || {
        let scope = config.ip.clone();
        let result = (|| -> Result<()> {
            if stop.load(Ordering::SeqCst) {
                return Ok(());
            }
            progress(&tx, &scope, "connecting", None, None);
            let mut zk = connect(&config)?;
            read_history(&mut zk, &config, &tx, max_records)?;
            let _ = zk.disconnect();
            Ok(())
        })();

        if let Err(err) = result {
            let _ = tx.send(WorkerEvent::TaskFailed {
                device: scope.clone(),
                task: TaskKind::History,
                message: err.to_string(),
            });
        }
        let _ = tx.send(WorkerEvent::TaskDone {
            device: scope,
            task: TaskKind::History,
        });
    });
}

/// Read the user list + all attendance logs from an already connected session.
///
/// Returns `(number of records reported by the device, whether it was truncated)`.
pub fn read_history(
    zk: &mut Zk,
    config: &DeviceConfig,
    tx: &Sender<WorkerEvent>,
    max_records: usize,
) -> Result<(usize, bool)> {
    let scope = config.ip.clone();
    let started = Instant::now();

    progress(tx, &scope, "reading_users", None, None);
    let users = zk.get_users()?;
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for user in &users {
        names.insert(user.user_id.clone(), user.name.clone());
    }
    // Some firmware (ABS880) writes the internal uid instead of the
    // employee PIN into attendance records; resolve via the directory.
    let directory = UserDirectory::from_entries(
        users
            .iter()
            .map(|user| (user.uid as u32, user.user_id.as_str(), user.name.as_str())),
    );
    let _ = tx.send(WorkerEvent::Users {
        device: scope.clone(),
        users: names.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
    });
    event::log(
        tx,
        LogLevel::Info,
        scope.clone(),
        LogKind::HistoryStart,
        users.len().to_string(),
    );

    // Record count first so the download phase can show a total;
    // the protocol streams the block in one call, so `processed`
    // stays unknown until chunks are handed over below.
    let expected = zk.read_sizes().ok().map(|sizes| sizes.records as usize);
    progress(tx, &scope, "downloading", None, expected);
    let mut attendance = zk.get_attendance()?;
    let total = attendance.len();
    attendance.sort_by_key(|a| a.timestamp);
    let mut truncated = false;
    if max_records > 0 && total > max_records {
        attendance.drain(..total - max_records);
        truncated = true;
        event::log(
            tx,
            LogLevel::Warn,
            scope.clone(),
            LogKind::HistoryTruncated,
            max_records.to_string(),
        );
    }

    let fetched_at = now_string();
    let records: Vec<AttendanceRecord> = attendance
        .into_iter()
        .map(|item| {
            let (user_id, user_name) = directory.resolve(&item.user_id);
            AttendanceRecord {
                device: scope.clone(),
                user_name,
                user_id,
                timestamp: item.timestamp.format("%Y-%m-%d %H:%M:%S").to_string(),
                status: item.status,
                punch: item.punch,
                source: RecordSource::History,
                fetched_at: fetched_at.clone(),
            }
        })
        .collect();

    event::log(
        tx,
        LogLevel::Info,
        scope.clone(),
        LogKind::HistoryDone,
        format!(
            "{}/{} · {} ms",
            records.len(),
            total,
            started.elapsed().as_millis()
        ),
    );

    // Send in chunks: a device with hundreds of thousands of records would freeze the UI in one packet.
    const CHUNK: usize = 25_000;
    let total_records = records.len();
    let mut sent = 0usize;
    let mut iter = records.into_iter().peekable();
    loop {
        let mut chunk: Vec<AttendanceRecord> = Vec::with_capacity(CHUNK.min(iter.len()));
        for _ in 0..CHUNK {
            match iter.next() {
                Some(record) => chunk.push(record),
                None => break,
            }
        }
        if chunk.is_empty() {
            break;
        }
        let is_last = iter.peek().is_none();
        sent += chunk.len();
        progress(tx, &scope, "downloading", Some(sent), Some(total_records));
        let _ = tx.send(WorkerEvent::Attendance {
            device: scope.clone(),
            records: chunk,
            truncated: truncated && is_last,
        });
        if is_last {
            break;
        }
    }

    Ok((total, truncated))
}

/// Realtime trace: keep the live capture session and reconnect automatically when the connection is lost.
///
/// If `preload`, old attendance logs are downloaded first, then the event subscription is registered.
pub fn spawn_live(
    config: DeviceConfig,
    tx: Sender<WorkerEvent>,
    stop: Arc<AtomicBool>,
    poll: Duration,
    reconnect: bool,
    preload: bool,
    max_records: usize,
) {
    thread::spawn(move || {
        let scope = config.ip.clone();
        let mut attempt: u32 = 0;

        if preload {
            event::log(
                &tx,
                LogLevel::Info,
                scope.clone(),
                LogKind::PreloadStart,
                config.ip.clone(),
            );
            match connect(&config) {
                Ok(mut zk) => {
                    match read_history(&mut zk, &config, &tx, max_records) {
                        Ok((total, _)) => event::log(
                            &tx,
                            LogLevel::Info,
                            scope.clone(),
                            LogKind::PreloadDone,
                            total.to_string(),
                        ),
                        Err(err) => event::log(
                            &tx,
                            LogLevel::Warn,
                            scope.clone(),
                            LogKind::PreloadFail,
                            err.to_string(),
                        ),
                    }
                    let _ = zk.disconnect();
                }
                Err(err) => event::log(
                    &tx,
                    LogLevel::Warn,
                    scope.clone(),
                    LogKind::PreloadFail,
                    err.to_string(),
                ),
            }
            if stop.load(Ordering::SeqCst) {
                let _ = tx.send(WorkerEvent::LiveState {
                    device: scope.clone(),
                    state: LiveState::Stopped,
                    detail: String::new(),
                });
                return;
            }
        }

        while !stop.load(Ordering::SeqCst) {
            let _ = tx.send(WorkerEvent::LiveState {
                device: scope.clone(),
                state: LiveState::Connecting,
                detail: String::new(),
            });
            event::log(
                &tx,
                LogLevel::Info,
                scope.clone(),
                LogKind::TraceStart,
                config.ip.clone(),
            );

            match connect(&config) {
                Ok(mut zk) => {
                    // Fetch the user directory on this connection so
                    // live punches get the same uid -> employee-code
                    // resolution as history (ABS880-style firmware).
                    // A failed read only loses resolution for this
                    // session; live_capture re-reads the directory
                    // internally and will surface a real failure.
                    let directory = match zk.get_users() {
                        Ok(users) => {
                            // Surface the directory so API consumers can
                            // persist employee names from live alone.
                            let _ = tx.send(WorkerEvent::Users {
                                device: scope.clone(),
                                users: users
                                    .iter()
                                    .map(|user| (user.user_id.clone(), user.name.clone()))
                                    .collect(),
                            });
                            UserDirectory::from_entries(users.iter().map(|user| {
                                (user.uid as u32, user.user_id.as_str(), user.name.as_str())
                            }))
                        }
                        Err(err) => {
                            event::log(
                                &tx,
                                LogLevel::Warn,
                                scope.clone(),
                                LogKind::UsersFail,
                                err.to_string(),
                            );
                            UserDirectory::default()
                        }
                    };
                    match zk.live_capture(poll) {
                        Ok(mut capture) => {
                            attempt = 0;
                            let _ = tx.send(WorkerEvent::LiveState {
                                device: scope.clone(),
                                state: LiveState::Active,
                                detail: String::new(),
                            });
                            event::log(
                                &tx,
                                LogLevel::Info,
                                scope.clone(),
                                LogKind::TraceActive,
                                config.ip.clone(),
                            );
                            loop {
                                if stop.load(Ordering::SeqCst) {
                                    capture.stop();
                                }
                                match capture.next() {
                                    Some(Ok(Some(attendance))) => {
                                        let (user_id, user_name) =
                                            directory.resolve(&attendance.user_id);
                                        let record = AttendanceRecord {
                                            device: scope.clone(),
                                            user_name,
                                            user_id,
                                            timestamp: attendance
                                                .timestamp
                                                .format("%Y-%m-%d %H:%M:%S")
                                                .to_string(),
                                            status: attendance.status,
                                            punch: attendance.punch,
                                            source: RecordSource::Live,
                                            fetched_at: now_string(),
                                        };
                                        event::log(
                                            &tx,
                                            LogLevel::Trace,
                                            scope.clone(),
                                            LogKind::TracePunch,
                                            format!("{} · {}", record.user_id, record.timestamp),
                                        );
                                        let _ = tx.send(WorkerEvent::Punch(record));
                                    }
                                    Some(Ok(None)) => {}
                                    Some(Err(err)) => {
                                        event::log(
                                            &tx,
                                            LogLevel::Error,
                                            scope.clone(),
                                            LogKind::TraceError,
                                            err.to_string(),
                                        );
                                        break;
                                    }
                                    None => break,
                                }
                            }
                            drop(capture);
                        }
                        Err(err) => event::log(
                            &tx,
                            LogLevel::Error,
                            scope.clone(),
                            LogKind::TraceError,
                            err.to_string(),
                        ),
                    }
                }
                Err(err) => event::log(
                    &tx,
                    LogLevel::Error,
                    scope.clone(),
                    LogKind::TraceError,
                    err.to_string(),
                ),
            }

            if stop.load(Ordering::SeqCst) || !reconnect {
                break;
            }

            attempt = attempt.saturating_add(1);
            let wait_secs: u64 = 5;
            let _ = tx.send(WorkerEvent::LiveState {
                device: scope.clone(),
                state: LiveState::Reconnecting,
                detail: format!("{attempt} / {wait_secs} s"),
            });
            event::log(
                &tx,
                LogLevel::Warn,
                scope.clone(),
                LogKind::TraceReconnect,
                format!("{attempt} / {wait_secs} s"),
            );
            for _ in 0..(wait_secs * 10) {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }

        let _ = tx.send(WorkerEvent::LiveState {
            device: scope.clone(),
            state: LiveState::Stopped,
            detail: String::new(),
        });
        event::log(&tx, LogLevel::Info, scope, LogKind::TraceStopped, config.ip);
    });
}
