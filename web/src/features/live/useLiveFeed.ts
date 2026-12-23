import { useCallback, useEffect, useReducer, useRef } from 'react';
import { authHeaders, qs } from '../../shared/api/http';
import { initialLiveState, liveReducer, type LiveState } from './liveReducer';

export interface LiveFeed {
  state: LiveState;
  start: (ip: string, port: number) => Promise<void>;
  stop: () => void;
}

/**
 * SSE live trace over fetch streaming (EventSource cannot send the
 * Authorization header). Feed state is a reducer; the AbortController
 * is owned here and always cleaned up on stop/unmount/restart.
 */
export function useLiveFeed(onError: (message: string) => void): LiveFeed {
  const [state, dispatch] = useReducer(liveReducer, initialLiveState);
  const abortRef = useRef<AbortController | null>(null);
  const onErrorRef = useRef(onError);
  onErrorRef.current = onError;

  const stop = useCallback(() => {
    abortRef.current?.abort();
    abortRef.current = null;
    dispatch({ type: 'stopRequested' });
  }, []);

  useEffect(() => () => abortRef.current?.abort(), []);

  const start = useCallback(async (ip: string, port: number) => {
    if (!ip) return;
    abortRef.current?.abort();
    const ctrl = new AbortController();
    abortRef.current = ctrl;
    dispatch({ type: 'startRequested' });
    try {
      const res = await fetch(`/api/v1/live${qs({ ip, port })}`, {
        headers: authHeaders(),
        signal: ctrl.signal,
      });
      if (!res.ok || !res.body) {
        const data = (await res.json().catch(() => null)) as { error?: string } | null;
        throw new Error(data?.error || res.statusText);
      }
      dispatch({ type: 'streamOpened' });
      const reader = res.body.getReader();
      const decoder = new TextDecoder();
      let buffer = '';
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        buffer += decoder.decode(value, { stream: true });
        const parts = buffer.split('\n\n');
        buffer = parts.pop() ?? '';
        for (const part of parts) {
          const kind = /^event: (.+)$/m.exec(part)?.[1] ?? 'message';
          const data = /^data: (.+)$/m.exec(part)?.[1];
          if (!data) continue; // heartbeat comment
          try {
            const parsed = JSON.parse(data) as Record<string, unknown>;
            if (kind === 'state' && typeof parsed.state === 'string') {
              dispatch({ type: 'serverState', state: parsed.state });
            }
            dispatch({
              type: 'eventReceived',
              event: { kind, text: JSON.stringify(parsed) },
            });
          } catch {
            // ignore malformed frames / heartbeats
          }
        }
      }
      if (!ctrl.signal.aborted) dispatch({ type: 'streamFailed' });
    } catch (error) {
      if (!ctrl.signal.aborted) {
        onErrorRef.current((error as Error).message);
        dispatch({ type: 'streamFailed' });
      }
    }
  }, []);

  return { state, start, stop };
}
