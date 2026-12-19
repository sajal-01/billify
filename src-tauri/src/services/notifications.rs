// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Notification center persistence and per-device notification settings (R01 Stage 2).
//!
//! Due-bill notifications remain computed when the app opens. This module
//! stores non-computed items (update notices, test notifications, future
//! system events) with read/dismissed state and an optional action.

use super::{AppError, audit::record_audit};
use crate::db::Database;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use specta::Type;

pub const MAX_TITLE_CHARS: usize = 120;
pub const MAX_BODY_CHARS: usize = 600;
const MAX_KIND_CHARS: usize = 64;
const MAX_DEDUPE_CHARS: usize = 200;
const LIST_LIMIT: i64 = 200;

pub const TOAST_POSITIONS: [&str; 6] = [
    "top-center",
    "bottom-center",
    "top-left",
    "bottom-left",
    "top-right",
    "bottom-right",
];

/// Actions the frontend knows how to perform. Anything else is rejected so a
/// stored row can never smuggle an arbitrary route or URL into the UI.
pub const ALLOWED_ACTIONS: [&str; 4] = [
    "open_update_panel",
    "open_updates_settings",
    "open_data_backup",
    "open_notifications",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum NotificationSeverity {
    Info,
    Success,
    Warning,
    Error,
}

impl NotificationSeverity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "info" => Some(Self::Info),
            "success" => Some(Self::Success),
            "warning" => Some(Self::Warning),
            "error" => Some(Self::Error),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct NotificationDto {
    pub id: String,
    pub kind: String,
    pub severity: NotificationSeverity,
    pub title: String,
    pub body: String,
    pub created: String,
    pub read: bool,
    pub dismissed: bool,
    pub dedupe_key: Option<String>,
    pub action: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct NotificationInput {
    pub kind: String,
    pub severity: NotificationSeverity,
    pub title: String,
    pub body: String,
    pub dedupe_key: Option<String>,
    pub action: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct NotificationSettings {
    pub toast_enabled: bool,
    pub toast_position: String,
}

fn validation(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(field.to_owned(), message.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: "Some fields need attention.".into(),
        fields: Some(fields),
    }
}

fn clean_text(value: &str, max_chars: usize) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect::<String>()
        .trim()
        .chars()
        .take(max_chars)
        .collect()
}

fn row_to_dto(row: &rusqlite::Row<'_>) -> rusqlite::Result<NotificationDto> {
    let severity: String = row.get(2)?;
    Ok(NotificationDto {
        id: row.get(0)?,
        kind: row.get(1)?,
        severity: NotificationSeverity::parse(&severity).unwrap_or(NotificationSeverity::Info),
        title: row.get(3)?,
        body: row.get(4)?,
        created: row.get(5)?,
        read: row.get::<_, i64>(6)? == 1,
        dismissed: row.get::<_, i64>(7)? == 1,
        dedupe_key: row.get(8)?,
        action: row.get(9)?,
    })
}

/// Insert a persisted notification. A matching `dedupe_key` refreshes the
/// existing row and marks it unread/undismissed instead of duplicating it.
pub fn push(db: &Database, input: NotificationInput) -> Result<NotificationDto, AppError> {
    let kind = clean_text(&input.kind, MAX_KIND_CHARS);
    if kind.is_empty() {
        return Err(validation("kind", "Notification kind is required."));
    }
    let title = clean_text(&input.title, MAX_TITLE_CHARS);
    if title.is_empty() {
        return Err(validation("title", "Notification title is required."));
    }
    let body = clean_text(&input.body, MAX_BODY_CHARS);
    let dedupe_key = input
        .dedupe_key
        .as_deref()
        .map(|key| clean_text(key, MAX_DEDUPE_CHARS))
        .filter(|key| !key.is_empty());
    let action = match input.action.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(value) if ALLOWED_ACTIONS.contains(&value) => Some(value.to_owned()),
        Some(_) => {
            return Err(validation("action", "Unknown notification action."));
        }
    };
    let now = chrono::Utc::now().to_rfc3339();
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("notifications_lock"))?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("notifications_transaction"))?;
    let existing: Option<String> = if let Some(key) = dedupe_key.as_deref() {
        tx.query_row(
            "SELECT id FROM notifications WHERE dedupe_key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("notifications_dedupe"))?
    } else {
        None
    };
    let id = match existing {
        Some(id) => {
            tx.execute(
                "UPDATE notifications
                 SET kind = ?2, severity = ?3, title = ?4, body = ?5, created = ?6,
                     read = 0, dismissed = 0, action = ?7
                 WHERE id = ?1",
                params![id, kind, input.severity.as_str(), title, body, now, action],
            )
            .map_err(|_| AppError::internal("notifications_update"))?;
            id
        }
        None => {
            let id = uuid::Uuid::now_v7().to_string();
            tx.execute(
                "INSERT INTO notifications
                    (id, kind, severity, title, body, created, read, dismissed, dedupe_key, action)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, 0, ?7, ?8)",
                params![
                    id,
                    kind,
                    input.severity.as_str(),
                    title,
                    body,
                    now,
                    dedupe_key,
                    action
                ],
            )
            .map_err(|_| AppError::internal("notifications_insert"))?;
            id
        }
    };
    tx.commit()
        .map_err(|_| AppError::internal("notifications_commit"))?;
    let row = conn
        .query_row(
            "SELECT id, kind, severity, title, body, created, read, dismissed, dedupe_key, action
             FROM notifications WHERE id = ?1",
            [&id],
            row_to_dto,
        )
        .map_err(|_| AppError::internal("notifications_read"))?;
    Ok(row)
}

pub fn list(db: &Database, include_dismissed: bool) -> Result<Vec<NotificationDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("notifications_lock"))?;
    let mut stmt = conn
        .prepare(
            "SELECT id, kind, severity, title, body, created, read, dismissed, dedupe_key, action
             FROM notifications
             WHERE dismissed = 0 OR ?1 = 1
             ORDER BY created DESC, rowid DESC
             LIMIT ?2",
        )
        .map_err(|_| AppError::internal("notifications_prepare"))?;
    let rows = stmt
        .query_map(params![include_dismissed, LIST_LIMIT], row_to_dto)
        .map_err(|_| AppError::internal("notifications_query"))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|_| AppError::internal("notifications_collect"))
}

pub fn mark_read(db: &Database, id: &str) -> Result<(), AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("notifications_lock"))?;
    let changed = conn
        .execute("UPDATE notifications SET read = 1 WHERE id = ?1", [id])
        .map_err(|_| AppError::internal("notifications_mark_read"))?;
    if changed == 0 {
        return Err(AppError {
            code: "NOTIFICATION_NOT_FOUND".into(),
            message: "That notification no longer exists.".into(),
            fields: None,
        });
    }
    Ok(())
}

pub fn mark_all_read(db: &Database) -> Result<u32, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("notifications_lock"))?;
    let changed = conn
        .execute("UPDATE notifications SET read = 1 WHERE read = 0", [])
        .map_err(|_| AppError::internal("notifications_mark_all_read"))?;
    Ok(u32::try_from(changed).unwrap_or(u32::MAX))
}

pub fn dismiss(db: &Database, id: &str) -> Result<(), AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("notifications_lock"))?;
    let changed = conn
        .execute("UPDATE notifications SET dismissed = 1 WHERE id = ?1", [id])
        .map_err(|_| AppError::internal("notifications_dismiss"))?;
    if changed == 0 {
        return Err(AppError {
            code: "NOTIFICATION_NOT_FOUND".into(),
            message: "That notification no longer exists.".into(),
            fields: None,
        });
    }
    Ok(())
}

/// Clear the notification center by dismissing every active item.
pub fn clear(db: &Database) -> Result<u32, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("notifications_lock"))?;
    let changed = conn
        .execute(
            "UPDATE notifications SET dismissed = 1 WHERE dismissed = 0",
            [],
        )
        .map_err(|_| AppError::internal("notifications_clear"))?;
    Ok(u32::try_from(changed).unwrap_or(u32::MAX))
}

pub fn get_settings(db: &Database) -> Result<NotificationSettings, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("notifications_lock"))?;
    let (toast_enabled, toast_position): (i64, String) = conn
        .query_row(
            "SELECT toast_enabled, toast_position FROM notification_settings WHERE singleton = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| AppError::internal("notification_settings_read"))?;
    Ok(NotificationSettings {
        toast_enabled: toast_enabled == 1,
        toast_position,
    })
}

pub fn set_settings(
    db: &Database,
    settings: NotificationSettings,
    actor: Option<&str>,
) -> Result<NotificationSettings, AppError> {
    if !TOAST_POSITIONS.contains(&settings.toast_position.as_str()) {
        return Err(validation(
            "toast_position",
            "Choose one of the six notification positions.",
        ));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("notifications_lock"))?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("notification_settings_transaction"))?;
    let device_id: String = tx
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton = 1",
            [],
            |row| row.get(0),
        )
        .map_err(|_| AppError::internal("notification_settings_device"))?;
    let before: Option<(i64, String)> = tx
        .query_row(
            "SELECT toast_enabled, toast_position FROM notification_settings WHERE singleton = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("notification_settings_read"))?;
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "INSERT INTO notification_settings
            (singleton, toast_enabled, toast_position, updated_by, updated_at)
         VALUES (1, ?1, ?2, ?3, ?4)
         ON CONFLICT(singleton) DO UPDATE SET
            toast_enabled = excluded.toast_enabled,
            toast_position = excluded.toast_position,
            updated_by = excluded.updated_by,
            updated_at = excluded.updated_at",
        params![
            i64::from(settings.toast_enabled),
            settings.toast_position,
            actor,
            now
        ],
    )
    .map_err(|_| AppError::internal("notification_settings_write"))?;
    let before_json = before.map(|(enabled, position)| {
        serde_json::json!({"toast_enabled": enabled == 1, "toast_position": position}).to_string()
    });
    let after_json = serde_json::json!({
        "toast_enabled": settings.toast_enabled,
        "toast_position": settings.toast_position,
    })
    .to_string();
    record_audit(
        &tx,
        "notification_settings",
        "1",
        "update",
        actor,
        before_json.as_deref(),
        Some(&after_json),
        &device_id,
    )
    .map_err(|_| AppError::internal("notification_settings_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("notification_settings_commit"))?;
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db() -> (tempfile::TempDir, Database) {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::db::open(&temp.path().join("billing.sqlite")).unwrap();
        (temp, db)
    }

    fn sample(title: &str, dedupe: Option<&str>) -> NotificationInput {
        NotificationInput {
            kind: "update".into(),
            severity: NotificationSeverity::Info,
            title: title.into(),
            body: "A new version is available.".into(),
            dedupe_key: dedupe.map(str::to_owned),
            action: Some("open_update_panel".into()),
        }
    }

    #[test]
    fn push_list_read_dismiss_and_clear() {
        let (_temp, db) = temp_db();
        let first = push(&db, sample("Update 1", None)).unwrap();
        let second = push(&db, sample("Update 2", None)).unwrap();
        assert_eq!(list(&db, false).unwrap().len(), 2);
        mark_read(&db, &first.id).unwrap();
        let rows = list(&db, false).unwrap();
        assert!(rows.iter().find(|n| n.id == first.id).unwrap().read);
        assert_eq!(mark_all_read(&db).unwrap(), 1);
        dismiss(&db, &second.id).unwrap();
        let rows = list(&db, false).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, first.id);
        assert_eq!(list(&db, true).unwrap().len(), 2);
        assert_eq!(clear(&db).unwrap(), 1);
        assert!(list(&db, false).unwrap().is_empty());
    }

    #[test]
    fn dedupe_key_refreshes_existing_row_and_marks_unread() {
        let (_temp, db) = temp_db();
        let first = push(&db, sample("Update 1", Some("update:1.2.4"))).unwrap();
        mark_read(&db, &first.id).unwrap();
        let again = push(&db, sample("Update 1 refreshed", Some("update:1.2.4"))).unwrap();
        assert_eq!(first.id, again.id);
        assert!(!again.read);
        assert_eq!(again.title, "Update 1 refreshed");
        assert_eq!(list(&db, false).unwrap().len(), 1);
    }

    #[test]
    fn rejects_unknown_action_and_long_values_are_capped() {
        let (_temp, db) = temp_db();
        let mut bad = sample("Bad", None);
        bad.action = Some("https://evil.example".into());
        assert_eq!(push(&db, bad).unwrap_err().code, "VALIDATION_ERROR");
        let mut long = sample(&"x".repeat(500), None);
        long.body = "y".repeat(5000);
        let saved = push(&db, long).unwrap();
        assert_eq!(saved.title.chars().count(), MAX_TITLE_CHARS);
        assert_eq!(saved.body.chars().count(), MAX_BODY_CHARS);
    }

    #[test]
    fn settings_default_and_validate_positions() {
        let (_temp, db) = temp_db();
        let defaults = get_settings(&db).unwrap();
        assert!(defaults.toast_enabled);
        assert_eq!(defaults.toast_position, "top-right");
        for position in TOAST_POSITIONS {
            let saved = set_settings(
                &db,
                NotificationSettings {
                    toast_enabled: false,
                    toast_position: position.into(),
                },
                Some("owner"),
            )
            .unwrap();
            assert_eq!(saved.toast_position, position);
            assert!(!saved.toast_enabled);
        }
        let bad = set_settings(
            &db,
            NotificationSettings {
                toast_enabled: true,
                toast_position: "middle".into(),
            },
            None,
        )
        .unwrap_err();
        assert_eq!(bad.code, "VALIDATION_ERROR");
    }
}
