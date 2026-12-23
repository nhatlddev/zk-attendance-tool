import { describe, expect, it } from 'vitest';
import {
  initialLiveState,
  liveReducer,
  liveStatusKey,
  MAX_LIVE_EVENTS,
  type LiveState,
} from './liveReducer';

describe('liveReducer', () => {
  it('start clears events and connects', () => {
    const dirty: LiveState = { status: 'stopped', events: [{ kind: 'punch', text: '{}' }] };
    expect(liveReducer(dirty, { type: 'startRequested' })).toEqual({
      status: 'connecting',
      events: [],
    });
  });

  it('maps server states to feed status', () => {
    const connecting: LiveState = { status: 'connecting', events: [] };
    expect(liveReducer(connecting, { type: 'serverState', state: 'active' }).status).toBe('active');
    expect(liveReducer(connecting, { type: 'serverState', state: 'reconnecting' }).status).toBe(
      'reconnecting',
    );
    expect(liveReducer(connecting, { type: 'serverState', state: 'stopped' }).status).toBe('stopped');
    expect(liveReducer(connecting, { type: 'serverState', state: 'connecting' }).status).toBe(
      'connecting',
    );
  });

  it('prepends events and caps the list', () => {
    let state = initialLiveState;
    for (let i = 0; i < MAX_LIVE_EVENTS + 25; i += 1) {
      state = liveReducer(state, {
        type: 'eventReceived',
        event: { kind: 'punch', text: String(i) },
      });
    }
    expect(state.events).toHaveLength(MAX_LIVE_EVENTS);
    expect(state.events[0].text).toBe(String(MAX_LIVE_EVENTS + 24));
  });

  it('stop and failure settle in stopped; idle stays idle', () => {
    const active: LiveState = { status: 'active', events: [] };
    expect(liveReducer(active, { type: 'stopRequested' }).status).toBe('stopped');
    expect(liveReducer(active, { type: 'streamFailed' }).status).toBe('stopped');
    expect(liveReducer(initialLiveState, { type: 'stopRequested' })).toBe(initialLiveState);
  });

  it('keeps existing i18n status keys', () => {
    expect(liveStatusKey('idle')).toBe('liveIdle');
    expect(liveStatusKey('active')).toBe('liveActive');
    expect(liveStatusKey('reconnecting')).toBe('liveReconnecting');
  });
});
