import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from 'react';
import { api, getToken, setToken } from '../api/client';
import type { LoginResponse, MeResponse, SetupStatusResponse } from '../api/types';
interface Auth {
  me: MeResponse | null; loading: boolean; needsSetup: boolean;
  login: (u: string, p: string) => Promise<void>;
  setup: (u: string, p: string, deferEnter?: boolean) => Promise<void>;
  logout: () => Promise<void>; refresh: () => Promise<void>; clearLocal: () => void;
}
const Ctx = createContext<Auth>(null as unknown as Auth);
export const useAuth = () => useContext(Ctx);
export function AuthProvider({ children }: { children: ReactNode }) {
  const [me, setMe] = useState<MeResponse | null>(null);
  const [needsSetup, setNeedsSetup] = useState(false);
  const [loading, setLoading] = useState(true);
  const refresh = useCallback(async () => {
    // Public endpoint: decides wizard vs login before any account exists.
    try { setNeedsSetup((await api<SetupStatusResponse>('/api/v1/auth/setup-status')).needs_setup); }
    catch { setNeedsSetup(false); }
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
    me, loading, needsSetup, refresh,
    login: (u, p) => enter('/api/v1/auth/login', u, p),
    // deferEnter: wizard shows its "done" step first; the session
    // token is already stored, refresh() then enters the dashboard.
    setup: async (u, p, deferEnter) => {
      if (!deferEnter) return enter('/api/v1/auth/setup', u, p);
      const r = await api<LoginResponse>('/api/v1/auth/setup', { method: 'POST', body: JSON.stringify({ username: u, password: p }) });
      setToken(r.token); setNeedsSetup(false);
    },
    logout: async () => { try { await api('/api/v1/auth/logout', { method: 'POST' }); } finally { setToken(''); setMe(null); } },
    clearLocal: () => { setToken(''); setMe(null); },
  };
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}
