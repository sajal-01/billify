// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Audit log service for recording entity changes.
//!
//! All business record mutations must call `record_audit` within the same
//! database transaction. The audit_log table is append-only, enforced by
//! SQLite triggers that block UPDATE and DELETE.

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
    conn.execute(
        "INSERT INTO audit_log (id, entity, entity_id, action, actor, before_json, after_json, device_id, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![id, entity, entity_id, action, actor, before_json, after_json, device_id, at],
    )?;
    Ok(())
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
}
