//! Persisted attendance records, deduplicated by the table's UNIQUE
//! constraint so re-downloading a device history is idempotent.

use std::collections::HashMap;

use rusqlite::params;

use super::sqlite::SqliteStore;
use super::{like_pattern, DailyPunches};
use crate::error::StoreResult;
use crate::model::{AttendanceFilter, AttendanceInsert, StoredAttendance};
use crate::now_utc;

impl SqliteStore {
    /// Insert a batch of records in one transaction, skipping rows that
    /// already exist. Returns how many rows were actually inserted.
    pub fn insert_attendance(
        &self,
        records: &[AttendanceInsert],
        actor: &str,
    ) -> StoreResult<usize> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        let now = now_utc();
        let mut inserted = 0usize;
        {
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO attendance_records \
                 (device_ip, device_port, user_id_on_device, timestamp, status, punch, source, \
                  created_at, modified_at, created_by, modified_by) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?9)",
            )?;
            for record in records {
                inserted += stmt.execute(params![
                    record.device_ip,
                    i64::from(record.device_port),
                    record.user_id_on_device,
                    record.timestamp,
                    i64::from(record.status),
                    i64::from(record.punch),
                    record.source,
                    now,
                    actor,
                ])?;
            }
        }
        tx.commit()?;
        Ok(inserted)
    }

    /// Query stored records, newest first, with the employee name joined
    /// in when known. Returns `(page, total_matching)`.
    pub fn list_attendance(
        &self,
        filter: &AttendanceFilter,
    ) -> StoreResult<(Vec<StoredAttendance>, i64)> {
        let conn = self.lock()?;
        let pattern = filter.search.as_deref().map(like_pattern);
        let mut conditions: Vec<String> = Vec::new();
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(ref from) = filter.from {
            args.push(from.clone().into());
            conditions.push(format!("a.timestamp >= ?{}", args.len()));
        }
        if let Some(ref to) = filter.to {
            args.push(to.clone().into());
            conditions.push(format!("a.timestamp <= ?{}", args.len()));
        }
        if let Some(ref device_ip) = filter.device_ip {
            args.push(device_ip.clone().into());
            conditions.push(format!("a.device_ip = ?{}", args.len()));
        }
        if let Some(ref user_id) = filter.user_id_on_device {
            args.push(user_id.clone().into());
            conditions.push(format!("a.user_id_on_device = ?{}", args.len()));
        }
        if let Some(ref pat) = pattern {
            args.push(pat.clone().into());
            let idx = args.len();
            conditions.push(format!(
                "(a.user_id_on_device LIKE ?{idx} ESCAPE '\\' \
                  OR e.name LIKE ?{idx} ESCAPE '\\' \
                  OR en.name LIKE ?{idx} ESCAPE '\\')"
            ));
        }
        let where_clause = if conditions.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", conditions.join(" AND "))
        };
        let has_search = pattern.is_some();
        let total: i64 = if filter.skip_total {
            0
        } else {
            let count_sql = if has_search {
                format!(
                    "SELECT COUNT(*) FROM attendance_records a \
                     LEFT JOIN employees e \
                       ON e.device_ip = a.device_ip AND e.device_port = a.device_port \
                      AND e.user_id_on_device = a.user_id_on_device \
                     LEFT JOIN (SELECT user_id_on_device, MIN(name) AS name \
                                FROM employees WHERE name <> '' \
                                GROUP BY user_id_on_device) en \
                       ON en.user_id_on_device = a.user_id_on_device \
                     {where_clause}"
                )
            } else {
                format!("SELECT COUNT(*) FROM attendance_records a {where_clause}")
            };
            conn.query_row(&count_sql, rusqlite::params_from_iter(args.iter()), |row| {
                row.get(0)
            })?
        };
        args.push(i64::from(filter.limit).into());
        let limit_idx = args.len();
        args.push(i64::from(filter.offset).into());
        let offset_idx = args.len();
        let select_sql = if has_search {
            format!(
                "SELECT a.device_ip, a.device_port, a.user_id_on_device, \
                        COALESCE(NULLIF(e.name, ''), en.name) AS user_name, \
                        a.timestamp, a.status, a.punch, a.source, a.created_at, a.modified_at, \
                        a.created_by, a.modified_by \
                 FROM attendance_records a \
                 LEFT JOIN employees e \
                   ON e.device_ip = a.device_ip AND e.device_port = a.device_port \
                  AND e.user_id_on_device = a.user_id_on_device \
                 LEFT JOIN (SELECT user_id_on_device, MIN(name) AS name \
                            FROM employees WHERE name <> '' \
                            GROUP BY user_id_on_device) en \
                   ON en.user_id_on_device = a.user_id_on_device \
                 {where_clause} \
                 ORDER BY a.timestamp DESC, a.id DESC LIMIT ?{limit_idx} OFFSET ?{offset_idx}"
            )
        } else {
            format!(
                "WITH paged AS ( \
                     SELECT a.id, a.device_ip, a.device_port, a.user_id_on_device, \
                            a.timestamp, a.status, a.punch, a.source, \
                            a.created_at, a.modified_at, a.created_by, a.modified_by \
                     FROM attendance_records a \
                     {where_clause} \
                     ORDER BY a.timestamp DESC, a.id DESC \
                     LIMIT ?{limit_idx} OFFSET ?{offset_idx} \
                 ) \
                 SELECT a.device_ip, a.device_port, a.user_id_on_device, \
                        COALESCE(NULLIF(e.name, ''), ( \
                            SELECT e2.name FROM employees e2 \
                            WHERE e2.user_id_on_device = a.user_id_on_device \
                              AND e2.name <> '' \
                            ORDER BY e2.modified_at DESC LIMIT 1 \
                        )) AS user_name, \
                        a.timestamp, a.status, a.punch, a.source, a.created_at, a.modified_at, \
                        a.created_by, a.modified_by \
                 FROM paged a \
                 LEFT JOIN employees e \
                   ON e.device_ip = a.device_ip AND e.device_port = a.device_port \
                  AND e.user_id_on_device = a.user_id_on_device \
                 ORDER BY a.timestamp DESC, a.id DESC"
            )
        };
        let mut stmt = conn.prepare(&select_sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), |row| {
            Ok(StoredAttendance {
                device_ip: row.get("device_ip")?,
                device_port: row.get::<_, i64>("device_port")? as u16,
                user_id_on_device: row.get("user_id_on_device")?,
                user_name: row.get("user_name")?,
                timestamp: row.get("timestamp")?,
                status: row.get::<_, i64>("status")? as u8,
                punch: row.get::<_, i64>("punch")? as u8,
                source: row.get("source")?,
                created_at: row.get("created_at")?,
                modified_at: row.get("modified_at")?,
                created_by: row.get("created_by")?,
                modified_by: row.get("modified_by")?,
            })
        })?;
        Ok((rows.collect::<Result<Vec<_>, _>>()?, total))
    }

    /// Minimal projection for daily shift calculation: `(user_id, timestamp)`
    /// punches with ZERO joins/sorts plus the deduplicated employee name map.
    pub fn daily_punches(
        &self,
        from: &str,
        to: &str,
        device_ip: Option<&str>,
        user_id: Option<&str>,
        search: Option<&str>,
    ) -> StoreResult<DailyPunches> {
        let conn = self.lock()?;
        let mut names: HashMap<String, String> = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT user_id_on_device, name FROM employees \
                 WHERE name <> '' ORDER BY modified_at DESC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?;
            for pair in rows {
                let (uid, name) = pair?;
                names.entry(uid).or_insert(name);
            }
        }
        let pattern = search.map(like_pattern);
        let matched_ids: Vec<String> = search
            .map(|term| {
                let needle = term.to_lowercase();
                names
                    .iter()
                    .filter(|(_, name)| name.to_lowercase().contains(&needle))
                    .map(|(uid, _)| uid.clone())
                    .collect()
            })
            .unwrap_or_default();
        let mut conditions: Vec<String> = vec!["timestamp >= ?1".into(), "timestamp <= ?2".into()];
        let mut args: Vec<rusqlite::types::Value> =
            vec![from.to_string().into(), to.to_string().into()];
        if let Some(ip) = device_ip {
            args.push(ip.to_string().into());
            conditions.push(format!("device_ip = ?{}", args.len()));
        }
        if let Some(uid) = user_id {
            args.push(uid.to_string().into());
            conditions.push(format!("user_id_on_device = ?{}", args.len()));
        }
        if let Some(ref pat) = pattern {
            args.push(pat.clone().into());
            let pat_idx = args.len();
            if matched_ids.is_empty() {
                conditions.push(format!("user_id_on_device LIKE ?{pat_idx} ESCAPE '\\'"));
            } else {
                let placeholders: Vec<String> = matched_ids
                    .into_iter()
                    .map(|id| {
                        args.push(id.into());
                        format!("?{}", args.len())
                    })
                    .collect();
                conditions.push(format!(
                    "(user_id_on_device LIKE ?{pat_idx} ESCAPE '\\' \
                      OR user_id_on_device IN ({}))",
                    placeholders.join(", ")
                ));
            }
        }
        let sql = format!(
            "SELECT user_id_on_device, timestamp FROM attendance_records WHERE {}",
            conditions.join(" AND ")
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        Ok((rows.collect::<Result<Vec<_>, _>>()?, names))
    }

    /// Total stored attendance rows (diagnostics/tests).
    pub fn attendance_count(&self) -> StoreResult<i64> {
        let conn = self.lock()?;
        Ok(
            conn.query_row("SELECT COUNT(*) FROM attendance_records", [], |row| {
                row.get(0)
            })?,
        )
    }
}
