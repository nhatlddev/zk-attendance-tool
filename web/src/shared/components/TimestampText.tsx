import { formatTimestamp } from '../lib/timestamp';

/**
 * A timestamp rendered as `YYYY-MM-DD HH:mm:ss` on one line, with
 * the raw API value kept in the title tooltip. Null/empty values
 * render as an em dash.
 */
export default function TimestampText({ value }: { value: string | null | undefined }) {
  if (!value) return <>—</>;
  return (
    <span style={{ whiteSpace: 'nowrap' }} title={value}>
      {formatTimestamp(value)}
    </span>
  );
}
