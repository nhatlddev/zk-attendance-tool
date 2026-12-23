//! HTTP interface layer: parsing, auth, routing, handlers, server.
//!
//! This layer translates between HTTP and the application use-cases; it
//! contains no business rules and no device access.

pub mod auth;
pub mod docs;
pub mod handlers;
pub mod query;
pub mod request;
pub mod response;
pub mod router;
pub mod server;

pub use request::Request;
pub use response::Response;
pub use router::HttpConfig;
