CREATE INDEX IF NOT EXISTS idx_attendance_user_ts ON attendance_records(user_id_on_device, timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_employees_user_id ON employees(user_id_on_device);
