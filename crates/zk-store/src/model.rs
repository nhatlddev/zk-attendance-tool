//! Plain data types exchanged with the store. These are also the JSON
//! shapes the API returns for stored data, so field names are part of
//! the wire contract; secrets (`password_hash`, token/key hashes) are
//! never serialized.

use serde::{Deserialize, Serialize};

/// Actor recorded in audit columns for writes with no human behind
/// them (background sync, live capture, startup, migrations).
pub const SYSTEM_ACTOR: &str = "system";

/// Authorization role of a user or API key.
///
/// `Viewer` is read-only (stored data, health); `Admin` additionally
/// manages users/API keys and runs device operations. The full matrix
/// is documented in `docs/architecture.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Admin,
    Viewer,
}

impl Role {
    /// Database/wire representation: `"admin"` or `"viewer"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Viewer => "viewer",
        }
    }

    /// Parse `"admin"` / `"viewer"` (case-insensitive).
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "admin" => Some(Self::Admin),
            "viewer" => Some(Self::Viewer),
            _ => None,
        }
    }

    /// Whether this role may perform admin-only operations.
    pub fn is_admin(self) -> bool {
        self == Self::Admin
    }
}

/// One login account.
#[derive(Debug, Clone, Serialize)]
pub struct User {
    pub id: i64,
    pub username: String,
    /// Argon2 PHC string. Never serialized.
    #[serde(skip)]
    pub password_hash: String,
    pub role: Role,
    pub created_at: String,
    pub modified_at: String,
    pub created_by: String,
    pub modified_by: String,
    pub disabled: bool,
}

/// A login session. Only the SHA-256 hash of the bearer token is stored.
#[derive(Debug, Clone)]
pub struct Session {
    pub token_hash: String,
    pub user_id: i64,
    pub expires_at: String,
    pub created_at: String,
    pub modified_at: String,
    pub created_by: String,
    pub modified_by: String,
}

/// An API key for integrations. Only the SHA-256 hash of the key is
/// stored; the plaintext is shown once at creation time by the API.
#[derive(Debug, Clone, Serialize)]
pub struct ApiKeyRecord {
    pub id: i64,
    pub name: String,
    /// SHA-256 hex of the full key. Never serialized.
    #[serde(skip)]
    pub key_hash: String,
    pub role: Role,
    pub created_at: String,
    pub modified_at: String,
    pub created_by: String,
    pub modified_by: String,
    pub last_used_at: Option<String>,
    pub revoked: bool,
}

/// Reachability of a known device, updated by probe/scan/live/sync.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceStatus {
    Unknown,
    Online,
    Offline,
}

impl DeviceStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Online => "online",
            Self::Offline => "offline",
        }
    }
    pub fn parse(raw: &str) -> Self {
        match raw {
            "online" => Self::Online,
            "offline" => Self::Offline,
            _ => Self::Unknown,
        }
    }
}

/// One recorded online/offline transition of a device.
#[derive(Debug, Clone, Serialize)]
pub struct DeviceStatusEvent {
    pub id: i64,
    pub device_ip: String,
    pub device_port: u16,
    pub status: DeviceStatus,
    pub ts: String,
    pub detail: String,
    pub created_at: String,
    pub modified_at: String,
    pub created_by: String,
    pub modified_by: String,
}

/// A device that has answered a probe or scan at least once.
#[derive(Debug, Clone, Serialize)]
pub struct StoredDevice {
    pub ip: String,
    pub port: u16,
    pub serial: Option<String>,
    pub name: Option<String>,
    /// Device platform/model string reported by the firmware.
    pub model: Option<String>,
    pub firmware: Option<String>,
    pub users_count: Option<u32>,
    pub records_count: Option<u32>,
    pub first_seen: String,
    pub last_seen: String,
    pub status: DeviceStatus,
    /// Last successful/attempted background or manual sync (UTC).
    pub last_sync_at: Option<String>,
    /// Last device-operation error, cleared on success.
    pub last_error: Option<String>,
    pub created_at: String,
    pub modified_at: String,
    pub created_by: String,
    pub modified_by: String,
}

/// Input for [`crate::Store::upsert_device`]: what a probe/scan learned
/// about one terminal. Empty strings/`None` mean "unknown" and do not
/// overwrite previously stored values.
#[derive(Debug, Clone, Default)]
pub struct DeviceUpsert {
    pub ip: String,
    pub port: u16,
    pub serial: Option<String>,
    pub name: Option<String>,
    pub model: Option<String>,
    pub firmware: Option<String>,
    pub users_count: Option<u32>,
    pub records_count: Option<u32>,
}

/// One employee as known on one device (`user_id_on_device` is the PIN
/// stored on the terminal; the same person may have different PINs on
/// different devices).
#[derive(Debug, Clone, Serialize)]
pub struct Employee {
    pub device_ip: String,
    pub device_port: u16,
    pub user_id_on_device: String,
    pub name: String,
    /// Raw firmware privilege code (0 = normal user).
    pub privilege: i64,
    pub created_at: String,
    pub modified_at: String,
    pub created_by: String,
    pub modified_by: String,
}

/// One persisted attendance punch.
#[derive(Debug, Clone, Serialize)]
pub struct StoredAttendance {
    pub device_ip: String,
    pub device_port: u16,
    pub user_id_on_device: String,
    /// Employee name joined from `employees`, when known.
    pub user_name: Option<String>,
    /// Punch time by the device clock, `YYYY-MM-DD HH:MM:SS`.
    pub timestamp: String,
    /// Raw firmware verification-method code.
    pub status: u8,
    /// Raw firmware in/out code.
    pub punch: u8,
    /// `"history"` (downloaded) or `"live"` (realtime capture).
    pub source: String,
    pub created_at: String,
    pub modified_at: String,
    pub created_by: String,
    pub modified_by: String,
}

/// Input row for [`crate::Store::insert_attendance`].
#[derive(Debug, Clone)]
pub struct AttendanceInsert {
    pub device_ip: String,
    pub device_port: u16,
    pub user_id_on_device: String,
    pub timestamp: String,
    pub status: u8,
    pub punch: u8,
    pub source: String,
}

/// Filters for [`crate::Store::list_attendance`]. `from`/`to` are
/// normalized `YYYY-MM-DD HH:MM:SS` bounds (inclusive); string
/// comparison is chronological for that format.
#[derive(Debug, Clone, Default)]
pub struct AttendanceFilter {
    pub from: Option<String>,
    pub to: Option<String>,
    pub device_ip: Option<String>,
    pub user_id_on_device: Option<String>,
    /// Free-text search over employee name and on-device user id
    /// (substring, case-insensitive for ASCII).
    pub search: Option<String>,
    pub limit: u32,
    pub offset: u32,
    /// When `true`, skip the `SELECT COUNT(*)` query and return `total = 0`.
    /// Useful for subsequent batches when a caller already knows the total.
    pub skip_total: bool,
}

/// One audit-log entry: who did what, when. `detail` must never contain
/// secrets (passwords, tokens, keys).
#[derive(Debug, Clone, Serialize)]
pub struct AuditEntry {
    pub id: i64,
    pub ts: String,
    pub actor: String,
    pub action: String,
    pub detail: String,
    pub created_at: String,
    pub modified_at: String,
    pub created_by: String,
    pub modified_by: String,
}

/// Aggregate counters for the dashboard overview. `today`/`month`
/// bounds are computed by the caller (device-clock local dates).
#[derive(Debug, Clone, Default, Serialize)]
pub struct OverviewStats {
    pub devices_total: i64,
    pub devices_online: i64,
    pub employees_total: i64,
    pub punches_today: i64,
    pub punches_this_month: i64,
}

/// One day of an employee's monthly summary: earliest punch
/// (check-in), latest punch (check-out) and punch count that day.
/// A single punch makes `first_punch == last_punch`. Dates are
/// device-clock dates; a punch after midnight belongs to the new
/// date, exactly as the device recorded it.
#[derive(Debug, Clone, Serialize)]
pub struct MonthlyDayRow {
    pub date: String,
    pub first_punch: String,
    pub last_punch: String,
    pub punch_count: i64,
}

/// One row of the monthly summary: one employee across ALL devices
/// (punches on different terminals merge), with per-day detail.
#[derive(Debug, Clone, Serialize)]
pub struct MonthlySummaryRow {
    pub user_id_on_device: String,
    pub user_name: Option<String>,
    pub punch_count: i64,
    pub days_present: i64,
    pub first_punch: String,
    pub last_punch: String,
    pub days: Vec<MonthlyDayRow>,
}

/// Assemble monthly rows from per-day aggregates ordered by
/// (user_id, date). Shared by both backends so semantics cannot drift.
pub fn assemble_monthly(
    daily: Vec<(String, Option<String>, MonthlyDayRow)>,
) -> Vec<MonthlySummaryRow> {
    let mut rows: Vec<MonthlySummaryRow> = Vec::new();
    for (user_id, user_name, day) in daily {
        match rows.last_mut() {
            Some(row) if row.user_id_on_device == user_id => {
                if row.user_name.is_none() {
                    row.user_name = user_name;
                }
                row.punch_count += day.punch_count;
                row.days_present += 1;
                if day.first_punch < row.first_punch {
                    row.first_punch = day.first_punch.clone();
                }
                if day.last_punch > row.last_punch {
                    row.last_punch = day.last_punch.clone();
                }
                row.days.push(day);
            }
            _ => rows.push(MonthlySummaryRow {
                user_id_on_device: user_id,
                user_name,
                punch_count: day.punch_count,
                days_present: 1,
                first_punch: day.first_punch.clone(),
                last_punch: day.last_punch.clone(),
                days: vec![day],
            }),
        }
    }
    rows.sort_by(|a, b| {
        a.user_name
            .as_deref()
            .unwrap_or("")
            .to_lowercase()
            .cmp(&b.user_name.as_deref().unwrap_or("").to_lowercase())
            .then_with(|| a.user_id_on_device.cmp(&b.user_id_on_device))
    });
    rows
}

/// Which database engine backs a [`crate::Store`]. Chosen at first-run
/// setup (or forced by environment); the repository API is identical.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackendKind {
    Sqlite,
    Postgres,
}

impl BackendKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgres",
        }
    }
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sqlite" => Some(Self::Sqlite),
            "postgres" | "postgresql" => Some(Self::Postgres),
            _ => None,
        }
    }
}
