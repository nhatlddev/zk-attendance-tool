-- V7: Covering index for timestamp-bounded daily/monthly/overview scans.
CREATE INDEX IF NOT EXISTS idx_attendance_ts_user ON attendance_records(timestamp, user_id_on_device);
