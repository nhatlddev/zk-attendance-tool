//! `zk-api`: a small localhost HTTP/JSON API over `zk-core`.
//!
//! Attendance data is personnel data, so the server binds `127.0.0.1:8787`
//! by default. Set `ZK_API_BIND` to listen elsewhere; a non-loopback bind
//! is refused unless `ZK_API_TOKEN` is also set, in which case every
//! request must carry that token in the `X-Api-Key` header.
//!
//! Environment variables:
//! - `ZK_API_BIND` — listen address, default `127.0.0.1:8787`.
//! - `ZK_API_TOKEN` — optional API key required in the `X-Api-Key` header.
//! - `ZK_DEVICE_PASSWORD` — ZKTeco device communication password (default 0).

#![forbid(unsafe_code)]

mod backend;
mod router;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use zk_core::model::Settings;

use backend::RealBackend;
use router::{ApiConfig, Request, Response};

const DEFAULT_BIND: &str = "127.0.0.1:8787";
/// Refuse request heads / bodies larger than this; API payloads are tiny.
const MAX_HEAD_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;

fn main() {
    if let Err(err) = run() {
        eprintln!("zk-api: {err}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let bind = std::env::var("ZK_API_BIND").unwrap_or_else(|_| DEFAULT_BIND.to_string());
    let addr: SocketAddr = bind
        .parse()
        .map_err(|_| format!("ZK_API_BIND is not a valid socket address: {bind}"))?;
    let token = std::env::var("ZK_API_TOKEN")
        .ok()
        .filter(|token| !token.is_empty());
    if !addr.ip().is_loopback() && token.is_none() {
        return Err(format!(
            "refusing to bind non-loopback address {addr} without ZK_API_TOKEN set"
        ));
    }

    let mut settings = Settings::default();
    if let Ok(raw) = std::env::var("ZK_DEVICE_PASSWORD") {
        settings.password = raw
            .trim()
            .parse()
            .map_err(|_| "ZK_DEVICE_PASSWORD must be a number".to_string())?;
    }

    let config = Arc::new(ApiConfig {
        token,
        default_range: settings.range.clone(),
    });
    let backend = Arc::new(RealBackend::new(settings));

    let listener = TcpListener::bind(addr).map_err(|err| format!("cannot bind {addr}: {err}"))?;
    println!(
        "zk-api {} listening on http://{addr}",
        env!("CARGO_PKG_VERSION")
    );

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let config = Arc::clone(&config);
                let backend = Arc::clone(&backend);
                thread::spawn(move || handle_connection(stream, &config, &backend));
            }
            Err(err) => eprintln!("zk-api: accept failed: {err}"),
        }
    }
    Ok(())
}

fn handle_connection(mut stream: TcpStream, config: &ApiConfig, backend: &RealBackend) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let response = match read_request(&mut stream) {
        Ok(Some(request)) => router::route(&request, config, backend),
        Ok(None) => return, // client connected and went away without a request
        Err(message) => Response {
            status: 400,
            body: serde_json::json!({ "error": message }),
            headers: Vec::new(),
        },
    };
    let _ = write_response(&mut stream, &response);
}

/// Read one HTTP request: request line, headers and `Content-Length` body.
fn read_request(stream: &mut TcpStream) -> Result<Option<Request>, String> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end = loop {
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        if buf.len() > MAX_HEAD_BYTES {
            return Err("request headers too large".to_string());
        }
        let read = stream
            .read(&mut chunk)
            .map_err(|err| format!("cannot read request: {err}"))?;
        if read == 0 {
            return if buf.is_empty() {
                Ok(None)
            } else {
                Err("connection closed before the request was complete".to_string())
            };
        }
        buf.extend_from_slice(&chunk[..read]);
    };

    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_ascii_uppercase();
    let target = parts.next().unwrap_or_default().to_string();
    if method.is_empty() || target.is_empty() {
        return Err("malformed request line".to_string());
    }

    let mut headers = Vec::new();
    let mut content_length = 0usize;
    let mut expect_continue = false;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim().to_string();
        let value = value.trim().to_string();
        if name.eq_ignore_ascii_case("content-length") {
            content_length = value
                .parse()
                .map_err(|_| "invalid Content-Length header".to_string())?;
        } else if name.eq_ignore_ascii_case("expect") && value.eq_ignore_ascii_case("100-continue")
        {
            expect_continue = true;
        }
        headers.push((name, value));
    }
    if content_length > MAX_BODY_BYTES {
        return Err("request body too large".to_string());
    }
    if expect_continue {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }

    let mut body = buf.split_off(head_end);
    while body.len() < content_length {
        let read = stream
            .read(&mut chunk)
            .map_err(|err| format!("cannot read request body: {err}"))?;
        if read == 0 {
            return Err("connection closed before the request body was complete".to_string());
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(content_length);

    let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
    Ok(Some(Request {
        method,
        path: path.to_string(),
        query: query.to_string(),
        headers,
        body,
    }))
}

fn write_response(stream: &mut TcpStream, response: &Response) -> std::io::Result<()> {
    let body = serde_json::to_vec(&response.body).unwrap_or_else(|_| b"{}".to_vec());
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        reason_phrase(response.status),
        body.len()
    );
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(&body)?;
    stream.flush()
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        502 => "Bad Gateway",
        504 => "Gateway Timeout",
        _ => "Unknown",
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
