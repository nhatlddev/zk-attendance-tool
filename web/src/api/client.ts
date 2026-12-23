const TOKEN_KEY = 'zk-session-token';
const API_KEY_KEY = 'zk-api-key';
export const getToken = () => sessionStorage.getItem(TOKEN_KEY) || '';
export const setToken = (t: string) => t ? sessionStorage.setItem(TOKEN_KEY, t) : sessionStorage.removeItem(TOKEN_KEY);
export const getApiKey = () => sessionStorage.getItem(API_KEY_KEY) || '';
export const setApiKey = (t: string) => t ? sessionStorage.setItem(API_KEY_KEY, t) : sessionStorage.removeItem(API_KEY_KEY);

export function authHeaders(extra: Record<string, string> = {}): Record<string, string> {
  const h = { ...extra };
  const token = getToken(); if (token) h.Authorization = `Bearer ${token}`;
  const key = getApiKey(); if (key) h['X-Api-Key'] = key;
  return h;
}
export class ApiError extends Error { constructor(public status: number, message: string) { super(message); } }

export async function api<T>(path: string, init: RequestInit = {}): Promise<T> {
  const res = await fetch(path, { ...init, headers: authHeaders({ 'Content-Type': 'application/json', ...(init.headers as Record<string, string> || {}) }) });
  const text = await res.text();
  let data: unknown = null; try { data = text ? JSON.parse(text) : null; } catch { /* keep null */ }
  if (!res.ok) throw new ApiError(res.status, (data as { error?: string })?.error || `${res.status} ${res.statusText}`);
  return data as T;
}
export const qs = (params: Record<string, string | number | undefined>) => {
  const p = new URLSearchParams();
  Object.entries(params).forEach(([k, v]) => { if (v !== undefined && v !== '') p.set(k, String(v)); });
  const s = p.toString(); return s ? `?${s}` : '';
};
export async function download(path: string, filename: string) {
  const res = await fetch(path, { headers: authHeaders() });
  if (!res.ok) { const d = await res.json().catch(() => null); throw new ApiError(res.status, d?.error || res.statusText); }
  const blob = await res.blob(); const url = URL.createObjectURL(blob);
  const a = document.createElement('a'); a.href = url; a.download = filename; a.click(); URL.revokeObjectURL(url);
}
export function curlPreview(method: string, path: string, body?: unknown): { masked: string; real: string } {
  const build = (mask: boolean) => {
    const parts = [`curl -X ${method} "${location.origin}${path}"`];
    const token = getToken(); if (token) parts.push(`-H "Authorization: Bearer ${mask ? '••••••' : token}"`);
    const key = getApiKey(); if (key) parts.push(`-H "X-Api-Key: ${mask ? '••••••' : key}"`);
    if (body !== undefined) parts.push(`-H "Content-Type: application/json"`, `-d '${JSON.stringify(body)}'`);
    return parts.join(' \\\n  ');
  };
  return { masked: build(true), real: build(false) };
}
