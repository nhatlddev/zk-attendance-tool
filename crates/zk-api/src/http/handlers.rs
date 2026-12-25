//! Thin endpoint handlers: extract HTTP input, authenticate, check the
//! role, call the application service, map the result onto a
//! [`Response`]. Validation and business rules live in the application
//! layer, not here.
//!
//! Role matrix (enforced here, documented in `docs/architecture.md`):
//!
//! | Endpoint group                                   | Viewer | Admin |
//! |--------------------------------------------------|--------|-------|
//! | `GET /health`, `GET /api/v1/auth/me`, logout     |   ✓    |   ✓   |
//! | `GET /api/v1/stored/*`, stats, reports, export   |   ✓    |   ✓   |
//! | probe / scan / attendance download (device ops)  |   ✗    |   ✓   |
//! | users, API keys, audit log (management)          |   ✗    |   ✓   |
//! | database backup / restore                        |   ✗    |   ✓   |
//!
//! Blocking work (device sessions, Argon2 password hashing, and
//! *every* store access) runs on `spawn_blocking`. This is a
//! correctness rule, not just performance: the sync PostgreSQL
//! client internally `block_on`s its own runtime, so calling (or
//! dropping a pooled client) on a tokio worker thread panics with
//! "Cannot start a runtime from within a runtime". SQLite never
//! exposed this; PostgreSQL does. No handler may touch a service
//! that reaches the store outside [`blocking`].

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, Method, Uri};
use serde::de::DeserializeOwned;

use super::auth::{cleared_session_cookie, extract_credentials, session_cookie};
use super::docs;
use super::query::{param, parse_query};
use super::response::Response;
use super::router::AppState;
use super::timezone::ClientTimezone;
use crate::application::dto::{
    BackfillRequest, CreateApiKeyRequest, CreateUserRequest, CredentialsRequest,
    DatabaseChoiceRequest, ProbeRequest, SetAutoLiveRequest, StatusResponse, SyncRequest,
};
use crate::application::Principal;
use crate::error::ApiError;

/// Authenticate the request; 401 when credentials are missing/invalid.
/// Runs on a blocking thread: session/API-key lookup hits the store
/// on (almost) every request.
async fn authenticate(state: &AppState, headers: &HeaderMap) -> Result<Principal, ApiError> {
    let auth = Arc::clone(&state.auth);
    let credentials = extract_credentials(headers);
    blocking(move || auth.authenticate(&credentials)).await
}

/// Authenticate and require the admin role (403 for viewers).
async fn authenticate_admin(state: &AppState, headers: &HeaderMap) -> Result<Principal, ApiError> {
    let principal = authenticate(state, headers).await?;
    principal.require_admin()?;
    Ok(principal)
}

fn require_method(method: &Method, allowed: &'static str) -> Result<(), ApiError> {
    if method.as_str() == allowed {
        Ok(())
    } else {
        Err(ApiError::MethodNotAllowed(allowed))
    }
}

/// Parse a JSON request body with the pre-axum error wording.
fn parse_body<T: DeserializeOwned>(body: &Bytes) -> Result<T, ApiError> {
    serde_json::from_slice(body)
        .map_err(|err| ApiError::bad_request(format!("invalid JSON body: {err}")))
}

/// Run a blocking use-case off the async runtime.
async fn blocking<T, F>(work: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, ApiError> + Send + 'static,
{
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|err| ApiError::internal(format!("background task failed: {err}")))?
}

/// Map a use-case result onto a response, rendering errors uniformly.
fn render(result: Result<Response, ApiError>) -> Response {
    result.unwrap_or_else(|err| Response::from_error(&err))
}

// ---- public docs routes ----

/// `GET /` — the embedded dashboard. Always on (it is the product
/// UI); `ZK_API_DOCS=off` only disables `/docs` + `/openapi.json`.
pub async fn root(method: Method) -> Response {
    render(
        async {
            require_method(&method, "GET")?;
            Ok(docs::spa_index())
        }
        .await,
    )
}

pub async fn docs_page(State(state): State<AppState>, method: Method) -> Response {
    render(docs_route(&state, &method, "/docs", docs::spa_index))
}

pub async fn openapi_spec(State(state): State<AppState>, method: Method) -> Response {
    render(docs_route(
        &state,
        &method,
        "/openapi.json",
        docs::openapi_spec,
    ))
}

/// Docs routes are 404 when disabled, 405 on the wrong method.
fn docs_route(
    state: &AppState,
    method: &Method,
    path: &str,
    serve: impl FnOnce() -> Response,
) -> Result<Response, ApiError> {
    if !state.docs_enabled {
        return Err(ApiError::NotFound(path.to_string()));
    }
    require_method(method, "GET")?;
    Ok(serve())
}

// ---- auth entry points ----

/// Public: tells the SPA whether to show the first-run setup wizard
/// instead of the login form. Reveals only "no account exists yet",
/// which the one-time setup endpoint already implies.
pub async fn setup_status(State(state): State<AppState>, method: Method) -> Response {
    render(
        async {
            require_method(&method, "GET")?;
            let setup = Arc::clone(&state.setup);
            let result = blocking(move || setup.status()).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

/// `POST /api/v1/setup/database/test` — wizard connection test.
/// Public only while setup is incomplete; the service locks it
/// afterwards (and when the environment forces the database).
pub async fn setup_database_test(
    State(state): State<AppState>,
    method: Method,
    body: Bytes,
) -> Response {
    render(
        async {
            require_method(&method, "POST")?;
            let request: DatabaseChoiceRequest = parse_body(&body)?;
            let setup = Arc::clone(&state.setup);
            let result = blocking(move || setup.test_database(&request)).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

/// `POST /api/v1/setup/database` — wizard database selection:
/// switches the live store and persists the choice to the config
/// file. Locked once an account exists (see application::setup).
pub async fn setup_database(
    State(state): State<AppState>,
    method: Method,
    body: Bytes,
) -> Response {
    render(
        async {
            require_method(&method, "POST")?;
            let request: DatabaseChoiceRequest = parse_body(&body)?;
            let setup = Arc::clone(&state.setup);
            let result = blocking(move || setup.select_database(&request)).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

/// `GET /api/v1/admin/system` — backend kind/source + versions for
/// the dashboard Admin panel (admin only, no credentials).
pub async fn system_info(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    render(
        async {
            authenticate_admin(&state, &headers).await?;
            require_method(&method, "GET")?;
            let setup = Arc::clone(&state.setup);
            let result = blocking(move || setup.system_info()).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

pub async fn setup(State(state): State<AppState>, method: Method, body: Bytes) -> Response {
    render(
        async {
            require_method(&method, "POST")?;
            let request: CredentialsRequest = parse_body(&body)?;
            let auth = Arc::clone(&state.auth);
            let outcome =
                blocking(move || auth.setup(&request.username, &request.password)).await?;
            Ok(login_response(outcome, true))
        }
        .await,
    )
}

pub async fn login(State(state): State<AppState>, method: Method, body: Bytes) -> Response {
    render(
        async {
            require_method(&method, "POST")?;
            let request: CredentialsRequest = parse_body(&body)?;
            let auth = Arc::clone(&state.auth);
            let outcome =
                blocking(move || auth.login(&request.username, &request.password)).await?;
            Ok(login_response(outcome, false))
        }
        .await,
    )
}

/// Login/setup payload plus the browser session cookie.
fn login_response(outcome: crate::application::auth::LoginOutcome, created: bool) -> Response {
    let cookie = session_cookie(&outcome.token);
    let response = if created {
        Response::created(outcome.into_response())
    } else {
        Response::ok(outcome.into_response())
    };
    response.with_header("Set-Cookie", &cookie)
}

pub async fn logout(State(state): State<AppState>, method: Method, headers: HeaderMap) -> Response {
    render(
        async {
            let principal = authenticate(&state, &headers).await?;
            require_method(&method, "POST")?;
            let credentials = extract_credentials(&headers);
            let auth = Arc::clone(&state.auth);
            blocking(move || auth.logout(&principal, &credentials)).await?;
            Ok(Response::ok(StatusResponse { status: "ok" })
                .with_header("Set-Cookie", &cleared_session_cookie()))
        }
        .await,
    )
}

pub async fn me(State(state): State<AppState>, method: Method, headers: HeaderMap) -> Response {
    render(
        async {
            let principal = authenticate(&state, &headers).await?;
            require_method(&method, "GET")?;
            Ok(Response::ok(state.auth.me(&principal)))
        }
        .await,
    )
}

// ---- device operations (admin) ----

pub async fn health(State(state): State<AppState>, method: Method, headers: HeaderMap) -> Response {
    render(
        async {
            authenticate(&state, &headers).await?;
            require_method(&method, "GET")?;
            Ok(Response::ok(state.devices.health()))
        }
        .await,
    )
}

pub async fn probe(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "POST")?;
            let request: ProbeRequest = parse_body(&body)?;
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let result = blocking(move || devices.probe(&actor, request)).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

pub async fn devices(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "GET")?;
            let params = parse_query(query.as_deref().unwrap_or_default())?;
            let range = param(&params, "range").map(str::to_string);
            let port = param(&params, "port").map(str::to_string);
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let result =
                blocking(move || devices.scan(&actor, range.as_deref(), port.as_deref())).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

pub async fn attendance(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "GET")?;
            let params = parse_query(query.as_deref().unwrap_or_default())?;
            let ip = param(&params, "ip").map(str::to_string);
            let port = param(&params, "port").map(str::to_string);
            let from = param(&params, "from").map(str::to_string);
            let to = param(&params, "to").map(str::to_string);
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let result = blocking(move || {
                devices.attendance(
                    &actor,
                    ip.as_deref(),
                    port.as_deref(),
                    from.as_deref(),
                    to.as_deref(),
                )
            })
            .await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

// ---- stored data (viewer and up) ----

pub async fn stored_devices(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    render(
        async {
            authenticate(&state, &headers).await?;
            require_method(&method, "GET")?;
            let devices = Arc::clone(&state.devices);
            let result = blocking(move || devices.stored_devices()).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

pub async fn stored_attendance(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    render(
        async {
            authenticate(&state, &headers).await?;
            require_method(&method, "GET")?;
            let params = parse_query(query.as_deref().unwrap_or_default())?;
            let owned: Vec<Option<String>> = [
                "from",
                "to",
                "ip",
                "user_id",
                "search",
                "limit",
                "offset",
                "skip_total",
            ]
            .iter()
            .map(|name| param(&params, name).map(str::to_string))
            .collect();
            let skip_total = matches!(owned[7].as_deref(), Some("true" | "1"));
            let devices = Arc::clone(&state.devices);
            let result = blocking(move || {
                devices.stored_attendance(
                    owned[0].as_deref(),
                    owned[1].as_deref(),
                    owned[2].as_deref(),
                    owned[3].as_deref(),
                    owned[4].as_deref(),
                    owned[5].as_deref(),
                    owned[6].as_deref(),
                    skip_total,
                )
            })
            .await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

// ---- management (admin) ----

pub async fn users(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            match method.as_str() {
                "GET" => {
                    let auth = Arc::clone(&state.auth);
                    let result = blocking(move || auth.list_users()).await?;
                    Ok(Response::ok(result))
                }
                "POST" => {
                    let request: CreateUserRequest = parse_body(&body)?;
                    let auth = Arc::clone(&state.auth);
                    let actor = principal.actor.clone();
                    let created = blocking(move || {
                        auth.create_user(
                            &actor,
                            &request.username,
                            &request.password,
                            request.role.as_deref(),
                        )
                    })
                    .await?;
                    Ok(Response::created(created))
                }
                _ => Err(ApiError::MethodNotAllowed("GET, POST")),
            }
        }
        .await,
    )
}

pub async fn user_by_id(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "DELETE")?;
            let id = parse_id(&id, "user")?;
            let auth = Arc::clone(&state.auth);
            blocking(move || auth.delete_user(&principal, id)).await?;
            Ok(Response::ok(StatusResponse { status: "ok" }))
        }
        .await,
    )
}

pub async fn api_keys(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            match method.as_str() {
                "GET" => {
                    let auth = Arc::clone(&state.auth);
                    let result = blocking(move || auth.list_api_keys()).await?;
                    Ok(Response::ok(result))
                }
                "POST" => {
                    let request: CreateApiKeyRequest = parse_body(&body)?;
                    let auth = Arc::clone(&state.auth);
                    let actor = principal.actor.clone();
                    let created = blocking(move || {
                        auth.create_api_key(&actor, &request.name, request.role.as_deref())
                    })
                    .await?;
                    Ok(Response::created(created))
                }
                _ => Err(ApiError::MethodNotAllowed("GET, POST")),
            }
        }
        .await,
    )
}

pub async fn api_key_by_id(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "DELETE")?;
            let id = parse_id(&id, "api key")?;
            let auth = Arc::clone(&state.auth);
            let actor = principal.actor.clone();
            blocking(move || auth.revoke_api_key(&actor, id)).await?;
            Ok(Response::ok(StatusResponse { status: "ok" }))
        }
        .await,
    )
}

pub async fn audit_log(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    render(
        async {
            authenticate_admin(&state, &headers).await?;
            require_method(&method, "GET")?;
            let params = parse_query(query.as_deref().unwrap_or_default())?;
            let limit = parse_page(param(&params, "limit"), "limit", 200)?;
            let offset = parse_page(param(&params, "offset"), "offset", 0)?;
            let auth = Arc::clone(&state.auth);
            let result = blocking(move || auth.audit_log(limit, offset)).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

/// Unknown paths: authentication first (401 beats 404, as before),
/// then the uniform 404 body.
pub async fn web_asset(Path(path): Path<String>, method: Method, headers: HeaderMap) -> Response {
    render(
        async {
            require_method(&method, "GET")?;
            let if_none_match = headers
                .get(axum::http::header::IF_NONE_MATCH)
                .and_then(|value| value.to_str().ok());
            docs::web_asset(&path, if_none_match)
                .ok_or_else(|| ApiError::NotFound(format!("/assets/{path}")))
        }
        .await,
    )
}

pub async fn unknown_path(
    State(state): State<AppState>,
    headers: HeaderMap,
    method: Method,
    uri: Uri,
) -> Response {
    // SPA fallback: non-API GET paths serve the React app so client
    // routes survive a refresh; API/unknown paths keep the JSON 404
    // contract (auth first, as before).
    if method == Method::GET && !uri.path().starts_with("/api/") && uri.path() != "/health" {
        return docs::spa_index();
    }
    render(
        async {
            authenticate(&state, &headers).await?;
            Err(ApiError::NotFound(uri.path().to_string()))
        }
        .await,
    )
}

fn parse_id(raw: &str, what: &str) -> Result<i64, ApiError> {
    raw.parse()
        .map_err(|_| ApiError::bad_request(format!("invalid {what} id: {raw}")))
}

fn parse_page(raw: Option<&str>, name: &str, default: u32) -> Result<u32, ApiError> {
    match raw {
        None => Ok(default),
        Some(raw) => {
            let value: u32 = raw
                .trim()
                .parse()
                .map_err(|_| ApiError::bad_request(format!("invalid {name}: {raw}")))?;
            if name == "limit" && (value == 0 || value > 5_000) {
                return Err(ApiError::bad_request("limit must be between 1 and 5000"));
            }
            Ok(value)
        }
    }
}

// ---- realtime trace + sync (Phase 2) ----

/// `GET /api/v1/live?ip=&port=` — Server-Sent Events stream of state
/// changes and punches from the shared per-device capture. Viewer and
/// up (read-only). Browser `EventSource` cannot set headers, so
/// clients authenticate via the session cookie or use fetch streaming
/// with `Authorization: Bearer` (the docs page does the latter).
/// `GET / PUT /api/v1/live/auto` — view (viewer+) or toggle (admin)
/// background live capture across all known devices.
pub async fn auto_live(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    render(
        async {
            match method.as_str() {
                "GET" => {
                    authenticate(&state, &headers).await?;
                    let devices = Arc::clone(&state.devices);
                    let result = blocking(move || Ok(devices.auto_live_status())).await?;
                    Ok(Response::ok(result))
                }
                "PUT" => {
                    let principal = authenticate_admin(&state, &headers).await?;
                    let request: SetAutoLiveRequest = parse_body(&body)?;
                    let devices = Arc::clone(&state.devices);
                    let actor = principal.actor;
                    let result =
                        blocking(move || devices.set_auto_live(&actor, request.enabled)).await?;
                    Ok(Response::ok(result))
                }
                _ => {
                    authenticate(&state, &headers).await?;
                    Err(ApiError::MethodNotAllowed("GET, PUT"))
                }
            }
        }
        .await,
    )
}

pub async fn live(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> axum::response::Response {
    use axum::response::sse::{Event, KeepAlive, Sse};
    use axum::response::IntoResponse;
    use tokio_stream::wrappers::BroadcastStream;
    use tokio_stream::StreamExt;

    let timezone = match ClientTimezone::from_headers(&headers) {
        Ok(timezone) => timezone,
        Err(err) => return Response::from_error(&err).into_response(),
    };
    let result = async {
        let principal = authenticate(&state, &headers).await?;
        require_method(&method, "GET")?;
        let params = parse_query(query.as_deref().unwrap_or_default())?;
        state.devices.subscribe_live(
            &principal.actor,
            param(&params, "ip"),
            param(&params, "port"),
        )
    }
    .await;
    match result {
        Ok(receiver) => {
            let stream = BroadcastStream::new(receiver).map(move |item| {
                let event = match item {
                    Ok(event) => {
                        let mut data = event.data;
                        timezone.convert_value(&mut data);
                        Event::default().event(event.event).data(data.to_string())
                    }
                    Err(_) => Event::default()
                        .event("error")
                        .data(r#"{"error":"subscriber lagged, events dropped"}"#),
                };
                Ok::<Event, std::convert::Infallible>(event)
            });
            Sse::new(stream)
                .keep_alive(
                    KeepAlive::new()
                        .interval(std::time::Duration::from_secs(15))
                        .text("heartbeat"),
                )
                .into_response()
        }
        Err(err) => Response::from_error(&err).into_response(),
    }
}

/// `POST /api/v1/devices/sync` — sync one device (`{"ip":...}`) or
/// every known device (empty body). Admin only.
pub async fn sync_devices(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "POST")?;
            let request: SyncRequest = if body.is_empty() {
                SyncRequest::default()
            } else {
                parse_body(&body)?
            };
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let result = blocking(move || devices.sync(&actor, request)).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

/// `POST /api/v1/devices/backfill` — download and persist one
/// device's entire attendance history, ignoring the sync window.
/// Admin only; `409` while that device is already syncing.
pub async fn backfill_device(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "POST")?;
            let request: BackfillRequest = parse_body(&body)?;
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let result = blocking(move || devices.backfill(&actor, request)).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

/// `GET /api/v1/devices/sync/status` — sync config + per-device state.
pub async fn sync_status(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    render(
        async {
            authenticate(&state, &headers).await?;
            require_method(&method, "GET")?;
            let devices = Arc::clone(&state.devices);
            let result = blocking(move || devices.sync_status()).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

// ---- async jobs with progress ----

/// `POST /api/v1/jobs/probe` — start a probe job (202 + snapshot).
pub async fn start_probe_job(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "POST")?;
            let request: ProbeRequest = parse_body(&body)?;
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let job = blocking(move || devices.start_probe_job(&actor, request)).await?;
            Ok(Response::with_status(202, job))
        }
        .await,
    )
}

/// `POST /api/v1/jobs/scan?range=&port=` — start a scan job.
pub async fn start_scan_job(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "POST")?;
            let params = parse_query(query.as_deref().unwrap_or_default())?;
            let range = param(&params, "range").map(str::to_string);
            let port = param(&params, "port").map(str::to_string);
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let job = blocking(move || devices.start_scan_job(&actor, range, port)).await?;
            Ok(Response::with_status(202, job))
        }
        .await,
    )
}

/// `POST /api/v1/jobs/sync` — start a sync job (one device or all).
pub async fn start_sync_job(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "POST")?;
            let request: SyncRequest = if body.is_empty() {
                SyncRequest::default()
            } else {
                parse_body(&body)?
            };
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let job = blocking(move || devices.start_sync_job(&actor, request)).await?;
            Ok(Response::with_status(202, job))
        }
        .await,
    )
}

/// `POST /api/v1/jobs/backfill` — start a full-history backfill job.
pub async fn start_backfill_job(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "POST")?;
            let request: BackfillRequest = parse_body(&body)?;
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let job = blocking(move || devices.start_backfill_job(&actor, request)).await?;
            Ok(Response::with_status(202, job))
        }
        .await,
    )
}

/// `POST /api/v1/jobs/attendance?ip=&port=&from=&to=` — start a
/// history-download job.
pub async fn start_attendance_job(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "POST")?;
            let params = parse_query(query.as_deref().unwrap_or_default())?;
            let owned: Vec<Option<String>> = ["ip", "port", "from", "to"]
                .iter()
                .map(|name| param(&params, name).map(str::to_string))
                .collect();
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let job = blocking(move || {
                let [ip, port, from, to] =
                    <[Option<String>; 4]>::try_from(owned).unwrap_or_default();
                devices.start_attendance_job(&actor, ip, port, from, to)
            })
            .await?;
            Ok(Response::with_status(202, job))
        }
        .await,
    )
}

/// `GET /api/v1/jobs/{id}` — poll one job's progress/result.
pub async fn job_by_id(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    render(
        async {
            authenticate_admin(&state, &headers).await?;
            require_method(&method, "GET")?;
            match state.devices.job(&id) {
                Some(job) => Ok(Response::ok(job)),
                None => Err(ApiError::NotFound(format!("/api/v1/jobs/{id}"))),
            }
        }
        .await,
    )
}

/// `GET /api/v1/jobs` — recent jobs, newest first.
pub async fn jobs(State(state): State<AppState>, method: Method, headers: HeaderMap) -> Response {
    render(
        async {
            authenticate_admin(&state, &headers).await?;
            require_method(&method, "GET")?;
            Ok(Response::ok(
                serde_json::json!({ "jobs": state.devices.jobs() }),
            ))
        }
        .await,
    )
}

/// `GET /api/v1/stored/devices/{ip}/status-history?port=&limit=&offset=`
pub async fn status_history(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    Path(ip): Path<String>,
    RawQuery(query): RawQuery,
) -> Response {
    render(
        async {
            authenticate(&state, &headers).await?;
            require_method(&method, "GET")?;
            let params = parse_query(query.as_deref().unwrap_or_default())?;
            let owned: Vec<Option<String>> = ["port", "limit", "offset"]
                .iter()
                .map(|name| param(&params, name).map(str::to_string))
                .collect();
            let devices = Arc::clone(&state.devices);
            let result = blocking(move || {
                devices.status_history(
                    &ip,
                    owned[0].as_deref(),
                    owned[1].as_deref(),
                    owned[2].as_deref(),
                )
            })
            .await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

// ---- dashboard / reports (Phase 3; viewer and up) ----

/// `GET /api/v1/stats/overview` — dashboard home counters.
pub async fn stats_overview(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    render(
        async {
            authenticate(&state, &headers).await?;
            require_method(&method, "GET")?;
            let devices = Arc::clone(&state.devices);
            let result = blocking(move || devices.overview()).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

/// `GET /api/v1/stored/employees?search=&limit=&offset=`
pub async fn stored_employees(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    render(
        async {
            authenticate(&state, &headers).await?;
            require_method(&method, "GET")?;
            let params = parse_query(query.as_deref().unwrap_or_default())?;
            let owned: Vec<Option<String>> = ["search", "limit", "offset"]
                .iter()
                .map(|name| param(&params, name).map(str::to_string))
                .collect();
            let devices = Arc::clone(&state.devices);
            let result = blocking(move || {
                devices.stored_employees(
                    owned[0].as_deref(),
                    owned[1].as_deref(),
                    owned[2].as_deref(),
                )
            })
            .await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

/// `GET /api/v1/reports/monthly?month=YYYY-MM&user_id=&search=`
pub async fn daily_report(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    render(
        async {
            authenticate(&state, &headers).await?;
            require_method(&method, "GET")?;
            let params = parse_query(query.as_deref().unwrap_or_default())?;
            let owned: Vec<Option<String>> = [
                "from",
                "to",
                "ip",
                "user_id",
                "search",
                "schedule_type",
                "shift_code",
                "override_shift",
                "limit",
                "offset",
            ]
            .iter()
            .map(|name| param(&params, name).map(str::to_string))
            .collect();
            let devices = Arc::clone(&state.devices);
            let result = blocking(move || {
                devices.daily_report(
                    owned[0].as_deref(),
                    owned[1].as_deref(),
                    owned[2].as_deref(),
                    owned[3].as_deref(),
                    owned[4].as_deref(),
                    owned[5].as_deref(),
                    owned[6].as_deref(),
                    owned[7].as_deref(),
                    owned[8].as_deref(),
                    owned[9].as_deref(),
                )
            })
            .await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

pub async fn monthly_report(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    render(
        async {
            authenticate(&state, &headers).await?;
            require_method(&method, "GET")?;
            let params = parse_query(query.as_deref().unwrap_or_default())?;
            let owned: Vec<Option<String>> = ["month", "user_id", "search"]
                .iter()
                .map(|name| param(&params, name).map(str::to_string))
                .collect();
            let devices = Arc::clone(&state.devices);
            let result = blocking(move || {
                devices.monthly_report(
                    owned[0].as_deref(),
                    owned[1].as_deref(),
                    owned[2].as_deref(),
                )
            })
            .await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

/// `GET /api/v1/export/attendance.csv|.xlsx` — file download honoring
/// the explorer filters. Viewer role may export (read-only); the
/// export is audit-logged in the service layer.
pub async fn export_attendance(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
    uri: Uri,
) -> Response {
    render(
        async {
            let principal = authenticate(&state, &headers).await?;
            require_method(&method, "GET")?;
            let format = if uri.path().ends_with(".xlsx") {
                "xlsx"
            } else {
                "csv"
            };
            let params = parse_query(query.as_deref().unwrap_or_default())?;
            let owned: Vec<Option<String>> = ["from", "to", "ip", "user_id", "search"]
                .iter()
                .map(|name| param(&params, name).map(str::to_string))
                .collect();
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let bytes = blocking(move || {
                devices.export_attendance(
                    &actor,
                    format,
                    owned[0].as_deref(),
                    owned[1].as_deref(),
                    owned[2].as_deref(),
                    owned[3].as_deref(),
                    owned[4].as_deref(),
                )
            })
            .await?;
            let (content_type, filename) = if format == "xlsx" {
                (
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                    "attendance.xlsx",
                )
            } else {
                ("text/csv; charset=utf-8", "attendance.csv")
            };
            Ok(Response::raw(content_type, bytes).with_header(
                "Content-Disposition",
                &format!("attachment; filename=\"{filename}\""),
            ))
        }
        .await,
    )
}

// ---- database backup / restore (admin) ----

/// `GET /api/v1/admin/backup` — download the whole database as a
/// standalone SQLite file. Audit-logged before the snapshot.
pub async fn backup(State(state): State<AppState>, method: Method, headers: HeaderMap) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "GET")?;
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let bytes = blocking(move || devices.backup_database(&actor)).await?;
            let filename = format!(
                "zk-attendance-backup-{}.db",
                chrono::Local::now().format("%Y%m%d-%H%M%S")
            );
            Ok(
                Response::raw("application/octet-stream", bytes).with_header(
                    "Content-Disposition",
                    &format!("attachment; filename=\"{filename}\""),
                ),
            )
        }
        .await,
    )
}

/// `POST /api/v1/admin/restore?confirm=true` — replace the whole
/// database with the raw backup file in the request body. The
/// explicit `confirm=true` guards against accidental restores; the
/// store validates the file before touching live data. This route
/// carries a much larger body limit than the rest of the API (see
/// the router).
pub async fn restore(
    State(state): State<AppState>,
    method: Method,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
    body: Bytes,
) -> Response {
    render(
        async {
            let principal = authenticate_admin(&state, &headers).await?;
            require_method(&method, "POST")?;
            let params = parse_query(query.as_deref().unwrap_or_default())?;
            if param(&params, "confirm") != Some("true") {
                return Err(ApiError::bad_request(
                    "restore replaces the entire database; retry with ?confirm=true",
                ));
            }
            let devices = Arc::clone(&state.devices);
            let actor = principal.actor.clone();
            let result = blocking(move || devices.restore_database(&actor, &body)).await?;
            Ok(Response::ok(result))
        }
        .await,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regression test for the PostgreSQL dashboard panic: the sync
    /// `postgres` client `block_on`s its own runtime internally, which
    /// panics ("Cannot start a runtime from within a runtime") on a
    /// tokio worker thread. Every store-touching handler therefore
    /// goes through [`blocking`]; this proves the helper really runs
    /// the closure where a nested `block_on` is legal, using the same
    /// shape the postgres crate uses. (No real PostgreSQL is available
    /// in unit tests, and the SQLite-backed integration tests cannot
    /// catch this class of bug.)
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn blocking_runs_where_nested_block_on_is_legal() {
        let worker = std::thread::current().id();
        let (thread, value) = blocking(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|err| ApiError::internal(err.to_string()))?;
            let value = runtime.block_on(async { 42 });
            Ok((std::thread::current().id(), value))
        })
        .await
        .unwrap();
        assert_eq!(value, 42);
        assert_ne!(thread, worker);
    }
}
