//! Authentication and account management use-cases.
//!
//! Credential kinds, in the order they are tried:
//!
//! 1. **Session token** — issued by `POST /api/v1/auth/login` (and
//!    first-run `setup`), sent as `Authorization: Bearer <token>` or
//!    the `zk_session` cookie. Only its SHA-256 hash is stored.
//! 2. **API key** — created by an admin (`zk_…`), sent as Bearer or
//!    `X-Api-Key`. Only its SHA-256 hash is stored.
//! 3. **Legacy token** — the `ZK_API_TOKEN` environment variable,
//!    acting as an admin API key for backward compatibility.
//!
//! When no credential is presented, access is allowed only in the
//! unconfigured localhost state (no users yet, no legacy token): that
//! is the window in which first-run setup happens, and
//! [`crate::config::ApiConfig::validate_bind`] guarantees the server
//! cannot be bound beyond loopback in that state. As soon as one user
//! exists (or a token is set), every API endpoint requires credentials.
//!
//! Passwords are hashed with Argon2id (the `argon2` crate defaults).
//! Failed logins are rate-limited per username: after
//! [`MAX_LOGIN_FAILURES`] consecutive failures the account name is
//! locked for [`LOGIN_LOCKOUT`] (in-memory; a restart clears it).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use argon2::password_hash::SaltString;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use sha2::{Digest, Sha256};
use zk_store::{Role, Store, User, SYSTEM_ACTOR};

use super::dto::{
    AccountDto, ApiKeyDto, ApiKeysResponse, AuditLogResponse, CreateApiKeyResponse, LoginResponse,
    MeResponse, UsersResponse,
};
use crate::config::MIN_PASSWORD_LEN;
use crate::error::ApiError;

/// Session lifetime: 7 days from login.
pub const SESSION_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// Consecutive login failures before the username is locked out.
pub const MAX_LOGIN_FAILURES: u32 = 5;
/// How long a locked-out username must wait.
pub const LOGIN_LOCKOUT: Duration = Duration::from_secs(60);

/// Credentials extracted from one HTTP request by the http layer.
#[derive(Debug, Default, Clone)]
pub struct Credentials {
    /// `Authorization: Bearer <value>`.
    pub bearer: Option<String>,
    /// `X-Api-Key: <value>`.
    pub api_key: Option<String>,
    /// `zk_session` cookie value.
    pub cookie_token: Option<String>,
}

impl Credentials {
    fn any_present(&self) -> bool {
        self.bearer.is_some() || self.api_key.is_some() || self.cookie_token.is_some()
    }
}

/// How a principal authenticated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrincipalKind {
    /// Unconfigured localhost mode (no users, no legacy token).
    Anonymous,
    /// `ZK_API_TOKEN` environment variable.
    LegacyToken,
    /// Login session of the given user id.
    Session { user_id: i64 },
    /// Stored API key with the given id.
    ApiKey { id: i64 },
}

/// An authenticated caller: audit actor name plus role.
#[derive(Debug, Clone)]
pub struct Principal {
    /// Audit-log actor: username, `api-key:<name>`, `legacy-token` or
    /// `anonymous`.
    pub actor: String,
    pub role: Role,
    pub kind: PrincipalKind,
    /// The account, for session logins.
    pub user: Option<User>,
}

impl Principal {
    /// Reject non-admin principals with 403.
    pub fn require_admin(&self) -> Result<(), ApiError> {
        if self.role.is_admin() {
            Ok(())
        } else {
            Err(ApiError::Forbidden(
                "this operation requires the admin role".to_string(),
            ))
        }
    }
}

/// Successful login/setup: bearer token plus the account.
#[derive(Debug)]
pub struct LoginOutcome {
    pub token: String,
    pub user: User,
}

impl LoginOutcome {
    pub fn into_response(self) -> LoginResponse {
        LoginResponse {
            token: self.token,
            user: AccountDto::from(&self.user),
        }
    }
}

#[derive(Debug, Default)]
struct LoginGuard {
    failures: u32,
    locked_until: Option<Instant>,
}

/// Auth/account use-cases over the store. Blocking (Argon2, store):
/// the http layer calls *every* method here via `spawn_blocking`,
/// including `authenticate` — the sync PostgreSQL client panics on
/// tokio worker threads (see `zk_store::Store`).
#[derive(Debug)]
pub struct AuthService {
    store: Arc<Store>,
    legacy_token: Option<String>,
    login_guards: Mutex<HashMap<String, LoginGuard>>,
}

impl AuthService {
    pub fn new(store: Arc<Store>, legacy_token: Option<String>) -> Self {
        Self {
            store,
            legacy_token,
            login_guards: Mutex::new(HashMap::new()),
        }
    }

    pub fn store(&self) -> &Arc<Store> {
        &self.store
    }

    /// Whether any account exists (first-run setup completed).
    pub fn has_users(&self) -> Result<bool, ApiError> {
        Ok(self.store.user_count()? > 0)
    }

    /// Whether first-run setup is still needed (zero accounts). This
    /// stays `true` in legacy-token-only deployments (`ZK_API_TOKEN`
    /// set, no accounts): the token closes anonymous access, but
    /// creating a real admin account via the wizard is still the
    /// recommended first step, and `setup` remains available once.
    pub fn needs_setup(&self) -> Result<bool, ApiError> {
        Ok(!self.has_users()?)
    }

    /// Create the bootstrap admin from `ZK_ADMIN_*` when the users
    /// table is empty. Returns whether an account was created.
    pub fn bootstrap_admin(&self, username: &str, password: &str) -> Result<bool, ApiError> {
        if self.has_users()? {
            return Ok(false);
        }
        let username = validate_username(username)?;
        validate_password(password)?;
        let hash = hash_password(password)?;
        self.store
            .create_user(&username, &hash, Role::Admin, SYSTEM_ACTOR)?;
        self.audit("system", "bootstrap_admin", &username);
        Ok(true)
    }

    /// Resolve request credentials to a principal (see module docs for
    /// the credential order and the anonymous localhost window).
    pub fn authenticate(&self, credentials: &Credentials) -> Result<Principal, ApiError> {
        for token in [
            credentials.bearer.as_deref(),
            credentials.cookie_token.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(principal) = self.session_principal(token)? {
                return Ok(principal);
            }
        }
        for candidate in [
            credentials.bearer.as_deref(),
            credentials.api_key.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(principal) = self.api_key_principal(candidate)? {
                return Ok(principal);
            }
            if let Some(legacy) = &self.legacy_token {
                if constant_time_eq(candidate.as_bytes(), legacy.as_bytes()) {
                    return Ok(Principal {
                        actor: "legacy-token".to_string(),
                        role: Role::Admin,
                        kind: PrincipalKind::LegacyToken,
                        user: None,
                    });
                }
            }
        }

        if credentials.any_present() {
            return Err(ApiError::Unauthorized);
        }
        if self.legacy_token.is_some() || self.has_users()? {
            return Err(ApiError::Unauthorized);
        }
        Ok(Principal {
            actor: "anonymous".to_string(),
            role: Role::Admin,
            kind: PrincipalKind::Anonymous,
            user: None,
        })
    }

    fn session_principal(&self, token: &str) -> Result<Option<Principal>, ApiError> {
        let Some((session, user)) = self.store.session_user(&sha256_hex(token))? else {
            return Ok(None);
        };
        if session.expires_at.as_str() <= zk_store::now_utc().as_str() {
            let _ = self.store.delete_session(&session.token_hash);
            return Ok(None);
        }
        Ok(Some(Principal {
            actor: user.username.clone(),
            role: user.role,
            kind: PrincipalKind::Session { user_id: user.id },
            user: Some(user),
        }))
    }

    fn api_key_principal(&self, candidate: &str) -> Result<Option<Principal>, ApiError> {
        let Some(key) = self.store.api_key_by_hash(&sha256_hex(candidate))? else {
            return Ok(None);
        };
        let _ = self
            .store
            .touch_api_key(key.id, &format!("api-key:{}", key.name));
        Ok(Some(Principal {
            actor: format!("api-key:{}", key.name),
            role: key.role,
            kind: PrincipalKind::ApiKey { id: key.id },
            user: None,
        }))
    }

    /// First-run setup: create the first admin exactly once, then log
    /// in. Afterwards this is a 409 — use login + user management.
    pub fn setup(&self, username: &str, password: &str) -> Result<LoginOutcome, ApiError> {
        if self.has_users()? {
            return Err(ApiError::Conflict(
                "setup already completed: an admin account exists".to_string(),
            ));
        }
        let username = validate_username(username)?;
        validate_password(password)?;
        let hash = hash_password(password)?;
        let user = self
            .store
            .create_user(&username, &hash, Role::Admin, &username)?;
        self.audit(&username, "setup", "first admin account created");
        self.issue_session(user)
    }

    /// Verify username/password and issue a session token.
    pub fn login(&self, username: &str, password: &str) -> Result<LoginOutcome, ApiError> {
        let username = username.trim();
        self.check_login_lock(username)?;
        let user = self.store.user_by_username(username)?;
        let verified = match &user {
            Some(user) if !user.disabled => verify_password(password, &user.password_hash),
            _ => {
                // Spend comparable time hashing so unknown/disabled
                // usernames are not trivially distinguishable by timing.
                let _ = hash_password(password);
                false
            }
        };
        if !verified {
            self.record_login_failure(username);
            self.audit(username, "login_failed", "");
            return Err(ApiError::Unauthorized);
        }
        self.clear_login_failures(username);
        let user = user.expect("verified login implies a user row");
        self.audit(&user.username, "login", "");
        self.issue_session(user)
    }

    /// Invalidate the caller's session, if it has one. API-key and
    /// legacy callers have nothing to invalidate; still audited.
    pub fn logout(&self, principal: &Principal, credentials: &Credentials) -> Result<(), ApiError> {
        for token in [
            credentials.bearer.as_deref(),
            credentials.cookie_token.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            self.store.delete_session(&sha256_hex(token))?;
        }
        self.audit(&principal.actor, "logout", "");
        Ok(())
    }

    /// `GET /api/v1/auth/me` payload for a principal.
    pub fn me(&self, principal: &Principal) -> MeResponse {
        MeResponse {
            actor: principal.actor.clone(),
            role: principal.role,
            user: principal.user.as_ref().map(AccountDto::from),
        }
    }

    // ---- admin: users ----

    pub fn list_users(&self) -> Result<UsersResponse, ApiError> {
        Ok(UsersResponse {
            users: self
                .store
                .list_users()?
                .iter()
                .map(AccountDto::from)
                .collect(),
        })
    }

    pub fn create_user(
        &self,
        actor: &str,
        username: &str,
        password: &str,
        role: Option<&str>,
    ) -> Result<AccountDto, ApiError> {
        let username = validate_username(username)?;
        validate_password(password)?;
        let role = parse_role(role)?;
        let hash = hash_password(password)?;
        let user = self.store.create_user(&username, &hash, role, actor)?;
        self.audit(
            actor,
            "user_created",
            &format!("{} ({})", user.username, user.role.as_str()),
        );
        Ok(AccountDto::from(&user))
    }

    pub fn delete_user(&self, principal: &Principal, id: i64) -> Result<(), ApiError> {
        let target = self
            .store
            .user_by_id(id)?
            .ok_or_else(|| ApiError::NotFound(format!("user {id}")))?;
        if principal.kind == (PrincipalKind::Session { user_id: id }) {
            return Err(ApiError::bad_request("you cannot delete your own account"));
        }
        if target.role.is_admin() {
            let admins = self
                .store
                .list_users()?
                .iter()
                .filter(|user| user.role.is_admin() && !user.disabled)
                .count();
            if admins <= 1 {
                return Err(ApiError::Conflict(
                    "cannot delete the last admin account".to_string(),
                ));
            }
        }
        self.store.delete_user(id)?;
        self.audit(&principal.actor, "user_deleted", &target.username);
        Ok(())
    }

    // ---- admin: API keys ----

    pub fn list_api_keys(&self) -> Result<ApiKeysResponse, ApiError> {
        Ok(ApiKeysResponse {
            api_keys: self
                .store
                .list_api_keys()?
                .iter()
                .map(ApiKeyDto::from)
                .collect(),
        })
    }

    /// Create an API key; the plaintext (`zk_…`) is returned once and
    /// only its SHA-256 hash is stored.
    pub fn create_api_key(
        &self,
        actor: &str,
        name: &str,
        role: Option<&str>,
    ) -> Result<CreateApiKeyResponse, ApiError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 64 {
            return Err(ApiError::bad_request(
                "api key name must be 1-64 characters",
            ));
        }
        let role = parse_role(role)?;
        let plaintext = format!("zk_{}", random_hex(32)?);
        let record = self
            .store
            .create_api_key(name, &sha256_hex(&plaintext), role, actor)?;
        self.audit(
            actor,
            "api_key_created",
            &format!("{} ({})", record.name, record.role.as_str()),
        );
        Ok(CreateApiKeyResponse {
            api_key: ApiKeyDto::from(&record),
            key: plaintext,
        })
    }

    pub fn revoke_api_key(&self, actor: &str, id: i64) -> Result<(), ApiError> {
        let record = self
            .store
            .api_key_by_id(id)?
            .ok_or_else(|| ApiError::NotFound(format!("api key {id}")))?;
        self.store.revoke_api_key(id, actor)?;
        self.audit(actor, "api_key_revoked", &record.name);
        Ok(())
    }

    // ---- admin: audit log ----

    pub fn audit_log(&self, limit: u32, offset: u32) -> Result<AuditLogResponse, ApiError> {
        let (entries, total) = self.store.list_audit(limit, offset)?;
        Ok(AuditLogResponse {
            total,
            count: entries.len(),
            entries,
        })
    }

    /// Best-effort audit append: a failed audit write must not fail the
    /// operation it describes, but it is reported on stderr.
    pub fn audit(&self, actor: &str, action: &str, detail: &str) {
        if let Err(err) = self.store.audit(actor, action, detail) {
            eprintln!("zk-api: audit log write failed ({action}): {err}");
        }
    }

    fn issue_session(&self, user: User) -> Result<LoginOutcome, ApiError> {
        let token = random_hex(32)?;
        let expires_at = (chrono::Utc::now()
            + chrono::Duration::from_std(SESSION_TTL).expect("session TTL fits chrono"))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
        self.store
            .create_session(&sha256_hex(&token), user.id, &expires_at, &user.username)?;
        Ok(LoginOutcome { token, user })
    }

    fn check_login_lock(&self, username: &str) -> Result<(), ApiError> {
        let guards = self
            .login_guards
            .lock()
            .map_err(|_| ApiError::internal("login guard lock poisoned"))?;
        if let Some(until) = guards.get(username).and_then(|guard| guard.locked_until) {
            if until > Instant::now() {
                return Err(ApiError::TooManyRequests(format!(
                    "too many failed login attempts; try again in {} seconds",
                    (until - Instant::now()).as_secs().max(1)
                )));
            }
        }
        Ok(())
    }

    fn record_login_failure(&self, username: &str) {
        if let Ok(mut guards) = self.login_guards.lock() {
            let guard = guards.entry(username.to_string()).or_default();
            guard.failures += 1;
            if guard.failures >= MAX_LOGIN_FAILURES {
                guard.locked_until = Some(Instant::now() + LOGIN_LOCKOUT);
                guard.failures = 0;
            }
        }
    }

    fn clear_login_failures(&self, username: &str) {
        if let Ok(mut guards) = self.login_guards.lock() {
            guards.remove(username);
        }
    }
}

/// Validate and normalize a username: 1–64 chars of `[A-Za-z0-9_.-]`.
pub fn validate_username(raw: &str) -> Result<String, ApiError> {
    let username = raw.trim();
    let valid = !username.is_empty()
        && username.chars().count() <= 64
        && username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
    if valid {
        Ok(username.to_string())
    } else {
        Err(ApiError::bad_request(
            "username must be 1-64 characters of letters, digits, '_', '-' or '.'",
        ))
    }
}

/// Validate a new password's length.
pub fn validate_password(password: &str) -> Result<(), ApiError> {
    if password.chars().count() < MIN_PASSWORD_LEN {
        return Err(ApiError::bad_request(format!(
            "password must be at least {MIN_PASSWORD_LEN} characters"
        )));
    }
    Ok(())
}

/// Parse an optional role field (`admin`/`viewer`, default `viewer`).
pub fn parse_role(raw: Option<&str>) -> Result<Role, ApiError> {
    match raw {
        None => Ok(Role::Viewer),
        Some(raw) => Role::parse(raw)
            .ok_or_else(|| ApiError::bad_request("role must be 'admin' or 'viewer'")),
    }
}

/// Argon2id-hash a password into a PHC string.
pub fn hash_password(password: &str) -> Result<String, ApiError> {
    // 16 random salt bytes from the OS, base64-encoded for the PHC
    // string (avoids depending on rand_core's OsRng feature wiring).
    let mut salt_bytes = [0u8; 16];
    getrandom::fill(&mut salt_bytes)
        .map_err(|err| ApiError::internal(format!("random generation failed: {err}")))?;
    let salt = SaltString::encode_b64(&salt_bytes)
        .map_err(|err| ApiError::internal(format!("salt encoding failed: {err}")))?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|err| ApiError::internal(format!("password hashing failed: {err}")))
}

/// Verify a password against a stored Argon2 PHC string.
pub fn verify_password(password: &str, phc: &str) -> bool {
    PasswordHash::new(phc)
        .map(|parsed| {
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok()
        })
        .unwrap_or(false)
}

/// SHA-256 of `value`, lowercase hex (session/API-key storage form).
pub fn sha256_hex(value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// `bytes` of OS randomness, lowercase hex.
pub fn random_hex(bytes: usize) -> Result<String, ApiError> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf)
        .map_err(|err| ApiError::internal(format!("random generation failed: {err}")))?;
    Ok(buf.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Compare two byte strings without leaking the match position via
/// timing (used for the legacy token; hashed credentials are compared
/// by database lookup on their SHA-256).
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> AuthService {
        AuthService::new(Arc::new(Store::open_in_memory().unwrap()), None)
    }

    #[test]
    fn password_hash_roundtrip() {
        let hash = hash_password("correct horse").unwrap();
        assert!(hash.starts_with("$argon2"));
        assert!(verify_password("correct horse", &hash));
        assert!(!verify_password("wrong horse", &hash));
        assert!(!verify_password("correct horse", "not-a-phc-string"));
    }

    #[test]
    fn validation_rules() {
        assert_eq!(validate_username(" admin-1 ").unwrap(), "admin-1");
        assert!(validate_username("").is_err());
        assert!(validate_username("has space").is_err());
        assert!(validate_password("short").is_err());
        assert!(validate_password("long-enough").is_ok());
        assert_eq!(parse_role(None).unwrap(), Role::Viewer);
        assert_eq!(parse_role(Some("Admin")).unwrap(), Role::Admin);
        assert!(parse_role(Some("root")).is_err());
    }

    #[test]
    fn setup_once_then_login_and_lockout() {
        let auth = service();
        // Anonymous window before setup.
        let principal = auth.authenticate(&Credentials::default()).unwrap();
        assert_eq!(principal.kind, PrincipalKind::Anonymous);

        let outcome = auth.setup("admin", "admin-password").unwrap();
        assert_eq!(outcome.user.role, Role::Admin);
        // Second setup is a conflict; anonymous access is now closed.
        assert_eq!(
            auth.setup("other", "other-password")
                .unwrap_err()
                .status_code(),
            409
        );
        assert_eq!(
            auth.authenticate(&Credentials::default())
                .unwrap_err()
                .status_code(),
            401
        );

        // Session token authenticates as the admin.
        let credentials = Credentials {
            bearer: Some(outcome.token.clone()),
            ..Default::default()
        };
        let principal = auth.authenticate(&credentials).unwrap();
        assert_eq!(principal.actor, "admin");
        assert!(principal.require_admin().is_ok());

        // Wrong passwords lock the username after MAX_LOGIN_FAILURES.
        for _ in 0..MAX_LOGIN_FAILURES {
            assert_eq!(
                auth.login("admin", "wrong-password")
                    .unwrap_err()
                    .status_code(),
                401
            );
        }
        assert_eq!(
            auth.login("admin", "admin-password")
                .unwrap_err()
                .status_code(),
            429
        );
    }

    #[test]
    fn api_key_and_legacy_token_authenticate() {
        let store = Arc::new(Store::open_in_memory().unwrap());
        let auth = AuthService::new(Arc::clone(&store), Some("legacy-secret".to_string()));
        auth.setup("admin", "admin-password").unwrap();
        let created = auth
            .create_api_key("admin", "payroll", Some("viewer"))
            .unwrap();
        assert!(created.key.starts_with("zk_"));

        let credentials = Credentials {
            api_key: Some(created.key.clone()),
            ..Default::default()
        };
        let principal = auth.authenticate(&credentials).unwrap();
        assert_eq!(principal.actor, "api-key:payroll");
        assert_eq!(principal.role, Role::Viewer);
        assert_eq!(principal.require_admin().unwrap_err().status_code(), 403);

        let credentials = Credentials {
            api_key: Some("legacy-secret".to_string()),
            ..Default::default()
        };
        let principal = auth.authenticate(&credentials).unwrap();
        assert_eq!(principal.kind, PrincipalKind::LegacyToken);
        assert!(principal.require_admin().is_ok());

        // Revoked keys stop working.
        auth.revoke_api_key("admin", created.api_key.id).unwrap();
        let credentials = Credentials {
            api_key: Some(created.key),
            ..Default::default()
        };
        assert_eq!(
            auth.authenticate(&credentials).unwrap_err().status_code(),
            401
        );
    }
}
