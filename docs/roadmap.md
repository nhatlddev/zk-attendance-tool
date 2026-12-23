# Roadmap

> **Tóm tắt (tiếng Việt):** `zk-attendance-tool` đang được hoàn thiện thành
> một nền tảng chấm công mã nguồn mở tự host (self-hosted): một binary duy
> nhất gồm web UI + API + lưu trữ SQLite, người dùng tải về chạy là dùng
> được. Phase 1 (server thật: axum, SQLite, đăng nhập/phân quyền, API key,
> audit log) đã xong trong PR này. Các phase tiếp theo: trace chấm công
> realtime qua SSE, dashboard web thân thiện, đóng gói Docker/installer.

## Vision

A **self-hosted, open-source attendance platform** for ZKTeco terminals:
one binary you download and run on a LAN machine, giving you a friendly
web UI, a documented HTTP API, persistent attendance data you can trace
and export, and proper authentication — no cloud account, no external
database, no installer wizard required to get started.

The desktop GUI remains a first-class frontend for offline/single-PC
use; both frontends share the same domain core.

## Target architecture

```text
┌────────────────────────────────────────────────────────────────┐
│ zk-app (egui desktop GUI)        zk-cli (planned)              │
│ zk-api (axum HTTP server + embedded web UI / docs)             │
├────────────────────────────────────────────────────────────────┤
│ application layer: use-cases, validation, RBAC, audit          │
│ ports: DeviceGateway trait (stubbed in tests)                  │
├──────────────────────────────┬─────────────────────────────────┤
│ zk-core                      │ zk-store                        │
│ domain + device sessions     │ SQLite repository API           │
│ scan / probe / history /     │ users · sessions · API keys     │
│ live capture (port 4370)     │ devices · employees · records   │
│                              │ audit log · migrations          │
└──────────────────────────────┴─────────────────────────────────┘
```

Crates:

| Crate      | Role |
|------------|------|
| `zk-core`  | Domain + device infrastructure. No GUI, no HTTP, no SQL. |
| `zk-store` | SQLite persistence (bundled SQLite, WAL, versioned migrations). Repository API only — no SQL leaks to callers. |
| `zk-api`   | Axum HTTP server: auth/RBAC, device operations, stored-data queries, embedded multilingual docs/test page, OpenAPI spec. |
| `zk-app`   | egui/eframe desktop GUI, 4 languages. |
| `zk-cli`   | *(planned)* scan/export/report from the command line, reusing the same services. |

## Principles

- **Domain isolation.** `zk-core` knows nothing about HTTP, SQL or GUI;
  frontends depend on it, never the reverse.
- **Ports and adapters.** Device access goes through the
  `DeviceGateway` trait; persistence through the `zk-store` repository
  API. Use-cases are testable with stubs and an in-memory database.
- **Clean, layered code.** `http → application → ports/store`;
  typed errors rendered once as `{"error": "..."}`; workspace lints
  (`unsafe_code = forbid`, clippy deny in new crates); rustfmt clean.
- **Reuse over rewrite.** The desktop GUI, API and future CLI share
  domain types, services and the JSON contract.
- **i18n everywhere.** Vietnamese, English, Simplified and Traditional
  Chinese in the GUI and the embedded docs; new user-facing text ships
  in all four languages (enforced by tests where practical).
- **Safe by default.** Attendance data is personnel data: loopback
  bind by default, non-loopback refused until authentication is in
  force, Argon2 password hashes, hashed session/API-key storage,
  audit log for security-relevant actions.
- **Single-binary deployment.** Embedded web assets, bundled SQLite,
  environment-variable configuration; Docker/installer are packaging,
  not prerequisites.

## Phases

### Phase 0 — Open-source foundation

- [x] MIT license (`LICENSE`, workspace `license = "MIT"`)
- [x] Public repository with CI (fmt, clippy, tests)
- [x] Architecture documentation (`docs/architecture.md`)
- [x] This roadmap
- [x] `CONTRIBUTING.md`, `SECURITY.md`, `CHANGELOG.md`, `CODE_OF_CONDUCT.md`
- [x] Issue/PR templates
- [x] Release workflow: tagged builds for Windows/Linux (`.github/workflows/release.yml`)
- [x] README install guide (release download + build from source); screenshots pending a real-device session
- [x] `cargo fmt`/clippy clean across the whole workspace (incl. GUI); workspace lints inherited by every crate

### Phase 1 — Real server: auth, persistence, audit ✅ (this PR)

- [x] Migrate `zk-api` HTTP layer to axum + tokio (blocking device
      work via `spawn_blocking`); all v1 endpoints/JSON preserved
- [x] New `zk-store` crate: SQLite (bundled, WAL), versioned
      migrations, repository API
- [x] Schema: users, sessions, API keys, devices, employees,
      attendance records (deduplicated), audit log
- [x] Username/password login (Argon2), 7-day sessions (Bearer +
      `HttpOnly` cookie), logout, `GET /api/v1/auth/me`
- [x] First-run setup exactly once (`POST /api/v1/auth/setup`) or
      `ZK_ADMIN_USERNAME`/`ZK_ADMIN_PASSWORD` bootstrap
- [x] RBAC: `viewer` read-only (health, stored data); `admin` for
      device operations and management
- [x] API keys (`zk_…`, shown once, revocable) + legacy
      `ZK_API_TOKEN` kept working as an admin key
- [x] User/API-key management endpoints, audit-log endpoint
- [x] Probe/scan/download persist devices, employees and records;
      stored-data read endpoints with filters and paging
- [x] Login rate limiting (5 failures → 60 s lockout per username)
- [x] Non-loopback bind allowed with token **or** existing users;
      refused while unconfigured
- [x] Docs page + OpenAPI updated for auth (4 languages)

### Phase 2 — Realtime trace and sync

- [x] Expose `zk-core` live capture as Server-Sent Events
      (`GET /api/v1/live`) with reconnect/back-off
- [x] Persist live punches as they arrive (`source = "live"`),
      deduplicated against downloaded history
- [x] Scheduled background sync per device (interval, last-sync state)
- [x] Device online/offline status tracking and history
- [x] Webhooks for new punches (optional, signed payloads)

### Phase 3 — Friendly web UI ✅

- [x] Embedded dashboard at `/` (same single binary): login +
      first-admin setup, overview counters, device list with
      scan/probe/sync actions, live attendance feed, employee
      directory
- [x] Attendance explorer: filter/search by employee, device, date;
      monthly summaries (`GET /api/v1/reports/monthly`)
- [x] Export to Excel/CSV from the web UI and API
      (`GET /api/v1/export/attendance.csv|.xlsx`, audit-logged)
- [x] Admin screens: users, API keys, audit log
- [x] 4-language UI matching the desktop app and docs page
      (i18n parity enforced by tests)
- [x] React + Ant Design frontend (`web/`, split components/pages)
      replacing the single-file HTML pages; built output embedded
      in the binary so single-binary deployment is preserved
- [ ] Desktop GUI polish for visual consistency (deferred; web UI
      is the primary surface now)

### Phase 4 — Packaging and operations

- [x] Docker image + compose example (`Dockerfile`,
      `docker-compose.yml`; server-only image, non-root, `/data`
      volume, 401-tolerant healthcheck — validated by inspection,
      build it once locally before relying on it)
- [x] Windows installer / portable zip; Linux packages
      (`packaging/windows/zk-attendance-tool.iss` +
      `make-portable.ps1`, `packaging/linux/` systemd unit +
      `install.sh` + `.desktop`; release workflow builds all three
      artifacts on tags — installer script not yet compiled/tested
      on a real Windows machine, first tagged CI run is its test)
- [x] PostgreSQL as a selectable alternative to SQLite (setup-wizard
      database step with connection test, config-file persistence,
      env override, same schema/migrations; no automatic data
      migration between backends yet)
- [x] Backup/restore of the SQLite database (documented + endpoint:
      `GET /api/v1/admin/backup`,
      `POST /api/v1/admin/restore?confirm=true`, admin-only, plus
      scheduled-backup examples in the deployment guide)
- [x] User guide and LAN deployment guide (reverse proxy, HTTPS)
      (`docs/user-guide.md` vi+en, `docs/deployment.md`)
- [x] Semver releases with changelog and upgrade notes
      (`docs/releasing.md` checklist + release-notes template)

## Non-goals

- **Cloud/multi-tenant SaaS.** This is a self-hosted LAN tool;
  one deployment serves one organization.
- **Payroll calculation.** The platform traces and exports attendance;
  salary rules belong to HR/payroll systems integrating via the API.
- **Non-ZKTeco protocols** (for now). The gateway port leaves room,
  but other vendors are out of scope until the ZKTeco path is solid.
- **Replacing the desktop GUI.** It stays for offline use.

## Contributing

Issues and PRs are welcome. Please keep the layering rules in
`docs/architecture.md`, add tests with behavior changes (stub gateway /
in-memory store patterns already exist), and run:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets
cargo test -p zk-api -p zk-core -p zk-store
```

By contributing you agree your contributions are licensed under the
MIT license (see `LICENSE`).
