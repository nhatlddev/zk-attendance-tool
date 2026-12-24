//! Dashboard/reporting queries (PostgreSQL). Timestamps are TEXT in
//! the same formats as SQLite, so prefix/substr logic is identical.

use super::PgStore;
use crate::error::StoreResult;
use crate::model::{assemble_monthly, Employee, MonthlyDayRow, MonthlySummaryRow, OverviewStats};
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
        let daily = client
            .query(
                "SELECT a.user_id_on_device AS user_id, \
                        (SELECT e.name FROM employees e \
                          WHERE e.user_id_on_device = a.user_id_on_device \
                            AND e.name <> '' LIMIT 1) AS user_name, \
                        substr(a.timestamp, 1, 10) AS date, \
                        MIN(a.timestamp) AS first_punch, \
                        MAX(a.timestamp) AS last_punch, \
                        COUNT(*) AS punch_count \
                 FROM attendance_records a \
                 WHERE a.timestamp >= $1 AND a.timestamp <= $2 \
                 GROUP BY a.user_id_on_device, substr(a.timestamp, 1, 10) \
                 ORDER BY a.user_id_on_device, date",
                &[&from, &to],
            )?
            .iter()
            .map(|row| {
                (
                    row.get::<_, String>("user_id"),
                    row.get::<_, Option<String>>("user_name"),
                    MonthlyDayRow {
                        date: row.get("date"),
                        first_punch: row.get("first_punch"),
                        last_punch: row.get("last_punch"),
                        punch_count: row.get("punch_count"),
                    },
                )
            })
            .collect();
        Ok(assemble_monthly(daily))
    }
}
