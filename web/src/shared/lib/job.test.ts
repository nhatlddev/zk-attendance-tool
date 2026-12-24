import { describe, expect, it } from 'vitest';
import {
  formatJobCount,
  formatJobDuration,
  jobDisplayPercent,
  jobElapsedMs,
  jobKindKey,
  jobPhaseKey,
} from './job';

describe('jobPhaseKey / jobKindKey', () => {
  it('maps every contract phase to its i18n key', () => {
    expect(jobPhaseKey('queued')).toBe('jobPhaseQueued');
    expect(jobPhaseKey('connecting')).toBe('jobPhaseConnecting');
    expect(jobPhaseKey('reading_info')).toBe('jobPhaseReadingInfo');
    expect(jobPhaseKey('reading_users')).toBe('jobPhaseReadingUsers');
    expect(jobPhaseKey('downloading')).toBe('jobPhaseDownloading');
    expect(jobPhaseKey('persisting')).toBe('jobPhasePersisting');
    expect(jobPhaseKey('scanning')).toBe('jobPhaseScanning');
    expect(jobPhaseKey('syncing')).toBe('jobPhaseSyncing');
    expect(jobPhaseKey('done')).toBe('jobPhaseDone');
    expect(jobPhaseKey('failed')).toBe('jobPhaseFailed');
  });

  it('falls back for unknown phases and maps kinds', () => {
    expect(jobPhaseKey('something_new')).toBe('jobPhaseWorking');
    expect(jobKindKey('probe')).toBe('jobKindProbe');
    expect(jobKindKey('scan')).toBe('jobKindScan');
    expect(jobKindKey('sync')).toBe('jobKindSync');
    expect(jobKindKey('backfill')).toBe('jobKindBackfill');
    expect(jobKindKey('attendance')).toBe('jobKindAttendance');
  });
});

describe('jobDisplayPercent', () => {
  it('rounds and clamps a known percent', () => {
    expect(jobDisplayPercent({ state: 'running', percent: 42.6 })).toBe(43);
    expect(jobDisplayPercent({ state: 'running', percent: 140 })).toBe(100);
    expect(jobDisplayPercent({ state: 'running', percent: -3 })).toBe(0);
  });

  it('stays indeterminate when the server does not know', () => {
    expect(jobDisplayPercent({ state: 'running', percent: null })).toBeNull();
    expect(jobDisplayPercent({ state: 'failed', percent: null })).toBeNull();
    expect(jobDisplayPercent({ state: 'failed', percent: 37 })).toBe(37);
  });

  it('reads 100 once done, whatever the last update said', () => {
    expect(jobDisplayPercent({ state: 'done', percent: 87 })).toBe(100);
    expect(jobDisplayPercent({ state: 'done', percent: null })).toBe(100);
  });
});

describe('jobElapsedMs / formatJobDuration', () => {
  it('ticks past the last poll snapshot only while running', () => {
    expect(jobElapsedMs({ state: 'running', elapsed_ms: 5_000 }, 1_000, 3_500)).toBe(7_500);
    expect(jobElapsedMs({ state: 'done', elapsed_ms: 5_000 }, 1_000, 99_000)).toBe(5_000);
    expect(jobElapsedMs({ state: 'failed', elapsed_ms: 5_000 }, 1_000, 99_000)).toBe(5_000);
  });

  it('never goes backwards', () => {
    expect(jobElapsedMs({ state: 'running', elapsed_ms: -10 }, 5_000, 1_000)).toBe(0);
  });

  it('formats compact durations', () => {
    expect(formatJobDuration(0)).toBe('0s');
    expect(formatJobDuration(12_900)).toBe('12s');
    expect(formatJobDuration(125_000)).toBe('2m 05s');
    expect(formatJobDuration(3_720_000)).toBe('1h 02m');
  });
});

describe('formatJobCount', () => {
  it('groups thousands per locale', () => {
    expect(formatJobCount(12345, 'en')).toBe('12,345');
    expect(formatJobCount(12345, 'vi')).toBe('12.345');
    expect(formatJobCount(0, 'en')).toBe('0');
  });
});
