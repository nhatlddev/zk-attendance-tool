import { describe, expect, it } from 'vitest';
import { isAnomalyCode } from './employeeCode';
import { PAGE_SIZE_OPTIONS } from './pagination';
import { formatTimeOfDay, formatTimestamp } from './timestamp';

describe('formatTimestamp', () => {
  it('renders ISO timestamps as YYYY-MM-DD HH:mm:ss', () => {
    expect(formatTimestamp('2026-12-24T08:01:02')).toBe('2026-12-24 08:01:02');
    expect(formatTimestamp('2026-12-24 08:01:02')).toBe('2026-12-24 08:01:02');
  });

  it('keeps the sent wall time, dropping fraction and offset', () => {
    expect(formatTimestamp('2026-12-24T08:01:02.123+07:00')).toBe('2026-12-24 08:01:02');
    expect(formatTimestamp('2026-12-24T08:01:02Z')).toBe('2026-12-24 08:01:02');
  });

  it('fills missing seconds and passes through unknown values', () => {
    expect(formatTimestamp('2026-12-24T08:01')).toBe('2026-12-24 08:01:00');
    expect(formatTimestamp('not-a-date')).toBe('not-a-date');
    expect(formatTimestamp(null)).toBe('—');
    expect(formatTimestamp(undefined)).toBe('—');
    expect(formatTimestamp('')).toBe('—');
  });

  it('extracts the time of day', () => {
    expect(formatTimeOfDay('2026-12-24T17:30:45')).toBe('17:30:45');
    expect(formatTimeOfDay(null)).toBe('—');
  });
});

describe('isAnomalyCode', () => {
  it('flags numeric codes shorter than 6 digits', () => {
    expect(isAnomalyCode('734')).toBe(true);
    expect(isAnomalyCode('856')).toBe(true);
    expect(isAnomalyCode('12345')).toBe(true);
  });

  it('does not flag real or non-numeric codes', () => {
    expect(isAnomalyCode('123456')).toBe(false);
    expect(isAnomalyCode('00123456')).toBe(false);
    expect(isAnomalyCode('ABC12')).toBe(false);
    expect(isAnomalyCode('')).toBe(false);
  });
});

describe('pagination options', () => {
  it('offers 10/20/50/100', () => {
    expect(PAGE_SIZE_OPTIONS).toEqual([10, 20, 50, 100]);
  });
});
