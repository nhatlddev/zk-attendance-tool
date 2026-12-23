//! Append-only audit log (PostgreSQL).

use super::PgStore;
use crate::error::StoreResult;
use crate::model::AuditEntry;
use crate::now_utc;

impl PgStore {
    pub fn audit(&self, actor: &str, action: &str, detail: &str) -> StoreResult<()> {
        let mut client = self.client()?;
        client.execute(
            "INSERT INTO audit_log (ts, actor, action, detail) VALUES ($1, $2, $3, $4)",
            &[&now_utc(), &actor, &action, &detail],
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
                "SELECT id, ts, actor, action, detail FROM audit_log \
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
            })
            .collect();
        Ok((entries, total))
    }
}
