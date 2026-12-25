//! Request/response DTOs of the API v1 contract.
//!
//! Field names here are the wire format; changing them is a breaking API
//! change. Device and record payloads reuse the `zk-core` model types,
//! which already define the JSON shape clients consume; stored-data
//! payloads reuse the `zk-store` model types for the same reason.

use serde::{Deserialize, Serialize};
use zk_core::model::{AttendanceRecord, DeviceInfo};
use zk_store::{
    ApiKeyRecord, AuditEntry, DeviceStatusEvent, Employee, MonthlySummaryRow, OverviewStats, Role,
    StoredAttendance, StoredDevice, User,
};

/// `GET /health` response.
#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub version: &'static str,
}

/// `POST /api/v1/devices/probe` request body.
#[derive(Debug, Deserialize)]
pub struct ProbeRequest {
    pub ip: String,
    pub port: Option<u16>,
}

/// One user stored on a device.
#[derive(Debug, Serialize)]
pub struct DeviceUserDto {
    pub user_id: String,
    pub name: String,
}

/// `POST /api/v1/devices/probe` response.
#[derive(Debug, Serialize)]
pub struct ProbeResponse {
    pub device: DeviceInfo,
    pub users: Vec<DeviceUserDto>,
}

/// `GET /api/v1/devices` response.
#[derive(Debug, Serialize)]
pub struct ScanResponse {
    pub range: String,
    pub found: usize,
    pub elapsed_ms: u128,
    pub stopped: bool,
    pub devices: Vec<DeviceInfo>,
}

/// `GET /api/v1/attendance` response.
#[derive(Debug, Serialize)]
pub struct AttendanceResponse {
    /// IP of the device the records came from.
    pub device: String,
    pub port: u16,
    /// Number of records after date filtering.
    pub count: usize,
    pub truncated: bool,
    pub records: Vec<AttendanceRecord>,
}

// ---- auth & account management ----

/// `POST /api/v1/auth/login` and `POST /api/v1/auth/setup` body.
#[derive(Debug, Deserialize)]
pub struct CredentialsRequest {
    pub username: String,
    pub password: String,
}

/// Database choice summary (never carries credentials).
#[derive(Debug, Serialize)]
pub struct DatabaseInfoDto {
    pub backend: zk_store::BackendKind,
    pub source: crate::config::DatabaseSource,
    /// True when the environment forces the database; the wizard
    /// shows it preselected and cannot change it.
    pub locked: bool,
}

/// `GET /api/v1/auth/setup-status` response: whether the first-run
/// setup wizard should be shown (no account exists yet), plus the
/// current database choice for the wizard's database step.
#[derive(Debug, Serialize)]
pub struct SetupStatusResponse {
    pub needs_setup: bool,
    pub database: DatabaseInfoDto,
}

/// Wizard database choice: `POST /api/v1/setup/database[/test]` body.
/// SQLite uses `path` (optional); PostgreSQL uses the connection
/// fields. The password is never echoed back or logged.
#[derive(Debug, Deserialize)]
pub struct DatabaseChoiceRequest {
    pub backend: String,
    pub path: Option<String>,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub database: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub sslmode: Option<String>,
}

/// `POST /api/v1/setup/database[/test]` response.
#[derive(Debug, Serialize)]
pub struct SetupDatabaseResponse {
    pub status: &'static str,
    pub backend: zk_store::BackendKind,
    /// False when the selected database already has accounts (the
    /// wizard then sends the user to login).
    pub needs_setup: bool,
    /// Credential-free description, e.g. `postgres host:5432/db`.
    pub describe: String,
}

/// `GET /api/v1/admin/system` response (admin only).
#[derive(Debug, Serialize)]
pub struct SystemInfoResponse {
    pub version: &'static str,
    pub database_backend: zk_store::BackendKind,
    pub database_source: crate::config::DatabaseSource,
    pub schema_version: i64,
}

/// Public view of one login account (never carries the password hash).
#[derive(Debug, Serialize)]
pub struct AccountDto {
    pub id: i64,
    pub username: String,
    pub role: Role,
    pub created_at: String,
    pub modified_at: String,
    pub created_by: String,
    pub modified_by: String,
    pub disabled: bool,
}

impl From<&User> for AccountDto {
    fn from(user: &User) -> Self {
        Self {
            id: user.id,
            username: user.username.clone(),
            role: user.role,
            created_at: user.created_at.clone(),
            modified_at: user.modified_at.clone(),
            created_by: user.created_by.clone(),
            modified_by: user.modified_by.clone(),
            disabled: user.disabled,
        }
    }
}

/// `POST /api/v1/auth/login` / `setup` response. The token is also set
/// as an `HttpOnly` session cookie for browser clients.
#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub user: AccountDto,
}

/// `GET /api/v1/auth/me` response: who the presented credentials are.
/// `user` is present only for session logins (not API keys / legacy
/// token / anonymous localhost mode).
#[derive(Debug, Serialize)]
pub struct MeResponse {
    pub actor: String,
    pub role: Role,
    pub user: Option<AccountDto>,
}

/// `POST /api/v1/users` body. `role` defaults to `viewer`.
#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    pub role: Option<String>,
}

/// `GET /api/v1/users` response.
#[derive(Debug, Serialize)]
pub struct UsersResponse {
    pub users: Vec<AccountDto>,
}

/// Public view of one API key (never carries the key hash).
#[derive(Debug, Serialize)]
pub struct ApiKeyDto {
    pub id: i64,
    pub name: String,
    pub role: Role,
    pub created_at: String,
    pub modified_at: String,
    pub created_by: String,
    pub modified_by: String,
    pub last_used_at: Option<String>,
    pub revoked: bool,
}

impl From<&ApiKeyRecord> for ApiKeyDto {
    fn from(key: &ApiKeyRecord) -> Self {
        Self {
            id: key.id,
            name: key.name.clone(),
            role: key.role,
            created_at: key.created_at.clone(),
            modified_at: key.modified_at.clone(),
            created_by: key.created_by.clone(),
            modified_by: key.modified_by.clone(),
            last_used_at: key.last_used_at.clone(),
            revoked: key.revoked,
        }
    }
}

/// `POST /api/v1/api-keys` body. `role` defaults to `viewer`.
#[derive(Debug, Deserialize)]
pub struct CreateApiKeyRequest {
    pub name: String,
    pub role: Option<String>,
}

/// `POST /api/v1/api-keys` response: the plaintext `key` is shown
/// exactly once, here; only its hash is stored.
#[derive(Debug, Serialize)]
pub struct CreateApiKeyResponse {
    #[serde(flatten)]
    pub api_key: ApiKeyDto,
    pub key: String,
}

/// `GET /api/v1/api-keys` response.
#[derive(Debug, Serialize)]
pub struct ApiKeysResponse {
    pub api_keys: Vec<ApiKeyDto>,
}

/// Simple acknowledgement body (`{"status": "ok"}`).
#[derive(Debug, Serialize)]
pub struct StatusResponse {
    pub status: &'static str,
}

/// `POST /api/v1/admin/restore` response: schema version of the
/// database now in place (after upgrading an older backup).
#[derive(Debug, Serialize)]
pub struct RestoreResponse {
    pub status: &'static str,
    pub schema_version: i64,
}

// ---- stored data ----

/// `GET /api/v1/live/auto` response.
#[derive(Debug, Serialize)]
pub struct AutoLiveStatusResponse {
    pub enabled: bool,
    pub active_captures: usize,
    pub locked: bool,
    pub source: crate::config::DatabaseSource,
}

/// `PUT /api/v1/live/auto` body.
#[derive(Debug, Deserialize)]
pub struct SetAutoLiveRequest {
    pub enabled: bool,
}

/// `GET /api/v1/stored/devices` response.
#[derive(Debug, Serialize)]
pub struct StoredDevicesResponse {
    pub count: usize,
    pub devices: Vec<StoredDevice>,
}

/// `GET /api/v1/reports/daily` response (one page plus total).
#[derive(Debug, Serialize)]
pub struct DailyReportResponse {
    pub from: String,
    pub to: String,
    pub total: i64,
    pub count: usize,
    pub limit: u32,
    pub offset: u32,
    pub rows: Vec<super::daily::DailyAttendanceRow>,
}

/// `GET /api/v1/stored/attendance` response (one page plus total).
#[derive(Debug, Serialize)]
pub struct StoredAttendanceResponse {
    /// Total rows matching the filters.
    pub total: i64,
    /// Rows in this page.
    pub count: usize,
    pub limit: u32,
    pub offset: u32,
    pub records: Vec<StoredAttendance>,
}

/// `GET /api/v1/audit-log` response (one page plus total).
#[derive(Debug, Serialize)]
pub struct AuditLogResponse {
    pub total: i64,
    pub count: usize,
    pub entries: Vec<AuditEntry>,
}

/// `POST /api/v1/devices/sync` body; both fields optional (omit `ip`
/// to sync every known device).
#[derive(Debug, Default, Deserialize)]
pub struct SyncRequest {
    pub ip: Option<String>,
    pub port: Option<u16>,
}

/// `POST /api/v1/devices/backfill` body: one device whose entire
/// attendance history is downloaded and persisted, ignoring the
/// `ZK_SYNC_DAYS` sync window.
#[derive(Debug, Deserialize)]
pub struct BackfillRequest {
    pub ip: String,
    pub port: Option<u16>,
}

/// `GET /api/v1/stored/devices/{ip}/status-history` response.
#[derive(Debug, Serialize)]
pub struct StatusHistoryResponse {
    pub device: String,
    pub port: u16,
    pub total: i64,
    pub count: usize,
    pub limit: u32,
    pub offset: u32,
    pub events: Vec<DeviceStatusEvent>,
}

// ---- dashboard / reports (Phase 3) ----

/// `GET /api/v1/stats/overview` response: counters plus the most
/// recent punches and every known device (dashboard home view).
#[derive(Debug, Serialize)]
pub struct OverviewResponse {
    #[serde(flatten)]
    pub stats: OverviewStats,
    pub recent_punches: Vec<StoredAttendance>,
    pub devices: Vec<StoredDevice>,
}

/// `GET /api/v1/stored/employees` response (one page plus total).
#[derive(Debug, Serialize)]
pub struct EmployeesResponse {
    pub total: i64,
    pub count: usize,
    pub limit: u32,
    pub offset: u32,
    pub employees: Vec<Employee>,
}

/// `GET /api/v1/reports/monthly?month=YYYY-MM` response.
#[derive(Debug, Serialize)]
pub struct MonthlyReportResponse {
    pub month: String,
    pub count: usize,
    pub rows: Vec<MonthlySummaryRow>,
}
