export interface StoredDevice {
  ip: string;
  port: number;
  name: string | null;
  model: string | null;
  serial: string | null;
  firmware: string | null;
  users_count: number | null;
  records_count: number | null;
  status: string;
  first_seen: string;
  last_seen: string;
  last_sync_at: string | null;
  last_error: string | null;
  created_at: string;
  modified_at: string;
  created_by: string;
  modified_by: string;
}

export interface StatusEvent {
  id: number;
  device_ip: string;
  device_port: number;
  status: string;
  ts: string;
  detail: string;
  created_at: string;
  modified_at: string;
  created_by: string;
  modified_by: string;
}

export interface SyncResult {
  ip: string;
  port: number;
  ok: boolean;
  mode: 'sync' | 'backfill';
  window_days: number | null;
  downloaded: number;
  stored: number;
  duration_ms: number;
  error: string | null;
}

/** Job contract is shared (attendance jobs reuse it); re-exported here. */
export type { Job, JobKind, JobPhase, JobState } from '../../shared/lib/job';

export interface DeviceTarget {
  ip: string;
  port: number;
}

/** Result payload of a finished scan job. */
export interface ScanJobResult {
  range: string;
  found: number;
  elapsed_ms: number;
  stopped: boolean;
  devices: unknown[];
}

/** Result payload of a finished sync job (one entry per device). */
export interface SyncJobResult {
  results: SyncResult[];
}
