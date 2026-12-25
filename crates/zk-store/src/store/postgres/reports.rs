//! Dashboard/reporting queries (PostgreSQL). Timestamps are TEXT in
//! the same formats as SQLite, so prefix/substr logic is identical.

use super::PgStore;
use crate::error::StoreResult;
use crate::model::{assemble_monthly, Employee, MonthlyDayRow, MonthlySummaryRow, OverviewStats};
use crate::store::like_pattern;

impl PgStore {
    pub fn overview_stats(&self, today: &str, month: &str) -> StoreResult<OverviewStats> {
        let mut client = self.client()?;
        let today_from = format!("{today} 00:00:00");
        let today_to = format!("{today} 23:59:59");
        let month_from = format!("{month}-01 00:00:00");
        let month_to = format!("{month}-31 23:59:59");
        let dev_row = client.query_one(
            "SELECT COUNT(*) AS total, \
                    COUNT(*) FILTER (WHERE status = 'online') AS online \
             FROM devices",
            &[],
        )?;
        let employees_total: i64 = client
            .query_one(
                "SELECT COUNT(DISTINCT user_id_on_device) FROM employees",
                &[],
            )?
            .get(0);
        let punch_row = client.query_one(
            "SELECT COUNT(*) AS this_month, \
                    COUNT(*) FILTER (WHERE timestamp >= $3 AND timestamp <= $4) AS today \
             FROM attendance_records \
             WHERE timestamp >= $1 AND timestamp <= $2",
            &[&month_from, &month_to, &today_from, &today_to],
        )?;
        Ok(OverviewStats {
            devices_total: dev_row.get("total"),
            devices_online: dev_row.get("online"),
            employees_total,
            punches_today: punch_row.get("today"),
            punches_this_month: punch_row.get("this_month"),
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

    pub fn monthly_summary(
        &self,
        from: &str,
        to: &str,
        user_id: Option<&str>,
        search: Option<&str>,
    ) -> StoreResult<Vec<MonthlySummaryRow>> {
        let mut client = self.client()?;
        let pattern = search.map(like_pattern);
        let mut conditions: Vec<String> =
            vec!["a.timestamp >= $1".into(), "a.timestamp <= $2".into()];
        let mut params: Vec<&(dyn postgres::types::ToSql + Sync)> = vec![&from, &to];
        if let Some(ref uid) = user_id {
            params.push(uid);
            conditions.push(format!("a.user_id_on_device = ${}", params.len()));
        }
        if let Some(ref pat) = pattern {
            params.push(pat);
            let idx = params.len();
            conditions.push(format!(
                "(a.user_id_on_device ILIKE ${idx} ESCAPE '\\' \
                  OR en.name ILIKE ${idx} ESCAPE '\\')"
            ));
        }
        let where_clause = conditions.join(" AND ");
        let daily = client
            .query(
                &format!(
                    "SELECT a.user_id_on_device AS user_id, \
                            en.name AS user_name, \
                            substr(a.timestamp, 1, 10) AS date, \
                            MIN(a.timestamp) AS first_punch, \
                            MAX(a.timestamp) AS last_punch, \
                            COUNT(*) AS punch_count \
                     FROM attendance_records a \
                     LEFT JOIN (SELECT DISTINCT ON (user_id_on_device) user_id_on_device, name \
                                FROM employees WHERE name <> '' \
                                ORDER BY user_id_on_device, modified_at DESC) en \
                       ON en.user_id_on_device = a.user_id_on_device \
                     WHERE {where_clause} \
                     GROUP BY a.user_id_on_device, en.name, substr(a.timestamp, 1, 10) \
                     ORDER BY a.user_id_on_device, date"
                ),
                &params,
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
