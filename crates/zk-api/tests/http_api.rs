//! Integration tests for the HTTP contract: the real axum router driven
//! in-process (`tower::ServiceExt::oneshot`) with a stub device gateway
//! and an in-memory store. No socket, no real device.

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use tower::ServiceExt;
use zk_api::application::{AuthService, DeviceService, SetupService};
use zk_api::config::{DatabaseChoice, DatabaseConfig, DatabaseSource};
use zk_api::http::{build_router, AppState};
use zk_api::ports::{
    AttendanceOutcome, DeviceGateway, GatewayError, LiveEvent, LiveSubscription, ProbeOutcome,
    ProgressReporter, ProgressUpdate, ScanOutcome,
};
use zk_core::model::{AttendanceRecord, DeviceInfo, RecordSource};
use zk_store::Store;

/// Gateway stub: returns canned data and records the scan targets.
#[derive(Default)]
struct StubGateway {
    scanned: Mutex<Vec<(String, u16)>>,
    fail_with: Option<u16>,
}

impl StubGateway {
    fn check(&self) -> Result<(), GatewayError> {
        match self.fail_with {
            Some(504) => Err(GatewayError::Timeout("stub timeout".into())),
            Some(_) => Err(GatewayError::Device("stub device failure".into())),
            None => Ok(()),
        }
    }
}

fn record(timestamp: &str) -> AttendanceRecord {
    AttendanceRecord {
        device: "192.168.1.201".to_string(),
        user_id: "1".to_string(),
        user_name: "An".to_string(),
        timestamp: timestamp.to_string(),
        status: 1,
        punch: 0,
        source: RecordSource::History,
        fetched_at: "2026-12-23 09:00:00".to_string(),
    }
}

impl DeviceGateway for StubGateway {
    fn probe(
        &self,
        ip: &str,
        port: u16,
        progress: &ProgressReporter,
    ) -> Result<ProbeOutcome, GatewayError> {
        progress.report(ProgressUpdate::counts("reading_users", 2, Some(3)));
        self.check()?;
        Ok(ProbeOutcome {
            device: DeviceInfo {
                ip: ip.to_string(),
                port,
                name: "Stub".to_string(),
                serial: "STUB123".to_string(),
                online: true,
                ..Default::default()
            },
            users: vec![("1".to_string(), "An".to_string())],
        })
    }

    fn scan(
        &self,
        targets: Vec<(String, u16)>,
        progress: &ProgressReporter,
    ) -> Result<ScanOutcome, GatewayError> {
        progress.report(ProgressUpdate::counts(
            "scanning",
            targets.len() as u64,
            Some(targets.len() as u64),
        ));
        self.check()?;
        *self.scanned.lock().unwrap() = targets;
        Ok(ScanOutcome {
            devices: Vec::new(),
            found: 0,
            elapsed_ms: 12,
            stopped: false,
        })
    }

    fn live(&self, _ip: &str, _port: u16) -> LiveSubscription {
        let (tx, rx) = std::sync::mpsc::channel();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            let _ = tx.send(LiveEvent::State {
                state: "active".to_string(),
                detail: String::new(),
            });
            let mut punch = record("2026-12-23 08:01:00");
            punch.source = RecordSource::Live;
            let _ = tx.send(LiveEvent::Punch(punch));
            while !worker_stop.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let _ = tx.send(LiveEvent::State {
                state: "stopped".to_string(),
                detail: String::new(),
            });
        });
        LiveSubscription::new(rx, stop)
    }

    fn attendance(
        &self,
        _ip: &str,
        _port: u16,
        progress: &ProgressReporter,
    ) -> Result<AttendanceOutcome, GatewayError> {
        progress.report(ProgressUpdate::counts("downloading", 3, Some(3)));
        self.check()?;
        Ok(AttendanceOutcome {
            records: vec![
                record("2026-12-01 07:59:00"),
                record("2026-12-15 08:01:00"),
                record("2026-12-23 17:30:00"),
            ],
            users: vec![
                ("1".to_string(), "An".to_string()),
                ("1050017".to_string(), "DOAN THI GAM".to_string()),
            ],
            truncated: false,
        })
    }
}

/// One test application: router + the store behind it.
struct TestApp {
    router: axum::Router,
    #[allow(dead_code)]
    store: Arc<Store>,
}

/// A captured HTTP response.
struct Resp {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Resp {
    fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or(serde_json::Value::Null)
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }
}

fn app_with(gateway: StubGateway, legacy_token: Option<&str>, docs_enabled: bool) -> TestApp {
    let store = Arc::new(Store::open_in_memory().unwrap());
    let state = AppState {
        devices: Arc::new(DeviceService::new(
            Arc::new(gateway),
            Arc::clone(&store),
            "172.16.1.0/24".to_string(),
        )),
        auth: Arc::new(AuthService::new(
            Arc::clone(&store),
            legacy_token.map(str::to_string),
        )),
        setup: Arc::new(SetupService::new(
            Arc::clone(&store),
            DatabaseConfig {
                choice: DatabaseChoice::Sqlite {
                    path: std::path::PathBuf::from("./zk-attendance.db"),
                },
                source: DatabaseSource::Default,
                config_path: std::env::temp_dir()
                    .join(format!("zk-test-config-{}.toml", std::process::id())),
            },
        )),
        docs_enabled,
    };
    TestApp {
        router: build_router(state),
        store,
    }
}

/// Default app: stub gateway, no legacy token, docs on, no users yet
/// (anonymous localhost window, as before Phase 1).
fn app() -> TestApp {
    app_with(StubGateway::default(), None, true)
}

impl TestApp {
    async fn call(&self, method: &str, target: &str, body: &str, headers: &[(&str, &str)]) -> Resp {
        self.call_bytes(method, target, body.as_bytes().to_vec(), headers)
            .await
    }

    async fn call_bytes(
        &self,
        method: &str,
        target: &str,
        body: Vec<u8>,
        headers: &[(&str, &str)],
    ) -> Resp {
        let mut builder = Request::builder().method(method).uri(target);
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let request = builder.body(Body::from(body)).unwrap();
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec();
        Resp {
            status,
            headers,
            body,
        }
    }

    async fn get(&self, target: &str) -> Resp {
        self.call("GET", target, "", &[]).await
    }

    /// Run first-run setup and return the admin bearer header value.
    async fn setup_admin(&self) -> String {
        let response = self
            .call(
                "POST",
                "/api/v1/auth/setup",
                r#"{"username":"admin","password":"admin-password"}"#,
                &[],
            )
            .await;
        assert_eq!(response.status, StatusCode::CREATED, "{}", response.text());
        format!("Bearer {}", response.json()["token"].as_str().unwrap())
    }
}

// ---- pre-Phase-1 contract (anonymous localhost window) ----

#[tokio::test]
async fn health_returns_200() {
    let response = app().get("/health").await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.json()["status"], "ok");
    assert!(response.json()["version"].is_string());
}

#[tokio::test]
async fn unknown_path_returns_404() {
    // Unknown API paths keep the JSON 404 contract; unknown non-API
    // GET paths are SPA client routes (see spa_fallback test).
    let response = app().get("/api/v1/nope").await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert!(response.json()["error"].is_string());
}

#[tokio::test]
async fn wrong_method_returns_405() {
    let response = app().call("POST", "/health", "", &[]).await;
    assert_eq!(response.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(response.header("allow"), Some("GET"));
}

#[tokio::test]
async fn probe_rejects_bad_ip() {
    let response = app()
        .call(
            "POST",
            "/api/v1/devices/probe",
            r#"{"ip":"300.1.1.1"}"#,
            &[],
        )
        .await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn probe_rejects_invalid_json_and_missing_ip() {
    let app = app();
    for body in ["not json", "{}", r#"{"ip":"192.168.1.201","port":0}"#] {
        let response = app.call("POST", "/api/v1/devices/probe", body, &[]).await;
        assert_eq!(response.status, StatusCode::BAD_REQUEST, "body: {body}");
    }
}

#[tokio::test]
async fn probe_returns_device_and_users() {
    let response = app()
        .call(
            "POST",
            "/api/v1/devices/probe",
            r#"{"ip":"192.168.1.201"}"#,
            &[],
        )
        .await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.json()["device"]["ip"], "192.168.1.201");
    assert_eq!(response.json()["device"]["port"], 4370);
    assert_eq!(response.json()["users"][0]["user_id"], "1");
    assert_eq!(response.json()["users"][0]["name"], "An");
}

#[tokio::test]
async fn legacy_token_is_required_when_configured() {
    let app = app_with(StubGateway::default(), Some("s3cret-token"), true);

    let missing = app.get("/health").await;
    assert_eq!(missing.status, StatusCode::UNAUTHORIZED);

    let wrong = app
        .call("GET", "/health", "", &[("X-Api-Key", "wrong")])
        .await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);

    // Header name lookup is case-insensitive; Bearer also works.
    let right = app
        .call("GET", "/health", "", &[("x-api-key", "s3cret-token")])
        .await;
    assert_eq!(right.status, StatusCode::OK);
    let bearer = app
        .call(
            "GET",
            "/health",
            "",
            &[("Authorization", "Bearer s3cret-token")],
        )
        .await;
    assert_eq!(bearer.status, StatusCode::OK);
}

#[tokio::test]
async fn scan_range_is_capped() {
    // /16 is inside the zk-core parser limit but over the API cap.
    let response = app().get("/api/v1/devices?range=10.0.0.0%2F16").await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn scan_uses_default_range() {
    let response = app().get("/api/v1/devices").await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.json()["range"], "172.16.1.0/24");
    assert_eq!(response.json()["found"], 0);
}

#[tokio::test]
async fn scan_rejects_bad_range() {
    let response = app().get("/api/v1/devices?range=banana").await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn attendance_filters_by_date() {
    let response = app()
        .get("/api/v1/attendance?ip=192.168.1.201&from=2026-12-15&to=2026-12-23")
        .await;
    assert_eq!(response.status, StatusCode::OK);
    // Bare dates cover both days in full: 15th and 23rd records stay.
    assert_eq!(response.json()["count"], 2);
    assert_eq!(response.json()["device"], "192.168.1.201");
    assert_eq!(response.json()["port"], 4370);
    assert_eq!(
        response.json()["records"][0]["timestamp"],
        "2026-12-15 08:01:00"
    );
}

#[tokio::test]
async fn attendance_validates_parameters() {
    let app = app();
    for target in [
        "/api/v1/attendance",
        "/api/v1/attendance?ip=banana",
        "/api/v1/attendance?ip=192.168.1.201&from=15-12-2026",
        "/api/v1/attendance?ip=192.168.1.201&from=2026-12-23&to=2026-12-01",
        "/api/v1/attendance?ip=192.168.1.201&port=99999",
    ] {
        let response = app.get(target).await;
        assert_eq!(response.status, StatusCode::BAD_REQUEST, "target: {target}");
    }
}

#[tokio::test]
async fn gateway_errors_map_to_502_and_504() {
    for (fail_with, expected) in [
        (502, StatusCode::BAD_GATEWAY),
        (504, StatusCode::GATEWAY_TIMEOUT),
    ] {
        let app = app_with(
            StubGateway {
                fail_with: Some(fail_with),
                ..Default::default()
            },
            None,
            true,
        );
        let response = app
            .call(
                "POST",
                "/api/v1/devices/probe",
                r#"{"ip":"192.168.1.201"}"#,
                &[],
            )
            .await;
        assert_eq!(response.status, expected);
        assert!(response.json()["error"].is_string());
    }
}

// ---- docs page / OpenAPI ----

#[tokio::test]
async fn spa_index_served_at_root_and_docs() {
    // React + Ant Design frontend (web/), built into assets/web and
    // embedded by build.rs. Both routes serve the SPA entry; the
    // client router renders dashboard vs guide by pathname.
    for target in ["/", "/docs"] {
        let response = app().get(target).await;
        assert_eq!(response.status, StatusCode::OK, "target: {target}");
        assert_eq!(
            response.header("content-type"),
            Some("text/html; charset=utf-8")
        );
        let html = response.text();
        assert!(html.contains("<div id=\"root\""), "SPA root missing");
        assert!(html.contains("/assets/"), "asset reference missing");
        // Browser auto-translate must not mangle the UI (own i18n).
        assert!(html.contains("translate=\"no\""), "translate=no missing");
        assert!(
            html.contains("content=\"notranslate\""),
            "notranslate meta missing"
        );
        assert!(html.contains("notranslate"), "notranslate class missing");
        assert!(!html.contains("http://"), "external http in index");
        assert!(!html.contains("https://"), "external https in index");
        assert_eq!(response.header("x-content-type-options"), Some("nosniff"));
        assert_eq!(response.header("x-frame-options"), Some("DENY"));
        assert!(response
            .header("content-security-policy")
            .is_some_and(
                |csp| csp.contains("default-src 'none'") && csp.contains("script-src 'self'")
            ));
        assert_eq!(response.header("referrer-policy"), Some("no-referrer"));
    }
}

#[tokio::test]
async fn spa_assets_served_with_mime_and_etag_revalidation() {
    let html = app().get("/").await.text();
    // Extract the JS entry referenced by index.html (stable name).
    let start = html.find("/assets/").expect("asset path") + 1;
    let end = html[start..].find('"').expect("asset path end") + start;
    let asset_path = format!("/{}", &html[start..end]);
    let response = app().get(&asset_path).await;
    assert_eq!(response.status, StatusCode::OK);
    assert!(response
        .header("content-type")
        .is_some_and(|ct| ct.contains("javascript") || ct.contains("css")));
    // Stable filenames: no immutable caching; ETag revalidation.
    assert_eq!(response.header("cache-control"), Some("no-cache"));
    let etag = response.header("etag").expect("etag header").to_string();
    assert!(etag.starts_with('"') && etag.ends_with('"'));
    let revalidated = app()
        .call("GET", &asset_path, "", &[("If-None-Match", &etag)])
        .await;
    assert_eq!(revalidated.status, StatusCode::NOT_MODIFIED);
    assert!(revalidated.body.is_empty());
    assert_eq!(revalidated.header("etag"), Some(etag.as_str()));
    assert_eq!(revalidated.header("cache-control"), Some("no-cache"));
    // A stale ETag gets the full body again.
    let stale = app()
        .call("GET", &asset_path, "", &[("If-None-Match", "\"stale\"")])
        .await;
    assert_eq!(stale.status, StatusCode::OK);
    assert!(!stale.body.is_empty());
    let missing = app().get("/assets/nope-404.js").await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn spa_fallback_serves_index_for_client_routes() {
    let response = app().get("/some/client/route").await;
    assert_eq!(response.status, StatusCode::OK);
    assert!(response.text().contains("<div id=\"root\""));
}

#[tokio::test]
async fn openapi_spec_is_valid_and_complete() {
    let response = app().get("/openapi.json").await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(response.header("content-type"), Some("application/json"));
    let spec = response.json();
    assert!(spec["openapi"]
        .as_str()
        .is_some_and(|v| v.starts_with("3.")));
    let paths = spec["paths"].as_object().expect("paths object");
    for path in [
        "/health",
        "/api/v1/devices/probe",
        "/api/v1/devices",
        "/api/v1/attendance",
        "/api/v1/auth/setup-status",
        "/api/v1/auth/setup",
        "/api/v1/auth/login",
        "/api/v1/auth/logout",
        "/api/v1/auth/me",
        "/api/v1/users",
        "/api/v1/users/{id}",
        "/api/v1/api-keys",
        "/api/v1/api-keys/{id}",
        "/api/v1/stored/devices",
        "/api/v1/stored/attendance",
        "/api/v1/stored/employees",
        "/api/v1/stats/overview",
        "/api/v1/live/auto",
        "/api/v1/reports/daily",
        "/api/v1/reports/monthly",
        "/api/v1/export/attendance.csv",
        "/api/v1/export/attendance.xlsx",
        "/api/v1/audit-log",
        "/api/v1/admin/backup",
        "/api/v1/admin/restore",
    ] {
        assert!(paths.contains_key(path), "openapi missing {path}");
    }
    assert_eq!(
        spec["components"]["securitySchemes"]["ApiKeyAuth"]["name"],
        "X-Api-Key"
    );
    assert!(spec["components"]["schemas"]["Error"].is_object());
}

#[tokio::test]
async fn docs_are_exempt_from_auth_but_api_is_not() {
    let app = app_with(StubGateway::default(), Some("s3cret-token"), true);
    for target in ["/docs", "/openapi.json", "/"] {
        let response = app.get(target).await;
        assert_ne!(
            response.status,
            StatusCode::UNAUTHORIZED,
            "target: {target}"
        );
    }
    let health = app.get("/health").await;
    assert_eq!(health.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn docs_disabled_returns_404() {
    let app = app_with(StubGateway::default(), None, false);
    for target in ["/docs", "/openapi.json"] {
        let response = app.get(target).await;
        assert_eq!(response.status, StatusCode::NOT_FOUND, "target: {target}");
    }
    // The dashboard is the product UI: ZK_API_DOCS=off does not disable it.
    let dashboard = app.get("/").await;
    assert_eq!(dashboard.status, StatusCode::OK);
    // API endpoints are unaffected.
    let health = app.get("/health").await;
    assert_eq!(health.status, StatusCode::OK);
}

#[tokio::test]
async fn docs_wrong_method_returns_405() {
    let app = app();
    for target in ["/docs", "/openapi.json", "/"] {
        let response = app.call("POST", target, "", &[]).await;
        assert_eq!(
            response.status,
            StatusCode::METHOD_NOT_ALLOWED,
            "target: {target}"
        );
        assert_eq!(response.header("allow"), Some("GET"));
    }
}

// ---- Phase 1: auth, RBAC, persistence, audit ----

#[tokio::test]
async fn setup_status_public_and_flips_after_setup() {
    let app = app();
    // Public, no credentials: wizard should show on a fresh install.
    let before = app.get("/api/v1/auth/setup-status").await;
    assert_eq!(before.status, StatusCode::OK);
    assert_eq!(before.json()["needs_setup"], true);
    assert_eq!(before.json()["database"]["backend"], "sqlite");
    assert_eq!(before.json()["database"]["locked"], false);
    // Wrong method is a 405 with Allow, like other public routes.
    let wrong = app.call("POST", "/api/v1/auth/setup-status", "", &[]).await;
    assert_eq!(wrong.status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(wrong.header("allow"), Some("GET"));

    app.setup_admin().await;
    let after = app.get("/api/v1/auth/setup-status").await;
    assert_eq!(after.status, StatusCode::OK);
    assert_eq!(after.json()["needs_setup"], false);

    // Legacy-token-only deployment: still needs_setup until a real
    // account exists (wizard stays useful), endpoint stays public.
    let token_app = app_with(StubGateway::default(), Some("legacy-secret"), true);
    let status = token_app.get("/api/v1/auth/setup-status").await;
    assert_eq!(status.status, StatusCode::OK);
    assert_eq!(status.json()["needs_setup"], true);
}

#[tokio::test]
async fn setup_database_test_select_and_lock_after_setup() {
    let app = app();
    // PostgreSQL test against an unreachable host: clear 400, and the
    // password must never be echoed back.
    let bad = app
        .call(
            "POST",
            "/api/v1/setup/database/test",
            r#"{"backend":"postgres","host":"127.0.0.1","port":1,"database":"zk","username":"u","password":"canary-value"}"#,
            &[],
        )
        .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{}", bad.text());
    assert!(
        !bad.text().contains("canary-value"),
        "leaked: {}",
        bad.text()
    );

    // SQLite choice: test then select (live switch + config persist).
    let dir = std::env::temp_dir().join(format!("zk-setup-db-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("chosen.db");
    let body = format!(
        r#"{{"backend":"sqlite","path":"{}"}}"#,
        db_path.display().to_string().replace('\\', "/")
    );
    let tested = app
        .call("POST", "/api/v1/setup/database/test", &body, &[])
        .await;
    assert_eq!(tested.status, StatusCode::OK, "{}", tested.text());
    assert_eq!(tested.json()["backend"], "sqlite");
    let selected = app.call("POST", "/api/v1/setup/database", &body, &[]).await;
    assert_eq!(selected.status, StatusCode::OK, "{}", selected.text());
    assert_eq!(selected.json()["needs_setup"], true);
    assert!(db_path.exists(), "selected sqlite file should be created");

    // Admin creation happens on the selected database...
    let token = app.setup_admin().await;
    assert_eq!(app.store.user_count().unwrap(), 1);
    // ...and locks the setup database endpoints forever.
    for target in ["/api/v1/setup/database/test", "/api/v1/setup/database"] {
        let locked = app.call("POST", target, &body, &[]).await;
        assert_eq!(
            locked.status,
            StatusCode::CONFLICT,
            "{target}: {}",
            locked.text()
        );
    }
    // System info is admin-only and credential-free.
    let anon = app.get("/api/v1/admin/system").await;
    assert_eq!(anon.status, StatusCode::UNAUTHORIZED);
    let info = app
        .call(
            "GET",
            "/api/v1/admin/system",
            "",
            &[("Authorization", &token)],
        )
        .await;
    assert_eq!(info.status, StatusCode::OK, "{}", info.text());
    assert_eq!(info.json()["database_backend"], "sqlite");
    assert_eq!(info.json()["database_source"], "config");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn setup_login_me_logout_flow() {
    let app = app();

    // Short passwords are rejected before any account exists.
    let weak = app
        .call(
            "POST",
            "/api/v1/auth/setup",
            r#"{"username":"admin","password":"short"}"#,
            &[],
        )
        .await;
    assert_eq!(weak.status, StatusCode::BAD_REQUEST);

    let setup = app
        .call(
            "POST",
            "/api/v1/auth/setup",
            r#"{"username":"admin","password":"admin-password"}"#,
            &[],
        )
        .await;
    assert_eq!(setup.status, StatusCode::CREATED);
    assert_eq!(setup.json()["user"]["username"], "admin");
    assert_eq!(setup.json()["user"]["role"], "admin");
    let cookie = setup.header("set-cookie").unwrap().to_string();
    assert!(cookie.starts_with("zk_session="));
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Lax"));

    // Setup is one-time; anonymous access closes afterwards.
    let again = app
        .call(
            "POST",
            "/api/v1/auth/setup",
            r#"{"username":"other","password":"other-password"}"#,
            &[],
        )
        .await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(app.get("/health").await.status, StatusCode::UNAUTHORIZED);

    // Wrong password → 401; right password → token + cookie.
    let wrong = app
        .call(
            "POST",
            "/api/v1/auth/login",
            r#"{"username":"admin","password":"wrong-password"}"#,
            &[],
        )
        .await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    let login = app
        .call(
            "POST",
            "/api/v1/auth/login",
            r#"{"username":"admin","password":"admin-password"}"#,
            &[],
        )
        .await;
    assert_eq!(login.status, StatusCode::OK);
    let token = login.json()["token"].as_str().unwrap().to_string();
    let bearer = format!("Bearer {token}");

    // Bearer and cookie both authenticate; /me reports the account.
    let me = app
        .call("GET", "/api/v1/auth/me", "", &[("Authorization", &bearer)])
        .await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.json()["actor"], "admin");
    assert_eq!(me.json()["user"]["role"], "admin");
    let cookie_pair = cookie.split(';').next().unwrap().to_string();
    let me = app
        .call("GET", "/api/v1/auth/me", "", &[("Cookie", &cookie_pair)])
        .await;
    assert_eq!(me.status, StatusCode::OK);

    // Logout invalidates the session.
    let logout = app
        .call(
            "POST",
            "/api/v1/auth/logout",
            "",
            &[("Authorization", &bearer)],
        )
        .await;
    assert_eq!(logout.status, StatusCode::OK);
    let me = app
        .call("GET", "/api/v1/auth/me", "", &[("Authorization", &bearer)])
        .await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn viewer_is_read_only() {
    let app = app();
    let admin = app.setup_admin().await;

    let created = app
        .call(
            "POST",
            "/api/v1/users",
            r#"{"username":"viewer","password":"viewer-password","role":"viewer"}"#,
            &[("Authorization", &admin)],
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    assert_eq!(created.json()["role"], "viewer");

    let login = app
        .call(
            "POST",
            "/api/v1/auth/login",
            r#"{"username":"viewer","password":"viewer-password"}"#,
            &[],
        )
        .await;
    let viewer = format!("Bearer {}", login.json()["token"].as_str().unwrap());
    let viewer_headers = [("Authorization", viewer.as_str())];

    // Allowed: health + stored data.
    assert_eq!(
        app.call("GET", "/health", "", &viewer_headers).await.status,
        StatusCode::OK
    );
    assert_eq!(
        app.call("GET", "/api/v1/stored/devices", "", &viewer_headers)
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        app.call("GET", "/api/v1/stored/attendance", "", &viewer_headers)
            .await
            .status,
        StatusCode::OK
    );

    // Forbidden: device operations and management.
    for (method, target, body) in [
        ("POST", "/api/v1/devices/probe", r#"{"ip":"192.168.1.201"}"#),
        ("GET", "/api/v1/devices", ""),
        ("GET", "/api/v1/attendance?ip=192.168.1.201", ""),
        ("GET", "/api/v1/users", ""),
        (
            "POST",
            "/api/v1/users",
            r#"{"username":"x","password":"x-password"}"#,
        ),
        ("GET", "/api/v1/api-keys", ""),
        ("GET", "/api/v1/audit-log", ""),
    ] {
        let response = app.call(method, target, body, &viewer_headers).await;
        assert_eq!(response.status, StatusCode::FORBIDDEN, "{method} {target}");
    }
}

#[tokio::test]
async fn api_key_lifecycle_over_http() {
    let app = app();
    let admin = app.setup_admin().await;
    let admin_headers = [("Authorization", admin.as_str())];

    let created = app
        .call(
            "POST",
            "/api/v1/api-keys",
            r#"{"name":"payroll","role":"viewer"}"#,
            &admin_headers,
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let key = created.json()["key"].as_str().unwrap().to_string();
    assert!(key.starts_with("zk_"));
    let key_id = created.json()["id"].as_i64().unwrap();

    // The list never shows the plaintext or hash.
    let list = app
        .call("GET", "/api/v1/api-keys", "", &admin_headers)
        .await;
    assert_eq!(list.json()["api_keys"][0]["name"], "payroll");
    assert!(!list.text().contains(&key));

    // Viewer key: health ok, device op forbidden. Both header forms work.
    assert_eq!(
        app.call("GET", "/health", "", &[("X-Api-Key", &key)])
            .await
            .status,
        StatusCode::OK
    );
    let bearer = format!("Bearer {key}");
    assert_eq!(
        app.call("GET", "/api/v1/devices", "", &[("Authorization", &bearer)])
            .await
            .status,
        StatusCode::FORBIDDEN
    );

    // Revoke → 401 from then on.
    let revoked = app
        .call(
            "DELETE",
            &format!("/api/v1/api-keys/{key_id}"),
            "",
            &admin_headers,
        )
        .await;
    assert_eq!(revoked.status, StatusCode::OK);
    assert_eq!(
        app.call("GET", "/health", "", &[("X-Api-Key", &key)])
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn user_management_guards() {
    let app = app();
    let admin = app.setup_admin().await;
    let admin_headers = [("Authorization", admin.as_str())];

    // Duplicate username → 409; bad role → 400.
    let duplicate = app
        .call(
            "POST",
            "/api/v1/users",
            r#"{"username":"admin","password":"another-password"}"#,
            &admin_headers,
        )
        .await;
    assert_eq!(duplicate.status, StatusCode::CONFLICT);
    let bad_role = app
        .call(
            "POST",
            "/api/v1/users",
            r#"{"username":"root","password":"root-password","role":"root"}"#,
            &admin_headers,
        )
        .await;
    assert_eq!(bad_role.status, StatusCode::BAD_REQUEST);

    // The only admin cannot delete themselves / the last admin.
    let users = app.call("GET", "/api/v1/users", "", &admin_headers).await;
    let admin_id = users.json()["users"][0]["id"].as_i64().unwrap();
    let self_delete = app
        .call(
            "DELETE",
            &format!("/api/v1/users/{admin_id}"),
            "",
            &admin_headers,
        )
        .await;
    assert_eq!(self_delete.status, StatusCode::BAD_REQUEST);

    // Unknown user → 404.
    let missing = app
        .call("DELETE", "/api/v1/users/9999", "", &admin_headers)
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn device_operations_persist_and_deduplicate() {
    let app = app();
    let admin = app.setup_admin().await;
    let admin_headers = [("Authorization", admin.as_str())];

    // Probe persists device + employees.
    let probe = app
        .call(
            "POST",
            "/api/v1/devices/probe",
            r#"{"ip":"192.168.1.201"}"#,
            &admin_headers,
        )
        .await;
    assert_eq!(probe.status, StatusCode::OK);
    let stored = app
        .call("GET", "/api/v1/stored/devices", "", &admin_headers)
        .await;
    assert_eq!(stored.json()["count"], 1);
    assert_eq!(stored.json()["devices"][0]["serial"], "STUB123");

    // Attendance download persists; a second download adds nothing.
    for _ in 0..2 {
        let download = app
            .call(
                "GET",
                "/api/v1/attendance?ip=192.168.1.201",
                "",
                &admin_headers,
            )
            .await;
        assert_eq!(download.status, StatusCode::OK);
        assert_eq!(download.json()["count"], 3);
    }
    let stored = app
        .call("GET", "/api/v1/stored/attendance", "", &admin_headers)
        .await;
    assert_eq!(stored.json()["total"], 3);
    assert_eq!(stored.json()["records"][0]["user_name"], "An");
    assert_eq!(stored.json()["records"][0]["source"], "history");

    // Filters + paging on stored data.
    let filtered = app
        .call(
            "GET",
            "/api/v1/stored/attendance?from=2026-12-15&to=2026-12-23&limit=1&offset=1",
            "",
            &admin_headers,
        )
        .await;
    assert_eq!(filtered.json()["total"], 2);
    assert_eq!(filtered.json()["count"], 1);
    let bad_limit = app
        .call(
            "GET",
            "/api/v1/stored/attendance?limit=0",
            "",
            &admin_headers,
        )
        .await;
    assert_eq!(bad_limit.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn audit_log_records_actions_without_secrets() {
    let app = app();
    let admin = app.setup_admin().await;
    let admin_headers = [("Authorization", admin.as_str())];

    app.call(
        "POST",
        "/api/v1/auth/login",
        r#"{"username":"admin","password":"wrong-password"}"#,
        &[],
    )
    .await;
    app.call(
        "POST",
        "/api/v1/devices/probe",
        r#"{"ip":"192.168.1.201"}"#,
        &admin_headers,
    )
    .await;
    app.call(
        "POST",
        "/api/v1/api-keys",
        r#"{"name":"payroll","role":"admin"}"#,
        &admin_headers,
    )
    .await;

    let audit = app
        .call("GET", "/api/v1/audit-log?limit=50", "", &admin_headers)
        .await;
    assert_eq!(audit.status, StatusCode::OK);
    let audit_json = audit.json();
    let actions: Vec<&str> = audit_json["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["action"].as_str().unwrap())
        .collect();
    for expected in ["setup", "login_failed", "probe", "api_key_created"] {
        assert!(
            actions.contains(&expected),
            "missing {expected}: {actions:?}"
        );
    }
    assert!(!audit.text().contains("admin-password"));
    assert!(!audit.text().contains("zk_"));
}

// ---- Phase 2: live trace, sync, device status ----

#[tokio::test]
async fn live_sse_streams_state_and_punch_and_persists() {
    use tokio_stream::StreamExt;
    let app = app();
    let admin = app.setup_admin().await;

    let request = Request::builder()
        .method("GET")
        .uri("/api/v1/live?ip=192.168.1.201")
        .header("Authorization", &admin)
        .body(Body::empty())
        .unwrap();
    let response = app.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok()),
        Some("text/event-stream")
    );
    let mut stream = response.into_body().into_data_stream();
    let mut text = String::new();
    for _ in 0..10 {
        if text.contains("event: punch") {
            break;
        }
        let chunk = tokio::time::timeout(std::time::Duration::from_secs(5), stream.next())
            .await
            .expect("sse chunk within timeout")
            .expect("stream open")
            .expect("chunk ok");
        text.push_str(&String::from_utf8_lossy(&chunk));
    }
    assert!(text.contains("event: state"), "{text}");
    assert!(text.contains("\"active\""), "{text}");
    assert!(text.contains("event: punch"), "{text}");
    assert!(text.contains("\"stored\":true"), "{text}");
    drop(stream);

    // The punch was persisted once, source=live, device online.
    let stored = app
        .call(
            "GET",
            "/api/v1/stored/attendance?ip=192.168.1.201",
            "",
            &[("Authorization", admin.as_str())],
        )
        .await;
    assert_eq!(stored.json()["total"], 1);
    assert_eq!(stored.json()["records"][0]["source"], "live");
    let devices = app
        .call(
            "GET",
            "/api/v1/stored/devices",
            "",
            &[("Authorization", admin.as_str())],
        )
        .await;
    assert_eq!(devices.json()["devices"][0]["status"], "online");
}

#[tokio::test]
async fn live_requires_auth_and_valid_ip() {
    let app = app();
    let admin = app.setup_admin().await;
    let no_auth = app.get("/api/v1/live?ip=192.168.1.201").await;
    assert_eq!(no_auth.status, StatusCode::UNAUTHORIZED);
    let bad_ip = app
        .call(
            "GET",
            "/api/v1/live?ip=banana",
            "",
            &[("Authorization", admin.as_str())],
        )
        .await;
    assert_eq!(bad_ip.status, StatusCode::BAD_REQUEST);
    let wrong_method = app
        .call(
            "POST",
            "/api/v1/live?ip=192.168.1.201",
            "",
            &[("Authorization", admin.as_str())],
        )
        .await;
    assert_eq!(wrong_method.status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn sync_persists_recent_window_and_dedupes() {
    let app = app();
    let admin = app.setup_admin().await;
    let headers = [("Authorization", admin.as_str())];
    // Register the device, then sync all known devices.
    app.call(
        "POST",
        "/api/v1/devices/probe",
        r#"{"ip":"192.168.1.201"}"#,
        &headers,
    )
    .await;
    let first = app.call("POST", "/api/v1/devices/sync", "", &headers).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text());
    let result = &first.json()["results"][0];
    assert_eq!(result["ok"], true);
    assert_eq!(result["downloaded"], 3);
    // Stub records are dated 2026-12-*; the 7-day window depends on the
    // run date, so only assert stored <= downloaded here and dedup below.
    let stored_first = result["stored"].as_u64().unwrap();
    assert!(stored_first <= 3);

    let second = app
        .call(
            "POST",
            "/api/v1/devices/sync",
            r#"{"ip":"192.168.1.201"}"#,
            &headers,
        )
        .await;
    assert_eq!(second.json()["results"][0]["stored"], 0, "dedup on re-sync");

    let status = app
        .call("GET", "/api/v1/devices/sync/status", "", &headers)
        .await;
    assert_eq!(status.status, StatusCode::OK);
    assert_eq!(status.json()["background_enabled"], false);
    assert_eq!(status.json()["devices"][0]["running"], false);
    assert!(status.json()["devices"][0]["last_finished_at"].is_string());

    // Status history recorded the probe's online transition.
    let history = app
        .call(
            "GET",
            "/api/v1/stored/devices/192.168.1.201/status-history",
            "",
            &headers,
        )
        .await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.text());
    assert!(history.json()["total"].as_u64().unwrap() >= 1);
    assert_eq!(history.json()["events"][0]["status"], "online");
}

#[tokio::test]
async fn backfill_persists_full_history_admin_only() {
    let app = app();
    let admin = app.setup_admin().await;
    let headers = [("Authorization", admin.as_str())];

    // No credentials / viewer: rejected before touching the device.
    let no_auth = app
        .call(
            "POST",
            "/api/v1/devices/backfill",
            r#"{"ip":"192.168.1.201"}"#,
            &[],
        )
        .await;
    assert_eq!(no_auth.status, StatusCode::UNAUTHORIZED);
    let viewer = create_viewer(&app, &admin).await;
    let forbidden = app
        .call(
            "POST",
            "/api/v1/devices/backfill",
            r#"{"ip":"192.168.1.201"}"#,
            &[("Authorization", viewer.as_str())],
        )
        .await;
    assert_eq!(forbidden.status, StatusCode::FORBIDDEN);

    // Bad ip is a 400, missing ip a parse error (also 400).
    let bad = app
        .call(
            "POST",
            "/api/v1/devices/backfill",
            r#"{"ip":"banana"}"#,
            &headers,
        )
        .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);

    // Admin backfill stores every stub record, however old.
    let result = app
        .call(
            "POST",
            "/api/v1/devices/backfill",
            r#"{"ip":"192.168.1.201"}"#,
            &headers,
        )
        .await;
    assert_eq!(result.status, StatusCode::OK, "{}", result.text());
    let body = result.json();
    assert_eq!(body["ok"], true);
    assert_eq!(body["mode"], "backfill");
    assert!(body["window_days"].is_null());
    assert_eq!(body["downloaded"], 3);
    assert_eq!(body["stored"], 3);
    assert!(body["duration_ms"].is_number());

    // Re-running dedupes; status remembers mode + configured window.
    let again = app
        .call(
            "POST",
            "/api/v1/devices/backfill",
            r#"{"ip":"192.168.1.201"}"#,
            &headers,
        )
        .await;
    assert_eq!(again.json()["stored"], 0);
    let status = app
        .call("GET", "/api/v1/devices/sync/status", "", &headers)
        .await;
    assert_eq!(status.json()["window_days"], 7);
    assert_eq!(status.json()["devices"][0]["last_mode"], "backfill");
    assert!(status.json()["devices"][0]["last_window_days"].is_null());

    // The backfill is audit-logged under its own action.
    let audit = app.call("GET", "/api/v1/audit-log", "", &headers).await;
    assert!(audit.json()["entries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["action"] == "backfill"));
}

#[tokio::test]
async fn download_and_sync_persist_employee_names_without_probe() {
    // Regression: scan+sync without probe left employees empty, so the
    // dashboard showed user_id instead of names.
    let app = app();
    let admin = app.setup_admin().await;
    let headers = [("Authorization", admin.as_str())];

    let download = app
        .call("GET", "/api/v1/attendance?ip=192.168.1.201", "", &headers)
        .await;
    assert_eq!(download.status, StatusCode::OK, "{}", download.text());
    let employees = app
        .call("GET", "/api/v1/stored/employees", "", &headers)
        .await;
    assert_eq!(employees.json()["total"], 2, "{}", employees.text());
    let body = employees.json();
    let names: Vec<&str> = body["employees"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"An"), "{names:?}");
    assert!(names.contains(&"DOAN THI GAM"), "{names:?}");
    // 7-digit code stored zero-padded to the configured width.
    assert!(body["employees"]
        .as_array()
        .unwrap()
        .iter()
        .any(|row| row["user_id_on_device"] == "01050017"));
    let stored = app
        .call("GET", "/api/v1/stored/attendance", "", &headers)
        .await;
    assert_eq!(stored.json()["records"][0]["user_name"], "An");

    // Sync path alone (fresh app, no probe/download first).
    let app = self::app();
    let admin = app.setup_admin().await;
    let headers = [("Authorization", admin.as_str())];
    let sync = app
        .call(
            "POST",
            "/api/v1/devices/sync",
            r#"{"ip":"192.168.1.201"}"#,
            &headers,
        )
        .await;
    assert_eq!(sync.status, StatusCode::OK, "{}", sync.text());
    assert_eq!(sync.json()["results"][0]["ok"], true);
    let employees = app
        .call("GET", "/api/v1/stored/employees?search=GAM", "", &headers)
        .await;
    assert_eq!(employees.json()["total"], 1, "{}", employees.text());
    assert_eq!(employees.json()["employees"][0]["name"], "DOAN THI GAM");
}

// ---- Phase 3: dashboard data, reports, export ----

/// Seed one device + employee + 3 December punches via probe/download,
/// returning the admin bearer header value.
async fn seeded_app() -> (TestApp, String) {
    let app = app();
    let admin = app.setup_admin().await;
    let headers = [("Authorization", admin.as_str())];
    let probe = app
        .call(
            "POST",
            "/api/v1/devices/probe",
            r#"{"ip":"192.168.1.201"}"#,
            &headers,
        )
        .await;
    assert_eq!(probe.status, StatusCode::OK, "{}", probe.text());
    let download = app
        .call("GET", "/api/v1/attendance?ip=192.168.1.201", "", &headers)
        .await;
    assert_eq!(download.status, StatusCode::OK, "{}", download.text());
    (app, admin)
}

#[tokio::test]
async fn overview_stats_and_recent_punches() {
    let (app, admin) = seeded_app().await;
    let headers = [("Authorization", admin.as_str())];
    let response = app
        .call("GET", "/api/v1/stats/overview", "", &headers)
        .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text());
    let body = response.json();
    assert_eq!(body["devices_total"], 1);
    assert_eq!(body["devices_online"], 1);
    assert_eq!(body["employees_total"], 2);
    assert_eq!(body["recent_punches"].as_array().unwrap().len(), 3);
    assert_eq!(body["recent_punches"][0]["user_name"], "An");
    assert_eq!(body["devices"][0]["ip"], "192.168.1.201");
}

#[tokio::test]
async fn employees_directory_search_and_paging() {
    let (app, admin) = seeded_app().await;
    let headers = [("Authorization", admin.as_str())];

    let all = app
        .call("GET", "/api/v1/stored/employees", "", &headers)
        .await;
    assert_eq!(all.status, StatusCode::OK);
    assert_eq!(all.json()["total"], 2);
    assert_eq!(all.json()["employees"][0]["name"], "An");
    assert_eq!(all.json()["employees"][0]["device_ip"], "192.168.1.201");

    let hit = app
        .call("GET", "/api/v1/stored/employees?search=gam", "", &headers)
        .await;
    assert_eq!(hit.json()["total"], 1);
    let miss = app
        .call("GET", "/api/v1/stored/employees?search=zzz", "", &headers)
        .await;
    assert_eq!(miss.json()["total"], 0);
    let bad = app
        .call("GET", "/api/v1/stored/employees?limit=0", "", &headers)
        .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn stored_attendance_search_matches_name_and_id() {
    let (app, admin) = seeded_app().await;
    let headers = [("Authorization", admin.as_str())];
    for (query, expected) in [
        ("search=An", 3),
        ("search=1", 3),
        ("search=1", 3),
        ("user_id=1", 3),
        ("search=zzz", 0),
    ] {
        let response = app
            .call(
                "GET",
                &format!("/api/v1/stored/attendance?{query}"),
                "",
                &headers,
            )
            .await;
        assert_eq!(response.status, StatusCode::OK, "{query}");
        assert_eq!(response.json()["total"], expected, "{query}");
    }
}

#[tokio::test]
async fn monthly_report_aggregates_punches() {
    let (app, admin) = seeded_app().await;
    let headers = [("Authorization", admin.as_str())];
    let response = app
        .call("GET", "/api/v1/reports/monthly?month=2026-12", "", &headers)
        .await;
    assert_eq!(response.status, StatusCode::OK, "{}", response.text());
    let body = response.json();
    assert_eq!(body["month"], "2026-12");
    assert_eq!(body["count"], 1);
    let row = &body["rows"][0];
    assert_eq!(row["user_name"], "An");
    assert_eq!(row["punch_count"], 3);
    assert_eq!(row["days_present"], 3);
    assert_eq!(row["first_punch"], "2026-12-01 07:59:00");
    assert_eq!(row["last_punch"], "2026-12-23 17:30:00");
    assert_eq!(row["user_id_on_device"], "1");
    let days = row["days"].as_array().unwrap();
    assert_eq!(days.len(), 3);
    assert_eq!(days[0]["date"], "2026-12-01");
    assert_eq!(days[0]["first_punch"], "2026-12-01 07:59:00");
    assert_eq!(days[0]["last_punch"], "2026-12-01 07:59:00");
    assert_eq!(days[0]["punch_count"], 1);

    let empty = app
        .call("GET", "/api/v1/reports/monthly?month=2026-11", "", &headers)
        .await;
    assert_eq!(empty.json()["count"], 0);
    for bad_month in ["2026-13", "2026-1", "banana"] {
        let bad = app
            .call(
                "GET",
                &format!("/api/v1/reports/monthly?month={bad_month}"),
                "",
                &headers,
            )
            .await;
        assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{bad_month}");
    }
}

#[tokio::test]
async fn monthly_report_filters_by_normalized_user_id_and_search() {
    let (app, admin) = seeded_app().await;
    app.store
        .upsert_employees(
            "192.168.1.201",
            4370,
            &[("00123456".to_string(), "Binh Tran".to_string())],
            "admin",
        )
        .unwrap();
    app.store
        .insert_attendance(
            &[zk_store::AttendanceInsert {
                device_ip: "192.168.1.201".to_string(),
                device_port: 4370,
                user_id_on_device: "00123456".to_string(),
                timestamp: "2026-12-10 08:00:00".to_string(),
                status: 1,
                punch: 0,
                source: "history".to_string(),
            }],
            "admin",
        )
        .unwrap();
    let headers = [("Authorization", admin.as_str())];

    let by_user = app
        .call(
            "GET",
            "/api/v1/reports/monthly?month=2026-12&user_id=123456",
            "",
            &headers,
        )
        .await;
    assert_eq!(by_user.status, StatusCode::OK, "{}", by_user.text());
    let body = by_user.json();
    assert_eq!(body["count"], 1);
    assert_eq!(body["rows"][0]["user_id_on_device"], "00123456");
    assert_eq!(body["rows"][0]["days"].as_array().unwrap().len(), 1);

    let by_name = app
        .call(
            "GET",
            "/api/v1/reports/monthly?month=2026-12&search=binh",
            "",
            &headers,
        )
        .await;
    assert_eq!(by_name.status, StatusCode::OK, "{}", by_name.text());
    assert_eq!(by_name.json()["count"], 1);
    assert_eq!(by_name.json()["rows"][0]["user_id_on_device"], "00123456");
}

#[tokio::test]
async fn export_csv_and_xlsx_with_filters_and_audit() {
    let (app, admin) = seeded_app().await;
    let headers = [("Authorization", admin.as_str())];

    let csv = app
        .call(
            "GET",
            "/api/v1/export/attendance.csv?from=2026-12-01&to=2026-12-31",
            "",
            &headers,
        )
        .await;
    assert_eq!(csv.status, StatusCode::OK, "{}", csv.text());
    assert_eq!(csv.header("content-type"), Some("text/csv; charset=utf-8"));
    assert!(csv
        .header("content-disposition")
        .is_some_and(|value| value.contains("attendance.csv")));
    assert!(csv.body.starts_with(b"\xEF\xBB\xBF"), "CSV must carry BOM");
    let text = csv.text();
    assert!(text.contains("timestamp,device_ip,device_port,user_id,user_name"));
    assert!(text.contains("2026-12-23 17:30:00,192.168.1.201,4370,1,An"));
    assert_eq!(text.matches("192.168.1.201").count(), 3);

    let filtered = app
        .call(
            "GET",
            "/api/v1/export/attendance.csv?search=zzz",
            "",
            &headers,
        )
        .await;
    assert_eq!(filtered.text().matches("192.168.1.201").count(), 0);

    let xlsx = app
        .call("GET", "/api/v1/export/attendance.xlsx", "", &headers)
        .await;
    assert_eq!(xlsx.status, StatusCode::OK);
    assert_eq!(
        xlsx.header("content-type"),
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
    );
    assert!(xlsx.body.starts_with(b"PK\x03\x04"), "xlsx is a zip");

    // Exports are audit-logged.
    let audit = app.call("GET", "/api/v1/audit-log", "", &headers).await;
    let audit_body = audit.json();
    let actions: Vec<&str> = audit_body["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| entry["action"].as_str())
        .collect();
    assert!(actions.contains(&"export_attendance"), "{actions:?}");
}

#[tokio::test]
async fn dashboard_endpoints_require_auth_and_allow_viewer() {
    let (app, admin) = seeded_app().await;
    // No credentials after setup: 401 everywhere, dashboard HTML exempt.
    for target in [
        "/api/v1/stats/overview",
        "/api/v1/stored/employees",
        "/api/v1/reports/monthly",
        "/api/v1/export/attendance.csv",
        "/api/v1/export/attendance.xlsx",
    ] {
        assert_eq!(
            app.get(target).await.status,
            StatusCode::UNAUTHORIZED,
            "{target}"
        );
    }
    assert_eq!(app.get("/").await.status, StatusCode::OK);

    // Viewer: read + export allowed.
    let headers = [("Authorization", admin.as_str())];
    app.call(
        "POST",
        "/api/v1/users",
        r#"{"username":"viewer","password":"viewer-password","role":"viewer"}"#,
        &headers,
    )
    .await;
    let login = app
        .call(
            "POST",
            "/api/v1/auth/login",
            r#"{"username":"viewer","password":"viewer-password"}"#,
            &[],
        )
        .await;
    let viewer = format!("Bearer {}", login.json()["token"].as_str().unwrap());
    let viewer_headers = [("Authorization", viewer.as_str())];
    for target in [
        "/api/v1/stats/overview",
        "/api/v1/stored/employees",
        "/api/v1/reports/monthly?month=2026-12",
        "/api/v1/export/attendance.csv",
        "/api/v1/export/attendance.xlsx",
    ] {
        assert_eq!(
            app.call("GET", target, "", &viewer_headers).await.status,
            StatusCode::OK,
            "{target}"
        );
    }
}

// ---- database backup / restore (admin) ----

/// Create a viewer account and return its bearer header value.
async fn create_viewer(app: &TestApp, admin: &str) -> String {
    let headers = [("Authorization", admin)];
    let created = app
        .call(
            "POST",
            "/api/v1/users",
            r#"{"username":"viewer","password":"viewer-password","role":"viewer"}"#,
            &headers,
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text());
    let login = app
        .call(
            "POST",
            "/api/v1/auth/login",
            r#"{"username":"viewer","password":"viewer-password"}"#,
            &[],
        )
        .await;
    format!("Bearer {}", login.json()["token"].as_str().unwrap())
}

#[tokio::test]
async fn backup_restore_admin_only_and_roundtrip() {
    let (app, admin) = seeded_app().await;
    let headers = [("Authorization", admin.as_str())];

    // Anonymous: 401 on both endpoints.
    assert_eq!(
        app.get("/api/v1/admin/backup").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.call_bytes(
            "POST",
            "/api/v1/admin/restore?confirm=true",
            vec![1, 2, 3],
            &[]
        )
        .await
        .status,
        StatusCode::UNAUTHORIZED
    );

    // Viewer: 403 on both endpoints.
    let viewer = create_viewer(&app, &admin).await;
    let viewer_headers = [("Authorization", viewer.as_str())];
    assert_eq!(
        app.call("GET", "/api/v1/admin/backup", "", &viewer_headers)
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.call_bytes(
            "POST",
            "/api/v1/admin/restore?confirm=true",
            vec![1, 2, 3],
            &viewer_headers,
        )
        .await
        .status,
        StatusCode::FORBIDDEN
    );

    // Admin download: standalone SQLite file with a dated filename.
    let backup = app.call("GET", "/api/v1/admin/backup", "", &headers).await;
    assert_eq!(backup.status, StatusCode::OK, "{}", backup.text());
    assert_eq!(
        backup.header("content-type"),
        Some("application/octet-stream")
    );
    let disposition = backup.header("content-disposition").unwrap_or_default();
    assert!(
        disposition.contains("attachment")
            && disposition.contains("zk-attendance-backup-")
            && disposition.contains(".db"),
        "content-disposition: {disposition}"
    );
    assert!(
        backup.body.starts_with(b"SQLite format 3\0"),
        "backup must carry the SQLite header"
    );

    // Mutate after the backup: this user must vanish on restore.
    let created = app
        .call(
            "POST",
            "/api/v1/users",
            r#"{"username":"extra","password":"extra-password","role":"viewer"}"#,
            &headers,
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text());

    // Missing/false confirm: 400, nothing restored.
    for target in [
        "/api/v1/admin/restore",
        "/api/v1/admin/restore?confirm=false",
    ] {
        let response = app
            .call_bytes("POST", target, backup.body.clone(), &headers)
            .await;
        assert_eq!(response.status, StatusCode::BAD_REQUEST, "{target}");
        assert!(response.json()["error"].is_string());
    }

    // Invalid upload: 400, current data intact.
    let invalid = app
        .call_bytes(
            "POST",
            "/api/v1/admin/restore?confirm=true",
            b"definitely not a database".to_vec(),
            &headers,
        )
        .await;
    assert_eq!(
        invalid.status,
        StatusCode::BAD_REQUEST,
        "{}",
        invalid.text()
    );
    let users = app.call("GET", "/api/v1/users", "", &headers).await;
    assert!(
        users.text().contains("\"extra\""),
        "failed restore must keep current data: {}",
        users.text()
    );

    // Real restore: replaces everything since the backup.
    let restored = app
        .call_bytes(
            "POST",
            "/api/v1/admin/restore?confirm=true",
            backup.body.clone(),
            &headers,
        )
        .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text());
    assert_eq!(restored.json()["status"], "ok");
    assert_eq!(
        restored.json()["schema_version"],
        zk_store::migrations::latest_version()
    );

    // The admin session existed in the backup, so it still works;
    // the post-backup user is gone and attendance survived.
    let users = app.call("GET", "/api/v1/users", "", &headers).await;
    assert_eq!(users.status, StatusCode::OK, "{}", users.text());
    assert!(!users.text().contains("\"extra\""), "{}", users.text());
    let attendance = app
        .call("GET", "/api/v1/stored/attendance", "", &headers)
        .await;
    assert_eq!(attendance.json()["total"], 3);

    // Audit trail: the download was recorded before the snapshot (so
    // it is inside the backup) and the restore after it (into the
    // restored database).
    let audit = app.call("GET", "/api/v1/audit-log", "", &headers).await;
    let audit_body = audit.json();
    let actions: Vec<&str> = audit_body["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|entry| entry["action"].as_str())
        .collect();
    assert!(actions.contains(&"backup_download"), "{actions:?}");
    assert!(actions.contains(&"restore_database"), "{actions:?}");
}

#[tokio::test]
async fn restore_body_limit_is_route_specific() {
    let app = app();
    let admin = app.setup_admin().await;
    let headers = [("Authorization", admin.as_str())];
    // Over the global 1 MB cap, well under the restore cap: the
    // upload reaches validation and fails as invalid (400), not 413.
    let big = vec![0u8; 1536 * 1024];
    let response = app
        .call_bytes(
            "POST",
            "/api/v1/admin/restore?confirm=true",
            big.clone(),
            &headers,
        )
        .await;
    assert_eq!(
        response.status,
        StatusCode::BAD_REQUEST,
        "{}",
        response.text()
    );

    // Other routes keep the 1 MB cap.
    let response = app.call_bytes("POST", "/api/v1/users", big, &headers).await;
    assert_eq!(
        response.status,
        StatusCode::PAYLOAD_TOO_LARGE,
        "{}",
        response.text()
    );
}

#[tokio::test]
async fn timezone_header_converts_audit_timestamps() {
    let app = app();
    let token = app.setup_admin().await;
    let bearer = token;

    // No header: UTC with Z, audit fields present.
    let response = app
        .call(
            "GET",
            "/api/v1/users",
            "",
            &[("authorization", bearer.as_str())],
        )
        .await;
    assert_eq!(response.status, StatusCode::OK);
    let user = &response.json()["users"][0];
    assert!(user["created_at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(user["created_by"], "admin");
    assert_eq!(user["modified_by"], "admin");

    // Asia/Bangkok: same instant at +07:00.
    let response = app
        .call(
            "GET",
            "/api/v1/users",
            "",
            &[
                ("authorization", bearer.as_str()),
                ("x-timezone", "Asia/Bangkok"),
            ],
        )
        .await;
    assert_eq!(response.status, StatusCode::OK);
    let converted = response.json()["users"][0]["created_at"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(converted.ends_with("+07:00"), "got {converted}");

    // Fixed offset form works too.
    let response = app
        .call(
            "GET",
            "/api/v1/users",
            "",
            &[("authorization", bearer.as_str()), ("x-timezone", "+07:00")],
        )
        .await;
    assert_eq!(response.status, StatusCode::OK);
    assert_eq!(
        response.json()["users"][0]["created_at"].as_str().unwrap(),
        converted
    );

    // Invalid timezone is a clear 400, not a silent fallback.
    let response = app
        .call(
            "GET",
            "/api/v1/users",
            "",
            &[
                ("authorization", bearer.as_str()),
                ("x-timezone", "Mars/Olympus"),
            ],
        )
        .await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);
    assert!(response.json()["error"]
        .as_str()
        .unwrap()
        .contains("X-Timezone"));
}

#[tokio::test]
async fn backfill_job_reports_progress_and_result() {
    let app = app();
    let admin = app.setup_admin().await;
    let headers = [("Authorization", admin.as_str())];

    // Viewer cannot start or poll jobs.
    let viewer = create_viewer(&app, &admin).await;
    let forbidden = app
        .call(
            "POST",
            "/api/v1/jobs/backfill",
            r#"{"ip":"192.168.1.201"}"#,
            &[("Authorization", viewer.as_str())],
        )
        .await;
    assert_eq!(forbidden.status, StatusCode::FORBIDDEN);

    // Start: 202 with a running snapshot.
    let started = app
        .call(
            "POST",
            "/api/v1/jobs/backfill",
            r#"{"ip":"192.168.1.201"}"#,
            &headers,
        )
        .await;
    assert_eq!(started.status, StatusCode::ACCEPTED, "{}", started.text());
    let job = started.json();
    assert_eq!(job["kind"], "backfill");
    assert_eq!(job["device"]["ip"], "192.168.1.201");
    let id = job["id"].as_str().unwrap().to_string();

    // Poll to completion; stub gateway reports download progress and
    // the persisting phase reports stored counts.
    let mut final_job = serde_json::Value::Null;
    for _ in 0..200 {
        let polled = app
            .call("GET", &format!("/api/v1/jobs/{id}"), "", &headers)
            .await;
        assert_eq!(polled.status, StatusCode::OK);
        final_job = polled.json();
        if final_job["state"] != "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(final_job["state"], "done", "{final_job}");
    assert_eq!(final_job["phase"], "done");
    assert_eq!(final_job["percent"], 100.0);
    assert_eq!(final_job["processed"], 3);
    assert_eq!(final_job["total"], 3);
    assert_eq!(final_job["stored"], 3);
    assert_eq!(final_job["result"]["mode"], "backfill");
    assert_eq!(final_job["result"]["downloaded"], 3);
    assert_eq!(final_job["result"]["stored"], 3);
    assert!(final_job["finished_at"].is_string());

    // Unknown job is a 404; list shows the finished job first.
    let missing = app.call("GET", "/api/v1/jobs/job-nope", "", &headers).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    let list = app.call("GET", "/api/v1/jobs", "", &headers).await;
    assert_eq!(list.json()["jobs"][0]["id"], id);

    // Scan job validates the range synchronously.
    let bad_scan = app
        .call("POST", "/api/v1/jobs/scan?range=banana", "", &headers)
        .await;
    assert_eq!(bad_scan.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn daily_report_computes_shifts_filters_and_paginates() {
    use zk_store::AttendanceInsert;
    let app = app();
    let admin = app.setup_admin().await;
    let headers = [
        ("Authorization", admin.as_str()),
        ("X-Timezone", "Asia/Bangkok"),
    ];
    app.store
        .upsert_employees(
            "10.0.0.1",
            4370,
            &[
                ("00000001".to_string(), "An Nguyen".to_string()),
                ("00000002".to_string(), "Binh Tran".to_string()),
            ],
            "test",
        )
        .unwrap();
    let rec = |uid: &str, ts: &str| AttendanceInsert {
        device_ip: "10.0.0.1".to_string(),
        device_port: 4370,
        user_id_on_device: uid.to_string(),
        timestamp: ts.to_string(),
        status: 1,
        punch: 0,
        source: "history".to_string(),
    };
    app.store
        .insert_attendance(
            &[
                rec("00000001", "2026-12-24 07:25:00"),
                rec("00000001", "2026-12-24 16:35:00"),
                rec("00000002", "2026-12-24 21:55:00"),
                rec("00000002", "2026-12-25 07:05:00"),
            ],
            "test",
        )
        .unwrap();

    let all = app
        .call(
            "GET",
            "/api/v1/reports/daily?from=2026-12-24&to=2026-12-24&limit=1&offset=0",
            "",
            &headers,
        )
        .await;
    assert_eq!(all.status, StatusCode::OK);
    let body = all.json();
    assert_eq!(body["total"], 2);
    assert_eq!(body["count"], 1);
    assert_eq!(body["rows"][0]["user_id_on_device"], "00000001");
    assert_eq!(body["rows"][0]["user_name"], "An Nguyen");
    assert_eq!(body["rows"][0]["shift"], "OFFICE");
    assert_eq!(body["rows"][0]["work_minutes"], 490);

    let shift3 = app
        .call(
            "GET",
            "/api/v1/reports/daily?from=2026-12-24&to=2026-12-24&shift_code=SHIFT_3",
            "",
            &headers,
        )
        .await;
    assert_eq!(shift3.status, StatusCode::OK);
    let s3 = shift3.json();
    assert_eq!(s3["total"], 1);
    assert_eq!(s3["rows"][0]["user_id_on_device"], "00000002");
    assert_eq!(s3["rows"][0]["check_out"], "2026-12-25 07:05:00");
    assert_eq!(s3["rows"][0]["crosses_midnight"], true);

    let search = app
        .call(
            "GET",
            "/api/v1/reports/daily?from=2026-12-24&to=2026-12-24&search=binh",
            "",
            &headers,
        )
        .await;
    assert_eq!(search.json()["total"], 1);
    assert_eq!(search.json()["rows"][0]["user_id_on_device"], "00000002");

    let bad = app
        .call(
            "GET",
            "/api/v1/reports/daily?from=2026-12-25&to=2026-12-24",
            "",
            &headers,
        )
        .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn auto_live_get_and_put_admin_only() {
    let app = app();
    let admin = app.setup_admin().await;
    let admin_hdr = [("Authorization", admin.as_str())];

    let initial = app.call("GET", "/api/v1/live/auto", "", &admin_hdr).await;
    assert_eq!(initial.status, StatusCode::OK);
    assert_eq!(initial.json()["enabled"], false);
    assert_eq!(initial.json()["locked"], false);

    let enable = app
        .call(
            "PUT",
            "/api/v1/live/auto",
            r#"{"enabled":true}"#,
            &admin_hdr,
        )
        .await;
    assert_eq!(enable.status, StatusCode::OK);
    assert_eq!(enable.json()["enabled"], true);

    let disable = app
        .call(
            "PUT",
            "/api/v1/live/auto",
            r#"{"enabled":false}"#,
            &admin_hdr,
        )
        .await;
    assert_eq!(disable.status, StatusCode::OK);
    assert_eq!(disable.json()["enabled"], false);

    let wrong = app.call("POST", "/api/v1/live/auto", "", &admin_hdr).await;
    assert_eq!(wrong.status, StatusCode::METHOD_NOT_ALLOWED);
}
