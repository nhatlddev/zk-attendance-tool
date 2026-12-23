//! Dashboard/reporting queries: overview counters, employee directory
//! search and monthly attendance aggregation. All SQL stays here; the
//! API layer passes already-validated bounds.

use rusqlite::params;

use super::Store;
use crate::error::StoreResult;
use crate::model::{Employee, MonthlySummaryRow, OverviewStats};

/// Escape a user search term for a `LIKE ... ESCAPE '\'` pattern and
/// wrap it in `%…%` for substring matching.
pub(crate) fn like_pattern(search: &str) -> String {
    let mut pattern = String::with_capacity(search.len() + 2);
    pattern.push('%');
    for ch in search.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('%');
    pattern
}

impl Store {
    /// Counters for the dashboard overview. `today` is `YYYY-MM-DD`
    /// and `month` is `YYYY-MM` in device-clock local time; punch
    /// timestamps use the same clock, so prefix matching is correct.
    pub fn overview_stats(&self, today: &str, month: &str) -> StoreResult<OverviewStats> {
        let conn = self.lock()?;
        let count = |sql: &str, args: &[&str]| -> StoreResult<i64> {
            Ok(conn.query_row(sql, rusqlite::params_from_iter(args), |row| row.get(0))?)
        };
        Ok(OverviewStats {
            devices_total: count("SELECT COUNT(*) FROM devices", &[])?,
            devices_online: count("SELECT COUNT(*) FROM devices WHERE status = 'online'", &[])?,
            employees_total: count("SELECT COUNT(*) FROM employees", &[])?,
            punches_today: count(
                "SELECT COUNT(*) FROM attendance_records \
                 WHERE substr(timestamp, 1, 10) = ?1",
                &[today],
            )?,
            punches_this_month: count(
                "SELECT COUNT(*) FROM attendance_records \
                 WHERE substr(timestamp, 1, 7) = ?1",
                &[month],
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
            "SELECT device_ip, device_port, user_id_on_device, name, privilege, updated_at \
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
                    updated_at: row.get("updated_at")?,
                })
            },
        )?;
        Ok((rows.collect::<Result<Vec<_>, _>>()?, total))
    }

    /// Monthly summary between normalized `from`/`to` timestamp bounds
    /// (inclusive): one row per employee per device with punch count,
    /// distinct days present and first/last punch of the month.
    pub fn monthly_summary(&self, from: &str, to: &str) -> StoreResult<Vec<MonthlySummaryRow>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT a.device_ip, a.device_port, a.user_id_on_device, \
                    e.name AS user_name, COUNT(*) AS punch_count, \
                    COUNT(DISTINCT substr(a.timestamp, 1, 10)) AS days_present, \
                    MIN(a.timestamp) AS first_punch, \
                    MAX(a.timestamp) AS last_punch \
             FROM attendance_records a \
             LEFT JOIN employees e \
               ON e.device_ip = a.device_ip AND e.device_port = a.device_port \
              AND e.user_id_on_device = a.user_id_on_device \
             WHERE a.timestamp >= ?1 AND a.timestamp <= ?2 \
             GROUP BY a.device_ip, a.device_port, a.user_id_on_device \
             ORDER BY e.name COLLATE NOCASE, a.user_id_on_device, a.device_ip",
        )?;
        let rows = stmt.query_map(params![from, to], |row| {
            Ok(MonthlySummaryRow {
                device_ip: row.get("device_ip")?,
                device_port: row.get::<_, i64>("device_port")? as u16,
                user_id_on_device: row.get("user_id_on_device")?,
                user_name: row.get("user_name")?,
                punch_count: row.get("punch_count")?,
                days_present: row.get("days_present")?,
                first_punch: row.get("first_punch")?,
                last_punch: row.get("last_punch")?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}
