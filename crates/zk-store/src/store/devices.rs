//! Devices seen on the LAN and the employees stored on them.

use rusqlite::{params, Row};

use super::sqlite::SqliteStore;
use crate::error::StoreResult;
use crate::model::{DeviceStatus, DeviceStatusEvent, DeviceUpsert, Employee, StoredDevice};
use crate::now_utc;

fn device_from_row(row: &Row<'_>) -> rusqlite::Result<StoredDevice> {
    Ok(StoredDevice {
        ip: row.get("ip")?,
        port: row.get::<_, i64>("port")? as u16,
        serial: row.get("serial")?,
        name: row.get("name")?,
        model: row.get("model")?,
        firmware: row.get("firmware")?,
        users_count: row.get::<_, Option<i64>>("users_count")?.map(|v| v as u32),
        records_count: row
            .get::<_, Option<i64>>("records_count")?
            .map(|v| v as u32),
        first_seen: row.get("first_seen")?,
        last_seen: row.get("last_seen")?,
        status: DeviceStatus::parse(&row.get::<_, String>("status")?),
        last_sync_at: row.get("last_sync_at")?,
        last_error: row.get("last_error")?,
        created_at: row.get("created_at")?,
        modified_at: row.get("modified_at")?,
        created_by: row.get("created_by")?,
        modified_by: row.get("modified_by")?,
    })
}

/// Treat empty strings as unknown so a partial probe never blanks out
/// previously learned values.
fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|text| !text.is_empty())
}

impl SqliteStore {
    /// Insert or refresh one device. `first_seen` is preserved from the
    /// earliest sighting, `last_seen` moves to now, and unknown fields
    /// (`None`/empty) keep their stored values.
    pub fn upsert_device(&self, device: &DeviceUpsert, actor: &str) -> StoreResult<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let now = now_utc();
        let previous: Option<String> = tx
            .query_row(
                "SELECT status FROM devices WHERE ip = ?1 AND port = ?2",
                params![device.ip, i64::from(device.port)],
                |row| row.get(0),
            )
            .ok();
        tx.execute(
            "INSERT INTO devices (ip, port, serial, name, model, firmware, \
                                  users_count, records_count, first_seen, last_seen, status, \
                                  created_at, modified_at, created_by, modified_by) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, 'online', ?9, ?9, ?10, ?10) \
             ON CONFLICT(ip, port) DO UPDATE SET \
                serial = COALESCE(excluded.serial, devices.serial), \
                name = COALESCE(excluded.name, devices.name), \
                model = COALESCE(excluded.model, devices.model), \
                firmware = COALESCE(excluded.firmware, devices.firmware), \
                users_count = COALESCE(excluded.users_count, devices.users_count), \
                records_count = COALESCE(excluded.records_count, devices.records_count), \
                last_seen = excluded.last_seen, status = 'online', last_error = NULL, \
                modified_at = excluded.modified_at, modified_by = excluded.modified_by",
            params![
                device.ip,
                i64::from(device.port),
                non_empty(&device.serial),
                non_empty(&device.name),
                non_empty(&device.model),
                non_empty(&device.firmware),
                device.users_count.map(i64::from),
                device.records_count.map(i64::from),
                now,
                actor,
            ],
        )?;
        if previous.as_deref() != Some("online") {
            tx.execute(
                "INSERT INTO device_status_events (device_ip, device_port, status, ts, detail, \
                                                   created_at, modified_at, created_by, modified_by) \
                 VALUES (?1, ?2, 'online', ?3, 'device answered', ?3, ?3, ?4, ?4)",
                params![device.ip, i64::from(device.port), now, actor],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Make sure a device row exists (status `unknown`) so status/sync
    /// state can attach to devices that have never answered yet.
    pub fn ensure_device(&self, ip: &str, port: u16, actor: &str) -> StoreResult<()> {
        let conn = self.lock()?;
        let now = now_utc();
        conn.execute(
            "INSERT OR IGNORE INTO devices (ip, port, first_seen, last_seen, \
                                            created_at, modified_at, created_by, modified_by) \
             VALUES (?1, ?2, ?3, ?3, ?3, ?3, ?4, ?4)",
            params![ip, i64::from(port), now, actor],
        )?;
        Ok(())
    }

    /// Record a reachability observation. Only actual transitions are
    /// appended to the status history. Returns whether it transitioned.
    pub fn set_device_status(
        &self,
        ip: &str,
        port: u16,
        status: DeviceStatus,
        detail: &str,
        actor: &str,
    ) -> StoreResult<bool> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let now = now_utc();
        tx.execute(
            "INSERT OR IGNORE INTO devices (ip, port, first_seen, last_seen, \
                                            created_at, modified_at, created_by, modified_by) \
             VALUES (?1, ?2, ?3, ?3, ?3, ?3, ?4, ?4)",
            params![ip, i64::from(port), now, actor],
        )?;
        let previous: String = tx.query_row(
            "SELECT status FROM devices WHERE ip = ?1 AND port = ?2",
            params![ip, i64::from(port)],
            |row| row.get(0),
        )?;
        let transitioned = previous != status.as_str();
        match status {
            DeviceStatus::Online => tx.execute(
                "UPDATE devices SET status = 'online', last_seen = ?3, last_error = NULL, \
                        modified_at = ?3, modified_by = ?4 WHERE ip = ?1 AND port = ?2",
                params![ip, i64::from(port), now, actor],
            )?,
            DeviceStatus::Offline => tx.execute(
                "UPDATE devices SET status = 'offline', last_error = ?3, \
                        modified_at = ?4, modified_by = ?5 WHERE ip = ?1 AND port = ?2",
                params![ip, i64::from(port), detail, now, actor],
            )?,
            DeviceStatus::Unknown => tx.execute(
                "UPDATE devices SET status = 'unknown', modified_at = ?3, modified_by = ?4 \
                 WHERE ip = ?1 AND port = ?2",
                params![ip, i64::from(port), now, actor],
            )?,
        };
        if transitioned {
            tx.execute(
                "INSERT INTO device_status_events (device_ip, device_port, status, ts, detail, \
                                                   created_at, modified_at, created_by, modified_by) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?4, ?4, ?6, ?6)",
                params![ip, i64::from(port), status.as_str(), now, detail, actor],
            )?;
        }
        tx.commit()?;
        Ok(transitioned)
    }

    /// Stamp a sync attempt: `last_sync_at` always moves; success marks
    /// the device online and clears `last_error`, failure marks it
    /// offline with the error recorded.
    pub fn record_sync(
        &self,
        ip: &str,
        port: u16,
        error: Option<&str>,
        actor: &str,
    ) -> StoreResult<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let now = now_utc();
        tx.execute(
            "INSERT OR IGNORE INTO devices (ip, port, first_seen, last_seen, \
                                            created_at, modified_at, created_by, modified_by) \
             VALUES (?1, ?2, ?3, ?3, ?3, ?3, ?4, ?4)",
            params![ip, i64::from(port), now, actor],
        )?;
        let previous: String = tx.query_row(
            "SELECT status FROM devices WHERE ip = ?1 AND port = ?2",
            params![ip, i64::from(port)],
            |row| row.get(0),
        )?;
        let (status, detail) = match error {
            None => ("online", "sync succeeded"),
            Some(message) => ("offline", message),
        };
        if error.is_none() {
            tx.execute(
                "UPDATE devices SET status = 'online', last_seen = ?3, last_sync_at = ?3, \
                        last_error = NULL, modified_at = ?3, modified_by = ?4 \
                 WHERE ip = ?1 AND port = ?2",
                params![ip, i64::from(port), now, actor],
            )?;
        } else {
            tx.execute(
                "UPDATE devices SET status = 'offline', last_sync_at = ?3, last_error = ?4, \
                        modified_at = ?3, modified_by = ?5 WHERE ip = ?1 AND port = ?2",
                params![ip, i64::from(port), now, detail, actor],
            )?;
        }
        if previous != status {
            tx.execute(
                "INSERT INTO device_status_events (device_ip, device_port, status, ts, detail, \
                                                   created_at, modified_at, created_by, modified_by) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?4, ?4, ?6, ?6)",
                params![ip, i64::from(port), status, now, detail, actor],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Status-transition history of one device, newest first.
    /// Returns `(page, total)`.
    pub fn device_status_history(
        &self,
        ip: &str,
        port: u16,
        limit: u32,
        offset: u32,
    ) -> StoreResult<(Vec<DeviceStatusEvent>, i64)> {
        let conn = self.lock()?;
        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM device_status_events WHERE device_ip = ?1 AND device_port = ?2",
            params![ip, i64::from(port)],
            |row| row.get(0),
        )?;
        let mut stmt = conn.prepare(
            "SELECT id, device_ip, device_port, status, ts, detail, \
                    created_at, modified_at, created_by, modified_by FROM device_status_events \
             WHERE device_ip = ?1 AND device_port = ?2 ORDER BY id DESC LIMIT ?3 OFFSET ?4",
        )?;
        let rows = stmt.query_map(
            params![ip, i64::from(port), i64::from(limit), i64::from(offset)],
            |row| {
                Ok(DeviceStatusEvent {
                    id: row.get("id")?,
                    device_ip: row.get("device_ip")?,
                    device_port: row.get::<_, i64>("device_port")? as u16,
                    status: DeviceStatus::parse(&row.get::<_, String>("status")?),
                    ts: row.get("ts")?,
                    detail: row.get("detail")?,
                    created_at: row.get("created_at")?,
                    modified_at: row.get("modified_at")?,
                    created_by: row.get("created_by")?,
                    modified_by: row.get("modified_by")?,
                })
            },
        )?;
        Ok((rows.collect::<Result<Vec<_>, _>>()?, total))
    }

    /// Every device ever seen, most recently seen first.
    pub fn list_devices(&self) -> StoreResult<Vec<StoredDevice>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT ip, port, serial, name, model, firmware, users_count, \
                    records_count, first_seen, last_seen, status, last_sync_at, last_error, \
                    created_at, modified_at, created_by, modified_by \
             FROM devices ORDER BY last_seen DESC, ip, port",
        )?;
        let rows = stmt.query_map([], device_from_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Insert or refresh the employee list read from one device.
    /// Employees missing from `employees` are left untouched (a partial
    /// read must not delete people).
    pub fn upsert_employees(
        &self,
        device_ip: &str,
        device_port: u16,
        employees: &[(String, String)],
        actor: &str,
    ) -> StoreResult<usize> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let now = now_utc();
        {
            let mut stmt = tx.prepare(
                "INSERT INTO employees (device_ip, device_port, user_id_on_device, name, \
                                        created_at, modified_at, created_by, modified_by) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6, ?6) \
                 ON CONFLICT(device_ip, device_port, user_id_on_device) DO UPDATE SET \
                    name = excluded.name, modified_at = excluded.modified_at, \
                    modified_by = excluded.modified_by",
            )?;
            for (user_id, name) in employees {
                stmt.execute(params![
                    device_ip,
                    i64::from(device_port),
                    user_id,
                    name,
                    now,
                    actor
                ])?;
            }
        }
        tx.commit()?;
        Ok(employees.len())
    }

    /// Employees known on one device, ordered by on-device user id.
    pub fn list_employees(&self, device_ip: &str, device_port: u16) -> StoreResult<Vec<Employee>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT device_ip, device_port, user_id_on_device, name, privilege, \
                    created_at, modified_at, created_by, modified_by \
             FROM employees WHERE device_ip = ?1 AND device_port = ?2 \
             ORDER BY user_id_on_device",
        )?;
        let rows = stmt.query_map(params![device_ip, i64::from(device_port)], |row| {
            Ok(Employee {
                device_ip: row.get("device_ip")?,
                device_port: row.get::<_, i64>("device_port")? as u16,
                user_id_on_device: row.get("user_id_on_device")?,
                name: row.get("name")?,
                privilege: row.get("privilege")?,
                created_at: row.get("created_at")?,
                modified_at: row.get("modified_at")?,
                created_by: row.get("created_by")?,
                modified_by: row.get("modified_by")?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}
