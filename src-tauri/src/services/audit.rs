// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Audit log service for recording entity changes.
//!
//! All business record mutations must call `record_audit` within the same
//! database transaction. The audit_log table is append-only, enforced by
//! SQLite triggers that block UPDATE and DELETE.

use super::AppError;
use rusqlite::{Connection, params};

/// Records an audit log entry within an existing transaction.
///
/// # Arguments
/// * `conn` - An active database connection (should be within a transaction)
/// * `entity` - Table/entity name (e.g. "parties", "items")
/// * `entity_id` - The primary key of the affected record
/// * `action` - One of: "create", "update", "delete", "restore"
/// * `actor` - Identifier of who performed the action (device_id for now)
/// * `before_json` - JSON snapshot before the change (None for creates)
/// * `after_json` - JSON snapshot after the change (None for hard deletes)
/// * `device_id` - Originating device identifier
#[allow(dead_code, clippy::too_many_arguments)] // Consumed by upcoming master-data and transaction services
pub fn record_audit(
    conn: &Connection,
    entity: &str,
    entity_id: &str,
    action: &str,
    actor: Option<&str>,
    before_json: Option<&str>,
    after_json: Option<&str>,
    device_id: &str,
) -> Result<(), rusqlite::Error> {
    let id = uuid::Uuid::now_v7().to_string();
    let at = chrono::Utc::now().to_rfc3339();
    // B11: attribute writes to the signed-in username unless the caller passed
    // an explicit non-device actor (for example `agent:<session>`).
    // Backup and export audit rows are copied into portable archives, which
    // must not carry the signed-in username (auth data stays on the device).
    let machine_entity = matches!(entity, "data_backup" | "data_export" | "backup_settings");
    let actor_owned: Option<String> = match actor {
        Some(value) if value != device_id => Some(value.to_owned()),
        _ if machine_entity => Some(device_id.to_owned()),
        _ => crate::services::auth::current_actor(),
    };
    let actor = actor_owned.as_deref().or(actor);
    conn.execute(
        "INSERT INTO audit_log (id, entity, entity_id, action, actor, before_json, after_json, device_id, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![id, entity, entity_id, action, actor, before_json, after_json, device_id, at],
    )?;
    Ok(())
}

use crate::db::Database;
use serde::{Deserialize, Serialize};
use specta::Type;

/// Filters for the audit viewer (AUD-01). All fields optional.
#[derive(Debug, Clone, Default, Deserialize, Serialize, Type)]
pub struct ListAuditLogInput {
    pub entity: Option<String>,
    pub action: Option<String>,
    pub actor: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub search: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AuditLogEntryDto {
    pub id: String,
    pub entity: String,
    pub entity_id: String,
    pub action: String,
    pub actor: Option<String>,
    pub before_json: Option<String>,
    pub after_json: Option<String>,
    pub device_id: String,
    pub at: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AuditLogPageDto {
    pub items: Vec<AuditLogEntryDto>,
    pub total: u32,
}

fn audit_where(input: &ListAuditLogInput) -> (String, Vec<String>) {
    let mut clauses: Vec<String> = vec!["1=1".into()];
    let mut params: Vec<String> = Vec::new();
    if let Some(v) = input
        .entity
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        clauses.push("entity = ?".into());
        params.push(v.to_owned());
    }
    if let Some(v) = input
        .action
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        clauses.push("action = ?".into());
        params.push(v.to_owned());
    }
    if let Some(v) = input
        .actor
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        clauses.push("COALESCE(actor, '') LIKE ?".into());
        params.push(format!("%{v}%"));
    }
    if let Some(v) = input
        .date_from
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        clauses.push("substr(at, 1, 10) >= ?".into());
        params.push(v.to_owned());
    }
    if let Some(v) = input
        .date_to
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        clauses.push("substr(at, 1, 10) <= ?".into());
        params.push(v.to_owned());
    }
    if let Some(v) = input
        .search
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        clauses.push("(entity LIKE ? OR entity_id LIKE ? OR COALESCE(actor, '') LIKE ? OR COALESCE(before_json, '') LIKE ? OR COALESCE(after_json, '') LIKE ?)".into());
        let like = format!("%{v}%");
        for _ in 0..5 {
            params.push(like.clone());
        }
    }
    (clauses.join(" AND "), params)
}

pub fn list_audit_log(
    db: &Database,
    input: ListAuditLogInput,
) -> Result<AuditLogPageDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (filter, params) = audit_where(&input);
    let total: i64 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM audit_log WHERE {filter}"),
            rusqlite::params_from_iter(params.iter()),
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("audit_count"))?;
    let limit = i64::from(input.limit.unwrap_or(100).clamp(1, 500));
    let offset = i64::from(input.offset.unwrap_or(0));
    let sql = format!(
        "SELECT id, entity, entity_id, action, actor, before_json, after_json, device_id, at
         FROM audit_log WHERE {filter}
         ORDER BY at DESC, rowid DESC LIMIT ? OFFSET ?"
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("audit_list_prepare"))?;
    let mut bind: Vec<String> = params;
    bind.push(limit.to_string());
    bind.push(offset.to_string());
    let rows = stmt
        .query_map(rusqlite::params_from_iter(bind.iter()), |row| {
            Ok(AuditLogEntryDto {
                id: row.get(0)?,
                entity: row.get(1)?,
                entity_id: row.get(2)?,
                action: row.get(3)?,
                actor: row.get(4)?,
                before_json: row.get(5)?,
                after_json: row.get(6)?,
                device_id: row.get(7)?,
                at: row.get(8)?,
            })
        })
        .map_err(|_| AppError::internal("audit_list_query"))?;
    let items = rows
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|_| AppError::internal("audit_list_collect"))?;
    Ok(AuditLogPageDto {
        items,
        total: u32::try_from(total).unwrap_or(u32::MAX),
    })
}

fn csv_cell(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

pub fn export_audit_log(db: &Database, input: ListAuditLogInput) -> Result<String, AppError> {
    let mut export = input;
    export.limit = Some(500);
    export.offset = Some(0);
    let page = list_audit_log(db, export)?;
    let mut out =
        String::from("at,actor,entity,entity_id,action,before_json,after_json,device_id\n");
    for row in page.items {
        let cells = [
            row.at,
            row.actor.unwrap_or_default(),
            row.entity,
            row.entity_id,
            row.action,
            row.before_json.unwrap_or_default(),
            row.after_json.unwrap_or_default(),
            row.device_id,
        ];
        out.push_str(
            &cells
                .iter()
                .map(|c| csv_cell(c))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
        let migrations = crate::db::migrations_for_test();
        migrations.to_latest(&mut conn).unwrap();
        conn
    }

    #[test]
    fn record_audit_inserts_entry() {
        let conn = test_db();
        record_audit(
            &conn,
            "parties",
            "test-id-123",
            "create",
            Some("device-1"),
            None,
            Some(r#"{"name":"Test Party"}"#),
            "device-1",
        )
        .unwrap();

        let (entity, action): (String, String) = conn
            .query_row(
                "SELECT entity, action FROM audit_log WHERE entity_id = ?1",
                ["test-id-123"],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(entity, "parties");
        assert_eq!(action, "create");
    }

    #[test]
    fn audit_log_rejects_update() {
        let conn = test_db();
        record_audit(
            &conn,
            "items",
            "item-1",
            "create",
            None,
            None,
            Some("{}"),
            "dev1",
        )
        .unwrap();
        let result = conn.execute(
            "UPDATE audit_log SET action = 'update' WHERE entity_id = 'item-1'",
            [],
        );
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("immutable"),
            "Expected immutability error: {err}"
        );
    }

    #[test]
    fn audit_log_rejects_delete() {
        let conn = test_db();
        record_audit(
            &conn,
            "items",
            "item-1",
            "create",
            None,
            None,
            Some("{}"),
            "dev1",
        )
        .unwrap();
        let result = conn.execute("DELETE FROM audit_log WHERE entity_id = 'item-1'", []);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(
            err.contains("immutable"),
            "Expected immutability error: {err}"
        );
    }

    #[test]
    fn audit_viewer_filters_paginates_and_exports_csv() {
        let conn = test_db();
        for (entity, actor, action) in [
            ("parties", "owner", "create"),
            ("items", "cashier1", "update"),
            ("sales_invoices", "owner", "update"),
        ] {
            record_audit(
                &conn,
                entity,
                &format!("{entity}-1"),
                action,
                Some(actor),
                Some("{\"a\":1}"),
                Some("{\"a\":2}"),
                "dev1",
            )
            .unwrap();
        }
        let db = Database(std::sync::Mutex::new(conn));
        let all = list_audit_log(&db, ListAuditLogInput::default()).unwrap();
        assert_eq!(all.total, 3);
        assert_eq!(all.items.len(), 3);
        let filtered = list_audit_log(
            &db,
            ListAuditLogInput {
                action: Some("update".into()),
                actor: Some("cashier".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(filtered.total, 1);
        assert_eq!(filtered.items[0].entity, "items");
        let searched = list_audit_log(
            &db,
            ListAuditLogInput {
                search: Some("sales_invoices".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(searched.total, 1);
        let paged = list_audit_log(
            &db,
            ListAuditLogInput {
                limit: Some(1),
                offset: Some(1),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(paged.total, 3);
        assert_eq!(paged.items.len(), 1);
        let csv = export_audit_log(&db, ListAuditLogInput::default()).unwrap();
        assert!(
            csv.starts_with("at,actor,entity,entity_id,action,before_json,after_json,device_id\n")
        );
        assert_eq!(csv.lines().count(), 4);
        // Entries remain immutable through the viewer's database.
        let conn = db.0.lock().unwrap();
        assert!(conn.execute("DELETE FROM audit_log", []).is_err());
    }
}
