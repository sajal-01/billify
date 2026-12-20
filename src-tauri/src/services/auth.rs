// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use super::AppError;
use super::permissions::{Role, parse_role, role_as_str};
use crate::db::DbResult;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use rusqlite_migration::{M, Migrations};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    path::Path,
    sync::{
        Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use uuid::Uuid;

const MAX_USERNAME_BYTES: usize = 64;
const MIN_PASSWORD_CHARS: usize = 8;
const MAX_PASSWORD_BYTES: usize = 1024;
const FAILURE_LIMIT: i64 = 5;
const COOLDOWN_SECONDS: i64 = 30;
const REMEMBER_SECONDS: i64 = 30 * 24 * 60 * 60;

#[derive(Deserialize, Type)]
pub struct AuthCredentials {
    pub username: String,
    pub password: String,
}

#[derive(Clone, Serialize, Type)]
pub struct AuthUser {
    pub id: String,
    pub username: String,
    /// One of `owner`, `accountant`, `cashier`, `stock_keeper`.
    pub role: String,
}

#[derive(Serialize, Type)]
pub struct AuthSession {
    pub user: Option<AuthUser>,
    pub can_signup: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery_required: Option<bool>,
}

#[derive(Clone, Serialize, Type)]
pub struct RecoveryKit {
    pub id: String,
    pub codes: Vec<String>,
}

#[derive(Serialize, Type)]
pub struct RecoveryVerification {
    pub token: String,
    pub username: String,
}

enum RecoveryTarget {
    Signup {
        username: String,
        password_hash: String,
    },
    User(String),
}

struct PendingKit {
    kit: RecoveryKit,
    target: RecoveryTarget,
}

struct ResetGrant {
    user_id: String,
    token: String,
    expires: Instant,
}

/// One account in the local user list (owner-only management view).
#[derive(Clone, Serialize, Type)]
pub struct UserDto {
    pub id: String,
    pub username: String,
    pub role: String,
    pub is_active: bool,
    pub created_at: String,
}

#[derive(Deserialize, Type)]
pub struct CreateUserInput {
    pub username: String,
    pub password: String,
    pub role: String,
}

/// The username of the signed-in user, for audit attribution across services
/// that only hold the business database connection. Set under the auth lock
/// on every sign-in and cleared on logout.
static ACTIVE_ACTOR: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn actor_cell() -> &'static Mutex<Option<String>> {
    ACTIVE_ACTOR.get_or_init(|| Mutex::new(None))
}

pub(crate) fn set_active_actor(username: Option<String>) {
    if let Ok(mut guard) = actor_cell().lock() {
        *guard = username;
    }
}

/// The signed-in username, or `None` when nobody is signed in (tests and
/// maintenance paths fall back to the device id).
pub(crate) fn current_actor() -> Option<String> {
    actor_cell().lock().ok().and_then(|guard| guard.clone())
}

pub(crate) struct Auth {
    state: Mutex<AuthState>,
    // Published under the same lock as the session so IPC admission never waits
    // on SQLite or Argon2. This is not a second session or a persisted token.
    signed_in: AtomicBool,
}

struct AuthState {
    db: Connection,
    user: Option<AuthUser>,
    remembered: bool,
    recovery_required: bool,
    pending_kit: Option<PendingKit>,
    reset_grant: Option<ResetGrant>,
    switching_workspace: bool,
}

impl Auth {
    #[cfg(test)]
    pub(crate) fn open(path: &Path) -> DbResult<Self> {
        Self::open_workspace(path, false)
    }

    pub(crate) fn open_workspace(path: &Path, require_login: bool) -> DbResult<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        Migrations::new(vec![
            M::up(include_str!("auth_v1.sql")),
            M::up(include_str!("auth_v2.sql")),
            M::up(include_str!("auth_v3.sql")),
            M::up(include_str!("auth_v4.sql")),
        ])
        .to_latest(&mut db)?;
        let now = Utc::now().timestamp();
        if require_login {
            db.execute(
                "UPDATE users SET remember_until = 0 WHERE remember_until > 0",
                [],
            )?;
        }
        db.execute(
            "UPDATE users SET remember_until = 0 WHERE remember_until > 0 AND remember_until <= ?1",
            [now],
        )?;
        let user = db
            .query_row(
                "SELECT id, username, role FROM users WHERE is_active = 1 AND remember_until > ?1
                 ORDER BY remember_until DESC LIMIT 1",
                [now],
                row_to_user,
            )
            .optional()?;
        let remembered = user.is_some();
        let recovery_required = match &user {
            Some(user) => db.query_row(
                "SELECT recovery_hash IS NULL FROM users WHERE id = ?1",
                [&user.id],
                |row| row.get(0),
            )?,
            None => false,
        };
        set_active_actor(user.as_ref().map(|u| u.username.clone()));
        super::approvals::set_current_role(user.as_ref().map(|u| u.role.clone()));
        Ok(Self {
            state: Mutex::new(AuthState {
                db,
                user,
                remembered,
                recovery_required,
                pending_kit: None,
                reset_grant: None,
                switching_workspace: false,
            }),
            signed_in: AtomicBool::new(remembered),
        })
    }

    fn lock(&self) -> Result<MutexGuard<'_, AuthState>, AppError> {
        self.state
            .lock()
            .map_err(|_| AppError::internal("auth_lock"))
    }

    pub(crate) fn is_signed_in(&self) -> bool {
        self.signed_in.load(Ordering::Acquire) && !self.state.is_poisoned()
    }

    #[cfg(test)]
    fn current_user(&self) -> Option<AuthUser> {
        self.lock().ok().and_then(|state| state.user.clone())
    }

    pub(crate) fn session(&self) -> Result<AuthSession, AppError> {
        self.lock()?.session()
    }

    pub(crate) fn stage_workspace_switch(
        &self,
        stage: impl FnOnce() -> Result<(), AppError>,
    ) -> Result<(), AppError> {
        let mut state = self.lock()?;
        state.ensure_not_switching()?;
        if state.user.is_some() {
            return Err(auth_error(
                "WORKSPACE_SIGN_OUT",
                "Sign out before changing workspaces.",
            ));
        }
        stage()?;
        state.switching_workspace = true;
        state.pending_kit = None;
        state.reset_grant = None;
        Ok(())
    }

    pub(crate) fn require_enrolled(&self) -> Result<AuthUser, AppError> {
        let state = self.lock()?;
        let user = state.user.clone().ok_or_else(authentication_required)?;
        if state.recovery_required {
            return Err(auth_error(
                "AUTH_RECOVERY_REQUIRED",
                "Save your recovery codes to continue.",
            ));
        }
        Ok(user)
    }

    pub(crate) fn prepare_recovery(
        &self,
        input: Option<AuthCredentials>,
    ) -> Result<RecoveryKit, AppError> {
        let mut state = self.lock()?;
        state.ensure_not_switching()?;
        let target = if let Some(input) = input {
            if state.user.is_some() || !state.can_signup()? {
                return Err(signup_closed());
            }
            let username = validate_username(&input.username)?;
            validate_password(&input.password)?;
            RecoveryTarget::Signup {
                username,
                password_hash: hash_password(&input.password)?,
            }
        } else {
            let user = state.user.as_ref().ok_or_else(authentication_required)?;
            if !state.recovery_required {
                return Err(auth_error(
                    "AUTH_RECOVERY_CONFIGURED",
                    "Recovery codes are already configured.",
                ));
            }
            if let Some(pending) = &state.pending_kit {
                return Ok(pending.kit.clone());
            }
            RecoveryTarget::User(user.id.clone())
        };
        let kit = RecoveryKit {
            id: random_alphanumeric(32)?,
            codes: (0..12)
                .map(|_| random_alphanumeric(5))
                .collect::<Result<_, _>>()?,
        };
        state.pending_kit = Some(PendingKit {
            kit: kit.clone(),
            target,
        });
        Ok(kit)
    }

    pub(crate) fn save_recovery(
        &self,
        kit_id: &str,
        save: impl FnOnce(&str) -> Result<bool, AppError>,
    ) -> Result<Option<AuthSession>, AppError> {
        let codes = self.lock()?.pending(kit_id)?.kit.codes.clone();
        if !save(&codes.join(","))? {
            return Ok(None);
        }
        let mut state = self.lock()?;
        let pending = state.pending(kit_id)?;
        let recovery_hash = hash_password(&codes.concat())?;
        match &pending.target {
            RecoveryTarget::Signup {
                username,
                password_hash,
            } => {
                let user = state.create_owner(username, password_hash, &recovery_hash)?;
                Ok(Some(self.sign_in(&mut state, user, false)))
            }
            RecoveryTarget::User(id) => {
                if !state.user.as_ref().is_some_and(|user| user.id == *id) {
                    return Err(authentication_required());
                }
                let updated = state.db.execute(
                    "UPDATE users SET recovery_hash = ?1 WHERE id = ?2 AND is_active = 1 AND recovery_hash IS NULL",
                    params![recovery_hash, id],
                ).map_err(|_| AppError::internal("auth_save_recovery"))?;
                if updated != 1 {
                    return Err(stale_recovery());
                }
                state.recovery_required = false;
                state.pending_kit = None;
                Ok(Some(state.session()?))
            }
        }
    }

    pub(crate) fn verify_recovery(&self, codes: &str) -> Result<RecoveryVerification, AppError> {
        let mut state = self.lock()?;
        if state.user.is_some() {
            return Err(stale_recovery());
        }
        state.ensure_not_switching()?;
        state.reset_grant = None;
        let now = Utc::now().timestamp();
        let (failures, retry_after): (i64, i64) = state
            .db
            .query_row(
                "SELECT failed_attempts, retry_after FROM recovery_throttle WHERE singleton = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .map_err(|_| AppError::internal("auth_recovery_throttle"))?;
        if now < retry_after {
            return Err(auth_error(
                "AUTH_RECOVERY_RATE_LIMITED",
                "Too many recovery attempts. Wait 30 seconds and try again.",
            ));
        }
        let secret = normalize_recovery(codes)?;
        let matched = {
            let db_error = |_| AppError::internal("auth_read_recovery_hashes");
            let mut stmt = state.db.prepare(
                "SELECT id, username, recovery_hash FROM users WHERE is_active = 1 AND recovery_hash IS NOT NULL",
            ).map_err(db_error)?;
            let mut rows = stmt.query([]).map_err(db_error)?;
            let mut matched = None;
            while let Some(row) = rows.next().map_err(db_error)? {
                let hash: String = row.get(2).map_err(db_error)?;
                if verify_secret(&secret, &hash)? {
                    matched = Some((
                        row.get::<_, String>(0).map_err(db_error)?,
                        row.get(1).map_err(db_error)?,
                    ));
                    break;
                }
            }
            matched
        };
        let (failures, retry_after) = if matched.is_some() {
            (0, 0)
        } else if failures + 1 >= FAILURE_LIMIT {
            (0, now + COOLDOWN_SECONDS)
        } else {
            (failures + 1, 0)
        };
        state.db.execute(
            "UPDATE recovery_throttle SET failed_attempts = ?1, retry_after = ?2 WHERE singleton = 1",
            params![failures, retry_after],
        ).map_err(|_| AppError::internal("auth_recovery_throttle"))?;
        let (user_id, username) = matched.ok_or_else(|| {
            auth_error(
                "AUTH_INVALID_RECOVERY",
                "Those recovery codes did not match an active local account.",
            )
        })?;
        let token = random_alphanumeric(40)?;
        state.reset_grant = Some(ResetGrant {
            user_id,
            token: token.clone(),
            expires: Instant::now() + Duration::from_secs(300),
        });
        Ok(RecoveryVerification { token, username })
    }

    pub(crate) fn reset_with_recovery(
        &self,
        token: &str,
        input: &AuthCredentials,
    ) -> Result<(), AppError> {
        let mut state = self.lock()?;
        let user_id = state
            .reset_grant
            .as_ref()
            .filter(|grant| {
                state.user.is_none() && grant.token == token && Instant::now() < grant.expires
            })
            .ok_or_else(stale_recovery)?
            .user_id
            .clone();
        let username = validate_username(&input.username)?;
        validate_password(&input.password)?;
        let password_hash = hash_password(&input.password)?;
        let tx = state
            .db
            .transaction()
            .map_err(|_| AppError::internal("auth_recovery_reset"))?;
        let updated = tx
            .execute(
                "UPDATE OR IGNORE users SET username = ?1, password_hash = ?2, remember_until = 0,
             failed_attempts = 0, retry_after = 0 WHERE id = ?3 AND is_active = 1",
                params![username, password_hash, user_id],
            )
            .map_err(|_| AppError::internal("auth_recovery_reset"))?;
        if updated == 0 {
            return Err(auth_error(
                "AUTH_RECOVERY_RESET_CONFLICT",
                "That username is already in use or the account is no longer active.",
            ));
        }
        tx.execute(
            "UPDATE auth_throttle SET failed_attempts = 0, retry_after = 0 WHERE singleton = 1",
            [],
        )
        .and_then(|_| tx.commit())
        .map_err(|_| AppError::internal("auth_recovery_reset"))?;
        state.reset_grant = None;
        state.pending_kit = None;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn signup(&self, input: &AuthCredentials) -> Result<AuthSession, AppError> {
        // Fixture helper for existing tests; production signup always uses the native writer.
        let mut state = self.lock()?;
        if !state.can_signup()? {
            return Err(signup_closed());
        }
        let username = validate_username(&input.username)?;
        validate_password(&input.password)?;
        let user = state.create_owner(
            &username,
            &hash_password(&input.password)?,
            &hash_password(&random_alphanumeric(60)?)?,
        )?;
        Ok(self.sign_in(&mut state, user, false))
    }

    pub(crate) fn login(
        &self,
        input: &AuthCredentials,
        remember_me: bool,
    ) -> Result<AuthSession, AppError> {
        let mut state = self.lock()?;
        state.ensure_not_switching()?;
        let now = Utc::now().timestamp();
        let user = state.verify_login(input, now)?;
        let needs_recovery = state
            .db
            .query_row(
                "SELECT recovery_hash IS NULL FROM users WHERE id = ?1",
                [&user.id],
                |row| row.get(0),
            )
            .map_err(|_| AppError::internal("auth_recovery_status"))?;
        let session = self.sign_in(&mut state, user, needs_recovery);
        if remember_me {
            state.set_remember_until(now + REMEMBER_SECONDS)?;
            state.remembered = true;
        } else if state.remembered {
            // Signing in without "Remember me" revokes an earlier disk grant.
            state.set_remember_until(0)?;
            state.remembered = false;
        }
        Ok(session)
    }

    fn sign_in(
        &self,
        state: &mut AuthState,
        user: AuthUser,
        recovery_required: bool,
    ) -> AuthSession {
        state.pending_kit = None;
        state.reset_grant = None;
        state.recovery_required = recovery_required;
        set_active_actor(Some(user.username.clone()));
        super::approvals::set_current_role(Some(user.role.clone()));
        state.user = Some(user.clone());
        self.signed_in.store(true, Ordering::Release);
        AuthSession {
            user: Some(user),
            can_signup: false,
            recovery_required: recovery_required.then_some(true),
        }
    }

    pub(crate) fn logout(&self) -> Result<AuthSession, AppError> {
        let mut state = self.lock()?;
        if state.remembered {
            // Revoke the disk grant before reporting logout as successful.
            state.set_remember_until(0)?;
            state.remembered = false;
        }
        self.signed_in.store(false, Ordering::Release);
        set_active_actor(None);
        super::approvals::set_current_role(None);
        state.pending_kit = None;
        state.reset_grant = None;
        state.recovery_required = false;
        if state.user.take().is_some() {
            return Ok(AuthSession {
                user: None,
                can_signup: false,
                recovery_required: None,
            });
        }
        state.session()
    }

    // -----------------------------------------------------------------------
    // B11: local user management (owner-only; enforced at IPC admission)
    // -----------------------------------------------------------------------

    pub(crate) fn list_users(&self) -> Result<Vec<UserDto>, AppError> {
        let state = self.lock()?;
        let mut stmt = state
            .db
            .prepare(
                "SELECT id, username, role, is_active, created_at FROM users
                 ORDER BY CASE role WHEN 'owner' THEN 0 WHEN 'accountant' THEN 1
                                    WHEN 'cashier' THEN 2 ELSE 3 END, username COLLATE NOCASE",
            )
            .map_err(|_| AppError::internal("auth_list_users_prepare"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(UserDto {
                    id: row.get(0)?,
                    username: row.get(1)?,
                    role: row.get(2)?,
                    is_active: row.get::<_, i64>(3)? != 0,
                    created_at: row.get(4)?,
                })
            })
            .map_err(|_| AppError::internal("auth_list_users_query"))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| AppError::internal("auth_list_users_collect"))
    }

    pub(crate) fn create_user(&self, input: CreateUserInput) -> Result<UserDto, AppError> {
        let state = self.lock()?;
        let username = validate_username(&input.username)?;
        validate_password(&input.password)?;
        let role = parse_role(input.role.trim()).ok_or_else(|| {
            auth_error(
                "AUTH_INVALID_ROLE",
                "Choose a role: owner, accountant, cashier or stock_keeper.",
            )
        })?;
        validate_role_for_management(role)?;
        let password_hash = hash_password(&input.password)?;
        let id = Uuid::now_v7().to_string();
        let created_at = Utc::now().to_rfc3339();
        let inserted = state
            .db
            .execute(
                "INSERT INTO users (id, username, password_hash, role, is_active, created_at)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5) ON CONFLICT(username) DO NOTHING",
                params![id, username, password_hash, role_as_str(role), created_at],
            )
            .map_err(|_| AppError::internal("auth_create_user"))?;
        if inserted == 0 {
            return Err(auth_error(
                "AUTH_USERNAME_EXISTS",
                "That username is already in use.",
            ));
        }
        Ok(UserDto {
            id,
            username,
            role: role_as_str(role).into(),
            is_active: true,
            created_at,
        })
    }

    pub(crate) fn update_user_role(&self, id: &str, role_raw: &str) -> Result<UserDto, AppError> {
        let mut state = self.lock()?;
        let role = parse_role(role_raw.trim()).ok_or_else(|| {
            auth_error(
                "AUTH_INVALID_ROLE",
                "Choose a role: owner, accountant, cashier or stock_keeper.",
            )
        })?;
        let target = state.load_user(id)?;
        if target.role == role_as_str(role) {
            return Ok(target);
        }
        if target.role == "owner" && target.is_active {
            state.ensure_other_owner(id)?;
        }
        state
            .db
            .execute(
                "UPDATE users SET role = ?1 WHERE id = ?2",
                params![role_as_str(role), id],
            )
            .map_err(map_last_owner_error)?;
        // Keep the live session and role cell in step when the signed-in user
        // changes their own role (for example owner demoting themselves).
        let updated = state.load_user(id)?;
        if state.user.as_ref().is_some_and(|current| current.id == id) {
            state.user = Some(AuthUser {
                id: updated.id.clone(),
                username: updated.username.clone(),
                role: updated.role.clone(),
            });
            super::approvals::set_current_role(Some(updated.role.clone()));
        }
        Ok(updated)
    }

    pub(crate) fn set_user_active(&self, id: &str, active: bool) -> Result<UserDto, AppError> {
        let mut state = self.lock()?;
        let target = state.load_user(id)?;
        if target.is_active == active {
            return Ok(target);
        }
        if target.role == "owner" && target.is_active && !active {
            state.ensure_other_owner(id)?;
        }
        state
            .db
            .execute(
                "UPDATE users SET is_active = ?1, remember_until = CASE WHEN ?1 = 0 THEN 0 ELSE remember_until END WHERE id = ?2",
                params![i64::from(active), id],
            )
            .map_err(map_last_owner_error)?;
        if !active {
            // Deactivating the signed-in user ends the session rather than
            // leaving an admitted-but-forbidden half-session.
            let was_current = state.user.as_ref().is_some_and(|current| current.id == id);
            if was_current {
                state.user = None;
                state.remembered = false;
                state.set_remember_until(0)?;
                set_active_actor(None);
                super::approvals::set_current_role(None);
                self.signed_in.store(false, Ordering::Release);
                return state.load_user(id);
            }
        }
        state.load_user(id)
    }

    pub(crate) fn reset_user_password(
        &self,
        id: &str,
        new_password: &str,
    ) -> Result<UserDto, AppError> {
        let state = self.lock()?;
        validate_password(new_password)?;
        state.load_user(id)?;
        let password_hash = hash_password(new_password)?;
        state
            .db
            .execute(
                "UPDATE users SET password_hash = ?1, failed_attempts = 0, retry_after = 0 WHERE id = ?2",
                params![password_hash, id],
            )
            .map_err(|_| AppError::internal("auth_reset_password"))?;
        state.load_user(id)
    }
}

fn row_to_user(row: &rusqlite::Row<'_>) -> rusqlite::Result<AuthUser> {
    Ok(AuthUser {
        id: row.get(0)?,
        username: row.get(1)?,
        role: row.get(2)?,
    })
}

impl AuthState {
    fn ensure_not_switching(&self) -> Result<(), AppError> {
        if self.switching_workspace {
            return Err(auth_error(
                "WORKSPACE_RESTART_REQUIRED",
                "Reopen Billify to finish switching workspaces.",
            ));
        }
        Ok(())
    }

    fn set_remember_until(&self, until: i64) -> Result<(), AppError> {
        let user_id = self.user.as_ref().map(|user| user.id.clone());
        match user_id {
            Some(id) => self.db.execute(
                "UPDATE users SET remember_until = ?1 WHERE id = ?2",
                params![until, id],
            ),
            None => self.db.execute("UPDATE users SET remember_until = 0", []),
        }
        .map_err(|_| AppError::internal("auth_remember_session"))?;
        Ok(())
    }

    fn can_signup(&self) -> Result<bool, AppError> {
        self.db
            .query_row("SELECT NOT EXISTS(SELECT 1 FROM users)", [], |row| {
                row.get(0)
            })
            .map_err(|_| AppError::internal("auth_owner_status"))
    }

    fn session(&self) -> Result<AuthSession, AppError> {
        Ok(AuthSession {
            user: self.user.clone(),
            can_signup: self.user.is_none() && self.can_signup()?,
            recovery_required: (self.user.is_some() && self.recovery_required).then_some(true),
        })
    }

    fn pending(&self, id: &str) -> Result<&PendingKit, AppError> {
        self.pending_kit
            .as_ref()
            .filter(|pending| pending.kit.id == id)
            .ok_or_else(stale_recovery)
    }

    fn create_owner(
        &self,
        username: &str,
        password_hash: &str,
        recovery_hash: &str,
    ) -> Result<AuthUser, AppError> {
        if !self.can_signup()? {
            return Err(signup_closed());
        }
        let user = AuthUser {
            id: Uuid::now_v7().to_string(),
            username: username.into(),
            role: role_as_str(Role::Owner).into(),
        };
        let inserted = self
            .db
            .execute(
                "INSERT INTO users (id, username, password_hash, role, is_active, created_at, recovery_hash)
                 SELECT ?1, ?2, ?3, 'owner', 1, ?4, ?5 WHERE NOT EXISTS (SELECT 1 FROM users)
                 ON CONFLICT(username) DO NOTHING",
                params![
                    user.id,
                    user.username,
                    password_hash,
                    Utc::now().to_rfc3339(),
                    recovery_hash,
                ],
            )
            .map_err(|_| AppError::internal("auth_create_owner"))?;
        if inserted == 0 {
            return Err(signup_closed());
        }
        Ok(user)
    }

    fn verify_login(&self, input: &AuthCredentials, now: i64) -> Result<AuthUser, AppError> {
        let (failures, retry_after): (i64, i64) = self
            .db
            .query_row(
                "SELECT failed_attempts, retry_after FROM auth_throttle WHERE singleton = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("auth_read_throttle"))?
            .unwrap_or((0, 0));
        if now < retry_after {
            return Err(auth_error(
                "AUTH_RATE_LIMITED",
                "Too many sign-in attempts. Wait 30 seconds and try again.",
            ));
        }

        let candidate = self
            .db
            .query_row(
                "SELECT id, username, role, password_hash FROM users WHERE username = ?1 AND is_active = 1",
                [normalize_username(&input.username).unwrap_or_default()],
                |row| {
                    Ok((
                        AuthUser {
                            id: row.get(0)?,
                            username: row.get(1)?,
                            role: row.get(2)?,
                        },
                        row.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(|_| AppError::internal("auth_read_user"))?;

        if let Some((user, hash)) = candidate
            && valid_password(&input.password)
        {
            if verify_secret(&input.password, &hash)? {
                if failures != 0 || retry_after != 0 {
                    self.set_throttle(0, 0)?;
                }
                return Ok(user);
            }
        }

        if failures + 1 >= FAILURE_LIMIT {
            self.set_throttle(0, now + COOLDOWN_SECONDS)?;
        } else {
            self.set_throttle(failures + 1, 0)?;
        }
        Err(invalid_credentials())
    }

    fn set_throttle(&self, failures: i64, retry_after: i64) -> Result<(), AppError> {
        self.db
            .execute(
                "INSERT INTO auth_throttle (singleton, failed_attempts, retry_after)
                 VALUES (1, ?1, ?2)
                 ON CONFLICT(singleton) DO UPDATE SET failed_attempts = excluded.failed_attempts, retry_after = excluded.retry_after",
                params![failures, retry_after],
            )
            .map_err(|_| AppError::internal("auth_throttle"))?;
        Ok(())
    }

    fn load_user(&self, id: &str) -> Result<UserDto, AppError> {
        self.db
            .query_row(
                "SELECT id, username, role, is_active, created_at FROM users WHERE id = ?1",
                [id],
                |row| {
                    Ok(UserDto {
                        id: row.get(0)?,
                        username: row.get(1)?,
                        role: row.get(2)?,
                        is_active: row.get::<_, i64>(3)? != 0,
                        created_at: row.get(4)?,
                    })
                },
            )
            .optional()
            .map_err(|_| AppError::internal("auth_load_user"))?
            .ok_or_else(|| auth_error("AUTH_USER_NOT_FOUND", "User not found."))
    }

    fn ensure_other_owner(&self, id: &str) -> Result<(), AppError> {
        let others: i64 = self
            .db
            .query_row(
                "SELECT COUNT(*) FROM users WHERE role = 'owner' AND is_active = 1 AND id <> ?1",
                [id],
                |row| row.get(0),
            )
            .map_err(|_| AppError::internal("auth_count_owners"))?;
        if others == 0 {
            return Err(last_owner_error());
        }
        Ok(())
    }
}

fn map_last_owner_error(error: rusqlite::Error) -> AppError {
    if error.to_string().contains("at least one active owner") {
        last_owner_error()
    } else {
        AppError::internal("auth_update_user")
    }
}

fn last_owner_error() -> AppError {
    auth_error(
        "AUTH_LAST_OWNER",
        "The last active owner cannot be removed, deactivated or demoted.",
    )
}

fn validate_username(raw: &str) -> Result<String, AppError> {
    normalize_username(raw).ok_or_else(|| {
        auth_error(
            "AUTH_INVALID_USERNAME",
            "Use 3–64 ASCII letters, digits, periods, underscores, or hyphens for the username.",
        )
    })
}

fn validate_password(password: &str) -> Result<(), AppError> {
    if !valid_password(password) {
        return Err(auth_error(
            "AUTH_INVALID_PASSWORD",
            "Use a password of at least 8 characters and at most 1024 bytes.",
        ));
    }
    Ok(())
}

fn validate_role_for_management(role: Role) -> Result<(), AppError> {
    if parse_role(role_as_str(role)).is_none() {
        return Err(auth_error("AUTH_INVALID_ROLE", "Invalid role."));
    }
    Ok(())
}

fn normalize_username(username: &str) -> Option<String> {
    if username.len() > MAX_USERNAME_BYTES {
        return None;
    }
    let username = username.trim();
    (username.len() >= 3
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')))
    .then(|| username.to_ascii_lowercase())
}

fn valid_password(password: &str) -> bool {
    password.len() <= MAX_PASSWORD_BYTES && password.chars().nth(MIN_PASSWORD_CHARS - 1).is_some()
}

fn random_alphanumeric(length: usize) -> Result<String, AppError> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut result = String::with_capacity(length);
    while result.len() < length {
        let mut bytes = [0u8; 64];
        getrandom::fill(&mut bytes).map_err(|_| AppError::internal("auth_recovery_rng"))?;
        // 252 is the largest multiple of 36 below 256; reject the biased tail.
        for byte in bytes
            .into_iter()
            .filter(|byte| *byte < 252)
            .take(length - result.len())
        {
            result.push(ALPHABET[usize::from(byte) % ALPHABET.len()] as char);
        }
    }
    Ok(result)
}

fn normalize_recovery(raw: &str) -> Result<String, AppError> {
    let invalid = || {
        auth_error(
            "AUTH_RECOVERY_FORMAT",
            "Paste all 12 five-character recovery codes, separated by commas and in their original order.",
        )
    };
    if raw.len() > 4096 {
        return Err(invalid());
    }
    let mut secret = String::with_capacity(60);
    let mut count = 0;
    for code in raw.split(',') {
        let start = secret.len();
        for ch in code.chars().filter(|ch| !ch.is_whitespace()) {
            if !ch.is_ascii_alphanumeric() || secret.len() - start == 5 {
                return Err(invalid());
            }
            secret.push(ch.to_ascii_uppercase());
        }
        if secret.len() - start != 5 || count == 12 {
            return Err(invalid());
        }
        count += 1;
    }
    if count != 12 {
        return Err(invalid());
    }
    Ok(secret)
}

fn verify_secret(secret: &str, hash: &str) -> Result<bool, AppError> {
    let hash = PasswordHash::new(hash).map_err(|_| AppError::internal("auth_parse_hash"))?;
    match Argon2::default().verify_password(secret.as_bytes(), &hash) {
        Ok(()) => Ok(true),
        Err(argon2::password_hash::Error::Password) => Ok(false),
        Err(_) => Err(AppError::internal("auth_verify_hash")),
    }
}

fn stale_recovery() -> AppError {
    auth_error(
        "AUTH_RECOVERY_EXPIRED",
        "This recovery step is no longer valid. Start it again.",
    )
}

fn hash_password(password: &str) -> Result<String, AppError> {
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(|_| AppError::internal("auth_salt_rng"))?;
    let salt = SaltString::encode_b64(&salt).map_err(|_| AppError::internal("auth_salt_encode"))?;
    // RustCrypto defaults to Argon2id v19, with 19 MiB of memory and two iterations.
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|_| AppError::internal("auth_hash_password"))
}

fn auth_error(code: &str, message: &str) -> AppError {
    AppError {
        code: code.into(),
        message: message.into(),
        fields: None,
    }
}

fn signup_closed() -> AppError {
    auth_error(
        "AUTH_SIGNUP_CLOSED",
        "An owner account already exists. Sign in instead.",
    )
}

fn invalid_credentials() -> AppError {
    auth_error(
        "AUTH_INVALID_CREDENTIALS",
        "Incorrect username or password.",
    )
}

pub(crate) fn authentication_required() -> AppError {
    auth_error("AUTH_REQUIRED", "Sign in to continue.")
}

pub(crate) fn permission_denied() -> AppError {
    auth_error(
        "AUTH_FORBIDDEN",
        "Your role does not allow this action. Ask the shop owner.",
    )
}

/// Serializes tests that rely on the process-wide actor/role cells so parallel
/// test threads do not observe each other's sign-in state.
#[cfg(test)]
pub(crate) static TEST_STATE_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub(crate) fn lock_test_state() -> MutexGuard<'static, ()> {
    TEST_STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = " a long test password ";

    fn credentials(username: &str, password: &str) -> AuthCredentials {
        AuthCredentials {
            username: username.into(),
            password: password.into(),
        }
    }
    #[test]
    fn recovery_file_is_required_and_resets_credentials_without_replacing_the_account() {
        let _lock = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let auth = Auth::open(&dir.path().join("auth.sqlite")).unwrap();
        let kit = auth
            .prepare_recovery(Some(credentials("owner", PASSWORD)))
            .unwrap();
        let mut expected = kit.codes.join(",");
        assert_eq!(expected.len(), 71);
        assert_eq!(kit.codes.len(), 12);
        assert!(
            auth.save_recovery(&kit.id, |_| Ok(false))
                .unwrap()
                .is_none()
        );
        assert!(
            auth.save_recovery(&kit.id, |_| Err(AppError::internal("test_write")))
                .is_err()
        );
        assert!(auth.session().unwrap().can_signup);
        let path = dir.path().join("recovery.txt");
        let user = auth
            .save_recovery(&kit.id, |codes| {
                std::fs::write(&path, codes).unwrap();
                Ok(true)
            })
            .unwrap()
            .unwrap()
            .user
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
        let old_hash: String = auth
            .lock()
            .unwrap()
            .db
            .query_row(
                "SELECT recovery_hash FROM users WHERE id = ?1",
                [&user.id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(old_hash.starts_with("$argon2id$"));
        auth.logout().unwrap();
        let mut reordered = kit.codes.clone();
        reordered.rotate_left(1);
        assert!(auth.verify_recovery(&reordered.join(",")).is_err());
        assert!(auth.verify_recovery(&kit.codes.concat()).is_err());
        expected = expected.replace(',', ",  \n").to_ascii_lowercase();
        let grant = auth.verify_recovery(&expected).unwrap();
        assert_eq!(grant.username, "owner");
        let replacement = credentials("new-owner", "a new password");
        assert!(auth.reset_with_recovery("invalid", &replacement).is_err());
        auth.reset_with_recovery(&grant.token, &replacement)
            .unwrap();
        assert!(
            auth.reset_with_recovery(&grant.token, &replacement)
                .is_err()
        );
        assert!(auth.session().unwrap().user.is_none());
        assert!(auth.login(&credentials("owner", PASSWORD), false).is_err());
        assert_eq!(
            auth.login(&replacement, false).unwrap().user.unwrap().id,
            user.id
        );
        let new_hash: String = auth
            .lock()
            .unwrap()
            .db
            .query_row(
                "SELECT recovery_hash FROM users WHERE id = ?1",
                [&user.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(old_hash, new_hash);
    }

    #[test]
    fn signup_validation_bounds() {
        let _state = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let auth = Auth::open(&dir.path().join("auth.sqlite")).unwrap();
        for name in ["ab", "some one", "éclair", &"a".repeat(65)] {
            let err = auth.signup(&credentials(name, PASSWORD)).err().unwrap();
            assert_eq!(err.code, "AUTH_INVALID_USERNAME");
        }
        for password in ["1234567", &"é".repeat(513)] {
            let err = auth.signup(&credentials("owner", password)).err().unwrap();
            assert_eq!(err.code, "AUTH_INVALID_PASSWORD");
        }
        assert!(valid_password("éééééééé"));
        assert!(valid_password(&"a".repeat(1024)));
        assert!(auth.session().unwrap().can_signup);
    }

    #[test]
    fn owner_persists_but_session_does_not() {
        let _state = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auth.sqlite");
        let auth = Auth::open(&path).unwrap();
        let session = auth.session().unwrap();
        assert!(session.user.is_none() && session.can_signup);
        let id = std::thread::scope(|scope| {
            let first = scope.spawn(|| auth.signup(&credentials("  Acme.Owner  ", PASSWORD)));
            let second = scope.spawn(|| auth.signup(&credentials("  Acme.Owner  ", PASSWORD)));
            match (first.join().unwrap(), second.join().unwrap()) {
                (Ok(session), Err(error)) | (Err(error), Ok(session)) => {
                    assert_eq!(error.code, "AUTH_SIGNUP_CLOSED");
                    assert!(!session.can_signup);
                    let user = session.user.unwrap();
                    assert_eq!(user.username, "acme.owner");
                    user.id
                }
                _ => panic!("exactly one signup must succeed"),
            }
        });
        assert_eq!(Uuid::parse_str(&id).unwrap().get_version_num(), 7);
        assert!(auth.is_signed_in());
        let (phc, created_at): (String, String) = auth
            .lock()
            .unwrap()
            .db
            .query_row("SELECT password_hash, created_at FROM users", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        let hash = PasswordHash::new(&phc).unwrap();
        assert_eq!(hash.algorithm.as_str(), "argon2id");
        assert!(hash.salt.is_some());
        assert_ne!(
            hash.salt,
            PasswordHash::new(&hash_password(PASSWORD).unwrap())
                .unwrap()
                .salt
        );
        assert_eq!(
            chrono::DateTime::parse_from_rfc3339(&created_at)
                .unwrap()
                .offset()
                .local_minus_utc(),
            0
        );
        assert_eq!(auth.session().unwrap().user.unwrap().id, id);
        drop(auth);

        let auth = Auth::open(&path).unwrap();
        let session = auth.session().unwrap();
        assert!(session.user.is_none() && !session.can_signup);
        assert!(!auth.is_signed_in());
        for input in [
            credentials("acme.owner", PASSWORD.trim()),
            credentials("someone-else", PASSWORD),
        ] {
            let error = auth.login(&input, false).err().unwrap();
            assert_eq!(error.code, "AUTH_INVALID_CREDENTIALS");
            assert_eq!(error.message, "Incorrect username or password.");
        }
        assert_eq!(
            auth.login(&credentials("ACME.OWNER", PASSWORD), false)
                .unwrap()
                .user
                .unwrap()
                .id,
            id
        );
        let session = auth.logout().unwrap();
        assert!(session.user.is_none() && !session.can_signup);
        assert!(!auth.is_signed_in());
        assert!(auth.logout().unwrap().user.is_none());
    }

    #[test]
    fn remembered_sign_in_survives_restart_and_logout_revokes_it() {
        let _state = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auth.sqlite");
        let owner = credentials("owner", PASSWORD);
        let auth = Auth::open(&path).unwrap();
        let id = auth.signup(&owner).unwrap().user.unwrap().id;
        auth.logout().unwrap();
        assert!(
            auth.login(&credentials("owner", "wrong password"), true)
                .is_err()
        );
        drop(auth);

        let auth = Auth::open(&path).unwrap();
        assert!(!auth.is_signed_in());
        auth.login(&owner, true).unwrap();
        drop(auth);

        let auth = Auth::open(&path).unwrap();
        assert!(auth.is_signed_in());
        assert_eq!(auth.session().unwrap().user.unwrap().id, id);
        assert!(auth.logout().unwrap().user.is_none());
        drop(auth);

        let auth = Auth::open(&path).unwrap();
        assert!(!auth.is_signed_in());
        let session = auth.session().unwrap();
        assert!(session.user.is_none() && !session.can_signup);
    }

    #[test]
    fn expired_or_unchecked_remembered_sign_in_is_not_restored() {
        let _state = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auth.sqlite");
        let owner = credentials("owner", PASSWORD);
        let auth = Auth::open(&path).unwrap();
        auth.signup(&owner).unwrap();
        auth.login(&owner, true).unwrap();
        auth.lock()
            .unwrap()
            .set_remember_until(Utc::now().timestamp())
            .unwrap();
        drop(auth);

        let auth = Auth::open(&path).unwrap();
        assert!(!auth.is_signed_in());
        auth.login(&owner, true).unwrap();
        auth.login(&owner, false).unwrap();
        assert!(auth.is_signed_in());
        drop(auth);
        assert!(!Auth::open(&path).unwrap().is_signed_in());
    }

    #[test]
    fn login_cooldown_persists_and_resets_after_success() {
        let _state = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auth.sqlite");
        let auth = Auth::open(&path).unwrap();
        let owner = credentials("owner", PASSWORD);
        auth.signup(&owner).unwrap();
        auth.logout().unwrap();
        for attempt in 0..FAILURE_LIMIT {
            let bad = credentials(&format!("guess-{attempt}"), "short");
            let err = auth.lock().unwrap().verify_login(&bad, 100).err().unwrap();
            assert_eq!(err.code, "AUTH_INVALID_CREDENTIALS");
        }
        drop(auth);
        let auth = Auth::open(&path).unwrap();
        let state = auth.lock().unwrap();
        let err = state
            .verify_login(&owner, 100 + COOLDOWN_SECONDS - 1)
            .err()
            .unwrap();
        assert_eq!(err.code, "AUTH_RATE_LIMITED");
        state.verify_login(&owner, 100 + COOLDOWN_SECONDS).unwrap();
        let throttle: (i64, i64) = state
            .db
            .query_row(
                "SELECT failed_attempts, retry_after FROM users",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(throttle, (0, 0));
    }

    #[test]
    fn logout_revokes_access_without_querying_the_database() {
        let _state = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let auth = Auth::open(&dir.path().join("auth.sqlite")).unwrap();
        auth.signup(&credentials("owner", PASSWORD)).unwrap();
        auth.lock()
            .unwrap()
            .db
            .execute("DROP TABLE users", [])
            .unwrap();
        let session = auth.logout().unwrap();
        assert!(session.user.is_none());
        assert!(!session.can_signup);
        assert!(!auth.is_signed_in());
        assert!(auth.lock().unwrap().user.is_none());
    }

    #[test]
    fn existing_business_can_be_claimed_and_business_data_excludes_auth() {
        let _state = lock_test_state();
        use crate::services::{data_safety, setup};
        use serde_json::json;
        use std::{fs::File, io::Read};

        let dir = tempfile::tempdir().unwrap();
        let business_db = crate::db::open(&dir.path().join("billing.sqlite")).unwrap();
        let setup_input = serde_json::from_value(json!({
            "legal_name": "Existing Business", "registration_type": "unregistered", "state_code": "27",
            "fy_label": "2026-27", "fy_start_date": "2026-04-01", "fy_end_date": "2027-03-31",
            "sales_invoice_prefix": "INV", "credit_note_prefix": "CN", "debit_note_prefix": "DN",
            "quotation_prefix": "QT", "purchase_invoice_prefix": "PINV", "receipt_prefix": "RCPT",
            "payment_prefix": "PAY"
        })).unwrap();
        let before = setup::complete_setup(&business_db, setup_input).unwrap();
        assert!(before.is_complete);

        let auth_path = dir.path().join("auth.sqlite");
        let auth = Auth::open(&auth_path).unwrap();
        assert!(auth.session().unwrap().can_signup);
        let owner = credentials("backup-isolation-owner", PASSWORD);
        let id = auth.signup(&owner).unwrap().user.unwrap().id;
        let after = setup::get_setup_status(&business_db).unwrap();
        assert!(after.is_complete);
        assert_eq!(after.business_id, before.business_id);
        assert_eq!(after.financial_year_id, before.financial_year_id);

        let contains_owner = |bytes: &[u8]| {
            [owner.username.as_str(), id.as_str(), "$argon2id$"]
                .iter()
                .any(|needle| {
                    bytes
                        .windows(needle.len())
                        .any(|window| window == needle.as_bytes())
                })
        };
        let mut backup = Vec::new();
        data_safety::backup_to_writer(&business_db, dir.path(), &mut backup, None).unwrap();
        assert!(!contains_owner(&backup));
        let export = dir.path().join("data.zip");
        data_safety::export_all_data(&business_db, dir.path(), &export).unwrap();
        let mut archive = zip::ZipArchive::new(File::open(export).unwrap()).unwrap();
        for index in 0..archive.len() {
            let mut bytes = Vec::new();
            archive
                .by_index(index)
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            assert!(!contains_owner(&bytes));
        }
        data_safety::stage_restore(&business_db, dir.path(), backup.as_slice(), None).unwrap();
        assert!(data_safety::apply_pending_restore(&business_db, dir.path()).unwrap());
        drop(auth);
        let auth = Auth::open(&auth_path).unwrap();
        assert!(!auth.session().unwrap().can_signup);
        assert_eq!(auth.login(&owner, false).unwrap().user.unwrap().id, id);
    }

    fn create_user(auth: &Auth, username: &str, role: &str) -> UserDto {
        auth.create_user(CreateUserInput {
            username: username.into(),
            password: PASSWORD.into(),
            role: role.into(),
        })
        .unwrap()
    }

    #[test]
    fn owner_signup_assigns_owner_role_and_user_management_keeps_last_owner() {
        let _state = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let auth = Auth::open(&dir.path().join("auth.sqlite")).unwrap();
        let owner = auth
            .signup(&credentials("owner", PASSWORD))
            .unwrap()
            .user
            .unwrap();
        assert_eq!(owner.role, "owner");
        let cashier = create_user(&auth, "cashier1", "cashier");
        assert_eq!(cashier.role, "cashier");
        assert_eq!(auth.list_users().unwrap().len(), 2);
        assert_eq!(
            auth.create_user(CreateUserInput {
                username: "cashier1".into(),
                password: PASSWORD.into(),
                role: "cashier".into(),
            })
            .err()
            .unwrap()
            .code,
            "AUTH_USERNAME_EXISTS"
        );
        // Demoting or deactivating the last active owner is refused.
        assert_eq!(
            auth.update_user_role(&owner.id, "accountant")
                .err()
                .unwrap()
                .code,
            "AUTH_LAST_OWNER"
        );
        assert_eq!(
            auth.set_user_active(&owner.id, false).err().unwrap().code,
            "AUTH_LAST_OWNER"
        );
        // With a second owner, the first can be demoted.
        let owner2 = create_user(&auth, "owner2", "owner");
        let demoted = auth.update_user_role(&owner.id, "accountant").unwrap();
        assert_eq!(demoted.role, "accountant");
        assert_eq!(
            auth.update_user_role(&owner2.id, "cashier")
                .err()
                .unwrap()
                .code,
            "AUTH_LAST_OWNER"
        );
        auth.set_user_active(&cashier.id, false).unwrap();
        assert!(
            !auth
                .list_users()
                .unwrap()
                .iter()
                .find(|u| u.id == cashier.id)
                .unwrap()
                .is_active
        );
        // Deactivated users cannot sign in.
        assert_eq!(
            auth.login(&credentials("cashier1", PASSWORD), false)
                .err()
                .unwrap()
                .code,
            "AUTH_INVALID_CREDENTIALS"
        );
        // Hard delete is blocked by the trigger.
        let err = auth
            .lock()
            .unwrap()
            .db
            .execute("DELETE FROM users WHERE id = ?1", [&cashier.id])
            .unwrap_err();
        assert!(err.to_string().contains("cannot be hard-deleted"));
    }

    #[test]
    fn each_role_logs_in_with_its_role_and_actor_includes_username() {
        let _state = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let auth = Auth::open(&dir.path().join("auth.sqlite")).unwrap();
        auth.signup(&credentials("owner", PASSWORD)).unwrap();
        create_user(&auth, "books", "accountant");
        assert_eq!(current_actor().as_deref(), Some("owner"));
        auth.logout().unwrap();
        assert_eq!(current_actor(), None);
        let session = auth.login(&credentials("books", PASSWORD), false).unwrap();
        assert_eq!(session.user.unwrap().role, "accountant");
        assert_eq!(current_actor().as_deref(), Some("books"));
        auth.set_user_active(
            &auth
                .list_users()
                .unwrap()
                .iter()
                .find(|u| u.username == "books")
                .unwrap()
                .id,
            false,
        )
        .unwrap();
        // Deactivating the signed-in user clears the active actor when it was themselves.
        assert!(auth.current_user().is_none());
    }

    #[test]
    fn reset_password_hashes_new_password_and_rejects_bad_input() {
        let _state = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let auth = Auth::open(&dir.path().join("auth.sqlite")).unwrap();
        auth.signup(&credentials("owner", PASSWORD)).unwrap();
        let user = create_user(&auth, "stock", "stock_keeper");
        assert_eq!(
            auth.reset_user_password(&user.id, "short")
                .err()
                .unwrap()
                .code,
            "AUTH_INVALID_PASSWORD"
        );
        auth.reset_user_password(&user.id, "a new long password")
            .unwrap();
        auth.logout().unwrap();
        assert!(auth.login(&credentials("stock", PASSWORD), false).is_err());
        assert!(
            auth.login(&credentials("stock", "a new long password"), false)
                .is_ok()
        );
    }

    #[test]
    fn invalid_role_is_rejected() {
        let _state = lock_test_state();
        let dir = tempfile::tempdir().unwrap();
        let auth = Auth::open(&dir.path().join("auth.sqlite")).unwrap();
        auth.signup(&credentials("owner", PASSWORD)).unwrap();
        let err = auth
            .create_user(CreateUserInput {
                username: "weird".into(),
                password: PASSWORD.into(),
                role: "admin".into(),
            })
            .err()
            .unwrap();
        assert_eq!(err.code, "AUTH_INVALID_ROLE");
    }
}
