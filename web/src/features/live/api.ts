import { api } from '../../shared/api/http';

export interface AutoLiveStatus {
  enabled: boolean;
  active_captures: number;
  locked: boolean;
  source: 'env' | 'config' | 'default';
}

export const fetchAutoLiveStatus = (): Promise<AutoLiveStatus> =>
  api<AutoLiveStatus>('/api/v1/live/auto');

export const updateAutoLive = (enabled: boolean): Promise<AutoLiveStatus> =>
  api<AutoLiveStatus>('/api/v1/live/auto', {
    method: 'PUT',
    body: JSON.stringify({ enabled }),
  });
