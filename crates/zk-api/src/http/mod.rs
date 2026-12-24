//! HTTP interface layer (axum): routing, handlers, credential
//! extraction, embedded docs, server bootstrap.
//!
//! This layer translates between HTTP and the application use-cases; it
//! contains no business rules, no device access and no SQL. Blocking
//! work (device sessions, Argon2, SQLite) runs via
//! `tokio::task::spawn_blocking`.

pub mod auth;
pub mod docs;
pub mod handlers;
pub mod query;
pub mod response;
pub mod router;
pub mod server;
pub mod timezone;

pub use response::Response;
pub use router::{build_router, AppState};
