//! Persisted attendance records (PostgreSQL), deduplicated by the
//! UNIQUE constraint via `ON CONFLICT DO NOTHING`.

use super::PgStore;
use crate::error::StoreResult;
use crate::model::{AttendanceFilter, AttendanceInsert, StoredAttendance};
use crate::now_utc;
use crate::store::like_pattern;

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
        // ILIKE = case-insensitive LIKE (SQLite's LIKE is ASCII
        // case-insensitive, so this matches the other backend).
        const WHERE_CLAUSE: &str = "WHERE ($1::text IS NULL OR a.timestamp >= $1) \
             AND ($2::text IS NULL OR a.timestamp <= $2) \
             AND ($3::text IS NULL OR a.device_ip = $3) \
             AND ($4::text IS NULL OR a.user_id_on_device = $4) \
             AND ($5::text IS NULL OR a.user_id_on_device ILIKE $5 ESCAPE '\\' \
                  OR e.name ILIKE $5 ESCAPE '\\' \
                  OR EXISTS (SELECT 1 FROM employees e2 \
                             WHERE e2.user_id_on_device = a.user_id_on_device \
                               AND e2.name ILIKE $5 ESCAPE '\\'))";
        let pattern = filter.search.as_deref().map(like_pattern);
        let total: i64 = client
            .query_one(
                &format!(
                    "SELECT COUNT(*) FROM attendance_records a \
                     LEFT JOIN employees e \
                       ON e.device_ip = a.device_ip AND e.device_port = a.device_port \
                      AND e.user_id_on_device = a.user_id_on_device \
                     {WHERE_CLAUSE}"
                ),
                &[
                    &filter.from,
                    &filter.to,
                    &filter.device_ip,
                    &filter.user_id_on_device,
                    &pattern,
                ],
            )?
            .get(0);
        let rows = client
            .query(
                &format!(
                    "SELECT a.device_ip, a.device_port, a.user_id_on_device, \
                            COALESCE(NULLIF(e.name, ''), \
                                     (SELECT e2.name FROM employees e2 \
                                      WHERE e2.user_id_on_device = a.user_id_on_device \
                                        AND e2.name <> '' LIMIT 1)) AS user_name, \
                            a.timestamp, a.status, a.punch, \
                            a.source, a.created_at, a.modified_at, a.created_by, a.modified_by \
                     FROM attendance_records a \
                     LEFT JOIN employees e \
                       ON e.device_ip = a.device_ip AND e.device_port = a.device_port \
                      AND e.user_id_on_device = a.user_id_on_device \
                     {WHERE_CLAUSE} \
                     ORDER BY a.timestamp DESC, a.id DESC LIMIT $6 OFFSET $7"
                ),
                &[
                    &filter.from,
                    &filter.to,
                    &filter.device_ip,
                    &filter.user_id_on_device,
                    &pattern,
                    &i64::from(filter.limit),
                    &i64::from(filter.offset),
                ],
            )?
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

    pub fn attendance_count(&self) -> StoreResult<i64> {
        let mut client = self.client()?;
        Ok(client
            .query_one("SELECT COUNT(*) FROM attendance_records", &[])?
            .get::<_, i64>(0))
    }
}
