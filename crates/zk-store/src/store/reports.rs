//! Dashboard/reporting queries: overview counters, employee directory
//! search and monthly attendance aggregation. All SQL stays here; the
//! API layer passes already-validated bounds.

use rusqlite::params;

use super::like_pattern;
use super::sqlite::SqliteStore;
use crate::error::StoreResult;
use crate::model::{assemble_monthly, Employee, MonthlyDayRow, MonthlySummaryRow, OverviewStats};

impl SqliteStore {
    /// Counters for the dashboard overview. `today` is `YYYY-MM-DD`
    /// and `month` is `YYYY-MM` in device-clock local time; punch
    /// timestamps use the same clock, so prefix matching is correct.
    pub fn overview_stats(&self, today: &str, month: &str) -> StoreResult<OverviewStats> {
        let conn = self.lock()?;
        let count = |sql: &str, args: &[&str]| -> StoreResult<i64> {
            Ok(conn.query_row(sql, rusqlite::params_from_iter(args), |row| row.get(0))?)
        };
        let today_from = format!("{today} 00:00:00");
        let today_to = format!("{today} 23:59:59");
        let month_from = format!("{month}-01 00:00:00");
        let month_to = format!("{month}-31 23:59:59");
        Ok(OverviewStats {
            devices_total: count("SELECT COUNT(*) FROM devices", &[])?,
            devices_online: count("SELECT COUNT(*) FROM devices WHERE status = 'online'", &[])?,
            employees_total: count(
                "SELECT COUNT(DISTINCT user_id_on_device) FROM employees",
                &[],
            )?,
            punches_today: count(
                "SELECT COUNT(*) FROM attendance_records \
                 WHERE timestamp >= ?1 AND timestamp <= ?2",
                &[today_from.as_str(), today_to.as_str()],
            )?,
            punches_this_month: count(
                "SELECT COUNT(*) FROM attendance_records \
                 WHERE timestamp >= ?1 AND timestamp <= ?2",
                &[month_from.as_str(), month_to.as_str()],
            )?,
        })
    }

    /// Employee directory across every device, optionally filtered by
    /// a search term matching name, on-device id or device IP.
    /// Returns `(page, total_matching)`.
    pub fn search_employees(
        &self,
        search: Option<&str>,
        limit: u32,
        offset: u32,
    ) -> StoreResult<(Vec<Employee>, i64)> {
        let conn = self.lock()?;
        let pattern = search.map(like_pattern);
        const WHERE_CLAUSE: &str = "WHERE (?1 IS NULL OR name LIKE ?1 ESCAPE '\\' \
             OR user_id_on_device LIKE ?1 ESCAPE '\\' \
             OR device_ip LIKE ?1 ESCAPE '\\')";
        let total: i64 = conn.query_row(
            &format!("SELECT COUNT(*) FROM employees {WHERE_CLAUSE}"),
            params![pattern],
            |row| row.get(0),
        )?;
        let mut stmt = conn.prepare(&format!(
            "SELECT device_ip, device_port, user_id_on_device, name, privilege, \
                    created_at, modified_at, created_by, modified_by \
             FROM employees {WHERE_CLAUSE} \
             ORDER BY name COLLATE NOCASE, device_ip, user_id_on_device \
             LIMIT ?2 OFFSET ?3"
        ))?;
        let rows = stmt.query_map(
            params![pattern, i64::from(limit), i64::from(offset)],
            |row| {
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
            },
        )?;
        Ok((rows.collect::<Result<Vec<_>, _>>()?, total))
    }

    /// Monthly summary between normalized `from`/`to` timestamp bounds
    /// (inclusive): one row per employee across all devices, with
    /// per-day first/last punch detail. Name resolves from any
    /// device's directory row for the (normalized) code.
    pub fn monthly_summary(
        &self,
        from: &str,
        to: &str,
        user_id: Option<&str>,
        search: Option<&str>,
    ) -> StoreResult<Vec<MonthlySummaryRow>> {
        let conn = self.lock()?;
        let pattern = search.map(like_pattern);
        let mut stmt = conn.prepare(
            "SELECT a.user_id_on_device AS user_id, \
                    (SELECT e.name FROM employees e \
                      WHERE e.user_id_on_device = a.user_id_on_device \
                        AND e.name <> '' LIMIT 1) AS user_name, \
                    substr(a.timestamp, 1, 10) AS date, \
                    MIN(a.timestamp) AS first_punch, \
                    MAX(a.timestamp) AS last_punch, \
                    COUNT(*) AS punch_count \
             FROM attendance_records a \
             WHERE a.timestamp >= ?1 AND a.timestamp <= ?2 \
               AND (?3 IS NULL OR a.user_id_on_device = ?3) \
               AND (?4 IS NULL OR a.user_id_on_device LIKE ?4 ESCAPE '\\' \
                    OR EXISTS (SELECT 1 FROM employees e2 \
                               WHERE e2.user_id_on_device = a.user_id_on_device \
                                 AND e2.name LIKE ?4 ESCAPE '\\')) \
             GROUP BY a.user_id_on_device, substr(a.timestamp, 1, 10) \
             ORDER BY a.user_id_on_device, date",
        )?;
        let rows = stmt.query_map(params![from, to, user_id, pattern], |row| {
            Ok((
                row.get::<_, String>("user_id")?,
                row.get::<_, Option<String>>("user_name")?,
                MonthlyDayRow {
                    date: row.get("date")?,
                    first_punch: row.get("first_punch")?,
                    last_punch: row.get("last_punch")?,
                    punch_count: row.get("punch_count")?,
                },
            ))
        })?;
        Ok(assemble_monthly(rows.collect::<Result<Vec<_>, _>>()?))
    }
}
