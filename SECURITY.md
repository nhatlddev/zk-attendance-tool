# Security policy

## Supported versions

| Version | Supported |
|---------|-----------|
| latest release / `develop` | ✅ |
| older releases | ❌ (please upgrade) |

## Reporting a vulnerability

Please **do not** open a public issue for security problems. Use
GitHub's private vulnerability reporting instead:
**Security → Report a vulnerability** on this repository
(GitHub Security Advisories). You should receive a response within a
few days; fixes are released as soon as practical and credited in the
changelog unless you prefer otherwise.

## Security model (summary)

Attendance data is personnel data, so the server is safe by default:

- `zk-api` binds **loopback only** by default. A non-loopback bind is
  refused until authentication is in force (a `ZK_API_TOKEN` is set,
  or at least one user account exists).
- Passwords are hashed with **Argon2id**; session tokens and API keys
  are stored only as SHA-256 hashes; API-key plaintext is shown once.
- Roles: `viewer` is read-only; `admin` runs device operations and
  manages users, API keys and the audit log.
- Security-relevant actions (login, setup, user/API-key changes,
  device operations) are written to an audit log without secrets.
- Login attempts are rate-limited (5 failures → 60 s lockout).
- The embedded docs page is self-contained (no external assets) and
  served with a restrictive Content-Security-Policy; it can be
  disabled with `ZK_API_DOCS=off`.

Deploying on a LAN: put the server behind a reverse proxy with HTTPS
if it leaves a trusted network, set a strong admin password, prefer
API keys over sharing accounts, and back up the SQLite database file
(`ZK_DB_PATH`) like any personnel-data store.
