# Changelog

All notable changes to this project are documented here. The format is
based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and
this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added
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
