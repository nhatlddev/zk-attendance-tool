# ZK Attendance Tool

[![CI](https://github.com/nhatlddev/zk-attendance-tool/actions/workflows/ci.yml/badge.svg)](https://github.com/nhatlddev/zk-attendance-tool/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-%E2%89%A51.85-orange.svg)](https://www.rust-lang.org/)

An open-source, self-hosted attendance platform for ZKTeco terminals over LAN (TCP/UDP port 4370): a cross-platform desktop app (Rust + egui/eframe) plus an HTTP API server (`zk-api`, axum) with login, roles, API keys, persistent attendance data and an audit log — one binary, no cloud. Database is your choice at first-run setup: embedded SQLite (default, zero config) or PostgreSQL.

See [docs/roadmap.md](docs/roadmap.md) for the vision and phased plan, [docs/architecture.md](docs/architecture.md) for the crate/layer map, [docs/user-guide.md](docs/user-guide.md) for the dashboard walkthrough (tiếng Việt + English), and [docs/deployment.md](docs/deployment.md) for LAN deployment (Docker / Windows service / systemd / reverse proxy).

## Install

### Download a release (recommended)

Grab the latest archive from
[GitHub Releases](https://github.com/nhatlddev/zk-attendance-tool/releases)
(built by the release workflow on version tags): a Windows installer
(`...-windows-setup.exe`, Start Menu shortcuts, data in
`%ProgramData%\ZK Attendance Tool`), a Windows portable `.zip`, and a
Linux `.tar.gz` (binaries + systemd unit/`install.sh`). The archives
contain both binaries with no runtime dependencies:

- `zk-api` — HTTP API server. Run it, create the first admin, open
  the docs/test page:

  ```powershell
  .\zk-api.exe            # Windows; ./zk-api on Linux
  # listens on http://127.0.0.1:8787 — then create the first admin:
  curl -X POST http://127.0.0.1:8787/api/v1/auth/setup -H "Content-Type: application/json" -d "{\"username\":\"admin\",\"password\":\"<choose-a-strong-password>\"}"
  # open http://127.0.0.1:8787/ — the dashboard (log in there;
  # first run offers first-admin setup). API guide/test page: /docs
  ```

- `zk-attendance-tool` — native desktop dashboard. Launch it,
  complete the first-run setup (language/theme, SQLite or PostgreSQL,
  first admin) and you are signed in to the same Overview, Devices,
  Live, Attendance, Employees and Admin pages as the web dashboard.

### Docker (server + dashboard)

```bash
git clone https://github.com/nhatlddev/zk-attendance-tool.git
cd zk-attendance-tool
# First run only: uncomment ZK_ADMIN_USERNAME/ZK_ADMIN_PASSWORD in
# docker-compose.yml and set a strong password (the container binds
# 0.0.0.0, which zk-api refuses until authentication is in force).
docker compose up -d --build
# Open http://<host>:8787/ and log in; then remove the ZK_ADMIN_*
# lines. Database lives in the zk-data volume (/data).
```

The image contains only `zk-api` (the desktop GUI stays native).
Full guide: [docs/deployment.md](docs/deployment.md); packaging
details: [packaging/README.md](packaging/README.md).

### Build from source

Requires Rust ≥ 1.85. On Linux the GUI additionally needs the usual
X11/Wayland development libraries for egui/winit; the API server
builds anywhere.

```bash
git clone https://github.com/nhatlddev/zk-attendance-tool.git
cd zk-attendance-tool
cargo build --release -p zk-api -p zk-app
./target/release/zk-api               # API server
./target/release/zk-attendance-tool   # desktop GUI
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for development setup,
[SECURITY.md](SECURITY.md) for the security model and vulnerability
reporting, [CHANGELOG.md](CHANGELOG.md) for release notes, and
[docs/roadmap.md](docs/roadmap.md) for the phased plan.

## Features

- **Network Scan** — CIDR / range / comma-separated IPs with optional `:port`; multi-threaded (1–256 threads); TCP 4370 handshake with automatic UDP fallback for legacy devices.
- **Device Info** — Name, serial, firmware, platform, MAC, device clock, user / record / fingerprint / face counts, plus status history.
- **Attendance Explorer** — Historical download with employee-name lookup and 64-bit hash deduplication; stored records with filters and paging; monthly summaries with per-day detail; shift-aware daily report; CSV and XLSX export.
- **Live Trace** — Real-time punch capture via `live_capture`; optional background auto-live keeps capture active for all known devices; auto-reconnect with exponential back-off.
- **Admin & Setup** — First-run wizard (SQLite or PostgreSQL with connection test, first admin), login with admin/viewer roles, users, API keys, SQLite backup/restore, system info and audit log.
- **UI** — Native egui desktop app (no webview); 4 languages (Vietnamese, English, Simplified Chinese, Traditional Chinese); Light / Dark theme; persisted UI preferences.
- **API Server + Dashboard** — `zk-api`: embedded React + Ant Design web dashboard at `/` (source in `web/`). The desktop app reuses the same `zk_api` application services in-process (no HTTP server), so both frontends share validation, RBAC, jobs and reports.

Audit/system timestamps are stored in UTC; send `X-Timezone: Asia/Bangkok` to receive them in your timezone (punch times stay device-local).

## Architecture

```
zk-attendance-tool/          Cargo workspace (v0.2.0)
├─ Cargo.toml
├─ crates/
│  ├─ zk-core/   # domain layer — NO GUI dependency
│  │   lib.rs  · error.rs  · model.rs  · net.rs  · event.rs
│  │   scan.rs  · session.rs  · store.rs        (8 unit tests)
│  ├─ zk-store/  # SQLite/PostgreSQL persistence (repository API, migrations, reports)
│  │   model.rs  · error.rs  · migrations.rs  · migrations/{sqlite,postgres}/V<n>__*.sql  · store/
│  ├─ zk-api/    # HTTP API server + dashboard, axum + auth (lib `zk_api` + bin `zk-api`, 59 tests)
│  │   main.rs  · lib.rs  · config.rs  · error.rs
│  │   http/  · application/  · ports/  · infrastructure/  · assets/ (built web UI + OpenAPI)
│  └─ zk-app/    # native desktop GUI + i18n  (bin `zk-attendance-tool`)
       main.rs · backend.rs · fonts.rs · state.rs · theme.rs
       i18n/{mod,en,vi,zh_cn,zh_tw}.rs
       ui/{mod,setup,login,overview,devices,live,attendance,employees,admin,widgets}.rs
```

- **Domain layer (`zk-core`)** has zero GUI/HTTP/SQL dependencies.
- **Desktop layer (`zk-app`)** uses `eframe`/`egui` 0.32; a worker thread enforces RBAC and runs database/device work through the `zk_api` application services (`mpsc` commands/events between UI and worker); loads Segoe UI + Microsoft YaHei / JhengHei / SimSun for CJK glyphs.
- **API layer (`zk-api`)** is layered `http (axum) → application → ports ← infrastructure`, with persistence behind the `zk-store` repository API; see [docs/architecture.md](docs/architecture.md) for the crate map, dependency rules, role matrix, and how to add an endpoint.

## Requirements

- Windows 10/11 (tested), Linux, macOS — any platform supported by egui/winit.
- Rust toolchain ≥ 1.85 (`rustup default stable`).
- ZKTeco terminals reachable on TCP/UDP 4370 (firewall open).

## Quick Start

```powershell
git clone <your-repo>
cd zk-attendance-tool
cargo run --release -p zk-app   # launch the desktop app
cargo test --workspace          # 83 tests (5 i18n + 8 core + 11 store + 59 api)
```

First launch opens the setup wizard: pick a language and theme, choose SQLite or PostgreSQL (with an optional connection test), and create the first admin account. The dashboard then opens with the Overview, Devices (scan/probe/sync/backfill), Live, Attendance, Employees and Admin pages. The default scan range is `172.16.1.0/24`; change it on the Devices page.

## HTTP API server (zk-api)

`zk-api` is an axum/tokio HTTP/JSON server over `zk-core` for tracing
attendance and integrating with HR / payroll software. It persists
devices, employees and attendance records in SQLite (bundled — no
system database needed) or PostgreSQL, with login, roles, API keys and
an audit log. The first-run setup wizard asks which database to use
(SQLite default, or PostgreSQL with a connection test); the choice is
saved to `zk-attendance.toml` next to the working directory.
Environment variables override it for Docker/headless deployments.

```powershell
cargo run -p zk-api            # listens on http://127.0.0.1:8787
# Open http://127.0.0.1:8787/ — first run offers first-admin setup
# right on the dashboard, then log in. API guide/test page: /docs
```

Attendance data is personnel data, so the API binds **localhost only** by
default, and a non-loopback bind is refused until authentication is in
force (`ZK_API_TOKEN` set, or at least one user account exists — do the
first setup on loopback, or bootstrap via `ZK_ADMIN_*`). Environment
variables:

| Variable | Default | Meaning |
|----------|---------|---------|
| `ZK_API_BIND` | `127.0.0.1:8787` | Listen address. |
| `ZK_API_TOKEN` | *(unset)* | Legacy admin API key: requests carrying it in `X-Api-Key` authenticate as admin. Optional once accounts exist. |
| `ZK_DEVICE_PASSWORD` | `0` | ZKTeco device communication password. |
| `ZK_API_DOCS` | `on` | Embedded docs/test page at `/docs` + OpenAPI spec at `/openapi.json`. Set to `off` to disable both (the dashboard at `/` always stays on). |
| `ZK_DB_PATH` | *(unset)* | Force SQLite at this file path (overrides the wizard/config file). |
| `ZK_DATABASE_URL` | *(unset)* | Force PostgreSQL: `postgres://user:password@host:5432/dbname` (add `?sslmode=require` for TLS). Overrides the wizard/config file; setting both database variables is an error. |
| `ZK_CONFIG_PATH` | `./zk-attendance.toml` | Setup-wizard config file holding the database choice (contains the PostgreSQL password — keep it private, never commit it). |
| `ZK_ADMIN_USERNAME` / `ZK_ADMIN_PASSWORD` | *(unset)* | First-run bootstrap: when both are set and no account exists, this admin is created at startup. |
| `ZK_SYNC_INTERVAL_SECS` | *(unset)* | Scheduled background sync of known devices, in seconds. |
| `ZK_SYNC_DAYS` | `7` | Days of history each sync persists (`0` = all history). The Devices-page “Download full history” button / `POST /api/v1/devices/backfill` always loads everything. |
| `ZK_USER_ID_WIDTH` | `8` | Zero-pad numeric employee codes that are 1–2 digits short of this width (`123456` → `00123456`); much shorter codes stay unchanged so anomalies remain visible; `0` disables. |
| `ZK_WEBHOOK_URL` / `ZK_WEBHOOK_SECRET` | *(unset)* | Signed (HMAC-SHA256) webhook POSTs for new punches. |

**Authentication.** After setup, every API endpoint requires one of: a
login session (`POST /api/v1/auth/login`, then `Authorization: Bearer
<token>` or the `zk_session` HttpOnly cookie; 7-day expiry), an API key
(`zk_…`, Bearer or `X-Api-Key`; plaintext shown once at creation), or the
legacy `ZK_API_TOKEN`. Passwords are Argon2-hashed; only SHA-256 hashes
of session tokens/API keys are stored. Five consecutive failed logins
lock the username for 60 seconds. `/` (dashboard shell), `/docs`,
`/openapi.json`, login and the one-time setup are public; every data
endpoint still requires credentials.

**Roles.** `viewer` is read-only (`/health`, stored data, stats,
reports, export, live trace, sync status). `admin` additionally runs device operations
(probe/scan/download/sync) and manages users, API keys and the audit
log. Probe/scan/download/sync/live persist what they learn
(deduplicated) and are audit-logged.

Endpoints (all responses are JSON; errors are `{"error": "..."}` with a
matching HTTP status — 400 invalid input, 401 missing/invalid
credentials, 403 insufficient role, 404 unknown path, 405 wrong method,
409 conflict, 429 login lockout, 502 device failure, 504 device timeout):

| Endpoint | Role | Description |
|----------|------|-------------|
| `GET /` | public | Embedded dashboard SPA (vi/en/zh-CN/zh-TW): overview, devices, live trace, attendance explorer + monthly summary, Excel/CSV export, employees, admin. React + Ant Design, embedded, works offline |
| `GET /docs` | public | Detailed multilingual guide (vi/en/zh-CN/zh-TW) with live try-it panels (same React app, works offline) |
| `GET /openapi.json` | public | OpenAPI 3.0 description of this API |
| `GET /api/v1/auth/setup-status` | public | `{"needs_setup": bool}` — true while no account exists; drives the dashboard's first-run setup wizard |
| `POST /api/v1/auth/setup` | public, once | Create the first admin; returns a session token + cookie (409 after setup) |
| `POST /api/v1/auth/login` | public | Username/password → session token + cookie |
| `POST /api/v1/auth/logout` | any | Invalidate the session |
| `GET /api/v1/auth/me` | any | Who the presented credentials are |
| `GET /health` | any | `{"status":"ok","version":"..."}` |
| `POST /api/v1/devices/probe` | admin | Body `{"ip":"192.168.1.201","port":4370}` (`port` optional) → device info + user list; persists both |
| `GET /api/v1/devices?range=192.168.1.0/24` | admin | Scan a range (CIDR / interval / list, max 4 096 hosts) → devices found; persists them |
| `GET /api/v1/attendance?ip=192.168.1.201&from=2026-12-01&to=2026-12-23` | admin | Download attendance history (persisted, deduplicated), return the date-filtered view |
| `GET /api/v1/stored/devices` | viewer+ | Known devices with online/offline status, last sync and last error |
| `GET /api/v1/stored/attendance?from=&to=&ip=&user_id=&search=&limit=&offset=` | viewer+ | Persisted records, filtered/searched and paged (newest first) |
| `GET /api/v1/stats/overview` | viewer+ | Dashboard counters, recent punches, device states |
| `GET /api/v1/stored/employees?search=&limit=&offset=` | viewer+ | Employee directory across devices |
| `GET /api/v1/reports/monthly?month=YYYY-MM` | viewer+ | Monthly summary per employee (punch count, days present, first/last) |
| `GET /api/v1/export/attendance.csv` / `.xlsx` | viewer+ | Export stored attendance (explorer filters; max 100 000 rows; audit-logged). CSV carries a UTF-8 BOM; XLSX has formatted header, freeze panes, autofilter |
| `GET`/`POST /api/v1/users`, `DELETE /api/v1/users/{id}` | admin | Manage login accounts |
| `GET`/`POST /api/v1/api-keys`, `DELETE /api/v1/api-keys/{id}` | admin | Manage API keys (POST returns the plaintext once; DELETE revokes) |
| `GET /api/v1/live?ip=&port=` | viewer+ | Realtime trace as Server-Sent Events (`state`/`punch`/`error`, heartbeat); one shared capture per device, punches persisted |
| `POST /api/v1/devices/sync` | admin | Sync one device (`{"ip":...}`) or all known devices (empty body); persists last `ZK_SYNC_DAYS` days (default 7) |
| `POST /api/v1/devices/backfill` | admin | Download + persist one device's **entire** history (`{"ip":...}`), ignoring `ZK_SYNC_DAYS`; 409 while syncing |
| `GET /api/v1/devices/sync/status` | viewer+ | Background-sync config + per-device sync state |
| `GET /api/v1/stored/devices/{ip}/status-history?port=&limit=&offset=` | viewer+ | Online/offline transition history |
| `GET /api/v1/audit-log?limit=&offset=` | admin | Audit log, newest first |
| `GET /api/v1/admin/system` | admin | Version + database backend/source + schema version |
| `GET /api/v1/admin/backup` | admin | Download a consistent SQLite backup snapshot (501 on PostgreSQL — use pg_dump) |
| `POST /api/v1/admin/restore?confirm=true` | admin | Restore the database from an uploaded backup (replaces current data) |

Use the dashboard at `http://127.0.0.1:8787/`, try endpoints from the browser at `http://127.0.0.1:8787/docs`, or with curl:

```powershell
curl -X POST http://127.0.0.1:8787/api/v1/auth/login -H "Content-Type: application/json" -d "{\"username\":\"admin\",\"password\":\"<choose-a-strong-password>\"}"
curl http://127.0.0.1:8787/health -H "Authorization: Bearer <session-token>"
curl -X POST http://127.0.0.1:8787/api/v1/devices/probe -H "Authorization: Bearer <session-token>" -H "Content-Type: application/json" -d "{\"ip\":\"192.168.1.201\"}"
curl "http://127.0.0.1:8787/api/v1/stored/attendance?from=2026-12-01&to=2026-12-23" -H "X-Api-Key: zk_<api-key>"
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

## Documentation

- [docs/user-guide.md](docs/user-guide.md) — dashboard walkthrough
  (tiếng Việt + English)
- [docs/deployment.md](docs/deployment.md) — LAN deployment: Docker,
  Windows installer/service, Linux systemd, reverse proxy + HTTPS,
  firewall, backup/restore, upgrades, troubleshooting
- [docs/architecture.md](docs/architecture.md) — crate/layer map
- [docs/roadmap.md](docs/roadmap.md) — phased plan
- [docs/releasing.md](docs/releasing.md) — maintainer release checklist
- [packaging/README.md](packaging/README.md) — installer/portable/
  systemd/Docker packaging

## License

**MIT License** — free for personal and commercial use. See
[LICENSE](LICENSE).

---

Built with 🦀 Rust · [egui](https://github.com/emilk/egui) · [zkteco](https://crates.io/crates/zkteco) · [eframe](https://crates.io/crates/eframe)