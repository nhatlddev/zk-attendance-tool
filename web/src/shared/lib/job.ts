/**
 * Background job contract shared by every feature that starts one
 * (devices today, attendance download later). The server runs long
 * device operations as jobs: POST /api/v1/jobs/* returns 202 with a
 * Job, and GET /api/v1/jobs/{id} is polled until state leaves
 * 'running'. Pure helpers live here so they can be unit-tested
 * without rendering; the visual part is shared/components/JobProgress.
 */

export type JobKind = 'probe' | 'scan' | 'sync' | 'backfill' | 'attendance';

export type JobState = 'running' | 'done' | 'failed';

export type JobPhase =
  | 'queued'
  | 'connecting'
  | 'reading_info'
  | 'reading_users'
  | 'downloading'
  | 'persisting'
  | 'scanning'
  | 'syncing'
  | 'done'
  | 'failed';

export interface Job<TResult = unknown> {
  id: string;
  kind: JobKind;
  device: { ip: string; port: number } | null;
  state: JobState;
  phase: JobPhase | (string & {});
  /** 0-100 when the server knows the total, null when indeterminate. */
  percent: number | null;
  processed: number | null;
  total: number | null;
  stored: number | null;
  message: string | null;
  started_at: string;
  finished_at: string | null;
  elapsed_ms: number;
  result: TResult | null;
  error: string | null;
}

const PHASE_KEYS: Record<string, string> = {
  queued: 'jobPhaseQueued',
  connecting: 'jobPhaseConnecting',
  reading_info: 'jobPhaseReadingInfo',
  reading_users: 'jobPhaseReadingUsers',
  downloading: 'jobPhaseDownloading',
  persisting: 'jobPhasePersisting',
  scanning: 'jobPhaseScanning',
  syncing: 'jobPhaseSyncing',
  done: 'jobPhaseDone',
  failed: 'jobPhaseFailed',
};

/** i18n key for a phase; unknown phases degrade to a generic label. */
export function jobPhaseKey(phase: string): string {
  return PHASE_KEYS[phase] ?? 'jobPhaseWorking';
}

const KIND_KEYS: Record<JobKind, string> = {
  probe: 'jobKindProbe',
  scan: 'jobKindScan',
  sync: 'jobKindSync',
  backfill: 'jobKindBackfill',
  attendance: 'jobKindAttendance',
};

export function jobKindKey(kind: JobKind): string {
  return KIND_KEYS[kind] ?? 'jobPhaseWorking';
}

/**
 * Percent to draw, or null for an indeterminate bar. A finished job
 * always reads 100 even if the last progress update stopped short;
 * a failed job keeps its last known percent (null stays null, the
 * bar renders as a static exception track instead of inventing one).
 */
export function jobDisplayPercent(job: Pick<Job, 'state' | 'percent'>): number | null {
  if (job.state === 'done') return 100;
  if (job.percent === null || !Number.isFinite(job.percent)) return null;
  return Math.min(100, Math.max(0, Math.round(job.percent)));
}

/**
 * Elapsed time to display. `elapsed_ms` is only as fresh as the last
 * poll, so while running we add the time since that snapshot arrived
 * (receivedAtMs) to keep the counter ticking between polls. This
 * avoids parsing started_at, whose zone depends on server headers.
 */
export function jobElapsedMs(
  job: Pick<Job, 'state' | 'elapsed_ms'>,
  receivedAtMs: number,
  nowMs: number,
): number {
  const base = Math.max(0, job.elapsed_ms);
  if (job.state !== 'running') return base;
  return base + Math.max(0, nowMs - receivedAtMs);
}

/** Compact language-neutral duration: 12s, 2m 05s, 1h 02m. */
export function formatJobDuration(ms: number): string {
  const totalSeconds = Math.max(0, Math.floor(ms / 1000));
  if (totalSeconds < 60) return `${totalSeconds}s`;
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  if (minutes < 60) return `${minutes}m ${String(seconds).padStart(2, '0')}s`;
  const hours = Math.floor(minutes / 60);
  return `${hours}h ${String(minutes % 60).padStart(2, '0')}m`;
}

/** Locale-grouped count, e.g. 12,345 (en) / 12.345 (vi). */
export function formatJobCount(value: number, locale: string): string {
  return value.toLocaleString(locale);
}
