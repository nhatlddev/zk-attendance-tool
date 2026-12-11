//! Scan the IP range to find attendance devices (TCP 4370, UDP fallback).

use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::event::{self, WorkerEvent};
use crate::model::{now_string, DeviceInfo, LogKind, LogLevel, Settings};
use crate::session::{connect, read_info, DeviceConfig};

/// Configuration for one scan.
#[derive(Debug, Clone)]
pub struct ScanConfig {
    pub targets: Vec<(String, u16)>,
    pub threads: usize,
    pub probe_timeout: Duration,
    pub password: u32,
    pub timeout: Duration,
    pub verify: bool,
    pub try_udp: bool,
}

impl ScanConfig {
    pub fn new(targets: Vec<(String, u16)>, settings: &Settings) -> Self {
        Self {
            targets,
            threads: settings.scan_threads.clamp(1, 256),
            probe_timeout: settings.probe_timeout(),
            password: settings.password,
            timeout: settings.timeout(),
            verify: settings.verify_zk,
            try_udp: settings.try_udp,
        }
    }
}

/// Scan the IP range with several threads: probe the TCP port, then ZKTeco handshake.
pub fn spawn(config: ScanConfig, tx: Sender<WorkerEvent>, stop: Arc<AtomicBool>) {
    thread::spawn(move || {
        let total = config.targets.len();
        let next = Arc::new(AtomicUsize::new(0));
        let checked = Arc::new(AtomicUsize::new(0));
        let found = Arc::new(AtomicUsize::new(0));
        let workers = config.threads.clamp(1, 256).min(total.max(1));
        let started = Instant::now();
        event::log(
            &tx,
            LogLevel::Info,
            "scan",
            LogKind::ScanStart,
            format!("{total} / {workers}"),
        );

        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let config = config.clone();
            let tx = tx.clone();
            let next = Arc::clone(&next);
            let checked = Arc::clone(&checked);
            let found = Arc::clone(&found);
            let stop = Arc::clone(&stop);
            handles.push(thread::spawn(move || loop {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let index = next.fetch_add(1, Ordering::SeqCst);
                if index >= config.targets.len() {
                    break;
                }
                let (ip, port) = config.targets[index].clone();
                probe_host(&config, &ip, port, &tx, &stop, &found);
                let done = checked.fetch_add(1, Ordering::SeqCst) + 1;
                if done % 8 == 0 || done == config.targets.len() {
                    let _ = tx.send(WorkerEvent::ScanProgress {
                        checked: done,
                        total: config.targets.len(),
                    });
                }
            }));
        }
        for handle in handles {
            let _ = handle.join();
        }

        let stopped = stop.load(Ordering::SeqCst);
        let found_count = found.load(Ordering::SeqCst);
        let elapsed_ms = started.elapsed().as_millis();
        let _ = tx.send(WorkerEvent::ScanProgress {
            checked: checked.load(Ordering::SeqCst),
            total,
        });
        let _ = tx.send(WorkerEvent::ScanDone {
            found: found_count,
            elapsed_ms,
            stopped,
        });
        event::log(
            &tx,
            LogLevel::Info,
            "scan",
            if stopped {
                LogKind::ScanStopped
            } else {
                LogKind::ScanDone
            },
            format!("{found_count} / {elapsed_ms} ms"),
        );
    });
}

/// Probe one address: if the port is open, try the ZKTeco handshake to confirm the device.
fn probe_host(
    config: &ScanConfig,
    ip: &str,
    port: u16,
    tx: &Sender<WorkerEvent>,
    stop: &AtomicBool,
    found: &AtomicUsize,
) {
    if stop.load(Ordering::SeqCst) {
        return;
    }
    let addr = match format!("{ip}:{port}").parse::<std::net::SocketAddr>() {
        Ok(addr) => addr,
        Err(_) => return,
    };
    let tcp_open = TcpStream::connect_timeout(&addr, config.probe_timeout).is_ok();
    if !tcp_open && !config.try_udp {
        return;
    }

    let device_config = DeviceConfig {
        ip: ip.to_string(),
        port,
        password: config.password,
        // TCP open: moderate wait. UDP branch: a real device replies within a few ms.
        timeout: if tcp_open {
            config.timeout.min(Duration::from_secs(5))
        } else {
            config.probe_timeout.max(Duration::from_millis(500))
        },
        force_udp: !tcp_open,
    };

    if !config.verify && tcp_open {
        found.fetch_add(1, Ordering::SeqCst);
        event::log(
            tx,
            LogLevel::Info,
            ip.to_string(),
            LogKind::PortOpen,
            port.to_string(),
        );
        let info = DeviceInfo {
            ip: ip.to_string(),
            port,
            online: true,
            last_seen: now_string(),
            ..Default::default()
        };
        let _ = tx.send(WorkerEvent::DeviceInfo(info));
        return;
    }

    match connect(&device_config) {
        Ok(mut zk) => {
            let mut info = read_info(&mut zk, &device_config, tx);
            let _ = zk.disconnect();
            info.online = true;
            info.last_seen = now_string();
            found.fetch_add(1, Ordering::SeqCst);
            event::log(
                tx,
                LogLevel::Info,
                ip.to_string(),
                LogKind::DeviceFound,
                format!(
                    "{} / {} / {}",
                    if info.udp { "UDP" } else { "TCP" },
                    info.name,
                    info.serial
                ),
            );
            let _ = tx.send(WorkerEvent::DeviceInfo(info));
        }
        Err(err) => {
            if tcp_open {
                event::log(
                    tx,
                    LogLevel::Warn,
                    ip.to_string(),
                    LogKind::HostNotZk,
                    format!("{ip}:{port} - {err}"),
                );
                let _ = tx.send(WorkerEvent::ScanHostOpen {
                    ip: ip.to_string(),
                    port,
                    detail: err.to_string(),
                });
            } else {
                event::log(
                    tx,
                    LogLevel::Trace,
                    ip.to_string(),
                    LogKind::UdpNoReply,
                    err.to_string(),
                );
            }
        }
    }
}
