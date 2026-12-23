//! Device use-cases behind the API endpoints.
//!
//! [`DeviceService`] owns input validation and business rules; device
//! access goes through the [`DeviceGateway`] port, so every use-case is
//! testable with a stub gateway and no HTTP involved. Successful
//! device operations also persist what they learned (devices,
//! employees, attendance records — deduplicated by `zk-store`) and
//! append an audit-log entry naming the actor.

use std::net::Ipv4Addr;
use std::sync::Arc;

use zk_core::model::{DeviceInfo, RecordSource};
use zk_core::net::{self, DEFAULT_PORT};
use zk_store::{AttendanceFilter, AttendanceInsert, DeviceStatus, DeviceUpsert, Store};

use super::dto::{
    AttendanceResponse, DeviceUserDto, HealthResponse, ProbeRequest, ProbeResponse, ScanResponse,
    StatusHistoryResponse, StoredAttendanceResponse, StoredDevicesResponse, SyncRequest,
};
use super::live::{LiveHub, LiveStreamEvent};
use super::sync::{SyncResponse, SyncService, SyncStatusResponse};
use super::webhook::{WebhookConfig, WebhookNotifier};
use crate::error::ApiError;
use crate::ports::DeviceGateway;

/// Largest range one synchronous scan request may cover. The `zk-core`
/// parser itself allows up to `net::MAX_HOSTS` (65 536), which is far too
/// slow to wait for inside a single HTTP request.
pub const MAX_SCAN_HOSTS: usize = 4_096;

/// Default/max page sizes for stored-attendance queries.
pub const DEFAULT_PAGE_LIMIT: u32 = 200;
pub const MAX_PAGE_LIMIT: u32 = 5_000;

/// The device use-cases: gateway port + store + configured defaults.
/// All methods are blocking; the http layer runs them via
/// `spawn_blocking`.
pub struct DeviceService {
    gateway: Arc<dyn DeviceGateway>,
    store: Arc<Store>,
    default_range: String,
    live: Arc<LiveHub>,
    sync: Arc<SyncService>,
}

/// Phase 2 runtime options (background sync + webhooks).
#[derive(Default)]
pub struct DeviceServiceOptions {
    pub sync_interval_secs: u64,
    pub webhook: Option<WebhookConfig>,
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
        ));
        let sync = Arc::new(SyncService::new(
            Arc::clone(&gateway),
            Arc::clone(&store),
            options.sync_interval_secs,
        ));
        Self {
            gateway,
            store,
            default_range,
            live,
            sync,
        }
    }

    /// Start background sync if configured (call inside tokio runtime).
    pub fn start_background(&self) {
        self.sync.start_background();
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

    pub fn sync_status(&self) -> Result<SyncStatusResponse, ApiError> {
        self.sync.status()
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
        let ip = parse_ip(&request.ip)?;
        let port = parse_port(request.port)?;
        let outcome = match self.gateway.probe(&ip, port) {
            Ok(outcome) => outcome,
            Err(err) => {
                let _ = self.store.set_device_status(
                    &ip,
                    port,
                    DeviceStatus::Offline,
                    &err.to_string(),
                );
                return Err(err.into());
            }
        };
        self.store.upsert_device(&device_upsert(&outcome.device))?;
        self.store.upsert_employees(&ip, port, &outcome.users)?;
        self.audit(
            actor,
            "probe",
            &format!("{ip}:{port} ({} users)", outcome.users.len()),
        );
        Ok(ProbeResponse {
            device: outcome.device,
            users: outcome
                .users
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
        let range = range.unwrap_or(&self.default_range);
        let port = match port {
            Some(raw) => parse_port_str(raw)?,
            None => DEFAULT_PORT,
        };
        let targets = net::parse_targets(range, port)
            .map_err(|err| ApiError::bad_request(err.to_string()))?;
        if targets.len() > MAX_SCAN_HOSTS {
            return Err(ApiError::bad_request(format!(
                "range covers {} hosts, limit is {MAX_SCAN_HOSTS}",
                targets.len()
            )));
        }
        let outcome = self.gateway.scan(targets)?;
        for device in &outcome.devices {
            self.store.upsert_device(&device_upsert(device))?;
        }
        self.audit(
            actor,
            "scan",
            &format!("{range} port {port}: {} found", outcome.found),
        );
        Ok(ScanResponse {
            range: range.to_string(),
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

        let outcome = match self.gateway.attendance(&ip, port) {
            Ok(outcome) => outcome,
            Err(err) => {
                let _ = self.store.set_device_status(
                    &ip,
                    port,
                    DeviceStatus::Offline,
                    &err.to_string(),
                );
                return Err(err.into());
            }
        };
        let _ =
            self.store
                .set_device_status(&ip, port, DeviceStatus::Online, "attendance download ok");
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
        let stored = self.store.insert_attendance(&inserts)?;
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

    /// Persisted attendance records, filtered and paged.
    #[allow(clippy::too_many_arguments)]
    pub fn stored_attendance(
        &self,
        from: Option<&str>,
        to: Option<&str>,
        ip: Option<&str>,
        user_id: Option<&str>,
        limit: Option<&str>,
        offset: Option<&str>,
    ) -> Result<StoredAttendanceResponse, ApiError> {
        let from = from.map(|raw| normalize_bound(raw, false)).transpose()?;
        let to = to.map(|raw| normalize_bound(raw, true)).transpose()?;
        if let (Some(from), Some(to)) = (&from, &to) {
            if from > to {
                return Err(ApiError::bad_request("from must not be after to"));
            }
        }
        let device_ip = ip.map(parse_ip).transpose()?;
        let limit = parse_page_value(limit, "limit", DEFAULT_PAGE_LIMIT)?;
        if limit == 0 || limit > MAX_PAGE_LIMIT {
            return Err(ApiError::bad_request(format!(
                "limit must be between 1 and {MAX_PAGE_LIMIT}"
            )));
        }
        let offset = parse_page_value(offset, "offset", 0)?;
        let (records, total) = self.store.list_attendance(&AttendanceFilter {
            from,
            to,
            device_ip,
            user_id_on_device: user_id.map(str::to_string),
            limit,
            offset,
        })?;
        Ok(StoredAttendanceResponse {
            total,
            count: records.len(),
            limit,
            offset,
            records,
        })
    }

    /// Best-effort audit append (see `AuthService::audit`).
    fn audit(&self, actor: &str, action: &str, detail: &str) {
        if let Err(err) = self.store.audit(actor, action, detail) {
            eprintln!("zk-api: audit log write failed ({action}): {err}");
        }
    }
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
    fn parse_ip_and_port_validate() {
        assert_eq!(parse_ip(" 192.168.1.201 ").unwrap(), "192.168.1.201");
        assert!(parse_ip("300.1.1.1").is_err());
        assert_eq!(parse_port(None).unwrap(), DEFAULT_PORT);
        assert!(parse_port(Some(0)).is_err());
        assert!(parse_port_str("99999").is_err());
    }
}
