import { describe, expect, it } from 'vitest';
import { authReducer, initialAuthState, selectMe, selectNeedsSetup } from './authReducer';
import type { MeResponse } from './types';

const me: MeResponse = { actor: 'admin', role: 'admin', user: null };

describe('authReducer', () => {
  it('starts loading', () => {
    expect(initialAuthState).toEqual({ status: 'loading' });
  });

  it('bootstrap with no account and no session enters setup', () => {
    const state = authReducer(initialAuthState, {
      type: 'bootstrapResolved',
      needsSetup: true,
      me: null,
    });
    expect(state).toEqual({ status: 'needsSetup' });
    expect(selectNeedsSetup(state)).toBe(true);
  });

  it('bootstrap with an account and no session is anonymous', () => {
    expect(
      authReducer(initialAuthState, { type: 'bootstrapResolved', needsSetup: false, me: null }),
    ).toEqual({ status: 'anonymous' });
  });

  it('bootstrap with a valid session authenticates even if setup is pending', () => {
    const state = authReducer(initialAuthState, {
      type: 'bootstrapResolved',
      needsSetup: true,
      me,
    });
    expect(state).toEqual({ status: 'authenticated', me });
    expect(selectMe(state)).toBe(me);
  });

  it('login authenticates, logout returns to anonymous', () => {
    const loggedIn = authReducer({ status: 'anonymous' }, { type: 'loginSucceeded', me });
    expect(loggedIn.status).toBe('authenticated');
    expect(authReducer(loggedIn, { type: 'loggedOut' })).toEqual({ status: 'anonymous' });
    expect(authReducer(loggedIn, { type: 'sessionExpired' })).toEqual({ status: 'anonymous' });
    expect(authReducer(loggedIn, { type: 'sessionCleared' })).toEqual({ status: 'anonymous' });
  });

  it('setup with deferEnter parks in setupDone until entering', () => {
    const done = authReducer(
      { status: 'needsSetup' },
      { type: 'setupSucceeded', me: null, deferEnter: true },
    );
    expect(done).toEqual({ status: 'setupDone' });
    expect(authReducer(done, { type: 'enteredDashboard', me })).toEqual({
      status: 'authenticated',
      me,
    });
  });

  it('setup without deferEnter authenticates immediately', () => {
    expect(
      authReducer({ status: 'needsSetup' }, { type: 'setupSucceeded', me, deferEnter: false }),
    ).toEqual({ status: 'authenticated', me });
  });

  it('clearing a session never re-enters the setup wizard', () => {
    expect(authReducer({ status: 'needsSetup' }, { type: 'sessionCleared' })).toEqual({
      status: 'needsSetup',
    });
  });
});
