import { useCallback, useEffect, useRef, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError } from '../../shared/api/http';
import type { Job } from '../../shared/lib/job';
import { attendanceKeys } from '../attendance/hooks';
import { overviewKeys } from '../overview/hooks';
import { fetchDevices, fetchJob, fetchStatusHistory } from './api';
import type { StoredDevice } from './types';

export const deviceKeys = {
  all: ['devices'] as const,
  list: () => [...deviceKeys.all, 'list'] as const,
  history: (ip: string, port: number) => [...deviceKeys.all, 'history', ip, port] as const,
};

export const jobKeys = {
  all: ['jobs'] as const,
  detail: (id: string) => [...jobKeys.all, id] as const,
};

export function useDevices() {
  return useQuery({ queryKey: deviceKeys.list(), queryFn: fetchDevices });
}

export interface JobRunnerHandlers {
  /** Job finished with state 'done'; result payload is on job.result. */
  onDone?: (job: Job) => void;
  /** Job finished with state 'failed'; reason is on job.error. */
  onFailed?: (job: Job) => void;
  /** Polling itself failed permanently (e.g. job expired server-side). */
  onPollError?: (error: Error) => void;
}

/** How long the finished progress panel lingers before disappearing. */
const DONE_LINGER_MS = 4_000;
const FAILED_LINGER_MS = 8_000;
const POLL_INTERVAL_MS = 700;

/**
 * Runs one background job at a time: start() POSTs via the given
 * starter, then polls GET /api/v1/jobs/{id} every 700ms while the job
 * is running (React Query stops the interval on done/failed and on
 * unmount). On settle it invalidates devices/overview/attendance,
 * fires the matching handler exactly once, and keeps the finished
 * job around briefly so the progress panel can show its end state.
 * Start errors (including the synchronous 409 for a device that is
 * already syncing/backfilling) reject start()'s promise for the
 * caller to toast.
 */
export function useJobRunner(handlers: JobRunnerHandlers) {
  const queryClient = useQueryClient();
  const [jobId, setJobId] = useState<string | null>(null);
  const [starting, setStarting] = useState(false);
  const handlersRef = useRef(handlers);
  const handledRef = useRef<string | null>(null);
  const busyRef = useRef(false);

  useEffect(() => {
    handlersRef.current = handlers;
  }, [handlers]);

  const poll = useQuery({
    queryKey: jobKeys.detail(jobId ?? ''),
    queryFn: () => fetchJob(jobId as string),
    enabled: jobId !== null,
    staleTime: 0,
    refetchInterval: (query) =>
      query.state.data?.state === 'running' &&
      !(query.state.error instanceof ApiError && query.state.error.status === 404)
        ? POLL_INTERVAL_MS
        : false,
  });
  const job = jobId !== null ? (poll.data ?? null) : null;
  const running = job?.state === 'running';
  const busy = starting || running;
  useEffect(() => {
    busyRef.current = busy;
  }, [busy]);

  const start = useCallback(
    async (starter: () => Promise<Job>): Promise<Job | null> => {
      if (busyRef.current) return null;
      setStarting(true);
      try {
        const started = await starter();
        handledRef.current = null;
        // Seed the poll cache so the panel renders immediately,
        // without waiting for the first interval tick.
        queryClient.setQueryData(jobKeys.detail(started.id), started);
        setJobId(started.id);
        return started;
      } finally {
        setStarting(false);
      }
    },
    [queryClient],
  );

  // Settle exactly once per job: refresh affected data, notify, and
  // auto-dismiss the panel after a short linger.
  useEffect(() => {
    if (!job || job.state === 'running' || handledRef.current === job.id) return;
    handledRef.current = job.id;
    void queryClient.invalidateQueries({ queryKey: deviceKeys.all });
    void queryClient.invalidateQueries({ queryKey: overviewKeys.all });
    void queryClient.invalidateQueries({ queryKey: attendanceKeys.all });
    if (job.state === 'done') handlersRef.current.onDone?.(job);
    else handlersRef.current.onFailed?.(job);
    const timer = setTimeout(
      () => setJobId((current) => (current === job.id ? null : current)),
      job.state === 'done' ? DONE_LINGER_MS : FAILED_LINGER_MS,
    );
    return () => clearTimeout(timer);
  }, [job, queryClient]);

  // A 404 while polling means the job is gone (server restart /
  // expiry); stop instead of leaving the UI busy forever.
  const pollError = poll.error;
  useEffect(() => {
    if (jobId === null || !(pollError instanceof ApiError) || pollError.status !== 404) return;
    if (handledRef.current === jobId) return;
    handledRef.current = jobId;
    handlersRef.current.onPollError?.(pollError);
    setJobId(null);
  }, [jobId, pollError]);

  return { job, start, starting, running, busy };
}

export function useStatusHistory(device: StoredDevice | null) {
  return useQuery({
    queryKey: deviceKeys.history(device?.ip ?? '', device?.port ?? 0),
    queryFn: () => fetchStatusHistory(device as StoredDevice),
    enabled: device !== null,
  });
}
