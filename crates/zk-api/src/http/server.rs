//! Axum/tokio server bootstrap: bind, announce, serve until Ctrl-C.

use std::net::SocketAddr;

use super::router::{build_router, AppState};
use crate::error::ApiError;

/// Bind `addr` and serve until the process is stopped (Ctrl-C).
/// Returns only on bind failure or a server error. Must be called
/// inside a tokio runtime (see `zk_api::run`).
pub async fn serve(addr: SocketAddr, state: AppState) -> Result<(), ApiError> {
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|source| ApiError::Bind { addr, source })?;
    println!(
        "zk-api {} listening on http://{addr}",
        env!("CARGO_PKG_VERSION")
    );
    if state.docs_enabled {
        println!("zk-api docs/test page: http://{addr}/docs");
    }
    state.devices.start_background();
    axum::serve(listener, build_router(state))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            println!("zk-api: shutting down");
        })
        .await
        .map_err(|err| ApiError::internal(format!("http server failed: {err}")))
}
