# Changelog

All notable changes to this project are documented here. The format is
based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Changed
- Desktop app (`zk-app`) now mirrors the web dashboard using the same
  `zk-api` application layer in-process (no HTTP server, no webview):
  - First-run setup wizard (language/theme, SQLite/PostgreSQL choice
    with connection test, create first admin), login, role-gated
    sidebar and pages, light/dark theme, and shared English/Vietnamese/
    Simplified Chinese/Traditional Chinese locale tables.
  - Dashboard pages: Overview, Devices (probe/scan/sync/backfill jobs
    with progress and status history), Live (auto-live toggle and
    realtime punch feed), Attendance (records, monthly summary with
    per-day detail, daily report, CSV/XLSX export), Employees, and
    Admin (users, API keys, SQLite backup/restore, system info, audit
    log). Wide tables scroll horizontally at narrow window sizes.
  - Blocking database/device work and RBAC checks run on a worker
    thread; the idle dashboard no longer repaints, and toasts, pending
    loads and running jobs schedule paints only while active.
  - Polished native Ant Design visual design (zero extra dependencies,
    no webview): custom crisp vector icon set (`ui/icons.rs`), real
    SemiBold typography, collapsible sidebar (`236px` ↔ `68px`), header
    theme/language/avatar controls, slide-over device details drawer and
    confirmation modals with dimmed backdrops, underline tabs, pill
    toggle switch for auto-live, pure-egui calendar date/month pickers,
    code pills, status dots, styled table headers, and empty states.
  - Lower CPU/RAM footprint: lazy CJK font loading (saves ~40–60 MB RAM
    when running in Vietnamese/English), `multisampling: 0` with `vsync`,
    and `lto = "thin"` / `strip = true` in the release profile.
- Attendance query performance (`zk-store`, `zk-api`):
  - Replaced per-row correlated employee-name subqueries in
    `list_attendance` and `monthly_summary` with a single
    deduplicated `LEFT JOIN` (SQLite & PostgreSQL).
  - Switched `list_attendance` and `monthly_summary` to dynamic
    `WHERE` clauses built only from active filters, and omitted
    the `employees` join from `COUNT(*)` when no `search` term is
    supplied.
  - Combined `overview_stats` device and attendance scans into
    single-pass aggregate queries (`FILTER (WHERE ...)` on
    PostgreSQL, `CASE WHEN` on SQLite).
  - Added migration V6 (`idx_attendance_ts_id` on
    `attendance_records(timestamp DESC, id DESC)`) and V7
    (`idx_attendance_ts_user` covering index on
    `attendance_records(timestamp, user_id_on_device)`) on both
    backends.
  - Optimized `list_attendance` (unfiltered search) to paginate
    `attendance_records` in a CTE before joining `employees`.
  - Added a fast-path check in `timezone_middleware` to skip
    `serde_json::Value` DOM parsing when responses carry no UTC
    audit timestamp keys.
  - Increased PostgreSQL `r2d2` connection pool (`max_size`
    8 → 16, `min_idle` 1 → 2).

### Added
- Optional background live capture (`ZK_AUTO_LIVE=on|true|1`,
  default `off`): keeps shared realtime capture running for all
  known devices (reconciled every 60s and started immediately on
  probe/scan), persisting punches as `source = "live"` right as
  employees check in. Shares the exact same session with SSE
  `/api/v1/live` and automatically pauses/resumes per device
  around `sync`/`backfill` to avoid ZKTeco TCP socket contention.
  Includes runtime web toggle endpoints `GET/PUT /api/v1/live/auto`
  (persisted to `zk-attendance.toml` under `[live]`, locked when
  `ZK_AUTO_LIVE` is set in env) and a control card on the Live page.
- Native shift-aware daily attendance endpoint
  `GET /api/v1/reports/daily` (`from`, `to`, `ip`, `user_id`,
  `search`, `schedule_type`, `shift_code`, `override_shift`,
  `limit`, `offset`) backed by a zero-join covering-index query
  (`daily_punches`) and Rust shift aggregation (`OFFICE` with
  4-hour Saturday rule, `SHIFT_1`/`SHIFT_2`/`SHIFT_3` with
  overnight pairing).
- Optional `skip_total=true` (or `1`) query parameter on
  `GET /api/v1/stored/attendance` so batch callers can skip
  repeating `SELECT COUNT(*)` on subsequent pages (returns
  `total: 0`).
- Progress bars for long operations: probe/scan/sync/backfill/
  attendance download can run as async jobs
  (`POST /api/v1/jobs/...` → 202, poll `GET /api/v1/jobs/{id}`),
  reporting phase (connecting/reading users/downloading/
  persisting/scanning), processed/total counts, stored rows,
  elapsed time and an honest overall percent (`null` =
  indeterminate while the device streams its history block).
  The dashboard Devices page shows an Ant Design progress bar
  with phase, counts and elapsed seconds instead of a spinner.
  Synchronous endpoints are unchanged for API clients; overlap
  protection (409), audit and sync status behave as before.
  Finished jobs expire after 10 minutes.
- Full-history backfill + configurable sync window: sync persists
  the last `ZK_SYNC_DAYS` days (default 7, `0` = all history), and
  the new admin endpoint `POST /api/v1/devices/backfill` (Devices
  page: “Download full history”, with confirmation) downloads and
  persists one device's entire attendance history regardless of the
  window — so last month is traceable after one backfill instead of
  only the recent sync window. Backfill shares sync's per-device
  overlap protection (409), audit log, employee-directory upsert
  and dedup; results/status now report mode, window and duration.
- Device diagnostic dump example:
  `cargo run -p zk-core --example dump_device -- <ip>` connects to a
  terminal directly and prints device info/sizes, the first users
  and attendance records as the protocol crate returns them,
  employee-code length histograms, and a simulation of directory
  resolution (exact / uid-mapped / unmatched with examples). For
  investigating devices that return unexpected codes; user
  passwords are never printed.

### Fixed
- Employee names no longer missing after scan+sync: attendance
  download, scheduled/manual sync and live capture now persist the
  user directory read alongside the history, instead of only probe
  doing so. Previously a device that was scanned and synced but
  never probed showed user ids instead of names in the dashboard.
- ABS880 (iClock 880) attendance records no longer show meaningless
  3-4 digit codes: that firmware writes the internal user index
  (`uid`) into its 16-byte attendance records instead of the
  employee PIN. History download and live capture now resolve each
  record against the device user directory — an exact `user_id`
  match is kept, otherwise a numeric id matching a directory `uid`
  is replaced with that user's real employee code and name, and
  unmatched codes are kept unchanged so they stay visible as
  anomalies. Already-stored short-code rows are not touched;
  re-syncing writes corrected twins alongside them.
- Employee codes keep their leading zeros: firmware that reports
  attendance user ids numerically (`00123456` arriving as `123456`)
  no longer breaks employee matching. Numeric codes that are 1-2
  digits short of `ZK_USER_ID_WIDTH` (default 8, `0` disables) are
  zero-padded on ingest (probe, history, sync, live) and in search;
  migration V4 pads stored rows and merges `123456`/`00123456`
  duplicates. Much shorter codes (e.g. `734`) are deliberately left
  unchanged: no real code is that short, so they stay visible as
  anomalies to investigate instead of becoming fake employees.
- Monthly report (`GET /api/v1/reports/monthly`) now groups by
  employee across all devices (was one row per device) and includes
  per-day detail (`days[]`: date, first punch = check-in, last
  punch = check-out, punch count). The dashboard monthly tab
  expands each employee into their daily table. `device_ip`/
  `device_port` were removed from monthly rows.
- Docs page table-of-contents links jump to sections again: the
  Ant Design Anchor now scrolls the app content container (the
  fixed-layout scroll area) instead of the window.
- PostgreSQL backend no longer panics ("Cannot start a runtime from
  within a runtime") when entering the dashboard after setup: every
  store-touching HTTP handler (including per-request authentication,
  setup-status, stored-data/report reads and management endpoints)
  now runs on `spawn_blocking`, as the sync PostgreSQL client must
  never be called — or its pooled clients dropped — on a tokio
  worker thread. Live-trace subscribe likewise defers its store
  writes to the blocking capture pump.

### Changed
- Schema migrations moved from hand-rolled version tracking to
  refinery (Flyway-style): embedded
  `crates/zk-store/migrations/{sqlite,postgres}/V<n>__<name>.sql`
  files, applied on open and recorded with checksums in
  `refinery_schema_history` (editing an applied migration now
  fails at startup). Existing databases are baselined
  automatically — no action needed, data is untouched.

### Added
- Dashboard usability: a device Details drawer (all stored fields,
  status history, copy-details button), self-explanatory
  "Test connection" / scan / sync buttons with tooltips, page-size
  changer (10/20/50/100) with totals on the devices, attendance,
  monthly, employees, audit, users and API-key tables, orange
  "anomaly code" tags on numeric employee codes shorter than 6
  digits, and consistent `YYYY-MM-DD HH:mm:ss` timestamp rendering
  (raw value in the tooltip) across tables. All strings localized
  in vi/en/zh-CN/zh-TW.
- Professional audit columns on every table (`created_at`,
  `modified_at`, `created_by`, `modified_by`, schema v3 on SQLite and
  PostgreSQL, backfilled on upgrade) with the acting user recorded
  on every write (`system` for background sync/live/startup).
  Audit/system timestamps are stored in UTC; clients send
  `X-Timezone: Asia/Bangkok` (IANA name or `+07:00`) to receive
  them converted with offset — the dashboard sends the browser
  timezone automatically. Punch timestamps stay device-local.
- PostgreSQL as a selectable alternative to SQLite: the first-run
  setup wizard gains a database step (SQLite default with optional
  path, or PostgreSQL host/port/database/username/password with a
  connection test), switches the live server without a restart, and
  persists the choice to `zk-attendance.toml`. Environment
  (`ZK_DATABASE_URL` / `ZK_DB_PATH`) overrides the wizard for
  Docker/headless use. Same repository API, schema and migrations on
  both backends; backup/restore endpoints return 501 on PostgreSQL
  (use pg_dump), `GET /api/v1/admin/system` reports the backend,
  docker-compose gains an optional `--profile postgres` service, and
  CI runs the PostgreSQL integration tests against a service
  container.
- Web frontend refactored to a standard React architecture:
  feature folders, React Query for server state, typed
  `useReducer` state machines for auth/preferences/live feed,
  ESLint + Vitest (reducer/http tests). No UI or behavior change.
- First-run setup wizard in the dashboard (welcome/language/theme,
  create admin, done) driven by the new public
  `GET /api/v1/auth/setup-status`; fixed sidebar/header while only
  the content scrolls; `translate="no"` so browser auto-translate
  cannot mangle the UI; stable (unhashed) frontend asset filenames
  with ETag revalidation instead of immutable hashed files.
- Web UI polish: no loading flash on first tab switch (idle/hover
  prefetch of page chunks, Suspense inside the layout), icon-rich
  header (language/theme/user menus), brand mark, page headers and
  colored stat cards.
- Phase 4 packaging and operations: database backup/restore
  endpoints (`GET /api/v1/admin/backup`,
  `POST /api/v1/admin/restore?confirm=true`, admin-only) with
  dashboard controls; Docker image + `docker-compose.yml` (server
  only, non-root, `/data` volume, healthcheck that treats the
  post-setup `401` from `/health` as alive); Windows Inno Setup
  installer script + portable-zip script and Linux systemd unit /
  `install.sh` / desktop entry under `packaging/` (release workflow
  now builds installer + portable zip + Linux tarball with the
  systemd files on version tags); LAN deployment guide
  (`docs/deployment.md`: bind/auth model, Docker, Windows service,
  systemd, Caddy/nginx reverse proxy + HTTPS, firewall, scheduled
  backups, upgrade/rollback, troubleshooting), end-user guide
  (`docs/user-guide.md`, Vietnamese + English), and a semver
  releasing checklist (`docs/releasing.md`).
- Phase 3 friendly web dashboard at `/`: embedded single-binary SPA
  (overview counters, devices with scan/probe/sync, live trace feed,
  attendance explorer with search + monthly summaries, Excel/CSV
  export, employee directory, admin screens for users/API keys/audit
  log), 4 languages with i18n parity tests, role-aware UI.
  New endpoints: `GET /api/v1/stats/overview`,
  `GET /api/v1/stored/employees`, `GET /api/v1/reports/monthly`,
  `GET /api/v1/export/attendance.csv|.xlsx` (viewer+, audit-logged);
  stored-attendance search by employee name/id.
- Phase 2 realtime trace and sync: `GET /api/v1/live` Server-Sent
  Events (shared per-device capture, viewer-readable), live punches
  persisted deduplicated, scheduled (`ZK_SYNC_INTERVAL_SECS`) and
  manual (`POST /api/v1/devices/sync`) sync of the last 7 days,
  device online/offline status + transition history (schema v2),
  and optional signed punch webhooks (`ZK_WEBHOOK_URL` /
  `ZK_WEBHOOK_SECRET`, HMAC-SHA256). Live trace panel on the docs
  page (4 languages).
- Open-source foundation: `CONTRIBUTING.md`, `SECURITY.md`,
  `CODE_OF_CONDUCT.md`, issue/PR templates, release workflow
  (Windows/Linux binaries on version tags).
- Login and first-admin setup form on the embedded docs page.

### Changed
- Whole workspace is now rustfmt- and clippy-clean, with workspace
  lints inherited by every crate.

## [0.2.0] - 2026-12-23

### Added
- `zk-api` HTTP API server (axum + tokio): health, device probe,
  LAN scan, attendance download; embedded multilingual
  (vi/en/zh-CN/zh-TW) guide + live test page at `/docs` and an
  OpenAPI spec at `/openapi.json`.
- `zk-store` SQLite persistence (bundled, WAL, versioned migrations):
  devices, employees, deduplicated attendance records, users,
  sessions, API keys, audit log.
- Authentication: Argon2 password login with 7-day sessions
  (Bearer/cookie), admin/viewer roles, API keys, one-time first-admin
  setup, login rate limiting, legacy `ZK_API_TOKEN` support.
- MIT license and project roadmap (`docs/roadmap.md`).
- Desktop GUI (egui): LAN scan with UDP fallback, device info,
  historical logs, live trace with auto-reconnect, CSV/log export,
  4-language UI, light/dark themes.

[Unreleased]: https://github.com/nhatlddev/zk-attendance-tool/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/nhatlddev/zk-attendance-tool/releases/tag/v0.2.0
