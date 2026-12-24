-- V3: audit columns on every table (created_at / modified_at /
-- created_by / modified_by, UTC RFC3339 text), modeled on a JPA
-- BaseEntity. Existing rows backfill from their domain timestamp
-- where one exists; actor defaults to 'system'.
ALTER TABLE users ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
ALTER TABLE users ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
ALTER TABLE users ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
UPDATE users SET modified_at = created_at;
ALTER TABLE sessions ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
ALTER TABLE sessions ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
ALTER TABLE sessions ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
UPDATE sessions SET modified_at = created_at;
ALTER TABLE api_keys ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
ALTER TABLE api_keys ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
ALTER TABLE api_keys ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
UPDATE api_keys SET modified_at = COALESCE(last_used_at, created_at);
ALTER TABLE devices ADD COLUMN created_at TEXT NOT NULL DEFAULT '';
ALTER TABLE devices ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
ALTER TABLE devices ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
ALTER TABLE devices ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
UPDATE devices SET created_at = first_seen, modified_at = last_seen;
ALTER TABLE employees RENAME COLUMN updated_at TO modified_at;
ALTER TABLE employees ADD COLUMN created_at TEXT NOT NULL DEFAULT '';
ALTER TABLE employees ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
ALTER TABLE employees ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
UPDATE employees SET created_at = modified_at;
ALTER TABLE attendance_records ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
ALTER TABLE attendance_records ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
ALTER TABLE attendance_records ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
UPDATE attendance_records SET modified_at = created_at;
ALTER TABLE audit_log ADD COLUMN created_at TEXT NOT NULL DEFAULT '';
ALTER TABLE audit_log ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
ALTER TABLE audit_log ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
ALTER TABLE audit_log ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
UPDATE audit_log SET created_at = ts, modified_at = ts,
    created_by = actor, modified_by = actor;
ALTER TABLE device_status_events ADD COLUMN created_at TEXT NOT NULL DEFAULT '';
ALTER TABLE device_status_events ADD COLUMN modified_at TEXT NOT NULL DEFAULT '';
ALTER TABLE device_status_events ADD COLUMN created_by TEXT NOT NULL DEFAULT 'system';
ALTER TABLE device_status_events ADD COLUMN modified_by TEXT NOT NULL DEFAULT 'system';
UPDATE device_status_events SET created_at = ts, modified_at = ts;
