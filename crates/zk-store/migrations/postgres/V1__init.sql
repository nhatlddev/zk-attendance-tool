-- V1: Phase 1 server schema - accounts, sessions, API keys, devices,
-- employees, attendance records, audit log.
CREATE TABLE users (
    id BIGSERIAL PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('admin', 'viewer')),
    created_at TEXT NOT NULL,
    disabled BOOLEAN NOT NULL DEFAULT FALSE
);
CREATE TABLE sessions (
    token_hash TEXT PRIMARY KEY,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    expires_at TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_sessions_user ON sessions(user_id);
CREATE TABLE api_keys (
    id BIGSERIAL PRIMARY KEY,
    name TEXT NOT NULL,
    key_hash TEXT NOT NULL UNIQUE,
    role TEXT NOT NULL CHECK (role IN ('admin', 'viewer')),
    created_at TEXT NOT NULL,
    last_used_at TEXT,
    revoked BOOLEAN NOT NULL DEFAULT FALSE
);
CREATE TABLE devices (
    ip TEXT NOT NULL,
    port INTEGER NOT NULL,
    serial TEXT,
    name TEXT,
    model TEXT,
    firmware TEXT,
    users_count INTEGER,
    records_count INTEGER,
    first_seen TEXT NOT NULL,
    last_seen TEXT NOT NULL,
    PRIMARY KEY (ip, port)
);
CREATE TABLE employees (
    device_ip TEXT NOT NULL,
    device_port INTEGER NOT NULL,
    user_id_on_device TEXT NOT NULL,
    name TEXT NOT NULL DEFAULT '',
    privilege INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (device_ip, device_port, user_id_on_device)
);
CREATE TABLE attendance_records (
    id BIGSERIAL PRIMARY KEY,
    device_ip TEXT NOT NULL,
    device_port INTEGER NOT NULL,
    user_id_on_device TEXT NOT NULL,
    timestamp TEXT NOT NULL,
    status INTEGER NOT NULL,
    punch INTEGER NOT NULL,
    source TEXT NOT NULL,
    created_at TEXT NOT NULL,
    UNIQUE (device_ip, device_port, user_id_on_device, timestamp, status, punch)
);
CREATE INDEX idx_attendance_ts ON attendance_records(timestamp);
CREATE INDEX idx_attendance_device ON attendance_records(device_ip, device_port);
CREATE TABLE audit_log (
    id BIGSERIAL PRIMARY KEY,
    ts TEXT NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    detail TEXT NOT NULL DEFAULT ''
);
CREATE INDEX idx_audit_ts ON audit_log(ts);
