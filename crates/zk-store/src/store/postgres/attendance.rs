//! Persisted attendance records (PostgreSQL), deduplicated by the
//! UNIQUE constraint via `ON CONFLICT DO NOTHING`.

use std::collections::HashMap;

use super::PgStore;
use crate::error::StoreResult;
use crate::model::{AttendanceFilter, AttendanceInsert, StoredAttendance};
use crate::now_utc;
use crate::store::{like_pattern, DailyPunches};

impl PgStore {
    pub fn insert_attendance(
        &self,
        records: &[AttendanceInsert],
        actor: &str,
    ) -> StoreResult<usize> {
        let mut client = self.client()?;
        let mut tx = client.transaction()?;
        let now = now_utc();
        let stmt = tx.prepare(
            "INSERT INTO attendance_records \
             (device_ip, device_port, user_id_on_device, timestamp, status, punch, source, \
              created_at, modified_at, created_by, modified_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, $9, $9) \
             ON CONFLICT (device_ip, device_port, user_id_on_device, timestamp, status, punch) \
             DO NOTHING",
        )?;
        let mut inserted = 0usize;
        for record in records {
            inserted += tx.execute(
                &stmt,
                &[
                    &record.device_ip,
                    &i32::from(record.device_port),
                    &record.user_id_on_device,
                    &record.timestamp,
                    &i32::from(record.status),
                    &i32::from(record.punch),
                    &record.source,
                    &now,
                    &actor,
                ],
            )? as usize;
        }
        tx.commit()?;
        Ok(inserted)
    }

    pub fn list_attendance(
        &self,
        filter: &AttendanceFilter,
    ) -> StoreResult<(Vec<StoredAttendance>, i64)> {
        let mut client = self.client()?;
        let pattern = filter.search.as_deref().map(like_pattern);
        let mut conditions: Vec<String> = Vec::new();
        let mut params: Vec<&(dyn postgres::types::ToSql + Sync)> = Vec::new();
        if let Some(ref from) = filter.from {
            params.push(from);
            conditions.push(format!("a.timestamp >= ${}", params.len()));
        }
        if let Some(ref to) = filter.to {
            params.push(to);
            conditions.push(format!("a.timestamp <= ${}", params.len()));
        }
        if let Some(ref device_ip) = filter.device_ip {
            params.push(device_ip);
            conditions.push(format!("a.device_ip = ${}", params.len()));
        }
        if let Some(ref user_id) = filter.user_id_on_device {
            params.push(user_id);
            conditions.push(format!("a.user_id_on_device = ${}", params.len()));
        }
        if let Some(ref pat) = pattern {
            params.push(pat);
            let idx = params.len();
            // ILIKE = case-insensitive LIKE (matches SQLite backend).
            conditions.push(format!(
                "(a.user_id_on_device ILIKE ${idx} ESCAPE '\\' \
                  OR e.name ILIKE ${idx} ESCAPE '\\' \
                  OR en.name ILIKE ${idx} ESCAPE '\\')"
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
                     LEFT JOIN (SELECT DISTINCT ON (user_id_on_device) user_id_on_device, name \
                                FROM employees WHERE name <> '' \
                                ORDER BY user_id_on_device, modified_at DESC) en \
                       ON en.user_id_on_device = a.user_id_on_device \
                     {where_clause}"
                )
            } else {
                format!("SELECT COUNT(*) FROM attendance_records a {where_clause}")
            };
            client.query_one(&count_sql, &params)?.get(0)
        };
        let limit = i64::from(filter.limit);
        let offset = i64::from(filter.offset);
        params.push(&limit);
        let limit_idx = params.len();
        params.push(&offset);
        let offset_idx = params.len();
        let select_sql = if has_search {
            format!(
                "SELECT a.device_ip, a.device_port, a.user_id_on_device, \
                        COALESCE(NULLIF(e.name, ''), en.name) AS user_name, \
                        a.timestamp, a.status, a.punch, \
                        a.source, a.created_at, a.modified_at, a.created_by, a.modified_by \
                 FROM attendance_records a \
                 LEFT JOIN employees e \
                   ON e.device_ip = a.device_ip AND e.device_port = a.device_port \
                  AND e.user_id_on_device = a.user_id_on_device \
                 LEFT JOIN (SELECT DISTINCT ON (user_id_on_device) user_id_on_device, name \
                            FROM employees WHERE name <> '' \
                            ORDER BY user_id_on_device, modified_at DESC) en \
                   ON en.user_id_on_device = a.user_id_on_device \
                 {where_clause} \
                 ORDER BY a.timestamp DESC, a.id DESC LIMIT ${limit_idx} OFFSET ${offset_idx}"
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
                     LIMIT ${limit_idx} OFFSET ${offset_idx} \
                 ) \
                 SELECT a.device_ip, a.device_port, a.user_id_on_device, \
                        COALESCE(NULLIF(e.name, ''), ( \
                            SELECT e2.name FROM employees e2 \
                            WHERE e2.user_id_on_device = a.user_id_on_device \
                              AND e2.name <> '' \
                            ORDER BY e2.modified_at DESC LIMIT 1 \
                        )) AS user_name, \
                        a.timestamp, a.status, a.punch, \
                        a.source, a.created_at, a.modified_at, a.created_by, a.modified_by \
                 FROM paged a \
                 LEFT JOIN employees e \
                   ON e.device_ip = a.device_ip AND e.device_port = a.device_port \
                  AND e.user_id_on_device = a.user_id_on_device \
                 ORDER BY a.timestamp DESC, a.id DESC"
            )
        };
        let rows = client
            .query(&select_sql, &params)?
            .iter()
            .map(|row| StoredAttendance {
                device_ip: row.get("device_ip"),
                device_port: row.get::<_, i32>("device_port") as u16,
                user_id_on_device: row.get("user_id_on_device"),
                user_name: row.get("user_name"),
                timestamp: row.get("timestamp"),
                status: row.get::<_, i32>("status") as u8,
                punch: row.get::<_, i32>("punch") as u8,
                source: row.get("source"),
                created_at: row.get("created_at"),
                modified_at: row.get("modified_at"),
                created_by: row.get("created_by"),
                modified_by: row.get("modified_by"),
            })
            .collect();
        Ok((rows, total))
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
        let mut client = self.client()?;
        let mut names: HashMap<String, String> = HashMap::new();
        for row in client.query(
            "SELECT user_id_on_device, name FROM employees \
             WHERE name <> '' ORDER BY modified_at DESC",
            &[],
        )? {
            let uid: String = row.get(0);
            let name: String = row.get(1);
            names.entry(uid).or_insert(name);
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
        let mut conditions: Vec<String> = vec!["timestamp >= $1".into(), "timestamp <= $2".into()];
        let mut params: Vec<&(dyn postgres::types::ToSql + Sync)> = vec![&from, &to];
        if let Some(ref ip) = device_ip {
            params.push(ip);
            conditions.push(format!("device_ip = ${}", params.len()));
        }
        if let Some(ref uid) = user_id {
            params.push(uid);
            conditions.push(format!("user_id_on_device = ${}", params.len()));
        }
        if let Some(ref pat) = pattern {
            params.push(pat);
            let pat_idx = params.len();
            if matched_ids.is_empty() {
                conditions.push(format!("user_id_on_device ILIKE ${pat_idx} ESCAPE '\\'"));
            } else {
                params.push(&matched_ids);
                let ids_idx = params.len();
                conditions.push(format!(
                    "(user_id_on_device ILIKE ${pat_idx} ESCAPE '\\' \
                      OR user_id_on_device = ANY(${ids_idx}))"
                ));
            }
        }
        let sql = format!(
            "SELECT user_id_on_device, timestamp FROM attendance_records WHERE {}",
            conditions.join(" AND ")
        );
        let punches = client
            .query(&sql, &params)?
            .into_iter()
            .map(|row| (row.get(0), row.get(1)))
            .collect();
        Ok((punches, names))
    }

    pub fn attendance_count(&self) -> StoreResult<i64> {
        let mut client = self.client()?;
        Ok(client
            .query_one("SELECT COUNT(*) FROM attendance_records", &[])?
            .get::<_, i64>(0))
    }
}
