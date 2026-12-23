# Contributing

Thanks for your interest in `zk-attendance-tool` — a self-hosted,
open-source attendance platform for ZKTeco terminals. Contributions of
all sizes are welcome: bug reports, device-compatibility reports,
translations, documentation and code.

## Development setup

Requirements: Rust ≥ 1.85 (stable), a ZKTeco terminal on your LAN for
device work (most development and all tests run without one).

```bash
git clone https://github.com/nhatlddev/zk-attendance-tool.git
cd zk-attendance-tool
cargo run -p zk-api        # HTTP API server on http://127.0.0.1:8787
cargo run -p zk-app        # desktop GUI
```

## Architecture rules

The workspace is layered; please keep it that way
(see [docs/architecture.md](docs/architecture.md) for the full map):

- `zk-core` — domain + device sessions. **No GUI, no HTTP, no SQL.**
- `zk-store` — SQLite persistence behind a repository API; no SQL
  leaks to callers.
- `zk-api` — axum HTTP layer: `http → application → ports/store`.
  Device access goes through the `DeviceGateway` trait so use-cases
  are testable with a stub; blocking device work runs via
  `tokio::task::spawn_blocking`.
- `zk-app` — egui desktop GUI; depends on `zk-core`, never the reverse.
- Typed errors, rendered once as `{"error": "..."}` with a matching
  HTTP status. `unsafe_code` is forbidden workspace-wide.

## Before you open a PR

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets
cargo test -p zk-api -p zk-core -p zk-store
# frontend changes (see web/README.md for the architecture):
cd web && npm run lint && npm test && npm run check-i18n && npm run build
```

- Add tests with behavior changes. Existing patterns: stub
  `DeviceGateway` + in-memory `zk-store` for API tests, repository
  tests in `zk-store`, i18n parity tests for the docs page.
- **i18n:** user-facing text ships in all four languages — Vietnamese,
  English, Simplified Chinese, Traditional Chinese — in both the GUI
  (`crates/zk-app/src/i18n/`) and the embedded docs page
  (`web/src/i18n/*.ts`, key parity checked by `npm run check-i18n`
  in `web/`; frontend is React + Ant Design — see `web/README.md`,
  and commit the rebuilt `crates/zk-api/assets/web/` output).
- Update `docs/roadmap.md` checkboxes and `CHANGELOG.md`
  (Unreleased section) when your change is user-visible.
- Keep PRs focused: one feature/fix per PR, branched from `develop`.

## Commit style

Conventional-commit style prefixes, as in the existing history:

```
feat(zk-api): add stored-data endpoints
fix(zk-app): correct date filter boundary
docs: document LAN deployment
test(zk-store): cover attendance dedup
```

## Reporting device compatibility

If you test against a ZKTeco model not yet mentioned, please open an
issue with the model, firmware version, and which operations worked
(scan / probe / history / live). Attendance data is personnel data —
never attach real employee records to issues or PRs; use synthetic
data in tests and screenshots.

## Code of conduct

This project follows the [Contributor Covenant](CODE_OF_CONDUCT.md).

## Release process

Releases are semver-tagged (`vX.Y.Z`); pushing a tag runs
`.github/workflows/release.yml`, which builds the Windows portable
zip + Inno Setup installer and the Linux tarball (with systemd
packaging) and uploads them to the GitHub Release. The full
checklist — version bump location, changelog, upgrade-notes
template, artifact verification — is in
[docs/releasing.md](docs/releasing.md); packaging details are in
[packaging/README.md](packaging/README.md).
