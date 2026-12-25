-- V6: Composite index matching ORDER BY timestamp DESC, id DESC in list_attendance.
CREATE INDEX IF NOT EXISTS idx_attendance_ts_id ON attendance_records(timestamp DESC, id DESC);
