//! Devices seen on the LAN and the employees stored on them.

use rusqlite::{params, Row};

use super::Store;
use crate::error::StoreResult;
use crate::model::{DeviceUpsert, Employee, StoredDevice};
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
    })
}

/// Treat empty strings as unknown so a partial probe never blanks out
/// previously learned values.
fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|text| !text.is_empty())
}

impl Store {
    /// Insert or refresh one device. `first_seen` is preserved from the
    /// earliest sighting, `last_seen` moves to now, and unknown fields
    /// (`None`/empty) keep their stored values.
    pub fn upsert_device(&self, device: &DeviceUpsert) -> StoreResult<()> {
        let conn = self.lock()?;
        let now = now_utc();
        conn.execute(
            "INSERT INTO devices (ip, port, serial, name, model, firmware, \
                                  users_count, records_count, first_seen, last_seen) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9) \
             ON CONFLICT(ip, port) DO UPDATE SET \
                serial = COALESCE(excluded.serial, devices.serial), \
                name = COALESCE(excluded.name, devices.name), \
                model = COALESCE(excluded.model, devices.model), \
                firmware = COALESCE(excluded.firmware, devices.firmware), \
                users_count = COALESCE(excluded.users_count, devices.users_count), \
                records_count = COALESCE(excluded.records_count, devices.records_count), \
                last_seen = excluded.last_seen",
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
            ],
        )?;
        Ok(())
    }

    /// Every device ever seen, most recently seen first.
    pub fn list_devices(&self) -> StoreResult<Vec<StoredDevice>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT ip, port, serial, name, model, firmware, users_count, \
                    records_count, first_seen, last_seen \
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
    ) -> StoreResult<usize> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let now = now_utc();
        {
            let mut stmt = tx.prepare(
                "INSERT INTO employees (device_ip, device_port, user_id_on_device, name, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(device_ip, device_port, user_id_on_device) DO UPDATE SET \
                    name = excluded.name, updated_at = excluded.updated_at",
            )?;
            for (user_id, name) in employees {
                stmt.execute(params![
                    device_ip,
                    i64::from(device_port),
                    user_id,
                    name,
                    now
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
            "SELECT device_ip, device_port, user_id_on_device, name, privilege, updated_at \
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
                updated_at: row.get("updated_at")?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}
