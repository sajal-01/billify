// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Edition and plan provider (R01 Stage 1).
//!
//! One binary serves both editions. The edition is a runtime setting enforced
//! here in Rust; the UI only reflects what this module returns. The first
//! provider is the developer switch. A licence-backed provider can replace
//! [`DeveloperEditionProvider`] later without any UI change.

use super::{AppError, audit::record_audit};
use crate::db::Database;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum Edition {
    Free,
    Cloud,
}

impl Edition {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Cloud => "cloud",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "free" => Some(Self::Free),
            "cloud" => Some(Self::Cloud),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct EditionInfo {
    pub edition: Edition,
    pub plan_name: String,
    pub status: String,
    pub source: String,
}

/// Source of the active edition. Implementations may read a developer switch
/// (now) or a signed licence (later).
pub trait EditionProvider {
    fn current(&self, db: &Database) -> Result<EditionInfo, AppError>;
}

/// The developer-mode edition switch used in `dev` channel builds.
pub struct DeveloperEditionProvider;

impl EditionProvider for DeveloperEditionProvider {
    fn current(&self, db: &Database) -> Result<EditionInfo, AppError> {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("edition_lock"))?;
        let (edition, plan_name, status): (String, String, String) = conn
            .query_row(
                "SELECT edition, plan_name, status FROM edition_settings WHERE singleton = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .map_err(|_| AppError::internal("edition_read"))?;
        let edition = Edition::parse(&edition).ok_or_else(|| AppError {
            code: "EDITION_INVALID".into(),
            message: "The stored edition setting is not valid.".into(),
            fields: None,
        })?;
        Ok(EditionInfo {
            edition,
            plan_name,
            status,
            source: "developer".into(),
        })
    }
}

pub fn current_edition(db: &Database) -> Result<EditionInfo, AppError> {
    DeveloperEditionProvider.current(db)
}

pub fn edition(db: &Database) -> Result<Edition, AppError> {
    Ok(current_edition(db)?.edition)
}

pub fn is_cloud(db: &Database) -> Result<bool, AppError> {
    Ok(edition(db)? == Edition::Cloud)
}

/// Guard for every Cloud-only command. Free edition gets a clear, stable error
/// instead of a silent no-op.
pub fn require_cloud(db: &Database) -> Result<(), AppError> {
    if is_cloud(db)? {
        Ok(())
    } else {
        Err(AppError {
            code: "CLOUD_EDITION_REQUIRED".into(),
            message:
                "This feature is available in the Cloud edition only. Switch to Cloud to use it."
                    .into(),
            fields: None,
        })
    }
}

/// Switch the developer edition. Records an audit entry in the same
/// transaction. Switching to Cloud enables Cloud-only behaviour only: it
/// creates no account and syncs nothing.
pub fn set_edition(
    db: &Database,
    edition: Edition,
    actor: Option<&str>,
) -> Result<EditionInfo, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("edition_lock"))?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("edition_transaction"))?;
    let device_id: String = tx
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton = 1",
            [],
            |row| row.get(0),
        )
        .map_err(|_| AppError::internal("edition_device"))?;
    let previous: Option<(String, String, String)> = tx
        .query_row(
            "SELECT edition, plan_name, status FROM edition_settings WHERE singleton = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("edition_read"))?;
    let (plan_name, status) = match edition {
        Edition::Free => ("Offline", "active"),
        Edition::Cloud => ("Active", "active"),
    };
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "INSERT INTO edition_settings (singleton, edition, plan_name, status, updated_by, updated_at)
         VALUES (1, ?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(singleton) DO UPDATE SET
            edition = excluded.edition,
            plan_name = excluded.plan_name,
            status = excluded.status,
            updated_by = excluded.updated_by,
            updated_at = excluded.updated_at",
        params![edition.as_str(), plan_name, status, actor, now],
    )
    .map_err(|_| AppError::internal("edition_write"))?;
    let before = previous.map(|(edition, plan_name, status)| {
        serde_json::json!({
            "edition": edition,
            "plan_name": plan_name,
            "status": status,
            "source": "developer",
        })
        .to_string()
    });
    let after = serde_json::json!({
        "edition": edition.as_str(),
        "plan_name": plan_name,
        "status": status,
        "source": "developer",
    })
    .to_string();
    record_audit(
        &tx,
        "edition_settings",
        "1",
        "update",
        actor,
        before.as_deref(),
        Some(&after),
        &device_id,
    )
    .map_err(|_| AppError::internal("edition_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("edition_commit"))?;
    Ok(EditionInfo {
        edition,
        plan_name: plan_name.into(),
        status: status.into(),
        source: "developer".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db() -> (tempfile::TempDir, Database) {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::db::open(&temp.path().join("billing.sqlite")).unwrap();
        (temp, db)
    }

    #[test]
    fn defaults_to_free_offline_from_developer_provider() {
        let (_temp, db) = temp_db();
        let info = current_edition(&db).unwrap();
        assert_eq!(info.edition, Edition::Free);
        assert_eq!(info.plan_name, "Offline");
        assert_eq!(info.status, "active");
        assert_eq!(info.source, "developer");
    }

    #[test]
    fn switching_to_cloud_updates_plan_and_audits() {
        let (_temp, db) = temp_db();
        let info = set_edition(&db, Edition::Cloud, Some("owner")).unwrap();
        assert_eq!(info.edition, Edition::Cloud);
        assert_eq!(info.plan_name, "Active");
        assert_eq!(info.source, "developer");
        assert_eq!(edition(&db).unwrap(), Edition::Cloud);
        let conn = db.0.lock().unwrap();
        let (action, after): (String, String) = conn
            .query_row(
                "SELECT action, after_json FROM audit_log WHERE entity = 'edition_settings'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(action, "update");
        let after: serde_json::Value = serde_json::from_str(&after).unwrap();
        assert_eq!(after["edition"], "cloud");
        assert_eq!(after["plan_name"], "Active");
    }

    #[test]
    fn cloud_only_guard_rejects_free_with_clear_code() {
        let (_temp, db) = temp_db();
        let error = require_cloud(&db).unwrap_err();
        assert_eq!(error.code, "CLOUD_EDITION_REQUIRED");
        assert!(error.message.contains("Cloud edition"));
        set_edition(&db, Edition::Cloud, None).unwrap();
        require_cloud(&db).unwrap();
    }
}
