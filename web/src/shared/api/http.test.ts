import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiError, api, authHeaders, qs, setApiKey, setToken } from './http';

function stubSessionStorage() {
  const store = new Map<string, string>();
  vi.stubGlobal('sessionStorage', {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => void store.set(key, value),
    removeItem: (key: string) => void store.delete(key),
  });
}

function jsonResponse(status: number, body: unknown): Response {
  return new Response(body === null ? null : JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

describe('http client', () => {
  beforeEach(stubSessionStorage);
  afterEach(() => vi.unstubAllGlobals());

  it('attaches bearer token and API key headers', () => {
    setToken('tok');
    setApiKey('zk_key');
    expect(authHeaders()).toMatchObject({ Authorization: 'Bearer tok', 'X-Api-Key': 'zk_key' });
    expect(authHeaders()['X-Timezone']).toBeTruthy();
    setToken('');
    expect(authHeaders()).toMatchObject({ 'X-Api-Key': 'zk_key' });
    expect(authHeaders().Authorization).toBeUndefined();
  });

  it('returns parsed JSON on success and sends auth + content type', async () => {
    setToken('tok');
    const fetchMock = vi.fn(async (_input: RequestInfo | URL, _init?: RequestInit) => jsonResponse(200, { ok: true }));
    vi.stubGlobal('fetch', fetchMock);
    await expect(api('/api/v1/stats/overview')).resolves.toEqual({ ok: true });
    const init = fetchMock.mock.calls[0][1] as RequestInit;
    expect(init.headers).toMatchObject({
      Authorization: 'Bearer tok',
      'Content-Type': 'application/json',
    });
  });

  it('normalizes API errors with status and server message', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => jsonResponse(401, { error: 'unauthorized' })));
    const error = await api('/api/v1/auth/me').catch((e: unknown) => e);
    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).status).toBe(401);
    expect((error as ApiError).message).toBe('unauthorized');
    expect((error as ApiError).isClientError).toBe(true);
  });

  it('falls back to status text and marks 5xx as retryable', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => new Response('boom', { status: 502 })));
    const error = (await api('/health').catch((e: unknown) => e)) as ApiError;
    expect(error.status).toBe(502);
    expect(error.isClientError).toBe(false);
    expect(error.message).toContain('502');
  });

  it('builds query strings skipping empty values', () => {
    expect(qs({ from: '2026-12-01', ip: undefined, search: '', limit: 50 })).toBe(
      '?from=2026-12-01&limit=50',
    );
    expect(qs({})).toBe('');
  });
});
