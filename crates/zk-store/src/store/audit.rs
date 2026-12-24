//! Append-only audit log: who did what, when. Callers must never put
//! secrets (passwords, tokens, keys) in `detail`.

use rusqlite::params;

use super::sqlite::SqliteStore;
use crate::error::StoreResult;
use crate::model::AuditEntry;
use crate::now_utc;

impl SqliteStore {
    /// Append one entry. `actor` is a username, `api-key:<name>`,
    /// `legacy-token`, `anonymous` or `system`.
    pub fn audit(&self, actor: &str, action: &str, detail: &str) -> StoreResult<()> {
        let conn = self.lock()?;
        let now = now_utc();
        conn.execute(
            "INSERT INTO audit_log (ts, actor, action, detail, \
                                    created_at, modified_at, created_by, modified_by) \
             VALUES (?1, ?2, ?3, ?4, ?1, ?1, ?2, ?2)",
            params![now, actor, action, detail],
        )?;
        Ok(())
    }

    /// Newest entries first, paged. Returns `(page, total)`.
    pub fn list_audit(&self, limit: u32, offset: u32) -> StoreResult<(Vec<AuditEntry>, i64)> {
        let conn = self.lock()?;
        let total: i64 = conn.query_row("SELECT COUNT(*) FROM audit_log", [], |row| row.get(0))?;
        let mut stmt = conn.prepare(
            "SELECT id, ts, actor, action, detail, \
                    created_at, modified_at, created_by, modified_by FROM audit_log \
             ORDER BY id DESC LIMIT ?1 OFFSET ?2",
        )?;
        let rows = stmt.query_map(params![i64::from(limit), i64::from(offset)], |row| {
            Ok(AuditEntry {
                id: row.get("id")?,
                ts: row.get("ts")?,
                actor: row.get("actor")?,
                action: row.get("action")?,
                detail: row.get("detail")?,
                created_at: row.get("created_at")?,
                modified_at: row.get("modified_at")?,
                created_by: row.get("created_by")?,
                modified_by: row.get("modified_by")?,
            })
        })?;
        Ok((rows.collect::<Result<Vec<_>, _>>()?, total))
    }
}
