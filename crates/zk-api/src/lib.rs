//! `zk-api`: a small localhost HTTP/JSON API over `zk-core`.
//!
//! Attendance data is personnel data, so the server binds
//! `127.0.0.1:8787` by default. Set `ZK_API_BIND` to listen elsewhere; a
//! non-loopback bind is refused unless `ZK_API_TOKEN` is also set, in
//! which case every API request must carry that token in the
//! `X-Api-Key` header. An interactive docs/test page is embedded at
//! `/docs` (spec at `/openapi.json`; disable with `ZK_API_DOCS=off`).
//! See [`config`] for all environment variables and
//! `docs/architecture.md` in the repository for the layer map.
//!
//! Layering (dependencies point inward):
//!
//! ```text
//! http ──▶ application ──▶ ports ◀── infrastructure ──▶ zk-core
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

pub use application::DeviceService;
pub use config::ApiConfig;
pub use error::ApiError;
pub use infrastructure::ZkCoreGateway;
pub use ports::DeviceGateway;

/// Composition root: wire the real gateway into the service and serve.
///
/// Blocks until the process is stopped; returns only on bind failure.
pub fn run(config: ApiConfig) -> Result<(), ApiError> {
    let settings = Settings {
        password: config.device_password,
        range: config.default_range.clone(),
        ..Settings::default()
    };
    let service = Arc::new(DeviceService::new(
        ZkCoreGateway::new(settings),
        config.default_range.clone(),
    ));
    http::server::serve(
        config.bind,
        http::HttpConfig {
            token: config.token,
            docs_enabled: config.docs_enabled,
        },
        service,
    )
}
