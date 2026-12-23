# zk-attendance web frontend

React 19 + TypeScript + Vite + Ant Design 6. Source is split into
small files: `src/api` (client/types), `src/auth`, `src/i18n`
(vi/en/zh-CN/zh-TW locale dictionaries), `src/components`
(shared + `docs/` guide sections + `admin/` panels), `src/pages`
(Login, Overview, Devices, Live, Attendance, Employees, Admin, Docs).

## Develop

```bash
# terminal 1: API server
cargo run -p zk-api
# terminal 2: frontend dev server (proxies /api, /health, /openapi.json)
cd web && npm install && npm run dev
```

## Build (embedded into the Rust binary)

```bash
cd web && npm ci && npm run build   # typecheck + vite build
```

Output goes to `crates/zk-api/assets/web/` (index.html + assets
with stable, unhashed filenames, so rebuilds overwrite the same
files instead of churning git history) and is committed, so
`cargo run -p zk-api` works without Node.
`crates/zk-api/build.rs` embeds that directory into the binary;
`/` and `/docs` serve the SPA, `/assets/*` the asset files with
ETag + `Cache-Control: no-cache` revalidation (304 when unchanged).

Checks: `npm run typecheck`, `npm run check-i18n` (locale key
parity across the 4 languages).
