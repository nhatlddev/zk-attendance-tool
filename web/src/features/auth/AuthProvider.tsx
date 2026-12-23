import { useCallback, useEffect, useMemo, useReducer, type ReactNode } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { getToken, setToken } from '../../shared/api/http';
import { fetchMe, fetchSetupStatus, loginRequest, logoutRequest, setupRequest } from './api';
import {
  authReducer,
  initialAuthState,
  selectLoading,
  selectMe,
  selectNeedsSetup,
} from './authReducer';
import { AuthContext, type Auth } from './AuthContext';

/**
 * Owns the auth session state machine. Side effects (HTTP, token
 * storage, query-cache clearing) live here; transitions are pure
 * reducer actions.
 */
export default function AuthProvider({ children }: { children: ReactNode }) {
  const [state, dispatch] = useReducer(authReducer, initialAuthState);
  const queryClient = useQueryClient();

  const refresh = useCallback(async () => {
    // Public endpoint: decides wizard vs login before any account exists.
    const needsSetup = await fetchSetupStatus()
      .then((status) => status.needs_setup)
      .catch(() => false);
    if (!getToken()) {
      dispatch({ type: 'bootstrapResolved', needsSetup, me: null });
      return;
    }
    try {
      const me = await fetchMe();
      dispatch({ type: 'bootstrapResolved', needsSetup, me });
    } catch {
      setToken('');
      dispatch({ type: 'bootstrapResolved', needsSetup, me: null });
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const value = useMemo<Auth>(
    () => ({
      state,
      me: selectMe(state),
      loading: selectLoading(state),
      needsSetup: selectNeedsSetup(state),
      refresh,
      login: async (username, password) => {
        const result = await loginRequest(username, password);
        setToken(result.token);
        queryClient.clear();
        dispatch({ type: 'loginSucceeded', me: await fetchMe() });
      },
      setup: async (username, password, deferEnter = false) => {
        const result = await setupRequest(username, password);
        setToken(result.token);
        queryClient.clear();
        // deferEnter: wizard shows its "done" step first; refresh()
        // on confirm transitions setupDone -> authenticated.
        dispatch({
          type: 'setupSucceeded',
          deferEnter,
          me: deferEnter ? null : await fetchMe(),
        });
      },
      logout: async () => {
        try {
          await logoutRequest();
        } finally {
          setToken('');
          queryClient.clear();
          dispatch({ type: 'loggedOut' });
        }
      },
      clearLocal: () => {
        setToken('');
        queryClient.clear();
        dispatch({ type: 'sessionCleared' });
      },
    }),
    [state, refresh, queryClient],
  );

  return <AuthContext.Provider value={value}>{children}</AuthContext.Provider>;
}
