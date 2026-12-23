# Architecture

`zk-attendance-tool` is a Cargo workspace of three crates with a strict
dependency direction: interface crates depend on the domain crate, never
the other way around.

## Workspace crate map

| Crate      | Role | Depends on |
|------------|------|------------|
| `zk-core`  | Domain + device infrastructure: model types, network-range parsing, scanning, device sessions, persistence. No GUI, no HTTP. | `zkteco`, `serde`, `chrono`, … |
| `zk-app`   | Presentation: egui/eframe desktop GUI, i18n. Consumes `zk-core` `WorkerEvent`s over `mpsc` channels. | `zk-core`, `eframe`/`egui` |
| `zk-api`   | Interface: localhost HTTP/JSON API for HR/payroll integration. Library (`zk_api`) + thin binary (`zk-api`). | `zk-core`, `serde`, `chrono` |

`zk-core` must stay free of GUI and HTTP concerns so both interfaces can
share it. `zk-app` and `zk-api` must not depend on each other.

## zk-api layering

```text
┌──────────────────────────────────────────────────────────────┐
│ http/            request · response · query · auth           │
│                  router · handlers · server (TcpListener)    │
├──────────────────────────────────────────────────────────────┤
│ application/     dto (wire contract) · service (use-cases,   │
│                  validation, scan cap, date filtering)       │
├──────────────────────────────────────────────────────────────┤
│ ports/           DeviceGateway trait + outcome/error types  │
├──────────────────────────────────────────────────────────────┤
│ infrastructure/  ZkCoreGateway adapter ──▶ zk-core sessions  │
└──────────────────────────────────────────────────────────────┘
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
- `config` and `error` depend on nothing else in the crate.
- No new external dependencies without a reason recorded here; the HTTP
  server is `std::net::TcpListener`, thread-per-connection.

## Request flow

```text
TcpListener (http/server)
  → parse Request (head/body caps, 100-continue)
  → router::route ── auth::authorize (X-Api-Key, constant-time)
                  └─ dispatch method/path (404 unknown, 405 wrong method)
  → handlers::*   parse DTO / query params
  → DeviceService use-case (validate, business rules)
  → DeviceGateway port
  → ZkCoreGateway: spawn_probe / scan::spawn / spawn_history,
    collect WorkerEvents with recv_timeout deadline
  → DTO → Response (JSON) → wire
```

Errors travel back as one typed `ApiError` and are rendered once, in
`http/response`, as `{"error": "..."}`.

## Adding an endpoint

1. Add request/response DTOs in `application/dto.rs` (field names are
   the wire contract).
2. Add a use-case method on `DeviceService` in
   `application/service.rs`; put validation and rules there. If it
   needs new device access, extend the `DeviceGateway` port first,
   then implement it in `infrastructure/zk_core_gateway.rs`.
3. Add a thin handler in `http/handlers.rs` (parse → service → respond)
   and one dispatch arm in `http/router.rs`.
4. Cover it in `tests/http_api.rs` with the stub gateway; add unit
   tests next to any new pure logic.
5. Document it in the README endpoint table.

## Configuration

Environment variables only; no config file, no secrets in the repo.

| Variable             | Default          | Meaning |
|----------------------|------------------|---------|
| `ZK_API_BIND`        | `127.0.0.1:8787` | Listen address. Non-loopback is refused unless `ZK_API_TOKEN` is set (attendance data is personnel data). |
| `ZK_API_TOKEN`       | *(unset)*        | When set, every API request (incl. `/health`) must carry it in `X-Api-Key`. `/docs` and `/openapi.json` are exempt (see below). |
| `ZK_DEVICE_PASSWORD` | `0`              | ZKTeco device communication password. |
| `ZK_API_DOCS`        | `on`             | Embedded docs/test page + OpenAPI spec. `off`/`false`/`0` disables both routes (404). |

Parsing and validation live in `config.rs` (`ApiConfig::from_env`,
pure `from_lookup` for tests).

## Embedded docs page and OpenAPI spec

`GET /docs` serves a self-contained, detailed multilingual guide
(vi/en/zh-CN/zh-TW, matching `zk-app`'s i18n set; language switcher
persisted in `localStorage`, auto-detected from `navigator.language`)
with a live try-it panel inside each endpoint section, and
`GET /openapi.json` a hand-written OpenAPI 3.0 spec; both
assets live in `crates/zk-api/assets/` and are compiled into the
binary with `include_str!` — no CDN, no extra files, works offline.
`GET /` redirects to `/docs`.

Auth exemption: the page and spec contain no data, and the page must
load before the user can type the API key, so these three routes skip
`X-Api-Key` even when `ZK_API_TOKEN` is set. The endpoints the page
calls enforce auth as usual; the key is kept only in the tab's
`sessionStorage` and sent as a header, never in a URL. Deployments
that do not want the page at all set `ZK_API_DOCS=off`, which turns
all three routes into 404s. The page is served with
`Content-Security-Policy: default-src 'none'` (inline script/style and
same-origin fetch only), `X-Frame-Options: DENY`, `nosniff`, and
`Referrer-Policy: no-referrer`.

The OpenAPI spec is maintained by hand next to the DTOs; the
integration tests pin that it parses and lists every v1 path. Update
it in the same change as any endpoint/DTO change.

## Error model

One enum, `error::ApiError`, for the whole crate:

| Variant | HTTP | Meaning |
|---------|------|---------|
| `BadRequest` | 400 | Invalid IP/port/JSON/query/date/range |
| `Unauthorized` | 401 | Missing/invalid `X-Api-Key` |
| `NotFound` | 404 | Unknown path |
| `MethodNotAllowed` | 405 | Known path, wrong method (`Allow` header set) |
| `BadGateway` | 502 | Device/worker failure (`GatewayError::Device`) |
| `GatewayTimeout` | 504 | Deadline exceeded (`GatewayError::Timeout`) |
| `Config`, `Bind` | — | Startup failures, reported on stderr, exit 1 |

Gateway failures are a separate `ports::GatewayError` so the port does
not depend on HTTP semantics; `From<GatewayError> for ApiError` maps
them at the application boundary.

## Testing strategy

- **Unit tests** next to pure logic: `config` (defaults, non-loopback
  rule), `error` (status mapping), `http::query`, `http::auth`,
  `http::response`, `application::service` (date bounds, IP/port).
- **Integration tests** (`crates/zk-api/tests/http_api.rs`) drive the
  public library API (`router::route` + stub `DeviceGateway`) and pin
  the HTTP contract: status codes, JSON shapes, auth, scan cap,
  attendance filtering, 502/504 mapping. No sockets, no real device.
- **CI** (`.github/workflows/ci.yml`): `cargo fmt -p zk-api -- --check`,
  clippy for `zk-api` (deny via workspace lints), clippy for `zk-core`
  (pre-existing warnings tolerated), `cargo test -p zk-api -p zk-core`.
  `zk-app` is excluded from CI (GUI system dependencies) and from the
  fmt gate until the whole workspace is rustfmt-clean.
- Workspace lints (`[workspace.lints]`): `unsafe_code = "forbid"` and
  `clippy::all = "deny"`, opted into by `zk-api` only — so clippy is
  strict for the API crate while `zk-core`'s pre-existing warning stays
  a warning. `zk-core` already forbids unsafe in `lib.rs`. `zk-core`
  and `zk-app` carry an intentionally empty `[lints]` section (with a
  comment) so cargo does not warn about missing lint inheritance;
  they opt in once clippy-clean.

## Future migration path (not now)

Deliberately deferred until a concrete need appears:

- **axum/tokio** if streaming (live-trace SSE), TLS, or many concurrent
  clients become requirements; the layering above keeps that swap
  inside `http/` + `infrastructure/`.
- **Generated OpenAPI** (from the DTOs) if the hand-written spec in
  `assets/openapi.json` starts drifting from the contract.
- **tracing** structured logs once the API runs as a service rather
  than a local helper.
- Async gateway port if device sessions move to an async runtime.
