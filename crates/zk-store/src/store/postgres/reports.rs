//! Dashboard/reporting queries (PostgreSQL). Timestamps are TEXT in
//! the same formats as SQLite, so prefix/substr logic is identical.

use super::PgStore;
use crate::error::StoreResult;
use crate::model::{Employee, MonthlySummaryRow, OverviewStats};
use crate::store::like_pattern;

impl PgStore {
    pub fn overview_stats(&self, today: &str, month: &str) -> StoreResult<OverviewStats> {
        let mut client = self.client()?;
        let mut count = |sql: &str, arg: Option<&str>| -> StoreResult<i64> {
            let row = match arg {
                Some(value) => client.query_one(sql, &[&value])?,
                None => client.query_one(sql, &[])?,
            };
            Ok(row.get::<_, i64>(0))
        };
        Ok(OverviewStats {
            devices_total: count("SELECT COUNT(*) FROM devices", None)?,
            devices_online: count("SELECT COUNT(*) FROM devices WHERE status = 'online'", None)?,
            employees_total: count("SELECT COUNT(*) FROM employees", None)?,
            punches_today: count(
                "SELECT COUNT(*) FROM attendance_records \
                 WHERE substr(timestamp, 1, 10) = $1",
                Some(today),
            )?,
            punches_this_month: count(
                "SELECT COUNT(*) FROM attendance_records \
                 WHERE substr(timestamp, 1, 7) = $1",
                Some(month),
            )?,
        })
    }

    pub fn search_employees(
        &self,
        search: Option<&str>,
        limit: u32,
        offset: u32,
    ) -> StoreResult<(Vec<Employee>, i64)> {
        let mut client = self.client()?;
        let pattern = search.map(like_pattern);
        const WHERE_CLAUSE: &str = "WHERE ($1::text IS NULL OR name ILIKE $1 ESCAPE '\\' \
             OR user_id_on_device ILIKE $1 ESCAPE '\\' \
             OR device_ip ILIKE $1 ESCAPE '\\')";
        let total: i64 = client
            .query_one(
                &format!("SELECT COUNT(*) FROM employees {WHERE_CLAUSE}"),
                &[&pattern],
            )?
            .get(0);
        let rows = client
            .query(
                &format!(
                    "SELECT device_ip, device_port, user_id_on_device, name, \
                            privilege, created_at, modified_at, created_by, modified_by \
                     FROM employees {WHERE_CLAUSE} \
                     ORDER BY lower(name), device_ip, user_id_on_device \
                     LIMIT $2 OFFSET $3"
                ),
                &[&pattern, &i64::from(limit), &i64::from(offset)],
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
            .collect();
        Ok((rows, total))
    }

    pub fn monthly_summary(&self, from: &str, to: &str) -> StoreResult<Vec<MonthlySummaryRow>> {
        let mut client = self.client()?;
        Ok(client
            .query(
                "SELECT a.device_ip, a.device_port, a.user_id_on_device, \
                        e.name AS user_name, COUNT(*) AS punch_count, \
                        COUNT(DISTINCT substr(a.timestamp, 1, 10)) AS days_present, \
                        MIN(a.timestamp) AS first_punch, \
                        MAX(a.timestamp) AS last_punch \
                 FROM attendance_records a \
                 LEFT JOIN employees e \
                   ON e.device_ip = a.device_ip AND e.device_port = a.device_port \
                  AND e.user_id_on_device = a.user_id_on_device \
                 WHERE a.timestamp >= $1 AND a.timestamp <= $2 \
                 GROUP BY a.device_ip, a.device_port, a.user_id_on_device, e.name \
                 ORDER BY lower(e.name), a.user_id_on_device, a.device_ip",
                &[&from, &to],
            )?
            .iter()
            .map(|row| MonthlySummaryRow {
                device_ip: row.get("device_ip"),
                device_port: row.get::<_, i32>("device_port") as u16,
                user_id_on_device: row.get("user_id_on_device"),
                user_name: row.get("user_name"),
                punch_count: row.get("punch_count"),
                days_present: row.get("days_present"),
                first_punch: row.get("first_punch"),
                last_punch: row.get("last_punch"),
            })
            .collect())
    }
}
