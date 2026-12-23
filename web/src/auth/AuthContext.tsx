import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from 'react';
import { api, getToken, setToken } from '../api/client';
import type { LoginResponse, MeResponse } from '../api/types';
interface Auth { me: MeResponse | null; loading: boolean; login: (u: string, p: string) => Promise<void>; setup: (u: string, p: string) => Promise<void>; logout: () => Promise<void>; refresh: () => Promise<void>; clearLocal: () => void }
const Ctx = createContext<Auth>(null as unknown as Auth);
export const useAuth = () => useContext(Ctx);
export function AuthProvider({ children }: { children: ReactNode }) {
  const [me, setMe] = useState<MeResponse | null>(null);
  const [loading, setLoading] = useState(true);
  const refresh = useCallback(async () => {
    if (!getToken()) { setMe(null); setLoading(false); return; }
    try { setMe(await api<MeResponse>('/api/v1/auth/me')); }
    catch { setToken(''); setMe(null); }
    setLoading(false);
  }, []);
  useEffect(() => { void refresh(); }, [refresh]);
  const enter = async (path: string, username: string, password: string) => {
    const r = await api<LoginResponse>(path, { method: 'POST', body: JSON.stringify({ username, password }) });
    setToken(r.token); await refresh();
  };
  const value: Auth = {
    me, loading, refresh,
    login: (u, p) => enter('/api/v1/auth/login', u, p),
    setup: (u, p) => enter('/api/v1/auth/setup', u, p),
    logout: async () => { try { await api('/api/v1/auth/logout', { method: 'POST' }); } finally { setToken(''); setMe(null); } },
    clearLocal: () => { setToken(''); setMe(null); },
  };
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
