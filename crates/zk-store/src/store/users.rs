//! Accounts, sessions and API keys.

use rusqlite::{params, OptionalExtension, Row};

use super::sqlite::SqliteStore;
use crate::error::{conflict_or, StoreResult};
use crate::model::{ApiKeyRecord, Role, Session, User};
use crate::now_utc;

fn user_from_row(row: &Row<'_>) -> rusqlite::Result<User> {
    let role_raw: String = row.get("role")?;
    Ok(User {
        id: row.get("id")?,
        username: row.get("username")?,
        password_hash: row.get("password_hash")?,
        // The CHECK constraint guarantees a known role; fall back to the
        // least-privileged one rather than failing the whole query.
        role: Role::parse(&role_raw).unwrap_or(Role::Viewer),
        created_at: row.get("created_at")?,
        modified_at: row.get("modified_at")?,
        created_by: row.get("created_by")?,
        modified_by: row.get("modified_by")?,
        disabled: row.get::<_, i64>("disabled")? != 0,
    })
}

fn api_key_from_row(row: &Row<'_>) -> rusqlite::Result<ApiKeyRecord> {
    let role_raw: String = row.get("role")?;
    Ok(ApiKeyRecord {
        id: row.get("id")?,
        name: row.get("name")?,
        key_hash: row.get("key_hash")?,
        role: Role::parse(&role_raw).unwrap_or(Role::Viewer),
        created_at: row.get("created_at")?,
        modified_at: row.get("modified_at")?,
        created_by: row.get("created_by")?,
        modified_by: row.get("modified_by")?,
        last_used_at: row.get("last_used_at")?,
        revoked: row.get::<_, i64>("revoked")? != 0,
    })
}

const USER_COLUMNS: &str =
    "id, username, password_hash, role, created_at, modified_at, created_by, modified_by, disabled";
const API_KEY_COLUMNS: &str = "id, name, key_hash, role, created_at, modified_at, created_by, \
    modified_by, last_used_at, revoked";

impl SqliteStore {
    // ---- users ----

    /// Number of accounts; zero means first-run setup is still pending.
    pub fn user_count(&self) -> StoreResult<i64> {
        let conn = self.lock()?;
        Ok(conn.query_row("SELECT COUNT(*) FROM users", [], |row| row.get(0))?)
    }

    /// Create an account. `password_hash` must already be an Argon2 PHC
    /// string; the store never sees plaintext passwords.
    pub fn create_user(
        &self,
        username: &str,
        password_hash: &str,
        role: Role,
        actor: &str,
    ) -> StoreResult<User> {
        let conn = self.lock()?;
        let now = now_utc();
        conn.execute(
            "INSERT INTO users (username, password_hash, role, created_at, modified_at, \
                                created_by, modified_by) \
             VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?5)",
            params![username, password_hash, role.as_str(), now, actor],
        )
        .map_err(|err| conflict_or(err, &format!("username '{username}'")))?;
        let id = conn.last_insert_rowid();
        drop(conn);
        // Just inserted, so it must exist.
        Ok(self
            .user_by_id(id)?
            .expect("newly inserted user must be readable"))
    }

    pub fn user_by_id(&self, id: i64) -> StoreResult<Option<User>> {
        let conn = self.lock()?;
        Ok(conn
            .query_row(
                &format!("SELECT {USER_COLUMNS} FROM users WHERE id = ?1"),
                params![id],
                user_from_row,
            )
            .optional()?)
    }

    pub fn user_by_username(&self, username: &str) -> StoreResult<Option<User>> {
        let conn = self.lock()?;
        Ok(conn
            .query_row(
                &format!("SELECT {USER_COLUMNS} FROM users WHERE username = ?1"),
                params![username],
                user_from_row,
            )
            .optional()?)
    }

    /// All accounts, oldest first. Password hashes are not serialized.
    pub fn list_users(&self) -> StoreResult<Vec<User>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&format!("SELECT {USER_COLUMNS} FROM users ORDER BY id"))?;
        let rows = stmt.query_map([], user_from_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Delete an account (its sessions cascade). Returns whether a row
    /// was removed.
    pub fn delete_user(&self, id: i64) -> StoreResult<bool> {
        let conn = self.lock()?;
        Ok(conn.execute("DELETE FROM users WHERE id = ?1", params![id])? > 0)
    }

    // ---- sessions ----

    /// Persist a session. `token_hash` is the SHA-256 hex of the bearer
    /// token; `expires_at` uses the [`crate::now_utc`] format.
    pub fn create_session(
        &self,
        token_hash: &str,
        user_id: i64,
        expires_at: &str,
        actor: &str,
    ) -> StoreResult<()> {
        let conn = self.lock()?;
        let now = now_utc();
        conn.execute(
            "INSERT INTO sessions (token_hash, user_id, expires_at, created_at, modified_at, \
                                   created_by, modified_by) \
             VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?5)",
            params![token_hash, user_id, expires_at, now, actor],
        )?;
        Ok(())
    }

    /// Look up a session by token hash, joined with its (enabled) user.
    /// Expiry is checked by the caller against the current time so the
    /// rule lives in one place in the auth layer.
    pub fn session_user(&self, token_hash: &str) -> StoreResult<Option<(Session, User)>> {
        let conn = self.lock()?;
        Ok(conn
            .query_row(
                "SELECT s.token_hash, s.user_id, s.expires_at, s.created_at, s.modified_at, \
                        s.created_by, s.modified_by, \
                        u.id, u.username, u.password_hash, u.role, u.created_at AS user_created_at, \
                        u.modified_at AS user_modified_at, u.created_by AS user_created_by, \
                        u.modified_by AS user_modified_by, u.disabled \
                 FROM sessions s JOIN users u ON u.id = s.user_id \
                 WHERE s.token_hash = ?1 AND u.disabled = 0",
                params![token_hash],
                |row| {
                    let role_raw: String = row.get("role")?;
                    Ok((
                        Session {
                            token_hash: row.get("token_hash")?,
                            user_id: row.get("user_id")?,
                            expires_at: row.get("expires_at")?,
                            created_at: row.get("created_at")?,
                            modified_at: row.get("modified_at")?,
                            created_by: row.get("created_by")?,
                            modified_by: row.get("modified_by")?,
                        },
                        User {
                            id: row.get("id")?,
                            username: row.get("username")?,
                            password_hash: row.get("password_hash")?,
                            role: Role::parse(&role_raw).unwrap_or(Role::Viewer),
                            created_at: row.get("user_created_at")?,
                            modified_at: row.get("user_modified_at")?,
                            created_by: row.get("user_created_by")?,
                            modified_by: row.get("user_modified_by")?,
                            disabled: row.get::<_, i64>("disabled")? != 0,
                        },
                    ))
                },
            )
            .optional()?)
    }

    /// Invalidate one session (logout). Returns whether it existed.
    pub fn delete_session(&self, token_hash: &str) -> StoreResult<bool> {
        let conn = self.lock()?;
        Ok(conn.execute(
            "DELETE FROM sessions WHERE token_hash = ?1",
            params![token_hash],
        )? > 0)
    }

    /// Drop every session that expired before `now` (housekeeping).
    pub fn delete_expired_sessions(&self, now: &str) -> StoreResult<usize> {
        let conn = self.lock()?;
        Ok(conn.execute("DELETE FROM sessions WHERE expires_at <= ?1", params![now])?)
    }

    // ---- API keys ----

    /// Create an API key row from the SHA-256 hash of the plaintext key.
    pub fn create_api_key(
        &self,
        name: &str,
        key_hash: &str,
        role: Role,
        actor: &str,
    ) -> StoreResult<ApiKeyRecord> {
        let conn = self.lock()?;
        let now = now_utc();
        conn.execute(
            "INSERT INTO api_keys (name, key_hash, role, created_at, modified_at, \
                                   created_by, modified_by) \
             VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?5)",
            params![name, key_hash, role.as_str(), now, actor],
        )
        .map_err(|err| conflict_or(err, "api key"))?;
        let id = conn.last_insert_rowid();
        drop(conn);
        Ok(self
            .api_key_by_id(id)?
            .expect("newly inserted api key must be readable"))
    }

    pub fn api_key_by_id(&self, id: i64) -> StoreResult<Option<ApiKeyRecord>> {
        let conn = self.lock()?;
        Ok(conn
            .query_row(
                &format!("SELECT {API_KEY_COLUMNS} FROM api_keys WHERE id = ?1"),
                params![id],
                api_key_from_row,
            )
            .optional()?)
    }

    /// Look up a non-revoked API key by its hash (authentication path).
    pub fn api_key_by_hash(&self, key_hash: &str) -> StoreResult<Option<ApiKeyRecord>> {
        let conn = self.lock()?;
        Ok(conn
            .query_row(
                &format!(
                    "SELECT {API_KEY_COLUMNS} FROM api_keys WHERE key_hash = ?1 AND revoked = 0"
                ),
                params![key_hash],
                api_key_from_row,
            )
            .optional()?)
    }

    pub fn list_api_keys(&self) -> StoreResult<Vec<ApiKeyRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(&format!(
            "SELECT {API_KEY_COLUMNS} FROM api_keys ORDER BY id"
        ))?;
        let rows = stmt.query_map([], api_key_from_row)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Record a successful authentication with this key.
    pub fn touch_api_key(&self, id: i64, actor: &str) -> StoreResult<()> {
        let conn = self.lock()?;
        let now = now_utc();
        conn.execute(
            "UPDATE api_keys SET last_used_at = ?1, modified_at = ?1, modified_by = ?3 \
             WHERE id = ?2",
            params![now, id, actor],
        )?;
        Ok(())
    }

    /// Revoke a key (kept for audit history). Returns whether a live
    /// key was revoked.
    pub fn revoke_api_key(&self, id: i64, actor: &str) -> StoreResult<bool> {
        let conn = self.lock()?;
        Ok(conn.execute(
            "UPDATE api_keys SET revoked = 1, modified_at = ?2, modified_by = ?3 \
             WHERE id = ?1 AND revoked = 0",
            params![id, now_utc(), actor],
        )? > 0)
    }
}
