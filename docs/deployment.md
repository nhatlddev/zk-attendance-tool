# Deployment guide — running zk-api on your LAN

How to run the `zk-api` server (dashboard + HTTP API) for a whole
office, not just on your own PC. For day-to-day use of the dashboard
see the [user guide](user-guide.md).

> **Tóm tắt:** `zk-api` mặc định chỉ nghe ở `127.0.0.1:8787`. Muốn
> máy khác trong LAN truy cập, phải tạo tài khoản admin trước (hoặc
> đặt `ZK_ADMIN_*` / `ZK_API_TOKEN`), rồi đặt
> `ZK_API_BIND=0.0.0.0:8787`. Có 3 cách triển khai: Docker, Windows
> (installer/portable + chạy như service), Linux (systemd). Nhớ sao
> lưu file SQLite định kỳ và mở firewall cổng 8787 (dashboard) +
> 4370 (máy chấm công).

## 1. The bind / authentication model (read this first)

Attendance data is personnel data, so `zk-api` is **safe by default**:

- Default bind is `127.0.0.1:8787` — reachable only from the same
  machine.
- A **non-loopback bind** (`ZK_API_BIND=0.0.0.0:8787` or a LAN IP) is
  **refused at startup** until authentication is in force, meaning
  either `ZK_API_TOKEN` is set **or** at least one user account
  exists in the database. This prevents accidentally exposing an
  unconfigured server to the whole LAN.
- After setup, every data endpoint requires credentials: a login
  session (dashboard), an API key (`zk_…`), or the legacy
  `ZK_API_TOKEN`. Roles: `viewer` = read-only, `admin` = device
  operations + user/key/audit/backup management.
- `GET /health` also requires auth after setup. A `401` response
  therefore means "server is alive" — health checks (Docker,
  systemd scripts, monitoring) should treat 401 as healthy.

### Creating the first admin

Pick one:

1. **Dashboard (loopback):** start `zk-api` with defaults, open
   `http://127.0.0.1:8787/`. The setup wizard walks through
   language/theme, **database choice** (SQLite or PostgreSQL, with a
   connection test), then creating the first admin. Then restart
   with `ZK_API_BIND=0.0.0.0:8787` for LAN access.
2. **Bootstrap env vars (Docker/systemd/service):** set
   `ZK_ADMIN_USERNAME` + `ZK_ADMIN_PASSWORD` (≥ 8 characters) for the
   first start; the admin is created at startup and the non-loopback
   bind is allowed immediately. **Remove the variables afterwards** —
   they are only honoured while no account exists, but there is no
   reason to keep a plaintext password in your config.
3. **API:** `POST /api/v1/auth/setup` once, on loopback.

### Environment variables

| Variable | Default | Meaning |
|----------|---------|---------|
| `ZK_API_BIND` | `127.0.0.1:8787` | Listen address. `0.0.0.0:8787` for LAN. |
| `ZK_DB_PATH` | *(unset)* | Force SQLite at this file path (overrides wizard/config file). |
| `ZK_DATABASE_URL` | *(unset)* | Force PostgreSQL (`postgres://user:password@host:5432/dbname`, `?sslmode=require` for TLS). Overrides wizard/config file. |
| `ZK_CONFIG_PATH` | `./zk-attendance.toml` | Wizard config file with the database choice. |
| `ZK_ADMIN_USERNAME` / `ZK_ADMIN_PASSWORD` | *(unset)* | First-run admin bootstrap (both, together). |
| `ZK_API_TOKEN` | *(unset)* | Legacy admin API key via `X-Api-Key`. Optional once accounts exist. |
| `ZK_DEVICE_PASSWORD` | `0` | ZKTeco device communication password. |
| `ZK_API_DOCS` | `on` | `/docs` + `/openapi.json`; set `off` to disable in production if you like. |
| `ZK_SYNC_INTERVAL_SECS` | *(unset/off)* | Scheduled background sync of known devices. |
| `ZK_SYNC_DAYS` | `7` | Days of history each sync persists (`0` = all history). Backfill from the Devices page always loads a device's full history. |
| `ZK_USER_ID_WIDTH` | `8` | Zero-pad numeric employee codes 1–2 digits short of this width (`123456` → `00123456`); much shorter codes unchanged (anomalies stay visible); `0` disables. |
| `ZK_WEBHOOK_URL` / `ZK_WEBHOOK_SECRET` | *(unset)* | Signed punch webhooks (HMAC-SHA256). |

### Choosing the database: SQLite or PostgreSQL

The first-run setup wizard asks which database to use, and the
choice is saved to `zk-attendance.toml` in the working directory
(override the location with `ZK_CONFIG_PATH`). That file contains
the PostgreSQL password when PostgreSQL is chosen — it is written
owner-only where the OS supports it; keep it private and never
commit it to version control (it is in `.gitignore`).

Precedence, highest first:

1. **Environment** — `ZK_DATABASE_URL` (PostgreSQL) or `ZK_DB_PATH`
   (SQLite), for Docker/headless deployments. The wizard then shows
   the database as locked and cannot change it. Setting both is a
   startup error.
2. **Config file** — the wizard's saved choice.
3. **Default** — SQLite at `./zk-attendance.db`, zero config.

| | SQLite (default) | PostgreSQL |
|---|---|---|
| Setup | Nothing to install; one file | You run a PostgreSQL server (≥ 13 recommended) |
| Best for | Single site, one server process, simple backups | Existing database infrastructure, larger/multi-site data, managed backups/replication |
| Backup | Dashboard download/restore, or copy the file | `pg_dump` / `pg_restore` (dashboard endpoints return 501) |
| TLS | n/a (local file) | `sslmode=disable\|prefer\|require` in the URL; rustls with webpki roots, self-signed certs are rejected |

PostgreSQL notes:

- Create an empty database and a user that owns it (the server runs
  its migrations on first connect; the account needs CREATE TABLE).
  Example: `createdb zk_attendance` or
  `CREATE DATABASE zk_attendance OWNER zk;`
- The wizard's **Test connection** verifies reachability *and*
  table-creation permission before you commit to the choice.
- Switching databases later starts **empty** — there is no automatic
  data migration between backends yet. Attendance history can be
  re-downloaded from the devices; accounts/API keys must be
  recreated. To change after setup, stop the server and either edit
  `zk-attendance.toml` or set the environment variables.
- Backup: `pg_dump -Fc zk_attendance > backup.dump`, restore with
  `pg_restore -d zk_attendance backup.dump` while the server is
  stopped (or into a fresh database, then point the config at it).

With Docker Compose, `docker compose --profile postgres up -d`
starts a PostgreSQL 16 service alongside the server and points
`ZK_DATABASE_URL` at it (see `docker-compose.yml`); without the
profile the server uses SQLite on the `zk-data` volume as before.


## 2. Docker

The image contains **only the server** (`zk-api` + dashboard); the
desktop GUI stays a native app.

```bash
git clone https://github.com/nhatlddev/zk-attendance-tool.git
cd zk-attendance-tool
# Edit docker-compose.yml: uncomment ZK_ADMIN_USERNAME/ZK_ADMIN_PASSWORD
# and set a strong password (first run only — see §1).
docker compose up -d --build
# Open http://<host>:8787/ and log in, then remove the ZK_ADMIN_* lines
# and `docker compose up -d` again.
```

- Database: named volume `zk-data` mounted at `/data`
  (`ZK_DB_PATH=/data/zk-attendance.db`). Back it up (§6).
- The container runs as a non-root user, restarts `unless-stopped`,
  and has a healthcheck that treats `401` from `/health` as alive.
- To serve only through a reverse proxy, change the port mapping to
  `127.0.0.1:8787:8787` (§5).
- Plain `docker run` works too — remember the first-run admin env
  vars, a volume for `/data`, and `-p 8787:8787`.

> Note: the image is built from the repo `Dockerfile`; it is not
> published to a registry yet.

## 3. Windows

Two packages on the [Releases](https://github.com/nhatlddev/zk-attendance-tool/releases)
page: the **installer** (`...-windows-setup.exe`, Inno Setup) and the
**portable zip**.

- **Installer:** installs both binaries to Program Files, Start Menu
  shortcuts for the server and the desktop app, and creates the data
  directory `%ProgramData%\ZK Attendance Tool` (the server shortcut
  starts there, so `zk-attendance.db` lands in ProgramData, not in
  the read-only Program Files). Uninstalling keeps the data
  directory.
- **Portable:** unzip anywhere, run `zk-api.exe`. The database is
  created in the current directory (or set `ZK_DB_PATH`).

For LAN access, set the environment before starting, e.g. in
PowerShell (first run only needs the `ZK_ADMIN_*` pair):

```powershell
$env:ZK_API_BIND = "0.0.0.0:8787"
$env:ZK_DB_PATH = "C:\ProgramData\ZK Attendance Tool\zk-attendance.db"
$env:ZK_ADMIN_USERNAME = "admin"
$env:ZK_ADMIN_PASSWORD = "<strong-password>"
.\zk-api.exe
```

### Running as a Windows service

`zk-api.exe` is a console program, not a native Windows service, so
wrap it. Two common options:

**NSSM** ([nssm.cc](https://nssm.cc), simplest):

```powershell
nssm install zk-api "C:\Program Files\ZK Attendance Tool\zk-api.exe"
nssm set zk-api AppDirectory "C:\ProgramData\ZK Attendance Tool"
nssm set zk-api AppEnvironmentExtra ZK_API_BIND=0.0.0.0:8787 ZK_DB_PATH="C:\ProgramData\ZK Attendance Tool\zk-attendance.db"
nssm set zk-api Start SERVICE_AUTO_START
nssm start zk-api
```

(Create the first admin before this — §1 — or add the `ZK_ADMIN_*`
pair to `AppEnvironmentExtra` for the first start and remove after.)

**`sc.exe`** (built-in, but the binary doesn't speak the service
control protocol, so it will be reported as "failed to respond" —
prefer NSSM or Task Scheduler with "run at startup" instead):

```powershell
# Not recommended for zk-api; shown only so you don't waste time on it.
sc.exe create zk-api binPath= "C:\Program Files\ZK Attendance Tool\zk-api.exe" start= auto
```

Task Scheduler alternative: create a task "At startup", run as
SYSTEM, action = `zk-api.exe` with *Start in* = the ProgramData data
directory, and set the `ZK_*` variables as system environment
variables.

## 4. Linux (systemd)

From the release tarball (binaries + `packaging/linux/`):

```bash
tar -xzf zk-attendance-tool-v<version>-linux.tar.gz
cd zk-attendance-tool-v<version>-linux
sudo ./packaging/linux/install.sh
# Edit /etc/systemd/system/zk-api.service: uncomment the ZK_ADMIN_*
# lines for the first start, then:
sudo systemctl daemon-reload
sudo systemctl start zk-api
journalctl -u zk-api -f
```

`install.sh` installs binaries to `/usr/local/bin`, creates the
`zk-attendance` system user, installs the hardened unit
(`packaging/linux/zk-api.service`: `StateDirectory` →
`/var/lib/zk-attendance`, `ProtectSystem=strict`, `NoNewPrivileges`,
…) and the desktop entry, and enables the service. After first login,
remove the `ZK_ADMIN_*` lines from the unit and `daemon-reload` +
`restart`.

## 5. Reverse proxy + HTTPS

For anything beyond a trusted LAN, put a reverse proxy with TLS in
front and bind `zk-api` to loopback only
(`ZK_API_BIND=127.0.0.1:8787`, or the `127.0.0.1:8787:8787` compose
mapping).

> ⚠️ **Session cookie note:** the `zk_session` cookie is `HttpOnly`
> but currently has **no `Secure` flag** (so plain-HTTP LAN use keeps
> working). That means the cookie *can* travel over plain HTTP if a
> user ever visits the HTTP address. Terminate TLS at the proxy,
> redirect HTTP → HTTPS there, and don't expose port 8787 directly
> to untrusted networks.

**Caddy** (automatic HTTPS):

```caddyfile
attendance.example.com {
    reverse_proxy 127.0.0.1:8787
}
```

**nginx:**

```nginx
server {
    listen 443 ssl;
    server_name attendance.example.com;
    ssl_certificate     /etc/letsencrypt/live/attendance.example.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/attendance.example.com/privkey.pem;

    location / {
        proxy_pass http://127.0.0.1:8787;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        # Live trace uses Server-Sent Events: don't buffer.
        proxy_buffering off;
        proxy_read_timeout 1h;
    }
}
```

(The SSE `proxy_buffering off` matters for the live-trace feed;
Caddy handles this automatically.)

## 6. Firewall

- **8787/tcp** — dashboard/API, from the LAN (or only from the
  reverse proxy host if you use one).
- **4370/tcp+udp** — outbound from the server to each ZKTeco
  terminal (and replies). Devices don't need inbound access to the
  server.

Windows: allow `zk-api.exe` through Windows Defender Firewall on the
private profile. Linux: e.g. `sudo ufw allow from 192.168.1.0/24 to any port 8787 proto tcp`.

## 7. Backup & restore

(SQLite below; on PostgreSQL use `pg_dump`/`pg_restore` — see §1.)

Everything (users, API keys, devices, employees, attendance, audit
log) is in the single SQLite file. Two ways to back it up:

1. **Backup endpoint (recommended, online-safe):**
   `GET /api/v1/admin/backup` (admin) downloads a consistent snapshot;
   `POST /api/v1/admin/restore?confirm=true` (admin, raw SQLite file
   as body) replaces the database with an uploaded backup. The
   dashboard's Admin screen exposes both. Always keep the
   pre-restore file the server sets aside / your own copy until
   you've verified the restore.
2. **File copy:** stop the server (or accept a possibly-torn copy —
   don't), then copy `zk-attendance.db` (plus `-wal`/`-shm` if
   present). For Docker, copy from the volume:
   `docker compose cp zk-api:/data/zk-attendance.db ./backup.db`
   (stop the container first for a clean file copy).

Schedule it. Linux cron (daily 02:00, keep 14 days, via API key):

```cron
0 2 * * * curl -sf -H "X-Api-Key: zk_<admin-api-key>" http://127.0.0.1:8787/api/v1/admin/backup -o /var/backups/zk-$(date +\%F).db && find /var/backups -name 'zk-*.db' -mtime +14 -delete
```

Windows PowerShell (Task Scheduler, daily):

```powershell
$stamp = Get-Date -Format yyyy-MM-dd
Invoke-WebRequest -Uri http://127.0.0.1:8787/api/v1/admin/backup `
  -Headers @{ "X-Api-Key" = "zk_<admin-api-key>" } `
  -OutFile "D:\backups\zk-$stamp.db"
Get-ChildItem D:\backups\zk-*.db | Where-Object LastWriteTime -lt (Get-Date).AddDays(-14) | Remove-Item
```

Test a restore occasionally on a throwaway instance — an untested
backup is a hope, not a backup.

## 8. Upgrading

1. **Back up first** (§7) — every time.
2. Replace the binary / pull the new image
   (`docker compose up -d --build`), restart the service.
3. Database migrations run automatically at startup.
4. Verify: log in, check Overview counters and one device sync.
5. **Rollback:** stop the server, restore the pre-upgrade backup
   (endpoint or file copy), run the old binary. Because migrations
   only move forward, don't point an old binary at a migrated
   database without restoring.

## 9. Troubleshooting

| Symptom | Likely cause / fix |
|---------|--------------------|
| Server exits immediately: "refusing to bind non-loopback…" | No auth in force yet. Create the first admin on loopback, or set `ZK_ADMIN_*` / `ZK_API_TOKEN` (§1). |
| Container restart-loops | Same as above — check `docker compose logs`; set the first-run admin vars. |
| `401` on `/health` | Normal after setup; the server is alive. Send credentials for a `200`. |
| Dashboard loads but login fails / locked out | 5 failed logins lock the username for 60 s. Wait, then retry; check the audit log as admin. |
| Other PCs can't reach `:8787` | Still bound to `127.0.0.1`, or firewall. Set `ZK_API_BIND=0.0.0.0:8787` and open 8787/tcp (§6). |
| Device probe/scan times out | Terminal not reachable on 4370 tcp/udp, wrong subnet/VLAN, or `ZK_DEVICE_PASSWORD` mismatch. Ping the device from the server host first. |
| Live trace stalls behind nginx | Missing `proxy_buffering off` for SSE (§5). |
| Database "readonly" / permission errors | The service user can't write `ZK_DB_PATH`'s directory. Windows: use ProgramData, not Program Files. Linux: `/var/lib/zk-attendance` owned by `zk-attendance`. Docker: the `/data` volume. |
| Forgot the only admin password | Stop the server, back up the DB, and restore an older backup — or start fresh with a new `ZK_DB_PATH` and re-sync devices (history on devices can be re-downloaded). There is deliberately no backdoor. |
