//! Ports: interfaces the application layer depends on.
//!
//! Adapters in [`crate::infrastructure`] implement these traits; tests
//! substitute stubs. Nothing in this module knows about HTTP or about
//! how a device session is actually opened.

pub mod device_gateway;

pub use device_gateway::{
    AttendanceOutcome, DeviceGateway, GatewayError, LiveEvent, LiveSubscription, ProbeOutcome,
    ProgressReporter, ProgressUpdate, ScanOutcome,
};
