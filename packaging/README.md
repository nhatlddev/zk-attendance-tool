# Packaging

How `zk-attendance-tool` is packaged for each platform (Phase 4).
End-user install instructions live in
[docs/deployment.md](../docs/deployment.md); this file is for
maintainers and packagers.

| Artifact | Built from | Contents |
|----------|-----------|----------|
| Docker image | [`Dockerfile`](../Dockerfile) + [`docker-compose.yml`](../docker-compose.yml) | `zk-api` server + dashboard only (no GUI), non-root, DB on `/data` volume |
| Windows installer `zk-attendance-tool-<ver>-windows-setup.exe` | [`windows/zk-attendance-tool.iss`](windows/zk-attendance-tool.iss) (Inno Setup 6) | Both binaries in Program Files, Start Menu shortcuts, data in `%ProgramData%\ZK Attendance Tool` |
| Windows portable `zk-attendance-tool-v<ver>-windows.zip` | [`windows/make-portable.ps1`](windows/make-portable.ps1) | Both binaries + docs, unzip-and-run, no admin rights |
| Linux tarball `zk-attendance-tool-v<ver>-linux.tar.gz` | release workflow | Both binaries + docs + the `linux/` files below |
| systemd unit | [`linux/zk-api.service`](linux/zk-api.service) | `zk-api` as system user `zk-attendance`, DB in `/var/lib/zk-attendance`, hardened |
| Linux installer | [`linux/install.sh`](linux/install.sh) | Installs binaries to `/usr/local/bin`, creates user, installs unit + desktop entry, enables service |
| Desktop entry | [`linux/zk-attendance-tool.desktop`](linux/zk-attendance-tool.desktop) | Launcher for the egui GUI |

## How the release workflow builds them

Pushing a `v*` tag runs `.github/workflows/release.yml`:

- **Windows** (`windows-latest`): `cargo build --release -p zk-api -p zk-app`,
  then `make-portable.ps1` for the portable zip, then Inno Setup
  (`ISCC.exe`, preinstalled on GitHub Windows images at
  `C:\Program Files (x86)\Inno Setup 6\ISCC.exe`, with a Chocolatey
  fallback) compiles `zk-attendance-tool.iss` with
  `/DMyAppVersion=<tag without the leading v>`.
- **Linux** (`ubuntu-latest`): same cargo build, then a tarball with
  both binaries, README/LICENSE/CHANGELOG, the user/deployment guides
  and `packaging/linux/*` (unit, `install.sh`, `.desktop`).
- Both jobs upload their artifacts to the GitHub Release for the tag.

The Docker image is **not** published by CI yet — build it locally
with `docker compose up -d --build` (see the README quickstart).
Publishing to a registry (e.g. GHCR) is a possible follow-up.

## Building locally

```powershell
# Windows portable zip + installer (needs Inno Setup 6 for the latter)
cargo build --release -p zk-api -p zk-app
pwsh packaging/windows/make-portable.ps1 -Version 0.2.0
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" /DMyAppVersion=0.2.0 packaging\windows\zk-attendance-tool.iss
```

```bash
# Linux install from a checkout
cargo build --release -p zk-api -p zk-app
sudo packaging/linux/install.sh

# Docker
docker compose up -d --build
```

## Honest status

- The Inno Setup script and `make-portable.ps1` were written but **not
  yet compiled/run on a real Windows machine** by the maintainers;
  the first tagged release through CI is their first real test.
- The Docker image definition was validated by inspection/YAML
  parsing; build it once locally before relying on it.
- `install.sh` + the systemd unit follow standard practice but have
  not been exercised on a clean VM yet.
