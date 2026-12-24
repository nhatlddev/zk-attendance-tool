//! Append-only audit log (PostgreSQL).

use super::PgStore;
use crate::error::StoreResult;
use crate::model::AuditEntry;
use crate::now_utc;

impl PgStore {
    pub fn audit(&self, actor: &str, action: &str, detail: &str) -> StoreResult<()> {
        let mut client = self.client()?;
        let now = now_utc();
        client.execute(
            "INSERT INTO audit_log (ts, actor, action, detail, \
                                    created_at, modified_at, created_by, modified_by) \
             VALUES ($1, $2, $3, $4, $1, $1, $2, $2)",
            &[&now, &actor, &action, &detail],
        )?;
        Ok(())
    }

    pub fn list_audit(&self, limit: u32, offset: u32) -> StoreResult<(Vec<AuditEntry>, i64)> {
        let mut client = self.client()?;
        let total: i64 = client
            .query_one("SELECT COUNT(*) FROM audit_log", &[])?
            .get(0);
        let entries = client
            .query(
                "SELECT id, ts, actor, action, detail, \
                        created_at, modified_at, created_by, modified_by FROM audit_log \
                 ORDER BY id DESC LIMIT $1 OFFSET $2",
                &[&i64::from(limit), &i64::from(offset)],
            )?
            .iter()
            .map(|row| AuditEntry {
                id: row.get("id"),
                ts: row.get("ts"),
                actor: row.get("actor"),
                action: row.get("action"),
                detail: row.get("detail"),
                created_at: row.get("created_at"),
                modified_at: row.get("modified_at"),
                created_by: row.get("created_by"),
                modified_by: row.get("modified_by"),
            })
            .collect();
        Ok((entries, total))
    }
}
