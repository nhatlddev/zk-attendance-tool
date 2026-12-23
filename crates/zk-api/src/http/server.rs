//! Minimal HTTP/1.1 server on `std::net::TcpListener`.
//!
//! One thread per connection, one request per connection
//! (`Connection: close`). Request head/body sizes are capped; API
//! payloads are tiny, so anything larger is a client bug or abuse.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::request::Request;
use super::response::Response;
use super::router::{self, HttpConfig};
use crate::application::DeviceService;
use crate::error::ApiError;
use crate::ports::DeviceGateway;

/// Refuse request heads / bodies larger than this.
const MAX_HEAD_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;

/// Bind `addr` and serve forever. Returns only on bind failure.
pub fn serve<G: DeviceGateway + 'static>(
    addr: SocketAddr,
    config: HttpConfig,
    service: Arc<DeviceService<G>>,
) -> Result<(), ApiError> {
    let listener = TcpListener::bind(addr).map_err(|source| ApiError::Bind { addr, source })?;
    println!(
        "zk-api {} listening on http://{addr}",
        env!("CARGO_PKG_VERSION")
    );
    if config.docs_enabled {
        println!("zk-api docs/test page: http://{addr}/docs");
    }

    let config = Arc::new(config);
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let config = Arc::clone(&config);
                let service = Arc::clone(&service);
                thread::spawn(move || {
                    handle_connection(stream, &config, &service);
                });
            }
            Err(err) => eprintln!("zk-api: accept failed: {err}"),
        }
    }
    Ok(())
}

fn handle_connection<G: DeviceGateway>(
    mut stream: TcpStream,
    config: &HttpConfig,
    service: &DeviceService<G>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));
    let response = match read_request(&mut stream) {
        Ok(Some(request)) => router::route(&request, config, service),
        Ok(None) => return, // client connected and went away without a request
        Err(message) => Response::from_error(&ApiError::bad_request(message)),
    };
    let _ = stream.write_all(&response.to_wire());
    let _ = stream.flush();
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

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
