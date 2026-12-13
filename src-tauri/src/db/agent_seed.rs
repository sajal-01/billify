// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Seed the action registry from the Rust contract.
//!
//! Migration `0014` creates the table; this function fills it from
//! [`services::agent_registry::SEEDS`], so the schemas the code validates with
//! and the schemas stored in the database cannot drift. It runs after every
//! migration and is idempotent: existing rows are left untouched, because a
//! stored contract is what approvals were granted against.

use rusqlite::{Connection, params};

use crate::services::agent_registry::SEEDS;

/// Insert any missing registry rows. Returns the number inserted.
pub(crate) fn seed_agent_registry(conn: &Connection) -> rusqlite::Result<usize> {
    let mut inserted = 0;
    for seed in SEEDS {
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM agent_action_registry WHERE action_key = ?1)",
            params![seed.action_key],
            |row| row.get(0),
        )?;
        if exists {
            continue;
        }
        let input_schema = serde_json::to_string(&(seed.input_schema)())
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        let output_schema = serde_json::to_string(&crate::services::agent_schemas::output_schema())
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        let (approval_field, approval_value) = match seed.approval_above {
            Some((field, value)) => (Some(field), Some(value)),
            None => (None, None),
        };
        conn.execute(
            "INSERT INTO agent_action_registry (
                action_key, module, entity_type, operation, kind, schema_version,
                input_schema, output_schema, required_permission,
                supported_modes, writes, post_verify, tests,
                approval_above_field, approval_above_value, created_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                seed.action_key,
                seed.module,
                seed.entity_type,
                seed.operation,
                seed.kind,
                input_schema,
                output_schema,
                seed.permission,
                seed.supported_modes,
                seed.writes,
                seed.post_verify,
                seed.tests,
                approval_field,
                approval_value,
                "1970-01-01T00:00:00Z",
            ],
        )?;
        inserted += 1;
    }
    Ok(inserted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::agent_registry::SEEDS;

    fn test_db() -> crate::db::Database {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.keep().join("billing.sqlite");
        crate::db::open(&path).unwrap()
    }

    #[test]
    fn seeding_is_idempotent() {
        let db = test_db();
        let conn = db.0.lock().unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM agent_action_registry", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count as usize, SEEDS.len());
        // A second pass changes nothing.
        assert_eq!(seed_agent_registry(&conn).unwrap(), 0);
    }

    #[test]
    fn every_seed_round_trips_through_the_registry_table() {
        let db = test_db();
        let actions = crate::services::agent_registry::list_actions(&db).unwrap();
        assert_eq!(actions.len(), SEEDS.len());
        for action in actions {
            assert!(action.schema_version >= 1);
            let value: serde_json::Value = serde_json::from_str(&action.input_schema).unwrap();
            assert!(jsonschema::options().build(&value).is_ok());
        }
    }
}
