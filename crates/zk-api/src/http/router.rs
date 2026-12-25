//! Axum router construction and shared application state.
//!
//! Every known path is registered with `any(...)` and the handler
//! checks the method itself, which preserves the pre-axum contract
//! exactly: authentication runs before the method check (401 beats
//! 405), wrong methods return `405 {"error": …}` with an `Allow`
//! header, and unknown paths return `404 {"error": "unknown path: …"}`.
//!
//! `/` (dashboard), `/docs` and `/openapi.json` are public: they
//! contain no data, and the docs page must load before the user can
//! enter credentials. `POST /api/v1/auth/login`,
//! `POST /api/v1/auth/setup` and `GET /api/v1/auth/setup-status` are
//! public by necessity (setup only works
//! once, before any account exists). Everything else requires
//! credentials once setup is complete; see
//! [`crate::application::auth`]. With docs disabled
//! (`ZK_API_DOCS=off`) the docs paths are plain 404s.

use std::sync::Arc;

use axum::extract::DefaultBodyLimit;
use axum::routing::any;
use axum::Router;

use super::handlers;
use super::timezone::timezone_middleware;
use crate::application::{AuthService, DeviceService, SetupService};

/// Shared state handed to every handler.
#[derive(Clone)]
pub struct AppState {
    pub devices: Arc<DeviceService>,
    pub auth: Arc<AuthService>,
    pub setup: Arc<SetupService>,
    /// Serve `/docs` + `/openapi.json`. The dashboard at `/` is
    /// always served regardless of this flag.
    pub docs_enabled: bool,
}

/// Refuse request bodies larger than this (API payloads are tiny).
const MAX_BODY_BYTES: usize = 1024 * 1024;

/// Restore uploads a whole database file, so that one route gets a
/// far larger cap. The route-level `DefaultBodyLimit` layer sits
/// inside the router-wide one below and overrides its extension for
/// that route only; every other route keeps `MAX_BODY_BYTES`.
const MAX_RESTORE_BYTES: usize = 256 * 1024 * 1024;

/// Build the full HTTP router. Pure construction, no socket I/O, so
/// integration tests drive it with `tower::ServiceExt::oneshot`.
pub fn build_router(state: AppState) -> Router {
    Router::new()
        // Public documentation routes.
        .route("/", any(handlers::root))
        .route("/docs", any(handlers::docs_page))
        .route("/openapi.json", any(handlers::openapi_spec))
        .route("/assets/{*path}", any(handlers::web_asset))
        // Public auth entry points.
        .route("/api/v1/auth/setup-status", any(handlers::setup_status))
        .route(
            "/api/v1/setup/database/test",
            any(handlers::setup_database_test),
        )
        .route("/api/v1/setup/database", any(handlers::setup_database))
        .route("/api/v1/auth/setup", any(handlers::setup))
        .route("/api/v1/auth/login", any(handlers::login))
        // Authenticated endpoints (role rules live in the handlers).
        .route("/health", any(handlers::health))
        .route("/api/v1/auth/logout", any(handlers::logout))
        .route("/api/v1/auth/me", any(handlers::me))
        .route("/api/v1/devices/probe", any(handlers::probe))
        .route("/api/v1/devices", any(handlers::devices))
        .route("/api/v1/attendance", any(handlers::attendance))
        .route("/api/v1/stored/devices", any(handlers::stored_devices))
        .route(
            "/api/v1/stored/attendance",
            any(handlers::stored_attendance),
        )
        .route("/api/v1/users", any(handlers::users))
        .route("/api/v1/users/{id}", any(handlers::user_by_id))
        .route("/api/v1/api-keys", any(handlers::api_keys))
        .route("/api/v1/api-keys/{id}", any(handlers::api_key_by_id))
        .route("/api/v1/audit-log", any(handlers::audit_log))
        .route("/api/v1/live", any(handlers::live))
        .route("/api/v1/live/auto", any(handlers::auto_live))
        .route("/api/v1/devices/sync", any(handlers::sync_devices))
        .route("/api/v1/devices/backfill", any(handlers::backfill_device))
        .route("/api/v1/devices/sync/status", any(handlers::sync_status))
        .route("/api/v1/jobs", any(handlers::jobs))
        .route("/api/v1/jobs/{id}", any(handlers::job_by_id))
        .route("/api/v1/jobs/probe", any(handlers::start_probe_job))
        .route("/api/v1/jobs/scan", any(handlers::start_scan_job))
        .route("/api/v1/jobs/sync", any(handlers::start_sync_job))
        .route("/api/v1/jobs/backfill", any(handlers::start_backfill_job))
        .route(
            "/api/v1/jobs/attendance",
            any(handlers::start_attendance_job),
        )
        .route(
            "/api/v1/stored/devices/{ip}/status-history",
            any(handlers::status_history),
        )
        .route("/api/v1/stats/overview", any(handlers::stats_overview))
        .route("/api/v1/stored/employees", any(handlers::stored_employees))
        .route("/api/v1/reports/daily", any(handlers::daily_report))
        .route("/api/v1/reports/monthly", any(handlers::monthly_report))
        .route(
            "/api/v1/export/attendance.csv",
            any(handlers::export_attendance),
        )
        .route(
            "/api/v1/export/attendance.xlsx",
            any(handlers::export_attendance),
        )
        .route("/api/v1/admin/system", any(handlers::system_info))
        .route("/api/v1/admin/backup", any(handlers::backup))
        .route(
            "/api/v1/admin/restore",
            any(handlers::restore).layer(DefaultBodyLimit::max(MAX_RESTORE_BYTES)),
        )
        .fallback(handlers::unknown_path)
        .layer(axum::middleware::from_fn(timezone_middleware))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(state)
}
