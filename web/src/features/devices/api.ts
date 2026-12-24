import { api, qs } from '../../shared/api/http';
import type { Job } from '../../shared/lib/job';
import type { DeviceTarget, StatusEvent, StoredDevice } from './types';

export const fetchDevices = async (): Promise<StoredDevice[]> =>
  (await api<{ devices: StoredDevice[] }>('/api/v1/stored/devices')).devices;

/**
 * Long device operations run as background jobs: each start call
 * returns 202 with the Job, then fetchJob polls it to completion.
 * Starting a sync/backfill for a device that already has one running
 * fails synchronously with 409.
 */
const startJob = (kind: string, body: Record<string, unknown>): Promise<Job> =>
  api<Job>(`/api/v1/jobs/${kind}`, { method: 'POST', body: JSON.stringify(body) });

export const startProbeJob = (device: DeviceTarget): Promise<Job> => startJob('probe', { ...device });

export const startScanJob = (range: string, port?: number): Promise<Job> =>
  startJob('scan', port === undefined ? { range } : { range, port });

/** No target = sync every known device. */
export const startSyncJob = (target?: DeviceTarget): Promise<Job> =>
  startJob('sync', target ? { ...target } : {});

export const startBackfillJob = (target: DeviceTarget): Promise<Job> =>
  startJob('backfill', { ...target });

export const startAttendanceJob = (
  target: DeviceTarget & { from?: string; to?: string },
): Promise<Job> => startJob('attendance', { ...target });

export const fetchJob = (id: string): Promise<Job> =>
  api<Job>(`/api/v1/jobs/${encodeURIComponent(id)}`);

export const fetchStatusHistory = async (device: {
  ip: string;
  port: number;
}): Promise<StatusEvent[]> =>
  (
    await api<{ events: StatusEvent[] }>(
      `/api/v1/stored/devices/${device.ip}/status-history${qs({ port: device.port, limit: 50 })}`,
    )
  ).events;
