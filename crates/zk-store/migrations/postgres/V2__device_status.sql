-- V2: Phase 2 device status tracking + sync state.
ALTER TABLE devices ADD COLUMN status TEXT NOT NULL DEFAULT 'unknown'
    CHECK (status IN ('unknown', 'online', 'offline'));
ALTER TABLE devices ADD COLUMN last_sync_at TEXT;
ALTER TABLE devices ADD COLUMN last_error TEXT;
CREATE TABLE device_status_events (
    id BIGSERIAL PRIMARY KEY,
    device_ip TEXT NOT NULL,
    device_port INTEGER NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('unknown', 'online', 'offline')),
    ts TEXT NOT NULL,
    detail TEXT NOT NULL DEFAULT ''
);
CREATE INDEX idx_device_status_ts
    ON device_status_events(device_ip, device_port, ts);
