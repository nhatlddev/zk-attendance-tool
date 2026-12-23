import { createContext, useContext } from 'react';
import type { AuthState } from './authReducer';
import type { MeResponse } from './types';

export interface Auth {
  state: AuthState;
  me: MeResponse | null;
  loading: boolean;
  needsSetup: boolean;
  login: (username: string, password: string) => Promise<void>;
  setup: (username: string, password: string, deferEnter?: boolean) => Promise<void>;
  logout: () => Promise<void>;
  refresh: () => Promise<void>;
  /** Drop the local session without a server call (e.g. after restore). */
  clearLocal: () => void;
}

export const AuthContext = createContext<Auth | null>(null);

export function useAuth(): Auth {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error('useAuth must be used within AuthProvider');
  return ctx;
}
