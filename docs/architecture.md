# Architecture

`zk-attendance-tool` is a Cargo workspace with a strict dependency
direction: interface crates depend on the domain crate, never the
other way around. The product direction (self-hosted open-source
attendance platform) and phased plan live in
[roadmap.md](roadmap.md); this document describes the code as it is.

## Workspace crate map

| Crate      | Role | Depends on |
|------------|------|------------|
| `zk-core`  | Domain + device infrastructure: model types, network-range parsing, scanning, device sessions, live capture. No GUI, no HTTP, no SQL. | `zkteco`, `serde`, `chrono`, … |
| `zk-store` | Persistence adapter: SQLite **or** PostgreSQL schema, migrations, one repository API for users/sessions/API keys/devices/employees/attendance/audit. No HTTP, no device access. | `rusqlite` (bundled), `postgres` + `r2d2_postgres` + rustls, `serde`, `chrono` |
| `zk-api`   | Interface: axum HTTP/JSON API server with auth/RBAC, embedded docs. Library (`zk_api`) + thin binary (`zk-api`). | `zk-core`, `zk-store`, `axum`, `tokio`, `argon2`, `sha2`, `getrandom`, `serde`, `chrono` |
| `zk-app`   | Presentation: egui/eframe desktop GUI, i18n. Reuses the `zk-api` application layer in-process (auth/RBAC, device jobs, reports, setup) with no HTTP server. | `zk-core`, `zk-store`, `zk-api`, `eframe`/`egui`, `egui_extras`, `rfd`, `tokio`, `serde`, `serde_json`, `chrono` |

`zk-core` must stay free of GUI, HTTP and SQL concerns so every
frontend can share it. `zk-app` embeds the `zk-api` `application`
services directly (its own `worker` thread and a single-thread tokio
runtime for background sync/live capture) instead of starting the
axum server, so desktop and web share one set of authorisation and
business rules. `zk-api` never depends on `zk-app`, and the desktop
does not use `zk-api`'s `http` layer. A future `zk-cli` reuses the same
application services.

## zk-api layering

```text
┌──────────────────────────────────────────────────────────────┐
│ http/            axum router · handlers · credential         │
│                  extraction · docs assets · server bootstrap │
├──────────────────────────────────────────────────────────────┤
│ application/     dto (wire contract) · service (device       │
│                  use-cases) · auth (login, RBAC, accounts)   │
├──────────────────────────────────────────────────────────────┤
│ ports/           DeviceGateway trait + outcome/error types   │
├──────────────────────────────────────────────────────────────┤
│ infrastructure/  ZkCoreGateway adapter ──▶ zk-core sessions  │
└──────────────────────────────────────────────────────────────┘
   application ──▶ zk-store repository API (no SQL above zk-store)
   config.rs / error.rs — cross-cutting leaves, no layer deps
   lib.rs — composition root (run)   main.rs — env + exit code
```

Dependency rules:

- `http → application → ports`; `infrastructure → ports + zk-core`.
- `application` and `http` never import `zk_core::session` or
  `zk_core::scan`; only the infrastructure adapter opens device
  sessions. (`zk_core::model` / `zk_core::net` types may appear in DTOs
  and validation because they define the existing JSON contract.)
- `ports` knows nothing about HTTP or about how sessions work.
- SQL exists only inside `zk-store`; handlers and services call its
  repository methods. Secrets never cross the store boundary in
  plaintext (Argon2 PHC strings, SHA-256 hashes).
- `config` and `error` depend on nothing else in the crate.
- External dependencies need a reason recorded here (see below).

### Why these dependencies (Phase 1)

The pre-Phase-1 API was dependency-free (`std::net::TcpListener`)
because it was a localhost helper. Phase 1 turns it into a real
server — accounts, persistence, LAN deployment, realtime next — so
the standard Rust stack is now justified, pinned to versions whose
MSRV is ≤ the workspace `rust-version` (1.85):

| Crate | Purpose |
|-------|---------|
| `axum` 0.8 + `tokio` 1 | HTTP routing/server; async runtime for Phase 2 SSE. Blocking device/Argon2/SQLite work runs via `spawn_blocking`. |
| `rusqlite` 0.37 (`bundled`) | SQLite without a system library — single-binary deployment holds. WAL mode. |
| `refinery` 0.9 | Flyway-style schema migrations: embedded `V<n>__<name>.sql` files per backend, checksum history in `refinery_schema_history`. Pinned to 0.9 (0.10 needs Rust 1.92; workspace MSRV is 1.85), with transitive `time` pinned to 0.3.44 for the same reason. |
| `argon2` 0.5 | Argon2id password hashing (PHC strings). |
| `sha2` 0.10 | SHA-256 hashes of session tokens / API keys at rest. |
| `getrandom` 0.3 | OS randomness for tokens, keys and password salts. |
| `tower` 0.5 (dev) | Drive the axum router in-process in integration tests. |
| `tokio-stream` 0.1 | Broadcast receiver → SSE stream adapter. |
| `ureq` 3 + `rustls` 0.23 (ring) | Webhook POSTs only; blocking client on `spawn_blocking`, https without OpenSSL/aws-lc toolchain. HMAC-SHA256 is implemented over `sha2` directly. |

## Request flow

```text
tokio TcpListener (http/server) → axum router (http/router)
  → handler: extract credentials (http/auth)
           → AuthService::authenticate → Principal { actor, role }
           → role check (admin-only groups)
           → method check (405 + Allow; auth runs first, so 401 beats 405)
  → application use-case (validate, business rules)
      ├─ DeviceService → DeviceGateway port → ZkCoreGateway
      │    (spawn_probe / scan::spawn / spawn_history, deadlines)
      │    → persist via zk-store, audit-log the operation
      └─ AuthService → zk-store (users, sessions, keys, audit)
  → DTO → Response (JSON) — errors rendered once as {"error": "..."}
```

Unknown paths authenticate first, then return the uniform 404 body,
preserving the pre-axum contract.

## Authentication and roles

Credential kinds, tried in order: **session token** (login; Bearer or
`zk_session` HttpOnly cookie; 7-day expiry; SHA-256 at rest), **API
key** (`zk_…`; Bearer or `X-Api-Key`; SHA-256 at rest; revocable),
**legacy `ZK_API_TOKEN`** (admin, backward compatibility).

First run: `POST /api/v1/auth/setup` creates the first admin exactly
once (then 409), or `ZK_ADMIN_USERNAME`/`ZK_ADMIN_PASSWORD` bootstrap
it at startup. Before setup completes — and only while no legacy
token is set — the API is open on loopback (the pre-Phase-1 behavior);
`ApiConfig::validate_bind` refuses a non-loopback bind until a token
is set or at least one user exists, so that window cannot be exposed
to the LAN. Passwords need ≥ 8 characters; 5 consecutive failed
logins lock the username for 60 seconds (in-memory).

Role matrix (enforced in `http/handlers`, rules in
`application::auth`):

| Endpoint group | Viewer | Admin |
|----------------|--------|-------|
| `GET /health`, `GET /api/v1/auth/me`, `POST /api/v1/auth/logout` | ✓ | ✓ |
| `GET /api/v1/stored/devices`, `GET /api/v1/stored/attendance`, status history | ✓ | ✓ |
| `GET /api/v1/live` (SSE trace), `GET /api/v1/devices/sync/status` | ✓ | ✓ |
| probe, scan, attendance download, `POST /api/v1/devices/sync` | ✗ 403 | ✓ |
| `GET`/`POST`/`DELETE /api/v1/users`, `/api/v1/api-keys`, `GET /api/v1/audit-log` | ✗ 403 | ✓ |

Audit log entries (actor, action, detail — never secrets): setup,
bootstrap, login success/failure, logout, user create/delete, API-key
create/revoke, probe, scan, attendance download (with stored counts),
live start/stop, sync (manual/background, with counts or error),
webhook delivery failures.

## Persistence (zk-store)

Two backends behind one `Store` repository API — callers never see
SQL or dialect. SQLite (default) is a single bundled file; PostgreSQL
is chosen in the first-run setup wizard or forced with
`ZK_DATABASE_URL`. `Store` holds the active backend behind an
`RwLock<Arc<Backend>>`, so the wizard can connect + migrate the chosen
database and swap it in live without a restart. The wizard endpoints
(`POST /api/v1/setup/database[/test]`) only work while no account
exists and never when the environment forces the database; the choice
persists to `zk-attendance.toml` (`ZK_CONFIG_PATH` overrides the
location). Precedence: environment > config file > default SQLite.
Backend implementations live side by side (`store/*.rs` on
`SqliteStore`, `store/postgres/*.rs` on `PgStore`, an r2d2 pool of
synchronous clients with rustls TLS) rather than behind a query
abstraction: the dialects differ exactly where it matters
(placeholders, `ON CONFLICT`, `ILIKE`, boolean types, `RETURNING`),
and explicit per-backend SQL is easier to audit than a translation
layer. Shared pieces are the model types, `like_pattern`, and the
migration version numbering.

Schema v3 on both backends. Migrations are Flyway-style refinery
files — `crates/zk-store/migrations/sqlite/V<n>__<name>.sql` and
`crates/zk-store/migrations/postgres/V<n>__<name>.sql`, embedded
into the binary and applied idempotently on open (grouped in one
transaction; PostgreSQL additionally serializes on an advisory
lock). Applied migrations are recorded with checksums in
`refinery_schema_history`; editing an applied file fails checksum
verification at startup. To change the schema, append
`V<n+1>__<name>.sql` to **both** backend folders (same version
numbering) — never edit a shipped migration. Databases created
before refinery (legacy `PRAGMA user_version` /
`zk_schema_migrations` markers) are baselined automatically on
first open, and those markers are kept in sync afterwards.
Timestamps are kept as TEXT in identical formats so API JSON
matches:

- `users(id, username UNIQUE, password_hash, role, created_at, disabled)`
- `sessions(token_hash PK, user_id FK CASCADE, expires_at, created_at)`
- `api_keys(id, name, key_hash UNIQUE, role, created_at, last_used_at, revoked)`
- `devices(ip, port, serial, name, model, firmware, users_count, records_count, first_seen, last_seen, status, last_sync_at, last_error, PK(ip,port))`
- `device_status_events(id, device_ip, device_port, status, ts, detail)` — transitions only (v2)
- `employees(device_ip, device_port, user_id_on_device, name, privilege, modified_at, PK composite)`
- `attendance_records(..., UNIQUE(device_ip, device_port, user_id_on_device, timestamp, status, punch))`
  — re-downloading a history is idempotent; `source` is `history`/`live`.
- `audit_log(id, ts, actor, action, detail)`

### Audit columns and timezones

Every table also carries `created_at`, `modified_at`, `created_by`,
`modified_by` (schema v3, modeled on a JPA `BaseEntity`). Audit and
system timestamps are stored as **UTC** RFC 3339 text
(`2026-12-24T01:30:00Z`) on both backends; migration v3 backfills
existing rows from their domain timestamp (`first_seen`, `ts`, …)
with actor `system` (audit-log rows keep their original actor).
Every store write method takes an explicit `actor` — the
authenticated username / `api-key:<name>` for user-triggered work,
`system` for background sync, live capture and startup — and bumps
`modified_at`/`modified_by` on update.

Clients present local time by sending `X-Timezone: Asia/Bangkok`
(any IANA name, or a fixed offset like `+07:00`). The HTTP layer
(`http/timezone.rs`, middleware over an allowlist of timestamp
field names) converts audit/system instants in JSON responses to
that zone with an explicit offset; without the header they stay
UTC, and an invalid value is a `400`. The dashboard sends the
browser timezone automatically. The attendance punch `timestamp`
is wall-clock time at the terminal and is **never** converted —
only its audit `created_at` (when we recorded it) is an instant.
CSV/XLSX export likewise keeps punch times as recorded.

Probe upserts the device + its employees; scan upserts found devices;
attendance download persists the full history (then returns the
date-filtered view, response shape unchanged). Unknown device fields
never overwrite stored values; `first_seen` is preserved.

Backup/restore (Phase 4) is SQLite-only: on PostgreSQL the
endpoints return `501` and operators use `pg_dump`/`pg_restore`
(the dashboard Admin panel shows this based on
`GET /api/v1/admin/system`). There is no automatic data migration
between backends yet — switching databases starts empty (attendance
can be re-downloaded from devices). The SQLite implementation lives
in `zk-store` (`store/backup.rs`) on SQLite's online backup API: `GET /api/v1/admin/backup` streams a
consistent snapshot even mid-write; `POST /api/v1/admin/restore?confirm=true`
validates the upload (magic header, `integrity_check`, schema version
not newer than this build, required tables) before swapping it into
the live connection under the store lock, then re-applies pragmas and
migrations so older backups upgrade in place. Both are admin-only and
audit-logged; see [deployment.md](deployment.md) for operations.

## Realtime trace, sync, webhooks (Phase 2)

`application::live::LiveHub` owns one capture per device: the first
SSE subscriber starts `spawn_live` through the gateway port, later
subscribers share a `tokio::sync::broadcast` channel, and the capture
stops when the last subscriber disconnects. The pump persists punches
(`source = "live"`, deduplicated against history), updates device
status (`active` → online, `reconnecting`/error → offline), and fires
the webhook exactly once per newly stored punch. SSE events:
`state`, `punch`, `error`, plus 15 s heartbeat comments. Viewer may
subscribe (read-only); browser `EventSource` cannot set headers, so
clients use the session cookie or fetch streaming with Bearer auth
(the docs page does the latter).

`application::sync::SyncService` downloads history per known device
and persists the last `ZK_SYNC_DAYS` days (default 7, `0` = all
history). Background sync is off by default
(`ZK_SYNC_INTERVAL_SECS=0`, no surprise LAN traffic); manual sync is
`POST /api/v1/devices/sync` (one device or all), and
`POST /api/v1/devices/backfill` persists one device's entire
history regardless of the window (the dashboard's “Download full
history” button). One sync/backfill per device at a time (409 /
per-device error), failures recorded in `last_error` + status
history, never fatal to the server. Sync status reports the
configured window plus each device's last mode/window/duration.

Long operations also run as **jobs with progress**
(`application::jobs::JobRegistry`, in-memory, finished jobs expire
after 10 minutes): `POST /api/v1/jobs/{probe,scan,sync,backfill,
attendance}` returns `202` + a snapshot, `GET /api/v1/jobs/{id}`
polls phase/percent/processed/total/stored/elapsed/result. The
gateway port takes a `ProgressReporter`; zk-core emits
`WorkerEvent::Progress` (scan reuses `ScanProgress`), and the
persisting phase inserts in 5 000-row batches so counts move.
Percent is overall and honest: while a device streams its history
block in one protocol call the processed count is unknowable, so
percent stays at the phase floor / `null` (indeterminate bar)
instead of being invented. Synchronous endpoints are unchanged;
the dashboard uses jobs for its progress bars. Sync/backfill
reservations are taken before the job spawns, so overlap is still
a synchronous `409`.

Webhooks (`ZK_WEBHOOK_URL`, optional `ZK_WEBHOOK_SECRET`): each new
live punch is POSTed as `{"event":"punch","device":{...},"record":{...},"ts":...}`
with `X-Zk-Signature: sha256=<HMAC-SHA256 hex>` when a secret is set.
Best-effort: 5 s timeout, one retry, failures audit-logged.
Sync-inserted records do not fire webhooks (backfill must not flood
the receiver).

## Adding an endpoint

1. Add request/response DTOs in `application/dto.rs` (field names are
   the wire contract).
2. Add a use-case method in `application/service.rs` or
   `application/auth.rs`; put validation and rules there. New device
   access extends the `DeviceGateway` port first, then the
   infrastructure adapter. New persistence goes in `zk-store` as a
   repository method (plus a migration if the schema changes).
3. Add a thin handler in `http/handlers.rs` (authenticate → role →
   method → service → respond) and one route in `http/router.rs`.
4. Cover it in `crates/zk-api/tests/http_api.rs` (stub gateway +
   in-memory store) and, for store behavior, in
   `crates/zk-store/tests/store.rs`.
5. Document it in the README endpoint table, the OpenAPI spec and the
   docs page (all four languages).

## Configuration

Environment variables only; no config file, no secrets in the repo.

| Variable | Default | Meaning |
|----------|---------|---------|
| `ZK_API_BIND` | `127.0.0.1:8787` | Listen address. Non-loopback refused until auth is in force (token set or ≥1 user). |
| `ZK_API_TOKEN` | *(unset)* | Legacy admin API key (`X-Api-Key`). |
| `ZK_DEVICE_PASSWORD` | `0` | ZKTeco device communication password. |
| `ZK_API_DOCS` | `on` | Embedded docs/test page + OpenAPI spec. `off`/`false`/`0` disables both routes (404); the dashboard at `/` always stays on. |
| `ZK_DB_PATH` | `./zk-attendance.db` | SQLite database file. |
| `ZK_ADMIN_USERNAME` / `ZK_ADMIN_PASSWORD` | *(unset)* | First-run admin bootstrap (both together; password ≥ 8 chars). |
| `ZK_SYNC_INTERVAL_SECS` | `0` (off) | Background sync interval. |
| `ZK_SYNC_DAYS` | `7` | Days persisted per sync (`0` = all history); backfill always loads everything. |
| `ZK_USER_ID_WIDTH` | `8` | Zero-pad numeric employee codes 1–2 digits short of this width (firmware may drop leading zeros; much shorter codes unchanged so anomalies stay visible); `0` disables. |
| `ZK_WEBHOOK_URL` / `ZK_WEBHOOK_SECRET` | *(unset)* | Punch webhook target; secret enables HMAC signature header. |

Parsing lives in `config.rs` (`ApiConfig::from_env`, pure
`from_lookup` for tests); the bind rule is checked in `run()` after
opening the store and bootstrapping, since it depends on whether
accounts exist.

## Embedded dashboard, docs page and OpenAPI spec

`GET /` serves the embedded dashboard SPA: React + TypeScript +
Ant Design (source in `web/`, split into api/auth/i18n/components/
pages; Vite build output committed under `crates/zk-api/assets/web`
and embedded by `build.rs`, stable-named assets served at
`/assets/*` with ETag revalidation, SPA fallback for client
routes). A first-run setup wizard (driven by the public
`GET /api/v1/auth/setup-status`) creates the first admin; then
login, overview, devices, live trace, attendance
explorer + monthly summary, Excel/CSV export, employees and admin
screens, in the same 4 languages (i18n parity via
`web/scripts/check-i18n.mjs`).
It is the product UI, so `ZK_API_DOCS=off` does not disable it.
Dashboard data comes from viewer-readable endpoints
(`GET /api/v1/stats/overview`, `/api/v1/stored/employees`,
`/api/v1/reports/monthly`, `/api/v1/export/attendance.csv|.xlsx`);
export is audit-logged and capped at 100 000 rows. Reporting queries
live in `zk-store` (`store/reports.rs`); CSV/XLSX rendering is a pure
function in `application/export.rs` (`rust_xlsxwriter`, pure Rust).

`GET /docs` serves the same React app (client route): a detailed
multilingual guide (vi/en/zh-CN/zh-TW; language switcher persisted
in `localStorage`, auto-detected from `navigator.language`) with a
live try-it panel inside each endpoint section, split into
`web/src/components/docs/*`. `GET /openapi.json` is a hand-written
OpenAPI 3.0 spec in `crates/zk-api/assets/`. No CDN, works offline,
full-width layout.

Auth exemption: the dashboard shell, page and spec contain no data,
and they must load before the user can enter credentials, so these
routes (plus login and the one-time setup) skip authentication. The endpoints the
page calls enforce auth as usual; an API key entered in the sidebar
is kept only in the tab's `sessionStorage` and sent as a header,
never in a URL. `ZK_API_DOCS=off` turns the docs routes into 404s.
The app is served with `Content-Security-Policy: default-src 'none'`
(same-origin script/style/fetch only; Ant Design inline styles),
`X-Frame-Options: DENY`, `nosniff`, and `Referrer-Policy: no-referrer`.

The OpenAPI spec is maintained by hand next to the DTOs; the
integration tests pin that it parses and lists every v1 path. Update
it in the same change as any endpoint/DTO change.

## Error model

One enum, `error::ApiError`, for the whole crate:

| Variant | HTTP | Meaning |
|---------|------|---------|
| `BadRequest` | 400 | Invalid IP/port/JSON/query/date/range/username/password |
| `Unauthorized` | 401 | Missing/invalid/expired credentials |
| `Forbidden` | 403 | Authenticated, role too low (viewer) |
| `NotFound` | 404 | Unknown path or missing user/API key |
| `MethodNotAllowed` | 405 | Known path, wrong method (`Allow` header set) |
| `Conflict` | 409 | Setup already done, duplicate username, last admin |
| `TooManyRequests` | 429 | Login lockout |
| `Internal` | 500 | Database/background-task failure |
| `BadGateway` | 502 | Device/worker failure (`GatewayError::Device`) |
| `GatewayTimeout` | 504 | Deadline exceeded (`GatewayError::Timeout`) |
| `Config`, `Bind` | — | Startup failures, reported on stderr, exit 1 |

Gateway failures are a separate `ports::GatewayError` so the port does
not depend on HTTP semantics; store failures are `zk_store::StoreError`
(conflicts map to 409, the rest to 500). Both convert at the
application boundary.

## Testing strategy

- **Unit tests** next to pure logic: `config` (defaults, bind rule,
  bootstrap validation), `error` (status mapping), `http::query`,
  `http::auth` (credential extraction, cookie), `http::response`,
  `application::service` (date bounds, IP/port), `application::auth`
  (hashing, validation, setup/login/lockout, API keys, legacy token).
- **Integration tests** (`crates/zk-api/tests/http_api.rs`) drive the
  real axum router in-process (`tower::ServiceExt::oneshot`) with a
  stub `DeviceGateway` and in-memory store, pinning the HTTP contract:
  status codes, JSON shapes, auth/RBAC, persistence + dedup, audit
  log, docs/OpenAPI. No sockets, no real device.
- **Store tests** (`crates/zk-store/tests/store.rs`): CRUD,
  uniqueness conflicts, session cascade, device upsert semantics,
  attendance dedup/filter/paging, migration idempotence on a file DB.
- **CI** (`.github/workflows/ci.yml`): frontend checks, workspace
  `cargo fmt --all -- --check`, clippy (warnings denied) and tests
  (incl. `zk-app` and the PostgreSQL backend).
- Workspace lints (`[workspace.lints]`): `unsafe_code = "forbid"` and
  `clippy::all = "deny"`, inherited by every crate
  (`[lints] workspace = true`).

## Future path

Per [roadmap.md](roadmap.md): Phases 0–4 are done (packaging lives in
`Dockerfile`, `docker-compose.yml` and `packaging/`; operations in
[deployment.md](deployment.md), releases in
[releasing.md](releasing.md)). Future work keeps to the layering
above — `http/` + `application/` plus new `zk-store` migrations —
without touching the domain crate.
