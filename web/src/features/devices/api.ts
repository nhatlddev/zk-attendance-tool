import { api, qs } from '../../shared/api/http';
import type { StatusEvent, StoredDevice, SyncResult } from './types';

export const fetchDevices = async (): Promise<StoredDevice[]> =>
  (await api<{ devices: StoredDevice[] }>('/api/v1/stored/devices')).devices;

export const scanDevices = (range: string): Promise<{ found: number }> =>
  api<{ found: number }>(`/api/v1/devices${qs({ range })}`);

export const probeDevice = (device: { ip: string; port: number }): Promise<unknown> =>
  api('/api/v1/devices/probe', { method: 'POST', body: JSON.stringify(device) });

export const syncDevices = async (
  target?: { ip: string; port: number },
): Promise<SyncResult[]> =>
  (
    await api<{ results: SyncResult[] }>('/api/v1/devices/sync', {
      method: 'POST',
      body: JSON.stringify(target ?? {}),
    })
  ).results;

export const backfillDevice = (target: { ip: string; port: number }): Promise<SyncResult> =>
  api<SyncResult>('/api/v1/devices/backfill', {
    method: 'POST',
    body: JSON.stringify(target),
  });

export const fetchStatusHistory = async (device: {
  ip: string;
  port: number;
}): Promise<StatusEvent[]> =>
  (
    await api<{ events: StatusEvent[] }>(
      `/api/v1/stored/devices/${device.ip}/status-history${qs({ port: device.port, limit: 50 })}`,
    )
  ).events;
