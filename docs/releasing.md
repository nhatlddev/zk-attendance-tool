# Releasing

Maintainer checklist for cutting a release of `zk-attendance-tool`.
The project follows [Semantic Versioning](https://semver.org/) and
keeps a [Keep a Changelog](https://keepachangelog.com/) style
`CHANGELOG.md`.

## Versioning rules

- **MAJOR** — breaking changes: API contract breaks, database schema
  changes that can't auto-migrate, removed env vars/endpoints.
- **MINOR** — new features, new endpoints, new packaging (e.g. the
  Phase 2/3/4 work), backwards-compatible schema migrations.
- **PATCH** — bug fixes and docs only.
- Pre-1.0 (`0.x`): MINOR may still contain breaking changes, but call
  them out explicitly in the changelog and release notes.

## Checklist

1. **Green mainline.** CI passes on `develop` (fmt, clippy, tests):
   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets
   cargo test -p zk-api -p zk-core -p zk-store
   ```
2. **Bump the version** in the single source of truth —
   `Cargo.toml` → `[workspace.package] version` — and refresh the
   lockfile (`cargo update -w` or just build once). Crates inherit
   it via `version.workspace = true`; the Inno Setup default in
   `packaging/windows/zk-attendance-tool.iss` is overridden by CI
   from the tag, but update it too so local builds match. Check the
   README architecture banner version as well.
3. **CHANGELOG:** move `## [Unreleased]` entries under
   `## [X.Y.Z] - YYYY-MM-DD`, grouped Added/Changed/Fixed/Removed,
   with an **Upgrade notes** subsection when anything needs operator
   action (new required env var, migration, behaviour change). Add
   the compare/release links at the bottom. Start a fresh empty
   `## [Unreleased]`.
4. **Roadmap:** tick the phase checkboxes this release completes in
   `docs/roadmap.md` (honestly — note untested packaging as such).
5. **Commit** on `develop` (`chore(release): vX.Y.Z`), merge to the
   release branch if used, then **tag**:
   ```bash
   git tag -a vX.Y.Z -m "vX.Y.Z"
   git push origin vX.Y.Z
   ```
6. **Workflow artifacts.** The tag triggers
   `.github/workflows/release.yml`, which builds and uploads to the
   GitHub Release:
   - `zk-attendance-tool-vX.Y.Z-windows.zip` — portable (both
     binaries + docs, via `packaging/windows/make-portable.ps1`)
   - `zk-attendance-tool-X.Y.Z-windows-setup.exe` — Inno Setup
     installer (`packaging/windows/zk-attendance-tool.iss`)
   - `zk-attendance-tool-vX.Y.Z-linux.tar.gz` — both binaries, docs,
     `packaging/linux/` (systemd unit, `install.sh`, `.desktop`)
   Verify all three assets appear and the workflow is green. The
   Docker image is not published by CI yet; users build it from the
   `Dockerfile` at the tag.
7. **Release notes:** edit the generated GitHub Release notes using
   the template below (paste the changelog section + upgrade notes).
8. **Smoke test** at least one artifact: unzip the portable build,
   run `zk-api`, create the first admin, open the dashboard, check
   `/health` (401 without credentials = alive). Note anything you
   couldn't test (e.g. installer on real Windows) in the notes.

## Release notes template

```markdown
## zk-attendance-tool vX.Y.Z

<One-paragraph summary of the release.>

### Highlights
- …

### Upgrade notes
- Back up first: Admin → Backup in the dashboard, or
  `GET /api/v1/admin/backup` (see docs/deployment.md §7–8).
- Database migrations run automatically on first start.
- <Any new/changed env vars, endpoints, or behaviour.>
- Rollback: restore the pre-upgrade backup, then run the old binary.

### Downloads
- Windows installer: `zk-attendance-tool-X.Y.Z-windows-setup.exe`
- Windows portable: `zk-attendance-tool-vX.Y.Z-windows.zip`
- Linux: `zk-attendance-tool-vX.Y.Z-linux.tar.gz`
- Docker: `docker compose up -d --build` from this tag
  (see docs/deployment.md)

Full changelog: CHANGELOG.md
```
