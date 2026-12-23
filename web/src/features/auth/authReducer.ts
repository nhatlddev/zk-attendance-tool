import type { MeResponse } from './types';

/**
 * Auth session as an explicit state machine instead of loose
 * booleans. Exactly one status is true at a time:
 *
 *   loading ──bootstrap──▶ needsSetup ──setup──▶ setupDone ──enter──▶ authenticated
 *      │                       │                                     ▲
 *      └──bootstrap──▶ anonymous ──login─────────────────────────────┘
 *                          ▲            logout / sessionExpired ─────┘
 *
 * `setupDone` is the wizard's final step: the session token is
 * already stored, but the dashboard is entered only on confirm.
 */
export type AuthState =
  | { status: 'loading' }
  | { status: 'needsSetup' }
  | { status: 'anonymous' }
  | { status: 'setupDone' }
  | { status: 'authenticated'; me: MeResponse };

export type AuthAction =
  | { type: 'bootstrapResolved'; needsSetup: boolean; me: MeResponse | null }
  | { type: 'loginSucceeded'; me: MeResponse }
  | { type: 'setupSucceeded'; me: MeResponse | null; deferEnter: boolean }
  | { type: 'enteredDashboard'; me: MeResponse }
  | { type: 'loggedOut' }
  | { type: 'sessionExpired' }
  | { type: 'sessionCleared' };

export const initialAuthState: AuthState = { status: 'loading' };

/** Pure reducer: all auth transitions in one auditable place. */
export function authReducer(state: AuthState, action: AuthAction): AuthState {
  switch (action.type) {
    case 'bootstrapResolved':
      if (action.me) return { status: 'authenticated', me: action.me };
      return action.needsSetup ? { status: 'needsSetup' } : { status: 'anonymous' };
    case 'loginSucceeded':
      return { status: 'authenticated', me: action.me };
    case 'setupSucceeded':
      if (action.deferEnter) return { status: 'setupDone' };
      return action.me
        ? { status: 'authenticated', me: action.me }
        : { status: 'anonymous' };
    case 'enteredDashboard':
      return { status: 'authenticated', me: action.me };
    case 'loggedOut':
    case 'sessionExpired':
    case 'sessionCleared':
      // Never bounce back into the wizard from an established
      // deployment; setup is a first-run-only state.
      return state.status === 'needsSetup' ? state : { status: 'anonymous' };
  }
}

export const selectMe = (state: AuthState): MeResponse | null =>
  state.status === 'authenticated' ? state.me : null;
export const selectLoading = (state: AuthState): boolean => state.status === 'loading';
export const selectNeedsSetup = (state: AuthState): boolean => state.status === 'needsSetup';
