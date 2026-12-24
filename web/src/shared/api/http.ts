/**
 * Thin HTTP client for the zk-api JSON API.
 *
 * Responsibilities: attach session token / API key, JSON encode/decode,
 * and normalize failures into ApiError. Everything feature-specific
 * (paths, payloads) lives in each feature's api.ts.
 */
const TOKEN_KEY = 'zk-session-token';
const API_KEY_KEY = 'zk-api-key';

export const getToken = (): string => sessionStorage.getItem(TOKEN_KEY) ?? '';
export const setToken = (token: string): void => {
  if (token) sessionStorage.setItem(TOKEN_KEY, token);
  else sessionStorage.removeItem(TOKEN_KEY);
};
export const getApiKey = (): string => sessionStorage.getItem(API_KEY_KEY) ?? '';
export const setApiKey = (key: string): void => {
  if (key) sessionStorage.setItem(API_KEY_KEY, key);
  else sessionStorage.removeItem(API_KEY_KEY);
};

export function authHeaders(extra: Record<string, string> = {}): Record<string, string> {
  const headers = { ...extra };
  // Server stores audit/system timestamps in UTC and converts them
  // to this zone in responses (see X-Timezone in the API docs).
  const timeZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  if (timeZone) headers['X-Timezone'] = timeZone;
  const token = getToken();
  if (token) headers.Authorization = `Bearer ${token}`;
  const key = getApiKey();
  if (key) headers['X-Api-Key'] = key;
  return headers;
}

export class ApiError extends Error {
  readonly status: number;
  constructor(status: number, message: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
  }
  /** 4xx = caller error; React Query must not retry these. */
  get isClientError(): boolean {
    return this.status >= 400 && this.status < 500;
  }
}

async function parseBody(res: Response): Promise<unknown> {
  const text = await res.text();
  if (!text) return null;
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return null;
  }
}

function errorFrom(status: number, statusText: string, data: unknown): ApiError {
  const message = (data as { error?: string } | null)?.error;
  return new ApiError(status, message || `${status} ${statusText}`);
}

export async function api<T>(path: string, init: RequestInit = {}): Promise<T> {
  const res = await fetch(path, {
    ...init,
    headers: authHeaders({
      'Content-Type': 'application/json',
      ...((init.headers as Record<string, string> | undefined) ?? {}),
    }),
  });
  const data = await parseBody(res);
  if (!res.ok) throw errorFrom(res.status, res.statusText, data);
  return data as T;
}

/** Raw request for non-JSON payloads (backup restore upload). */
export async function apiRaw(path: string, init: RequestInit): Promise<Response> {
  const res = await fetch(path, { ...init, headers: authHeaders(init.headers as Record<string, string>) });
  if (!res.ok) throw errorFrom(res.status, res.statusText, await parseBody(res.clone()));
  return res;
}

export const qs = (params: Record<string, string | number | undefined>): string => {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== '') search.set(key, String(value));
  }
  const text = search.toString();
  return text ? `?${text}` : '';
};
