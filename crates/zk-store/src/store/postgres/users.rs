//! Accounts, sessions and API keys (PostgreSQL).

use postgres::Row;

use super::PgStore;
use crate::error::{pg_conflict_or, StoreResult};
use crate::model::{ApiKeyRecord, Role, Session, User};
use crate::now_utc;

fn user_from_row(row: &Row) -> User {
    let role_raw: String = row.get("role");
    User {
        id: row.get("id"),
        username: row.get("username"),
        password_hash: row.get("password_hash"),
        role: Role::parse(&role_raw).unwrap_or(Role::Viewer),
        created_at: row.get("created_at"),
        modified_at: row.get("modified_at"),
        created_by: row.get("created_by"),
        modified_by: row.get("modified_by"),
        disabled: row.get("disabled"),
    }
}

fn api_key_from_row(row: &Row) -> ApiKeyRecord {
    let role_raw: String = row.get("role");
    ApiKeyRecord {
        id: row.get("id"),
        name: row.get("name"),
        key_hash: row.get("key_hash"),
        role: Role::parse(&role_raw).unwrap_or(Role::Viewer),
        created_at: row.get("created_at"),
        modified_at: row.get("modified_at"),
        created_by: row.get("created_by"),
        modified_by: row.get("modified_by"),
        last_used_at: row.get("last_used_at"),
        revoked: row.get("revoked"),
    }
}

const USER_COLUMNS: &str =
    "id, username, password_hash, role, created_at, modified_at, created_by, modified_by, disabled";
const API_KEY_COLUMNS: &str = "id, name, key_hash, role, created_at, modified_at, created_by, \
    modified_by, last_used_at, revoked";

impl PgStore {
    pub fn user_count(&self) -> StoreResult<i64> {
        let mut client = self.client()?;
        Ok(client
            .query_one("SELECT COUNT(*) FROM users", &[])?
            .get::<_, i64>(0))
    }

    pub fn create_user(
        &self,
        username: &str,
        password_hash: &str,
        role: Role,
        actor: &str,
    ) -> StoreResult<User> {
        let mut client = self.client()?;
        let now = now_utc();
        let row = client
            .query_one(
                &format!(
                    "INSERT INTO users (username, password_hash, role, created_at, modified_at, \
                                        created_by, modified_by) \
                     VALUES ($1, $2, $3, $4, $4, $5, $5) RETURNING {USER_COLUMNS}"
                ),
                &[&username, &password_hash, &role.as_str(), &now, &actor],
            )
            .map_err(|err| pg_conflict_or(err, &format!("username '{username}'")))?;
        Ok(user_from_row(&row))
    }

    pub fn user_by_id(&self, id: i64) -> StoreResult<Option<User>> {
        let mut client = self.client()?;
        Ok(client
            .query_opt(
                &format!("SELECT {USER_COLUMNS} FROM users WHERE id = $1"),
                &[&id],
            )?
            .map(|row| user_from_row(&row)))
    }

    pub fn user_by_username(&self, username: &str) -> StoreResult<Option<User>> {
        let mut client = self.client()?;
        Ok(client
            .query_opt(
                &format!("SELECT {USER_COLUMNS} FROM users WHERE username = $1"),
                &[&username],
            )?
            .map(|row| user_from_row(&row)))
    }

    pub fn list_users(&self) -> StoreResult<Vec<User>> {
        let mut client = self.client()?;
        Ok(client
            .query(
                &format!("SELECT {USER_COLUMNS} FROM users ORDER BY id"),
                &[],
            )?
            .iter()
            .map(user_from_row)
            .collect())
    }

    pub fn delete_user(&self, id: i64) -> StoreResult<bool> {
        let mut client = self.client()?;
        Ok(client.execute("DELETE FROM users WHERE id = $1", &[&id])? > 0)
    }

    pub fn create_session(
        &self,
        token_hash: &str,
        user_id: i64,
        expires_at: &str,
        actor: &str,
    ) -> StoreResult<()> {
        let mut client = self.client()?;
        let now = now_utc();
        client.execute(
            "INSERT INTO sessions (token_hash, user_id, expires_at, created_at, modified_at, \
                                   created_by, modified_by) \
             VALUES ($1, $2, $3, $4, $4, $5, $5)",
            &[&token_hash, &user_id, &expires_at, &now, &actor],
        )?;
        Ok(())
    }

    pub fn session_user(&self, token_hash: &str) -> StoreResult<Option<(Session, User)>> {
        let mut client = self.client()?;
        Ok(client
            .query_opt(
                "SELECT s.token_hash, s.user_id, s.expires_at, s.created_at, s.modified_at, \
                        s.created_by, s.modified_by, \
                        u.id, u.username, u.password_hash, u.role, \
                        u.created_at AS user_created_at, u.modified_at AS user_modified_at, \
                        u.created_by AS user_created_by, u.modified_by AS user_modified_by, \
                        u.disabled \
                 FROM sessions s JOIN users u ON u.id = s.user_id \
                 WHERE s.token_hash = $1 AND u.disabled = FALSE",
                &[&token_hash],
            )?
            .map(|row| {
                let role_raw: String = row.get("role");
                (
                    Session {
                        token_hash: row.get("token_hash"),
                        user_id: row.get("user_id"),
                        expires_at: row.get("expires_at"),
                        created_at: row.get("created_at"),
                        modified_at: row.get("modified_at"),
                        created_by: row.get("created_by"),
                        modified_by: row.get("modified_by"),
                    },
                    User {
                        id: row.get("id"),
                        username: row.get("username"),
                        password_hash: row.get("password_hash"),
                        role: Role::parse(&role_raw).unwrap_or(Role::Viewer),
                        created_at: row.get("user_created_at"),
                        modified_at: row.get("user_modified_at"),
                        created_by: row.get("user_created_by"),
                        modified_by: row.get("user_modified_by"),
                        disabled: row.get("disabled"),
                    },
                )
            }))
    }

    pub fn delete_session(&self, token_hash: &str) -> StoreResult<bool> {
        let mut client = self.client()?;
        Ok(client.execute("DELETE FROM sessions WHERE token_hash = $1", &[&token_hash])? > 0)
    }

    pub fn delete_expired_sessions(&self, now: &str) -> StoreResult<usize> {
        let mut client = self.client()?;
        Ok(client.execute("DELETE FROM sessions WHERE expires_at <= $1", &[&now])? as usize)
    }

    pub fn create_api_key(
        &self,
        name: &str,
        key_hash: &str,
        role: Role,
        actor: &str,
    ) -> StoreResult<ApiKeyRecord> {
        let mut client = self.client()?;
        let now = now_utc();
        let row = client
            .query_one(
                &format!(
                    "INSERT INTO api_keys (name, key_hash, role, created_at, modified_at, \
                                           created_by, modified_by) \
                     VALUES ($1, $2, $3, $4, $4, $5, $5) RETURNING {API_KEY_COLUMNS}"
                ),
                &[&name, &key_hash, &role.as_str(), &now, &actor],
            )
            .map_err(|err| pg_conflict_or(err, "api key"))?;
        Ok(api_key_from_row(&row))
    }

    pub fn api_key_by_id(&self, id: i64) -> StoreResult<Option<ApiKeyRecord>> {
        let mut client = self.client()?;
        Ok(client
            .query_opt(
                &format!("SELECT {API_KEY_COLUMNS} FROM api_keys WHERE id = $1"),
                &[&id],
            )?
            .map(|row| api_key_from_row(&row)))
    }

    pub fn api_key_by_hash(&self, key_hash: &str) -> StoreResult<Option<ApiKeyRecord>> {
        let mut client = self.client()?;
        Ok(client
            .query_opt(
                &format!(
                    "SELECT {API_KEY_COLUMNS} FROM api_keys \
                     WHERE key_hash = $1 AND revoked = FALSE"
                ),
                &[&key_hash],
            )?
            .map(|row| api_key_from_row(&row)))
    }

    pub fn list_api_keys(&self) -> StoreResult<Vec<ApiKeyRecord>> {
        let mut client = self.client()?;
        Ok(client
            .query(
                &format!("SELECT {API_KEY_COLUMNS} FROM api_keys ORDER BY id"),
                &[],
            )?
            .iter()
            .map(api_key_from_row)
            .collect())
    }

    pub fn touch_api_key(&self, id: i64, actor: &str) -> StoreResult<()> {
        let mut client = self.client()?;
        let now = now_utc();
        client.execute(
            "UPDATE api_keys SET last_used_at = $1, modified_at = $1, modified_by = $3 \
             WHERE id = $2",
            &[&now, &id, &actor],
        )?;
        Ok(())
    }

    pub fn revoke_api_key(&self, id: i64, actor: &str) -> StoreResult<bool> {
        let mut client = self.client()?;
        let now = now_utc();
        Ok(client.execute(
            "UPDATE api_keys SET revoked = TRUE, modified_at = $2, modified_by = $3 \
             WHERE id = $1 AND revoked = FALSE",
            &[&id, &now, &actor],
        )? > 0)
    }
}
