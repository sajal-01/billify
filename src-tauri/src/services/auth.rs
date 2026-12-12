// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use super::AppError;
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
        Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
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
}

#[derive(Serialize, Type)]
pub struct AuthSession {
    pub user: Option<AuthUser>,
    pub can_signup: bool,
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
}

impl Auth {
    pub(crate) fn open(path: &Path) -> DbResult<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        Migrations::new(vec![
            M::up(include_str!("auth_v1.sql")),
            M::up(include_str!("auth_v2.sql")),
        ])
        .to_latest(&mut db)?;
        let now = Utc::now().timestamp();
        db.execute(
            "UPDATE users SET remember_until = 0 WHERE remember_until > 0 AND remember_until <= ?1",
            [now],
        )?;
        let user = db
            .query_row(
                "SELECT id, username FROM users WHERE singleton = 1 AND remember_until > ?1",
                [now],
                |row| {
                    Ok(AuthUser {
                        id: row.get(0)?,
                        username: row.get(1)?,
                    })
                },
            )
            .optional()?;
        let remembered = user.is_some();
        Ok(Self {
            state: Mutex::new(AuthState {
                db,
                user,
                remembered,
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

    pub(crate) fn session(&self) -> Result<AuthSession, AppError> {
        self.lock()?.session()
    }

    pub(crate) fn signup(&self, input: &AuthCredentials) -> Result<AuthSession, AppError> {
        let mut state = self.lock()?;
        let user = state.create_owner(input)?;
        Ok(self.sign_in(&mut state, user))
    }

    pub(crate) fn login(
        &self,
        input: &AuthCredentials,
        remember_me: bool,
    ) -> Result<AuthSession, AppError> {
        let mut state = self.lock()?;
        let now = Utc::now().timestamp();
        let user = state.verify_login(input, now)?;
        if remember_me || state.remembered {
            state.set_remember_until(if remember_me {
                now + REMEMBER_SECONDS
            } else {
                0
            })?;
            state.remembered = remember_me;
        }
        Ok(self.sign_in(&mut state, user))
    }

    fn sign_in(&self, state: &mut AuthState, user: AuthUser) -> AuthSession {
        state.user = Some(user.clone());
        self.signed_in.store(true, Ordering::Release);
        AuthSession {
            user: Some(user),
            can_signup: false,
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
        if state.user.take().is_some() {
            return Ok(AuthSession {
                user: None,
                can_signup: false,
            });
        }
        state.session()
    }
}

impl AuthState {
    fn set_remember_until(&self, until: i64) -> Result<(), AppError> {
        self.db
            .execute(
                "UPDATE users SET remember_until = ?1 WHERE singleton = 1",
                [until],
            )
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
        })
    }

    fn create_owner(&self, input: &AuthCredentials) -> Result<AuthUser, AppError> {
        if !self.can_signup()? {
            return Err(signup_closed());
        }
        let username = normalize_username(&input.username).ok_or_else(|| {
            auth_error(
                "AUTH_INVALID_USERNAME",
                "Use 3–64 ASCII letters, digits, periods, underscores, or hyphens for the username.",
            )
        })?;
        if !valid_password(&input.password) {
            return Err(auth_error(
                "AUTH_INVALID_PASSWORD",
                "Use a password of at least 8 characters and at most 1024 bytes.",
            ));
        }
        let password_hash = hash_password(&input.password)?;
        let user = AuthUser {
            id: Uuid::now_v7().to_string(),
            username,
        };
        let inserted = self
            .db
            .execute(
                "INSERT INTO users (singleton, id, username, password_hash, created_at)
             VALUES (1, ?1, ?2, ?3, ?4) ON CONFLICT(singleton) DO NOTHING",
                params![
                    user.id,
                    user.username,
                    password_hash,
                    Utc::now().to_rfc3339()
                ],
            )
            .map_err(|_| AppError::internal("auth_create_owner"))?;
        if inserted == 0 {
            return Err(signup_closed());
        }
        Ok(user)
    }

    fn verify_login(&self, input: &AuthCredentials, now: i64) -> Result<AuthUser, AppError> {
        let owner = self.db.query_row(
            "SELECT id, username, password_hash, failed_attempts, retry_after FROM users WHERE singleton = 1",
            [],
            |row| {
                Ok((AuthUser { id: row.get(0)?, username: row.get(1)? },
                    row.get::<_, String>(2)?, row.get::<_, i64>(3)?, row.get::<_, i64>(4)?))
            },
        ).optional().map_err(|_| AppError::internal("auth_read_owner"))?;
        let Some((user, hash, failures, retry_after)) = owner else {
            return Err(invalid_credentials());
        };
        if now < retry_after {
            return Err(auth_error(
                "AUTH_RATE_LIMITED",
                "Too many sign-in attempts. Wait 30 seconds and try again.",
            ));
        }

        if let Some(username) = normalize_username(&input.username)
            && valid_password(&input.password)
        {
            // Verify for every well-formed username, not just the correct one.
            let hash =
                PasswordHash::new(&hash).map_err(|_| AppError::internal("auth_parse_hash"))?;
            let matched = match Argon2::default().verify_password(input.password.as_bytes(), &hash)
            {
                Ok(()) => true,
                Err(argon2::password_hash::Error::Password) => false,
                Err(_) => return Err(AppError::internal("auth_verify_hash")),
            };
            if matched && username == user.username {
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
                "UPDATE users SET failed_attempts = ?1, retry_after = ?2 WHERE singleton = 1",
                params![failures, retry_after],
            )
            .map_err(|_| AppError::internal("auth_throttle"))?;
        Ok(())
    }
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
    fn signup_validation_bounds() {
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
}
