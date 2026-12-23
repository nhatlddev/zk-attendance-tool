# zk-attendance web frontend

React 19 + TypeScript + Vite + Ant Design 6, embedded into the
`zk-api` binary (no Node needed to run the product).

## Architecture

Feature-first layout; state is split by kind, not by convenience:

```text
src/
  app/          composition root: providers, query client, page
                registry (lazy chunks + prefetch), layout shell
  features/     one folder per product area, each owning its
    auth/         Login/Setup pages, authReducer, AuthProvider
    overview/     page + api.ts + hooks.ts + types.ts
    devices/      (same shape for attendance, employees, admin)
    live/         SSE feed: liveReducer + useLiveFeed hook
    docs/         guide sections, try-it, health query
  shared/       api/http client, shared components, lib helpers
  i18n/         locale dictionaries + preferences (language/theme)
```

### State taxonomy (which tool for which state)

| Kind | Tool | Examples |
| --- | --- | --- |
| Server state | TanStack React Query (`useQuery`/`useMutation`) | devices, attendance, employees, stats, users, API keys, audit log, health |
| Client/global state | `useReducer` + Context, pure reducer files | auth session state machine (`features/auth/authReducer.ts`), preferences language/theme (`i18n/preferencesReducer.ts`), live feed (`features/live/liveReducer.ts`) |
| Local UI state | `useState` in the component | form fields, modal open, filters, current page |

Rules of thumb:

- Never fetch in `useEffect`. Server data goes through a feature
  hook (`features/<name>/hooks.ts`) with a query-key factory;
  mutations invalidate the affected keys (scan/probe/sync refresh
  devices + overview, user/key mutations refresh their lists,
  restore clears the whole cache and logs out).
- Filters that drive a query are local state included in the
  query key, so each filter set caches separately.
- Query defaults: 30s stale time, no retry on 4xx, retry twice on
  transient failures, refetch on window focus
  (`src/app/queryClient.ts`).
- Reducers are pure and unit-tested (`*.test.ts` next to them);
  side effects (HTTP, token storage, persistence) live in the
  provider/hook, which dispatches actions.
- No Redux: the only global client state is auth + preferences,
  which Context + reducer covers without boilerplate. Revisit if
  cross-feature client state grows.

### Adding a feature

1. `src/features/<name>/` with `<Name>Page.tsx`, `api.ts`
   (endpoint functions over `shared/api/http`), `hooks.ts`
   (query-key factory + `useQuery`/`useMutation`), `types.ts`.
2. Register the lazy page in `src/app/pageRegistry.ts` and add the
   menu entry in `src/app/AppLayout.tsx`.
3. User-facing text in all four `src/i18n/*.ts` dictionaries
   (`npm run check-i18n` enforces parity).
4. Keep files small; split components under
   `features/<name>/components/` when a page grows.

## Develop

```bash
# terminal 1: API server
cargo run -p zk-api
# terminal 2: frontend dev server (proxies /api, /health, /openapi.json)
cd web && npm install && npm run dev
```

## Checks

```bash
npm run lint        # ESLint (typescript-eslint, react-hooks, react-refresh)
npm test            # Vitest: reducers + http client
npm run check-i18n  # locale key parity across 4 languages
npm run typecheck   # tsc strict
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
