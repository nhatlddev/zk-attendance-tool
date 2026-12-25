//! Application layer: use-cases and their DTOs.
//!
//! This layer validates input, applies business rules (scan cap, date
//! filtering, RBAC, login lockout) and calls the
//! [`crate::ports::DeviceGateway`] port plus the `zk-store` repository
//! API. It has no HTTP types and never opens a device session or
//! writes SQL itself.

pub mod auth;
pub mod daily;
pub mod dto;
pub mod export;
pub mod jobs;
pub mod live;
pub mod service;
pub mod setup;
pub mod sync;
pub mod user_id;
pub mod webhook;

pub use auth::{AuthService, Credentials, Principal, PrincipalKind};
pub use jobs::{JobDevice, JobRegistry, JobSnapshot};
pub use live::{LiveHub, LiveStreamEvent};
pub use service::{DeviceService, MAX_SCAN_HOSTS};
pub use setup::SetupService;
pub use sync::{SyncDeviceResult, SyncResponse, SyncService, SyncStatusResponse};
pub use webhook::{WebhookConfig, WebhookNotifier};
