const TIMESTAMP_RE =
  /^(\d{4}-\d{2}-\d{2})[T ](\d{2}):(\d{2})(?::(\d{2}))?/;

/**
 * Format an API timestamp as `YYYY-MM-DD HH:mm:ss` for display.
 *
 * The wall-clock components are rendered exactly as sent: punch
 * timestamps are device-local and audit/device timestamps are
 * already converted server-side (X-Timezone), so re-interpreting
 * the offset in the browser would shift them. Fractional seconds
 * and the offset suffix are dropped; unrecognized values are
 * returned unchanged so nothing is ever hidden.
 */
export function formatTimestamp(value: string | null | undefined): string {
  if (!value) return '—';
  const match = TIMESTAMP_RE.exec(value.trim());
  if (!match) return value;
  const [, date, hour, minute, second = '00'] = match;
  return `${date} ${hour}:${minute}:${second}`;
}

/** Time-of-day part (`HH:mm:ss`) of a timestamp, for daily tables. */
export function formatTimeOfDay(value: string | null | undefined): string {
  const formatted = formatTimestamp(value);
  return formatted.length > 11 ? formatted.slice(11) : formatted;
}
