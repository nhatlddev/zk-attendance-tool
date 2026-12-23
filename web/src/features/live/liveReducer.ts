export type LiveStatus = 'idle' | 'connecting' | 'active' | 'reconnecting' | 'stopped';

export interface LiveEvent {
  kind: string;
  text: string;
}

export interface LiveState {
  status: LiveStatus;
  events: LiveEvent[];
}

export type LiveAction =
  | { type: 'startRequested' }
  | { type: 'streamOpened' }
  | { type: 'serverState'; state: string }
  | { type: 'eventReceived'; event: LiveEvent }
  | { type: 'streamFailed' }
  | { type: 'stopRequested' };

export const MAX_LIVE_EVENTS = 200;
export const initialLiveState: LiveState = { status: 'idle', events: [] };

const serverStatus = (state: string): LiveStatus =>
  state === 'active'
    ? 'active'
    : state === 'reconnecting'
      ? 'reconnecting'
      : state === 'stopped'
        ? 'stopped'
        : 'connecting';

/** Pure reducer for the SSE live-trace feed. */
export function liveReducer(state: LiveState, action: LiveAction): LiveState {
  switch (action.type) {
    case 'startRequested':
      return { status: 'connecting', events: [] };
    case 'streamOpened':
      return state.status === 'connecting' ? state : { ...state, status: 'connecting' };
    case 'serverState':
      return { ...state, status: serverStatus(action.state) };
    case 'eventReceived':
      return {
        ...state,
        events: [action.event, ...state.events].slice(0, MAX_LIVE_EVENTS),
      };
    case 'streamFailed':
      return { ...state, status: 'stopped' };
    case 'stopRequested':
      return state.status === 'idle' ? state : { ...state, status: 'stopped' };
  }
}

/** i18n key for the status badge, preserving existing strings. */
export const liveStatusKey = (status: LiveStatus): string =>
  ({
    idle: 'liveIdle',
    connecting: 'liveConnecting',
    active: 'liveActive',
    reconnecting: 'liveReconnecting',
    stopped: 'liveStopped',
  })[status];
