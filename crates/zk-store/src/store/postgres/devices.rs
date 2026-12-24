//! Devices and employees (PostgreSQL). Mirrors the SQLite semantics:
//! only status transitions enter the history, unknown fields never
//! blank out stored values.

use postgres::Row;

use super::PgStore;
use crate::error::StoreResult;
use crate::model::{DeviceStatus, DeviceStatusEvent, DeviceUpsert, Employee, StoredDevice};
use crate::now_utc;

fn device_from_row(row: &Row) -> StoredDevice {
    StoredDevice {
        ip: row.get("ip"),
        port: row.get::<_, i32>("port") as u16,
        serial: row.get("serial"),
        name: row.get("name"),
        model: row.get("model"),
        firmware: row.get("firmware"),
        users_count: row.get::<_, Option<i32>>("users_count").map(|v| v as u32),
        records_count: row.get::<_, Option<i32>>("records_count").map(|v| v as u32),
        first_seen: row.get("first_seen"),
        last_seen: row.get("last_seen"),
        status: DeviceStatus::parse(&row.get::<_, String>("status")),
        last_sync_at: row.get("last_sync_at"),
        last_error: row.get("last_error"),
        created_at: row.get("created_at"),
        modified_at: row.get("modified_at"),
        created_by: row.get("created_by"),
        modified_by: row.get("modified_by"),
    }
}

fn non_empty(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|text| !text.is_empty())
}

const DEVICE_COLUMNS: &str = "ip, port, serial, name, model, firmware, users_count, \
    records_count, first_seen, last_seen, status, last_sync_at, last_error, \
    created_at, modified_at, created_by, modified_by";

impl PgStore {
    pub fn upsert_device(&self, device: &DeviceUpsert, actor: &str) -> StoreResult<()> {
        let mut client = self.client()?;
        let mut tx = client.transaction()?;
        let now = now_utc();
        let previous: Option<String> = tx
            .query_opt(
                "SELECT status FROM devices WHERE ip = $1 AND port = $2 FOR UPDATE",
                &[&device.ip, &i32::from(device.port)],
            )?
            .map(|row| row.get(0));
        tx.execute(
            "INSERT INTO devices (ip, port, serial, name, model, firmware, \
                                  users_count, records_count, first_seen, last_seen, status, \
                                  created_at, modified_at, created_by, modified_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9, 'online', $9, $9, $10, $10) \
             ON CONFLICT (ip, port) DO UPDATE SET \
                serial = COALESCE(EXCLUDED.serial, devices.serial), \
                name = COALESCE(EXCLUDED.name, devices.name), \
                model = COALESCE(EXCLUDED.model, devices.model), \
                firmware = COALESCE(EXCLUDED.firmware, devices.firmware), \
                users_count = COALESCE(EXCLUDED.users_count, devices.users_count), \
                records_count = COALESCE(EXCLUDED.records_count, devices.records_count), \
                last_seen = EXCLUDED.last_seen, status = 'online', last_error = NULL, \
                modified_at = EXCLUDED.modified_at, modified_by = EXCLUDED.modified_by",
            &[
                &device.ip,
                &i32::from(device.port),
                &non_empty(&device.serial),
                &non_empty(&device.name),
                &non_empty(&device.model),
                &non_empty(&device.firmware),
                &device.users_count.map(|v| v as i32),
                &device.records_count.map(|v| v as i32),
                &now,
                &actor,
            ],
        )?;
        if previous.as_deref() != Some("online") {
            tx.execute(
                "INSERT INTO device_status_events (device_ip, device_port, status, ts, detail, \
                                                   created_at, modified_at, created_by, modified_by) \
                 VALUES ($1, $2, 'online', $3, 'device answered', $3, $3, $4, $4)",
                &[&device.ip, &i32::from(device.port), &now, &actor],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn ensure_device(&self, ip: &str, port: u16, actor: &str) -> StoreResult<()> {
        let mut client = self.client()?;
        let now = now_utc();
        client.execute(
            "INSERT INTO devices (ip, port, first_seen, last_seen, \
                                  created_at, modified_at, created_by, modified_by) \
             VALUES ($1, $2, $3, $3, $3, $3, $4, $4) \
             ON CONFLICT (ip, port) DO NOTHING",
            &[&ip, &i32::from(port), &now, &actor],
        )?;
        Ok(())
    }

    pub fn set_device_status(
        &self,
        ip: &str,
        port: u16,
        status: DeviceStatus,
        detail: &str,
        actor: &str,
    ) -> StoreResult<bool> {
        let mut client = self.client()?;
        let mut tx = client.transaction()?;
        let now = now_utc();
        tx.execute(
            "INSERT INTO devices (ip, port, first_seen, last_seen, \
                                  created_at, modified_at, created_by, modified_by) \
             VALUES ($1, $2, $3, $3, $3, $3, $4, $4) \
             ON CONFLICT (ip, port) DO NOTHING",
            &[&ip, &i32::from(port), &now, &actor],
        )?;
        let previous: String = tx
            .query_one(
                "SELECT status FROM devices WHERE ip = $1 AND port = $2 FOR UPDATE",
                &[&ip, &i32::from(port)],
            )?
            .get(0);
        let transitioned = previous != status.as_str();
        match status {
            DeviceStatus::Online => tx.execute(
                "UPDATE devices SET status = 'online', last_seen = $3, last_error = NULL, \
                        modified_at = $3, modified_by = $4 WHERE ip = $1 AND port = $2",
                &[&ip, &i32::from(port), &now, &actor],
            )?,
            DeviceStatus::Offline => tx.execute(
                "UPDATE devices SET status = 'offline', last_error = $3, \
                        modified_at = $4, modified_by = $5 WHERE ip = $1 AND port = $2",
                &[&ip, &i32::from(port), &detail, &now, &actor],
            )?,
            DeviceStatus::Unknown => tx.execute(
                "UPDATE devices SET status = 'unknown', modified_at = $3, modified_by = $4 \
                 WHERE ip = $1 AND port = $2",
                &[&ip, &i32::from(port), &now, &actor],
            )?,
        };
        if transitioned {
            tx.execute(
                "INSERT INTO device_status_events (device_ip, device_port, status, ts, detail, \
                                                   created_at, modified_at, created_by, modified_by) \
                 VALUES ($1, $2, $3, $4, $5, $4, $4, $6, $6)",
                &[
                    &ip,
                    &i32::from(port),
                    &status.as_str(),
                    &now,
                    &detail,
                    &actor,
                ],
            )?;
        }
        tx.commit()?;
        Ok(transitioned)
    }

    pub fn record_sync(
        &self,
        ip: &str,
        port: u16,
        error: Option<&str>,
        actor: &str,
    ) -> StoreResult<()> {
        let mut client = self.client()?;
        let mut tx = client.transaction()?;
        let now = now_utc();
        tx.execute(
            "INSERT INTO devices (ip, port, first_seen, last_seen, \
                                  created_at, modified_at, created_by, modified_by) \
             VALUES ($1, $2, $3, $3, $3, $3, $4, $4) \
             ON CONFLICT (ip, port) DO NOTHING",
            &[&ip, &i32::from(port), &now, &actor],
        )?;
        let previous: String = tx
            .query_one(
                "SELECT status FROM devices WHERE ip = $1 AND port = $2 FOR UPDATE",
                &[&ip, &i32::from(port)],
            )?
            .get(0);
        let (status, detail) = match error {
            None => ("online", "sync succeeded"),
            Some(message) => ("offline", message),
        };
        if error.is_none() {
            tx.execute(
                "UPDATE devices SET status = 'online', last_seen = $3, last_sync_at = $3, \
                        last_error = NULL, modified_at = $3, modified_by = $4 \
                 WHERE ip = $1 AND port = $2",
                &[&ip, &i32::from(port), &now, &actor],
            )?;
        } else {
            tx.execute(
                "UPDATE devices SET status = 'offline', last_sync_at = $3, last_error = $4, \
                        modified_at = $3, modified_by = $5 WHERE ip = $1 AND port = $2",
                &[&ip, &i32::from(port), &now, &detail, &actor],
            )?;
        }
        if previous != status {
            tx.execute(
                "INSERT INTO device_status_events (device_ip, device_port, status, ts, detail, \
                                                   created_at, modified_at, created_by, modified_by) \
                 VALUES ($1, $2, $3, $4, $5, $4, $4, $6, $6)",
                &[&ip, &i32::from(port), &status, &now, &detail, &actor],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn device_status_history(
        &self,
        ip: &str,
        port: u16,
        limit: u32,
        offset: u32,
    ) -> StoreResult<(Vec<DeviceStatusEvent>, i64)> {
        let mut client = self.client()?;
        let total: i64 = client
            .query_one(
                "SELECT COUNT(*) FROM device_status_events \
                 WHERE device_ip = $1 AND device_port = $2",
                &[&ip, &i32::from(port)],
            )?
            .get(0);
        let events = client
            .query(
                "SELECT id, device_ip, device_port, status, ts, detail, \
                        created_at, modified_at, created_by, modified_by \
                 FROM device_status_events \
                 WHERE device_ip = $1 AND device_port = $2 \
                 ORDER BY id DESC LIMIT $3 OFFSET $4",
                &[&ip, &i32::from(port), &i64::from(limit), &i64::from(offset)],
            )?
            .iter()
            .map(|row| DeviceStatusEvent {
                id: row.get("id"),
                device_ip: row.get("device_ip"),
                device_port: row.get::<_, i32>("device_port") as u16,
                status: DeviceStatus::parse(&row.get::<_, String>("status")),
                ts: row.get("ts"),
                detail: row.get("detail"),
                created_at: row.get("created_at"),
                modified_at: row.get("modified_at"),
                created_by: row.get("created_by"),
                modified_by: row.get("modified_by"),
            })
            .collect();
        Ok((events, total))
    }

    pub fn list_devices(&self) -> StoreResult<Vec<StoredDevice>> {
        let mut client = self.client()?;
        Ok(client
            .query(
                &format!(
                    "SELECT {DEVICE_COLUMNS} FROM devices \
                     ORDER BY last_seen DESC, ip, port"
                ),
                &[],
            )?
            .iter()
            .map(device_from_row)
            .collect())
    }

    pub fn upsert_employees(
        &self,
        device_ip: &str,
        device_port: u16,
        employees: &[(String, String)],
        actor: &str,
    ) -> StoreResult<usize> {
        let mut client = self.client()?;
        let mut tx = client.transaction()?;
        let now = now_utc();
        let stmt = tx.prepare(
            "INSERT INTO employees (device_ip, device_port, user_id_on_device, name, \
                                    created_at, modified_at, created_by, modified_by) \
             VALUES ($1, $2, $3, $4, $5, $5, $6, $6) \
             ON CONFLICT (device_ip, device_port, user_id_on_device) DO UPDATE SET \
                name = EXCLUDED.name, modified_at = EXCLUDED.modified_at, \
                modified_by = EXCLUDED.modified_by",
        )?;
        for (user_id, name) in employees {
            tx.execute(
                &stmt,
                &[
                    &device_ip,
                    &i32::from(device_port),
                    &user_id,
                    &name,
                    &now,
                    &actor,
                ],
            )?;
        }
        tx.commit()?;
        Ok(employees.len())
    }

    pub fn list_employees(&self, device_ip: &str, device_port: u16) -> StoreResult<Vec<Employee>> {
        let mut client = self.client()?;
        Ok(client
            .query(
                "SELECT device_ip, device_port, user_id_on_device, name, privilege, \
                        created_at, modified_at, created_by, modified_by \
                 FROM employees WHERE device_ip = $1 AND device_port = $2 \
                 ORDER BY user_id_on_device",
                &[&device_ip, &i32::from(device_port)],
            )?
            .iter()
            .map(|row| Employee {
                device_ip: row.get("device_ip"),
                device_port: row.get::<_, i32>("device_port") as u16,
                user_id_on_device: row.get("user_id_on_device"),
                name: row.get("name"),
                privilege: i64::from(row.get::<_, i32>("privilege")),
                created_at: row.get("created_at"),
                modified_at: row.get("modified_at"),
                created_by: row.get("created_by"),
                modified_by: row.get("modified_by"),
            })
            .collect())
    }
}
