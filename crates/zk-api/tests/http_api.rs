//! Integration tests for the HTTP contract, through the public library
//! API with a stub device gateway (no socket, no real device).

use std::sync::Mutex;

use zk_api::application::DeviceService;
use zk_api::http::router::route;
use zk_api::http::{HttpConfig, Request, Response};
use zk_api::ports::{AttendanceOutcome, DeviceGateway, GatewayError, ProbeOutcome, ScanOutcome};
use zk_core::model::{AttendanceRecord, DeviceInfo, RecordSource};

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
    fn probe(&self, ip: &str, port: u16) -> Result<ProbeOutcome, GatewayError> {
        self.check()?;
        Ok(ProbeOutcome {
            device: DeviceInfo {
                ip: ip.to_string(),
                port,
                name: "Stub".to_string(),
                online: true,
                ..Default::default()
            },
            users: vec![("1".to_string(), "An".to_string())],
        })
    }

    fn scan(&self, targets: Vec<(String, u16)>) -> Result<ScanOutcome, GatewayError> {
        self.check()?;
        *self.scanned.lock().unwrap() = targets;
        Ok(ScanOutcome {
            devices: Vec::new(),
            found: 0,
            elapsed_ms: 12,
            stopped: false,
        })
    }

    fn attendance(&self, _ip: &str, _port: u16) -> Result<AttendanceOutcome, GatewayError> {
        self.check()?;
        Ok(AttendanceOutcome {
            records: vec![
                record("2026-12-01 07:59:00"),
                record("2026-12-15 08:01:00"),
                record("2026-12-23 17:30:00"),
            ],
            truncated: false,
        })
    }
}

fn service(gateway: StubGateway) -> DeviceService<StubGateway> {
    DeviceService::new(gateway, "172.16.1.0/24".to_string())
}

/// Router config for tests: docs on, token as given.
fn config(token: Option<&str>) -> HttpConfig {
    HttpConfig {
        token: token.map(str::to_string),
        docs_enabled: true,
    }
}

fn get(target: &str) -> Response {
    route(
        &Request::new("GET", target, ""),
        &config(None),
        &service(StubGateway::default()),
    )
}

#[test]
fn health_returns_200() {
    let response = get("/health");
    assert_eq!(response.status, 200);
    assert_eq!(response.json_body()["status"], "ok");
    assert!(response.json_body()["version"].is_string());
}

#[test]
fn unknown_path_returns_404() {
    let response = get("/nope");
    assert_eq!(response.status, 404);
    assert!(response.json_body()["error"].is_string());
}

#[test]
fn wrong_method_returns_405() {
    let response = route(
        &Request::new("POST", "/health", ""),
        &config(None),
        &service(StubGateway::default()),
    );
    assert_eq!(response.status, 405);
    assert_eq!(
        response.headers,
        vec![("Allow".to_string(), "GET".to_string())]
    );
}

#[test]
fn probe_rejects_bad_ip() {
    let response = route(
        &Request::new("POST", "/api/v1/devices/probe", r#"{"ip":"300.1.1.1"}"#),
        &config(None),
        &service(StubGateway::default()),
    );
    assert_eq!(response.status, 400);
}

#[test]
fn probe_rejects_invalid_json_and_missing_ip() {
    for body in ["not json", "{}", r#"{"ip":"192.168.1.201","port":0}"#] {
        let response = route(
            &Request::new("POST", "/api/v1/devices/probe", body),
            &config(None),
            &service(StubGateway::default()),
        );
        assert_eq!(response.status, 400, "body: {body}");
    }
}

#[test]
fn probe_returns_device_and_users() {
    let response = route(
        &Request::new("POST", "/api/v1/devices/probe", r#"{"ip":"192.168.1.201"}"#),
        &config(None),
        &service(StubGateway::default()),
    );
    assert_eq!(response.status, 200);
    assert_eq!(response.json_body()["device"]["ip"], "192.168.1.201");
    assert_eq!(response.json_body()["device"]["port"], 4370);
    assert_eq!(response.json_body()["users"][0]["user_id"], "1");
    assert_eq!(response.json_body()["users"][0]["name"], "An");
}

#[test]
fn token_is_required_when_configured() {
    let service = service(StubGateway::default());

    let missing = route(
        &Request::new("GET", "/health", ""),
        &config(Some("s3cret")),
        &service,
    );
    assert_eq!(missing.status, 401);

    let wrong = Request::new("GET", "/health", "").with_header("X-Api-Key", "wrong");
    assert_eq!(route(&wrong, &config(Some("s3cret")), &service).status, 401);

    let right = Request::new("GET", "/health", "").with_header("x-api-key", "s3cret");
    assert_eq!(route(&right, &config(Some("s3cret")), &service).status, 200);
}

#[test]
fn scan_range_is_capped() {
    let gateway = StubGateway::default();
    // /16 is inside the zk-core parser limit but over the API cap.
    let response = route(
        &Request::new("GET", "/api/v1/devices?range=10.0.0.0%2F16", ""),
        &config(None),
        &service(gateway),
    );
    assert_eq!(response.status, 400);
}

#[test]
fn scan_uses_default_range() {
    let response = get("/api/v1/devices");
    assert_eq!(response.status, 200);
    assert_eq!(response.json_body()["range"], "172.16.1.0/24");
    assert_eq!(response.json_body()["found"], 0);
}

#[test]
fn scan_rejects_bad_range() {
    let response = get("/api/v1/devices?range=banana");
    assert_eq!(response.status, 400);
}

#[test]
fn attendance_filters_by_date() {
    let response = get("/api/v1/attendance?ip=192.168.1.201&from=2026-12-15&to=2026-12-23");
    assert_eq!(response.status, 200);
    // Bare dates cover both days in full: 15th and 23rd records stay.
    assert_eq!(response.json_body()["count"], 2);
    assert_eq!(response.json_body()["device"], "192.168.1.201");
    assert_eq!(response.json_body()["port"], 4370);
    assert_eq!(
        response.json_body()["records"][0]["timestamp"],
        "2026-12-15 08:01:00"
    );
}

#[test]
fn attendance_validates_parameters() {
    for target in [
        "/api/v1/attendance",
        "/api/v1/attendance?ip=banana",
        "/api/v1/attendance?ip=192.168.1.201&from=15-12-2026",
        "/api/v1/attendance?ip=192.168.1.201&from=2026-12-23&to=2026-12-01",
        "/api/v1/attendance?ip=192.168.1.201&port=99999",
    ] {
        let response = get(target);
        assert_eq!(response.status, 400, "target: {target}");
    }
}

#[test]
fn gateway_errors_map_to_502_and_504() {
    for (fail_with, expected) in [(502, 502), (504, 504)] {
        let gateway = StubGateway {
            fail_with: Some(fail_with),
            ..Default::default()
        };
        let response = route(
            &Request::new("POST", "/api/v1/devices/probe", r#"{"ip":"192.168.1.201"}"#),
            &config(None),
            &service(gateway),
        );
        assert_eq!(response.status, expected);
        assert!(response.json_body()["error"].is_string());
    }
}

#[test]
fn docs_page_is_self_contained_html() {
    let response = get("/docs");
    assert_eq!(response.status, 200);
    assert_eq!(response.content_type, "text/html; charset=utf-8");
    let html = response.body_text();
    for path in [
        "/health",
        "/api/v1/devices/probe",
        "/api/v1/devices",
        "/api/v1/attendance",
        "/openapi.json",
    ] {
        assert!(html.contains(path), "docs page missing {path}");
    }
    // Guide sections (read-while-testing layout with TOC anchors).
    for anchor in [
        "overview",
        "quickstart",
        "config",
        "auth",
        "workflow",
        "health",
        "probe",
        "devices",
        "attendance",
        "errors",
        "troubleshooting",
        "integration",
        "openapi",
    ] {
        assert!(
            html.contains(&format!("<section id=\"{anchor}\"")),
            "docs page missing section {anchor}"
        );
        assert!(
            html.contains(&format!("href=\"#{anchor}\"")),
            "docs TOC missing link {anchor}"
        );
    }
    // Multilingual switcher: vi / en / zh-CN / zh-TW.
    for lang in ["vi", "en", "zh-CN", "zh-TW"] {
        assert!(
            html.contains(&format!("data-lang=\"{lang}\"")),
            "docs page missing language {lang}"
        );
    }
    // Offline/Falcon-safe: no external assets of any kind. The only
    // absolute URLs allowed are localhost examples in the guide text.
    let without_localhost = html.replace("http://127.0.0.1", "");
    assert!(
        !without_localhost.contains("http://"),
        "external http reference in docs"
    );
    assert!(
        !without_localhost.contains("https://"),
        "external https reference in docs"
    );
    assert!(!html.contains("<script src"), "external script in docs");
    assert!(!html.contains("<link"), "external stylesheet in docs");
    // Security headers on the page.
    let header = |name: &str| {
        response
            .headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(header("X-Content-Type-Options"), Some("nosniff"));
    assert_eq!(header("X-Frame-Options"), Some("DENY"));
    assert!(header("Content-Security-Policy").is_some_and(|csp| csp.contains("default-src 'none'")));
    assert_eq!(header("Referrer-Policy"), Some("no-referrer"));
}

#[test]
fn docs_i18n_dictionaries_have_identical_keys() {
    let html = get("/docs").body_text();
    // The dictionary is embedded as JSON between the i18n markers.
    let start = html.find("const I18N = ").expect("i18n dictionary") + "const I18N = ".len();
    let end = html.find(";\n// </i18n>").expect("i18n end marker");
    let dict: serde_json::Value =
        serde_json::from_str(&html[start..end]).expect("i18n dictionary is valid JSON");
    let dict = dict.as_object().expect("i18n dictionary is an object");
    let languages: Vec<&String> = dict.keys().collect();
    assert_eq!(languages.len(), 4, "expected 4 languages: {languages:?}");
    let mut reference: Option<Vec<&String>> = None;
    for lang in ["vi", "en", "zh-CN", "zh-TW"] {
        let entries = dict[lang]
            .as_object()
            .unwrap_or_else(|| panic!("missing language {lang}"));
        assert!(
            entries.len() > 100,
            "{lang} dictionary too small: {} keys",
            entries.len()
        );
        assert!(
            entries
                .values()
                .all(|v| v.as_str().is_some_and(|s| !s.is_empty())),
            "{lang} has empty translations"
        );
        let mut keys: Vec<&String> = entries.keys().collect();
        keys.sort();
        match &reference {
            None => reference = Some(keys),
            Some(expected) => assert_eq!(&keys, expected, "{lang} key set differs"),
        }
    }
}

#[test]
fn openapi_spec_is_valid_and_complete() {
    let response = get("/openapi.json");
    assert_eq!(response.status, 200);
    assert_eq!(response.content_type, "application/json");
    let spec = response.json_body();
    assert!(spec["openapi"]
        .as_str()
        .is_some_and(|v| v.starts_with("3.")));
    let paths = spec["paths"].as_object().expect("paths object");
    for path in [
        "/health",
        "/api/v1/devices/probe",
        "/api/v1/devices",
        "/api/v1/attendance",
    ] {
        assert!(paths.contains_key(path), "openapi missing {path}");
    }
    assert_eq!(
        spec["components"]["securitySchemes"]["ApiKeyAuth"]["name"],
        "X-Api-Key"
    );
    assert!(spec["components"]["schemas"]["Error"].is_object());
}

#[test]
fn root_redirects_to_docs() {
    let response = get("/");
    assert_eq!(response.status, 302);
    assert_eq!(
        response.headers,
        vec![("Location".to_string(), "/docs".to_string())]
    );
}

#[test]
fn docs_are_exempt_from_token_but_api_is_not() {
    let service = service(StubGateway::default());
    let config = config(Some("s3cret"));
    for target in ["/docs", "/openapi.json", "/"] {
        let response = route(&Request::new("GET", target, ""), &config, &service);
        assert_ne!(response.status, 401, "target: {target}");
    }
    let health = route(&Request::new("GET", "/health", ""), &config, &service);
    assert_eq!(health.status, 401);
}

#[test]
fn docs_disabled_returns_404() {
    let service = service(StubGateway::default());
    let config = HttpConfig {
        token: None,
        docs_enabled: false,
    };
    for target in ["/docs", "/openapi.json", "/"] {
        let response = route(&Request::new("GET", target, ""), &config, &service);
        assert_eq!(response.status, 404, "target: {target}");
    }
    // API endpoints are unaffected.
    let health = route(&Request::new("GET", "/health", ""), &config, &service);
    assert_eq!(health.status, 200);
}

#[test]
fn docs_wrong_method_returns_405() {
    for target in ["/docs", "/openapi.json", "/"] {
        let response = route(
            &Request::new("POST", target, ""),
            &config(None),
            &service(StubGateway::default()),
        );
        assert_eq!(response.status, 405, "target: {target}");
        assert_eq!(
            response.headers,
            vec![("Allow".to_string(), "GET".to_string())]
        );
    }
}
