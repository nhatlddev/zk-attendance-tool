//! `zk-api`: the HTTP/JSON API server of zk-attendance-tool.
//!
//! An axum/tokio server over `zk-core` device access, with SQLite
//! persistence (`zk-store`), username/password login with roles
//! (admin/viewer), API keys, an audit log, realtime SSE trace, the
//! embedded multilingual dashboard at `/`, and the docs/test page at
//! `/docs` (spec at `/openapi.json`; disable docs with
//! `ZK_API_DOCS=off` — the dashboard always stays on).
//!
//! Attendance data is personnel data, so the server binds
//! `127.0.0.1:8787` by default and refuses a non-loopback bind until
//! authentication is in force (legacy `ZK_API_TOKEN` set, or at least
//! one user account exists). First run: either set
//! `ZK_ADMIN_USERNAME`/`ZK_ADMIN_PASSWORD`, or start on loopback and
//! `POST /api/v1/auth/setup` once. See [`config`] for all environment
//! variables and `docs/architecture.md` for the layer map and the
//! role matrix.
//!
//! Layering (dependencies point inward):
//!
//! ```text
//! http (axum) ──▶ application ──▶ ports ◀── infrastructure ──▶ zk-core
//!                    │
//!                    └──────────▶ zk-store (SQLite repository API)
//!            config / error are cross-cutting leaves
//! ```

#![forbid(unsafe_code)]

pub mod application;
pub mod config;
pub mod error;
pub mod http;
pub mod infrastructure;
pub mod ports;

use std::sync::Arc;

use zk_core::model::Settings;
use zk_store::Store;

pub use application::{
    AuthService, DeviceService, LiveHub, SetupService, SyncService, WebhookNotifier,
};
pub use config::ApiConfig;
pub use error::ApiError;
pub use http::{build_router, AppState};
pub use infrastructure::ZkCoreGateway;
pub use ports::DeviceGateway;

/// Composition root: open the store, bootstrap the first admin if
/// configured, validate the bind address, wire the services and serve.
///
/// Blocks until the process is stopped; returns on startup failure.
pub fn run(config: ApiConfig) -> Result<(), ApiError> {
    let store = Arc::new(
        match &config.database.choice {
            config::DatabaseChoice::Sqlite { path } => Store::open(path),
            config::DatabaseChoice::Postgres { url } => Store::open_postgres(url),
        }
        .map_err(ApiError::from)?,
    );
    println!(
        "zk-api: database {} (source: {})",
        store.describe(),
        config.database.source.as_str()
    );
    let setup = Arc::new(SetupService::new(
        Arc::clone(&store),
        config.database.clone(),
    ));
    let auth = Arc::new(AuthService::new(Arc::clone(&store), config.token.clone()));

    if let (Some(username), Some(password)) = (&config.admin_username, &config.admin_password) {
        if auth.bootstrap_admin(username, password)? {
            println!("zk-api: created bootstrap admin account '{username}'");
        }
    }
    config.validate_bind(auth.has_users()?)?;
    if !auth.has_users()? && config.token.is_none() {
        println!(
            "zk-api: no accounts yet — create the first admin with \
             POST /api/v1/auth/setup (loopback only until then)"
        );
    }
    // Housekeeping: expired sessions never authenticate again.
    let _ = store.delete_expired_sessions(&zk_store::now_utc());

    let settings = Settings {
        password: config.device_password,
        range: config.default_range.clone(),
        ..Settings::default()
    };
    if config.webhook.is_some() {
        println!("zk-api: punch webhooks enabled");
    }
    if config.auto_live {
        println!("zk-api: background live capture enabled");
    }
    let devices = Arc::new(DeviceService::with_options(
        Arc::new(ZkCoreGateway::new(settings)),
        store,
        config.default_range.clone(),
        application::service::DeviceServiceOptions {
            sync_interval_secs: config.sync_interval_secs,
            sync_days: config.sync_days,
            webhook: config.webhook.clone(),
            user_id_width: config.user_id_width,
            auto_live: config.auto_live,
            auto_live_source: config.auto_live_source,
            config_path: Some(config.database.config_path.clone()),
        },
    ));
    let state = AppState {
        devices,
        auth,
        setup,
        docs_enabled: config.docs_enabled,
    };

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|err| ApiError::internal(format!("cannot start tokio runtime: {err}")))?;
    runtime.block_on(http::server::serve(config.bind, state))
}
