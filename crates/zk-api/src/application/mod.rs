//! Application layer: use-cases and their DTOs.
//!
//! This layer validates input, applies business rules (scan cap, date
//! filtering) and calls the [`crate::ports::DeviceGateway`] port. It has
//! no HTTP types and never opens a device session itself.

pub mod dto;
pub mod service;

pub use service::{DeviceService, MAX_SCAN_HOSTS};
