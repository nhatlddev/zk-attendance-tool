//! Outbound webhooks for new live punches.
//!
//! When `ZK_WEBHOOK_URL` is configured, every newly persisted live
//! punch is POSTed as JSON:
//!
//! ```json
//! {"event":"punch","device":{"ip":"192.168.1.201","port":4370},
//!  "record":{...},"ts":"2026-12-23T09:00:00Z"}
//! ```
//!
//! With `ZK_WEBHOOK_SECRET` set, the request carries
//! `X-Zk-Signature: sha256=<hex HMAC-SHA256 of the raw body>` so the
//! receiver can verify authenticity. Delivery is best-effort: 5 s
//! timeout, one retry, failures audit-logged, never blocking the live
//! stream. Sync-inserted records do not fire webhooks (live only), so
//! a backfill cannot flood the receiver.
//!
//! Transport is `ureq` (blocking, run via `spawn_blocking`) with
//! rustls/ring — much smaller than reqwest/hyper for one POST, and
//! https works without OpenSSL or extra Windows build tooling.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use zk_core::model::AttendanceRecord;
use zk_store::Store;

/// Webhook target from configuration.
#[derive(Debug, Clone)]
pub struct WebhookConfig {
    pub url: String,
    pub secret: Option<String>,
}

/// Fires punch webhooks; a no-op when unconfigured.
#[derive(Clone)]
pub struct WebhookNotifier {
    config: Option<WebhookConfig>,
    store: Arc<Store>,
}

impl WebhookNotifier {
    pub fn new(config: Option<WebhookConfig>, store: Arc<Store>) -> Self {
        if config.is_some() {
            // ureq's rustls-no-provider build needs a process-wide
            // crypto provider; ring avoids the aws-lc toolchain.
            #[allow(deprecated)] // ring provider: no aws-lc toolchain needed
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        Self { config, store }
    }

    pub fn is_enabled(&self) -> bool {
        self.config.is_some()
    }

    /// Queue delivery of one punch (fire-and-forget on a blocking
    /// thread; must be called from within a tokio runtime).
    pub fn punch(&self, ip: &str, port: u16, record: &AttendanceRecord) {
        let Some(config) = self.config.clone() else {
            return;
        };
        let body = punch_payload(ip, port, record).to_string();
        let store = Arc::clone(&self.store);
        let detail = format!("{ip}:{port} user {}", record.user_id);
        tokio::task::spawn_blocking(move || {
            if let Err(err) = deliver(&config, &body) {
                eprintln!("zk-api: webhook delivery failed ({detail}): {err}");
                let _ = store.audit("system", "webhook_failed", &format!("{detail}: {err}"));
            }
        });
    }
}

/// JSON payload for one punch webhook.
pub fn punch_payload(ip: &str, port: u16, record: &AttendanceRecord) -> Value {
    json!({
        "event": "punch",
        "device": { "ip": ip, "port": port },
        "record": record,
        "ts": zk_store::now_utc(),
    })
}

/// `sha256=<hex>` HMAC-SHA256 signature of `body` under `secret`.
pub fn sign(secret: &str, body: &str) -> String {
    format!(
        "sha256={}",
        hex(&hmac_sha256(secret.as_bytes(), body.as_bytes()))
    )
}

/// HMAC-SHA256 (RFC 2104) over the `sha2` crate — small enough to
/// implement directly instead of adding the `hmac` crate.
fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut key_block = [0u8; BLOCK];
    if key.len() > BLOCK {
        key_block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let inner: Vec<u8> = key_block.iter().map(|b| b ^ 0x36).collect();
    let outer: Vec<u8> = key_block.iter().map(|b| b ^ 0x5c).collect();
    let inner_hash = Sha256::digest([inner.as_slice(), message].concat());
    Sha256::digest([outer.as_slice(), inner_hash.as_slice()].concat()).into()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// POST the payload; one retry on failure. Blocking — call off-runtime.
fn deliver(config: &WebhookConfig, body: &str) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .build()
        .into();
    let mut last_error = String::new();
    for attempt in 0..2 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
        let mut request = agent
            .post(&config.url)
            .header("Content-Type", "application/json")
            .header("X-Zk-Event", "punch");
        if let Some(secret) = &config.secret {
            request = request.header("X-Zk-Signature", sign(secret, body));
        }
        match request.send(body) {
            Ok(response) if response.status().is_success() => return Ok(()),
            Ok(response) => last_error = format!("receiver returned HTTP {}", response.status()),
            Err(err) => last_error = err.to_string(),
        }
    }
    Err(last_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_matches_rfc4231_test_case_2() {
        // RFC 4231 TC2: key "Jefe", data "what do ya want for nothing?"
        assert_eq!(
            sign("Jefe", "what do ya want for nothing?"),
            "sha256=5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn payload_shape() {
        let record = AttendanceRecord {
            device: "192.168.1.201".into(),
            user_id: "7".into(),
            user_name: String::new(),
            timestamp: "2026-12-23 08:01:00".into(),
            status: 1,
            punch: 0,
            source: zk_core::model::RecordSource::Live,
            fetched_at: "2026-12-23 08:01:01".into(),
        };
        let payload = punch_payload("192.168.1.201", 4370, &record);
        assert_eq!(payload["event"], "punch");
        assert_eq!(payload["device"]["ip"], "192.168.1.201");
        assert_eq!(payload["device"]["port"], 4370);
        assert_eq!(payload["record"]["user_id"], "7");
        assert!(payload["ts"].is_string());
    }
}
