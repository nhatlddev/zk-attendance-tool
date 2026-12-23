# ZK Attendance Tool

A cross-platform desktop application (Rust + egui/eframe) for scanning, reading, and real-time tracing ZKTeco attendance terminals over LAN (TCP/UDP port 4370).

## Features

- **Network Scan** — CIDR / range / comma-separated IPs with optional `:port`; multi-threaded (1–256 threads); TCP 4370 handshake with automatic UDP fallback for legacy devices.
- **Device Info** — Name, serial, firmware, platform, MAC, device clock, user / record / fingerprint / face counts.
- **Historical Logs** — Full log download with employee-name lookup, 64-bit hash deduplication, filtering by keyword / device / date range / source.
- **Live Trace** — Real-time punch capture via `live_capture`; optional pre-load of on-device history before streaming; auto-reconnect with exponential back-off.
- **Audit Log** — Structured trace log (TRACE/INFO/WARN/ERROR) with per-entry `LogKind`; **log lines re-translate on language switch** because they are stored as `(LogKind, detail)`.
- **Export** — CSV (UTF-8 BOM, Excel-friendly) and `.log` (plain text).
- **Cache** — Auto-save/load `state.json` (devices, records, user names, logs, settings); retention limits 800 k records / 5 k log lines; background writer thread avoids UI jank.
- **UI** — 4 languages (Vietnamese, English, Simplified Chinese, Traditional Chinese); Light / Dark / System theme; scalable font 0.80–1.60; persistent settings.

## Architecture

```
zk-attendance-tool/          Cargo workspace (v0.2.0)
├─ Cargo.toml
├─ crates/
│  ├─ zk-core/   # domain layer — NO GUI dependency
│  │   lib.rs  · error.rs  · model.rs  · net.rs  · event.rs
│  │   scan.rs  · session.rs  · store.rs        (8 unit tests)
│  ├─ zk-api/    # localhost HTTP/JSON API  (lib `zk_api` + bin `zk-api`, 31 tests)
│  │   main.rs  · lib.rs  · config.rs  · error.rs
│  │   http/  · application/  · ports/  · infrastructure/
│  └─ zk-app/    # GUI + i18n  (bin `zk-attendance-tool`)
       main.rs · fonts.rs · theme.rs · state.rs
       i18n/{mod,vi,en,zh_cn,zh_tw}.rs          (5 unit tests)
       ui/{mod,toolbar,side_panel,devices,attendance,live,logs,settings,status}.rs
```

- **Domain layer (`zk-core`)** has zero GUI dependencies; communicates via `mpsc` channels sending `WorkerEvent` to the UI.
- **UI layer (`zk-app`)** uses `eframe`/`egui` 0.32; loads Segoe UI + Microsoft YaHei / JhengHei / SimSun for CJK glyphs.
- **API layer (`zk-api`)** is layered `http → application → ports ← infrastructure`; see [docs/architecture.md](docs/architecture.md) for the crate map, dependency rules, and how to add an endpoint.

## Requirements

- Windows 10/11 (tested), Linux, macOS — any platform supported by egui/winit.
- Rust toolchain ≥ 1.85 (`rustup default stable`).
- ZKTeco terminals reachable on TCP/UDP 4370 (firewall open).

## Quick Start

```powershell
git clone <your-repo>
cd zk-attendance-tool
cargo run --release -p zk-app   # launch the desktop app
cargo test --workspace          # 44 tests (5 i18n + 8 core + 31 api)
```

Default IP range is `172.16.1.0/24`; change it in the toolbar and click **Scan devices**.

## HTTP API (zk-api)

`zk-api` is a small HTTP/JSON server over `zk-core` for integrating with HR /
payroll software. It has no extra dependencies beyond the workspace crates.

```powershell
cargo run -p zk-api            # listens on http://127.0.0.1:8787
# then open the built-in docs/test page in your browser:
#   http://127.0.0.1:8787/docs
```

Attendance data is personnel data, so the API binds **localhost only** by
default. Environment variables:

| Variable | Default | Meaning |
|----------|---------|---------|
| `ZK_API_BIND` | `127.0.0.1:8787` | Listen address. A non-loopback address is refused unless `ZK_API_TOKEN` is set. |
| `ZK_API_TOKEN` | *(unset)* | When set, every API request must carry this value in the `X-Api-Key` header (`/docs` and `/openapi.json` are exempt so the docs page can load). |
| `ZK_DEVICE_PASSWORD` | `0` | ZKTeco device communication password. |
| `ZK_API_DOCS` | `on` | Embedded docs/test page at `/docs` + OpenAPI spec at `/openapi.json`. Set to `off` to disable both. |

Endpoints (all responses are JSON; errors are `{"error": "..."}` with a
matching HTTP status — 400 invalid input, 401 missing/invalid API key,
404 unknown path, 405 wrong method, 502 device failure, 504 device timeout):

| Endpoint | Description |
|----------|-------------|
| `GET /docs` | Detailed multilingual guide (vi/en/zh-CN/zh-TW) with live try-it panels per endpoint (self-contained, works offline; `/` redirects here) |
| `GET /openapi.json` | OpenAPI 3.0 description of this API |
| `GET /health` | `{"status":"ok","version":"..."}` |
| `POST /api/v1/devices/probe` | Body `{"ip":"192.168.1.201","port":4370}` (`port` optional) → device info + user list |
| `GET /api/v1/devices?range=192.168.1.0/24` | Scan a range (CIDR / interval / list, max 4 096 hosts; `range` defaults to the configured scan range, optional `port`) → devices found |
| `GET /api/v1/attendance?ip=192.168.1.201&from=2026-12-01&to=2026-12-23` | Attendance history of one device; `from`/`to` accept `YYYY-MM-DD` (whole day) or `YYYY-MM-DD HH:MM:SS`, optional `port` |

Try endpoints from the browser at `http://127.0.0.1:8787/docs`, or with curl:

```powershell
curl http://127.0.0.1:8787/health
curl -X POST http://127.0.0.1:8787/api/v1/devices/probe -H "Content-Type: application/json" -d "{\"ip\":\"192.168.1.201\"}"
curl "http://127.0.0.1:8787/api/v1/devices?range=192.168.1.0/24"
curl "http://127.0.0.1:8787/api/v1/attendance?ip=192.168.1.201&from=2026-12-01&to=2026-12-23"
# With ZK_API_TOKEN set, add:  -H "X-Api-Key: <your-token>"
```

## Language Support

| Language | Code | File |
|----------|------|------|
| Vietnamese | `vi` | `i18n/vi.rs` |
| English | `en` | `i18n/en.rs` |
| 简体中文 | `zh-cn` | `i18n/zh_cn.rs` |
| 繁體中文 | `zh-tw` | `i18n/zh_tw.rs` |

All UI strings, log templates, and data labels are **compile-time checked** — adding a language means implementing the full `Strings` struct; the compiler guarantees completeness.

## Configuration

Settings are persisted in `data/state.json` (next to the exe on Windows, or `%APPDATA%/zk-attendance-tool`):

```toml
range = "172.16.1.0/24"     # scan range
port = 4370                 # ZKTeco port
password = 0                # device password (0 = none)
timeout_ms = 20000          # socket timeout
probe_timeout_ms = 600      # scan probe timeout
scan_threads = 48           # parallel scan threads
verify_zk = true            # ZKTeco handshake during scan
try_udp = true              # UDP fallback when TCP closed
preload_history = true      # load on-device logs before live trace
auto_reconnect = true       # auto-reconnect live sessions
poll_secs = 1               # live_capture tick interval
ui_scale = 1.0              # UI zoom 0.80–1.60
language = "vi"             # vi / en / zh-cn / zh-tw
theme = "system"            # dark / light / system
```

## License

**MIT License** — free for personal and commercial use.

```
MIT License

Copyright (c) 2024

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

---

Built with 🦀 Rust · [egui](https://github.com/emilk/egui) · [zkteco](https://crates.io/crates/zkteco) · [eframe](https://crates.io/crates/eframe)