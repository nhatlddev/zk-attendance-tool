//! Persisted attendance records, deduplicated by the table's UNIQUE
//! constraint so re-downloading a device history is idempotent.

use rusqlite::params;

use super::like_pattern;
use super::sqlite::SqliteStore;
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
        // Fixed-shape WHERE with nullable parameters: one prepared
        // statement covers every filter combination.
        const WHERE_CLAUSE: &str = "WHERE (?1 IS NULL OR a.timestamp >= ?1) \
             AND (?2 IS NULL OR a.timestamp <= ?2) \
             AND (?3 IS NULL OR a.device_ip = ?3) \
             AND (?4 IS NULL OR a.user_id_on_device = ?4) \
             AND (?5 IS NULL OR a.user_id_on_device LIKE ?5 ESCAPE '\\' \
                  OR e.name LIKE ?5 ESCAPE '\\' \
                  OR EXISTS (SELECT 1 FROM employees e2 \
                             WHERE e2.user_id_on_device = a.user_id_on_device \
                               AND e2.name LIKE ?5 ESCAPE '\\'))";
        let pattern = filter.search.as_deref().map(like_pattern);
        let total: i64 = conn.query_row(
            &format!(
                "SELECT COUNT(*) FROM attendance_records a \
                 LEFT JOIN employees e \
                   ON e.device_ip = a.device_ip AND e.device_port = a.device_port \
                  AND e.user_id_on_device = a.user_id_on_device \
                 {WHERE_CLAUSE}"
            ),
            params![
                filter.from,
                filter.to,
                filter.device_ip,
                filter.user_id_on_device,
                pattern
            ],
            |row| row.get(0),
        )?;
        let mut stmt = conn.prepare(&format!(
            "SELECT a.device_ip, a.device_port, a.user_id_on_device, \
                    COALESCE(NULLIF(e.name, ''), \
                             (SELECT e2.name FROM employees e2 \
                              WHERE e2.user_id_on_device = a.user_id_on_device \
                                AND e2.name <> '' LIMIT 1)) AS user_name, \
                    a.timestamp, a.status, a.punch, a.source, a.created_at, a.modified_at, \
                    a.created_by, a.modified_by \
             FROM attendance_records a \
             LEFT JOIN employees e \
               ON e.device_ip = a.device_ip AND e.device_port = a.device_port \
              AND e.user_id_on_device = a.user_id_on_device \
             {WHERE_CLAUSE} \
             ORDER BY a.timestamp DESC, a.id DESC LIMIT ?6 OFFSET ?7"
        ))?;
        let rows = stmt.query_map(
            params![
                filter.from,
                filter.to,
                filter.device_ip,
                filter.user_id_on_device,
                pattern,
                i64::from(filter.limit),
                i64::from(filter.offset),
            ],
            |row| {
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
            },
        )?;
        Ok((rows.collect::<Result<Vec<_>, _>>()?, total))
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
