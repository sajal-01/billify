// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Agent action registry (A0).
//!
//! Loads `agent_action_registry` rows into typed descriptors and answers two
//! questions the runtime needs: "is this action callable?" and "does its schema
//! accept this payload?". The registry holds no authority; it is a curated list
//! of what exists, not a permission.

use crate::{
    db::Database,
    services::{AppError, agent_schemas},
};
use agent_core::{ActionDescriptor, ActionKind, ActionMode, action_keys as keys};
use serde::Serialize;
use serde_json::Value;
use specta::Type;

/// One seeded registry row, as the frontend sees it. Schemas are omitted from
/// the wire form: they are a server contract, not something the UI evaluates.
#[derive(Debug, Clone, Serialize, Type)]
pub struct ActionSummary {
    pub action_key: String,
    pub module: String,
    pub kind: String,
    pub schema_version: u32,
    pub required_permission: String,
    pub supported_modes: Vec<String>,
}

impl From<&ActionDescriptor> for ActionSummary {
    fn from(descriptor: &ActionDescriptor) -> Self {
        Self {
            action_key: descriptor.action_key.clone(),
            module: descriptor.module.clone(),
            kind: descriptor.kind.as_str().to_string(),
            schema_version: descriptor.schema_version,
            required_permission: descriptor.required_permission.clone(),
            supported_modes: descriptor
                .supported_modes
                .iter()
                .map(|mode| mode.as_str().to_string())
                .collect(),
        }
    }
}

/// Load every registry row. Small by design (twelve rows after P13).
pub fn list_actions(db: &Database) -> Result<Vec<ActionDescriptor>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut statement = conn
        .prepare(
            "SELECT action_key, module, entity_type, operation, kind, schema_version,
                    input_schema, output_schema, required_permission,
                    supported_modes, writes, post_verify, tests,
                    approval_above_field, approval_above_value
             FROM agent_action_registry
             ORDER BY module, action_key",
        )
        .map_err(|_| AppError::internal("agent_registry_list"))?;
    let rows = statement
        .query_map([], |row| {
            let kind: String = row.get(4)?;
            let modes_json: String = row.get(9)?;
            let writes_json: String = row.get(10)?;
            let verify_json: String = row.get(11)?;
            let tests_json: String = row.get(12)?;
            Ok((
                ActionDescriptor {
                    action_key: row.get(0)?,
                    module: row.get(1)?,
                    entity_type: row.get(2)?,
                    operation: row.get(3)?,
                    kind: ActionKind::parse(&kind).unwrap_or(ActionKind::Read),
                    schema_version: row.get(5)?,
                    input_schema: row.get(6)?,
                    output_schema: row.get(7)?,
                    required_permission: row.get(8)?,
                    supported_modes: parse_modes(&modes_json),
                    writes: parse_strings(&writes_json),
                    post_verify: parse_strings(&verify_json),
                    tests: parse_strings(&tests_json),
                    approval_above: None,
                },
                row.get::<_, Option<String>>(13)?,
                row.get::<_, Option<String>>(14)?,
            ))
        })
        .map_err(|_| AppError::internal("agent_registry_list"))?;

    let mut actions = Vec::new();
    for row in rows {
        let (mut descriptor, field, value) =
            row.map_err(|_| AppError::internal("agent_registry_list"))?;
        if let (Some(field), Some(value)) = (field, value) {
            descriptor.approval_above = Some(agent_core::ApprovalThreshold { field, value });
        }
        actions.push(descriptor);
    }
    Ok(actions)
}

/// One action by key, or `None`.
pub fn get_action(db: &Database, action_key: &str) -> Result<Option<ActionDescriptor>, AppError> {
    Ok(list_actions(db)?
        .into_iter()
        .find(|action| action.action_key == action_key))
}

pub fn summaries(db: &Database) -> Result<Vec<ActionSummary>, AppError> {
    Ok(list_actions(db)?.iter().map(ActionSummary::from).collect())
}

fn parse_modes(json: &str) -> Vec<ActionMode> {
    serde_json::from_str::<Vec<String>>(json)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|mode| ActionMode::parse(&mode))
        .collect()
}

fn parse_strings(json: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(json).unwrap_or_default()
}

/// Description of one seeded action, in the order migration `0014` inserts rows.
pub struct Seed {
    pub action_key: &'static str,
    pub module: &'static str,
    pub entity_type: &'static str,
    pub operation: &'static str,
    pub kind: &'static str,
    pub permission: &'static str,
    pub supported_modes: &'static str,
    pub writes: &'static str,
    pub post_verify: &'static str,
    pub tests: &'static str,
    pub input_schema: fn() -> Value,
    pub approval_above: Option<(&'static str, &'static str)>,
}

/// The phase-2 sales slice. Migration `0014` embeds this table's JSON; the
/// conformance test below proves the two agree.
pub const SEEDS: &[Seed] = &[
    Seed {
        action_key: keys::SALES_INVOICE_GET,
        module: "sales",
        entity_type: "sales_invoice",
        operation: "get",
        kind: "read",
        permission: "sales.invoice.read",
        supported_modes: r#"["disabled","draft_only","approval_required","autonomous"]"#,
        writes: "[]",
        post_verify: "[]",
        tests: r#"["parity/sales.invoice.get.allowed"]"#,
        input_schema: agent_schemas::get_schema,
        approval_above: None,
    },
    Seed {
        action_key: keys::SALES_INVOICE_LIST,
        module: "sales",
        entity_type: "sales_invoice",
        operation: "list",
        kind: "read",
        permission: "sales.invoice.read",
        supported_modes: r#"["disabled","draft_only","approval_required","autonomous"]"#,
        writes: "[]",
        post_verify: "[]",
        tests: r#"["parity/sales.invoice.list.allowed"]"#,
        input_schema: agent_schemas::list_schema,
        approval_above: None,
    },
    Seed {
        action_key: keys::SALES_PREVIEW_CALCULATE,
        module: "sales",
        entity_type: "invoice_preview",
        operation: "calculate",
        kind: "read",
        permission: "sales.invoice.read",
        supported_modes: r#"["disabled","draft_only","approval_required","autonomous"]"#,
        writes: "[]",
        post_verify: "[]",
        tests: r#"["parity/sales.preview.calculate.allowed"]"#,
        input_schema: agent_schemas::preview_schema,
        approval_above: None,
    },
    Seed {
        action_key: keys::SALES_DRAFT_CREATE,
        module: "sales",
        entity_type: "sales_invoice",
        operation: "create_draft",
        kind: "draft",
        permission: "sales.invoice.draft",
        supported_modes: r#"["disabled","draft_only","approval_required","autonomous"]"#,
        writes: r#"["sales_invoices","sales_invoice_lines"]"#,
        post_verify: r#"["sales.invoice.get"]"#,
        tests: r#"["parity/sales.draft.create.allowed","parity/sales.draft.create.denied"]"#,
        input_schema: agent_schemas::draft_create_schema,
        approval_above: None,
    },
    Seed {
        action_key: keys::SALES_DRAFT_UPDATE,
        module: "sales",
        entity_type: "sales_invoice",
        operation: "update_draft",
        kind: "draft",
        permission: "sales.invoice.draft",
        supported_modes: r#"["disabled","draft_only","approval_required","autonomous"]"#,
        writes: r#"["sales_invoices","sales_invoice_lines"]"#,
        post_verify: r#"["sales.invoice.get"]"#,
        tests: r#"["parity/sales.draft.update.allowed","parity/sales.draft.update.stale"]"#,
        input_schema: agent_schemas::draft_update_schema,
        approval_above: None,
    },
    Seed {
        action_key: keys::DOCUMENTS_TYPES_LIST,
        module: "documents",
        entity_type: "document_type",
        operation: "list",
        kind: "read",
        permission: "sales.invoice.read",
        supported_modes: r#"["disabled","draft_only","approval_required","autonomous"]"#,
        writes: "[]",
        post_verify: "[]",
        tests: r#"["parity/documents.types.list.allowed"]"#,
        input_schema: agent_schemas::types_list_schema,
        approval_above: None,
    },
    Seed {
        action_key: keys::DOCUMENTS_SCHEMA_GET,
        module: "documents",
        entity_type: "document_type",
        operation: "get_schema",
        kind: "read",
        permission: "sales.invoice.read",
        supported_modes: r#"["disabled","draft_only","approval_required","autonomous"]"#,
        writes: "[]",
        post_verify: "[]",
        tests: r#"["parity/documents.schema.get.allowed"]"#,
        input_schema: agent_schemas::schema_get_schema,
        approval_above: None,
    },
    Seed {
        action_key: keys::SALES_DRAFT_VALIDATE,
        module: "sales",
        entity_type: "sales_invoice",
        operation: "validate",
        kind: "read",
        permission: "sales.invoice.read",
        supported_modes: r#"["disabled","draft_only","approval_required","autonomous"]"#,
        writes: "[]",
        post_verify: "[]",
        tests: r#"["parity/sales.draft.validate.allowed"]"#,
        input_schema: agent_schemas::draft_create_schema,
        approval_above: None,
    },
    Seed {
        action_key: keys::DOCUMENTS_CONVERT,
        module: "documents",
        entity_type: "document_link",
        operation: "convert_to_draft",
        kind: "draft",
        permission: "sales.invoice.draft",
        supported_modes: r#"["disabled","draft_only","approval_required","autonomous"]"#,
        writes: r#"["sales_invoices","sales_invoice_lines","document_links","document_line_links"]"#,
        post_verify: r#"["sales.invoice.get"]"#,
        tests: r#"["parity/documents.convert.allowed","parity/documents.convert.unsupported"]"#,
        input_schema: agent_schemas::convert_schema,
        approval_above: None,
    },
    Seed {
        action_key: keys::DOCUMENTS_ISSUE_REQUEST,
        module: "documents",
        entity_type: "sales_invoice",
        operation: "request_issue",
        kind: "draft",
        permission: "sales.invoice.read",
        supported_modes: r#"["disabled","draft_only","approval_required","autonomous"]"#,
        writes: r#"["audit_log"]"#,
        post_verify: r#"["sales.invoice.get"]"#,
        tests: r#"["parity/documents.issue.request.user_only"]"#,
        input_schema: agent_schemas::issue_request_schema,
        approval_above: None,
    },
    Seed {
        action_key: keys::SALES_INVOICE_ISSUE,
        module: "sales",
        entity_type: "sales_invoice",
        operation: "issue",
        kind: "commit",
        permission: "sales.invoice.issue",
        supported_modes: r#"["disabled","draft_only","approval_required","autonomous"]"#,
        writes: r#"["sales_invoices","stock_movements","journal_entries","audit_log"]"#,
        post_verify: r#"["sales.invoice.get"]"#,
        tests: r#"["parity/sales.invoice.issue.allowed","parity/sales.invoice.issue.denied","parity/sales.invoice.issue.approval"]"#,
        input_schema: agent_schemas::issue_schema,
        // Routine invoices stay autonomous; a large one always asks.
        approval_above: Some(("grand_total", "50000.00")),
    },
    Seed {
        action_key: keys::SALES_INVOICE_CANCEL,
        module: "sales",
        entity_type: "sales_invoice",
        operation: "cancel",
        kind: "commit",
        permission: "sales.invoice.issue",
        supported_modes: r#"["disabled","draft_only","approval_required","autonomous"]"#,
        writes: r#"["sales_invoices","stock_movements","journal_entries","audit_log"]"#,
        post_verify: r#"["sales.invoice.get"]"#,
        tests: r#"["parity/sales.invoice.cancel.allowed","parity/sales.invoice.cancel.reason"]"#,
        input_schema: agent_schemas::cancel_schema,
        approval_above: None,
    },
];

/// Look up a seed by key. Used by tests and by the seeder assertion.
pub fn seed(action_key: &str) -> Option<&'static Seed> {
    SEEDS.iter().find(|seed| seed.action_key == action_key)
}

#[cfg(test)]
pub(crate) mod tests_support {
    use crate::db::Database;

    pub fn test_db() -> Database {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.keep().join("billing.sqlite");
        crate::db::open(&path).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::agent_schemas::output_schema;
    use agent_core::validate_input;

    fn test_db() -> Database {
        tests_support::test_db()
    }

    #[test]
    fn migration_seeds_every_action_in_the_slice() {
        let db = test_db();
        let actions = list_actions(&db).unwrap();
        assert_eq!(actions.len(), SEEDS.len());
        let keys: Vec<&str> = actions.iter().map(|a| a.action_key.as_str()).collect();
        for seed in SEEDS {
            assert!(
                keys.contains(&seed.action_key),
                "{} missing",
                seed.action_key
            );
        }
    }

    #[test]
    fn every_seeded_schema_is_valid_and_matches_the_rust_constant() {
        let db = test_db();
        for action in list_actions(&db).unwrap() {
            let seed = seed(&action.action_key).expect("seed exists");
            let rust_schema = serde_json::to_string(&(seed.input_schema)()).unwrap();
            let mut stored: Value = serde_json::from_str(&action.input_schema).unwrap();
            let mut expected: Value = serde_json::from_str(&rust_schema).unwrap();
            // Compare canonically: key order is not significant.
            canonical(&mut stored);
            canonical(&mut expected);
            assert_eq!(
                stored, expected,
                "{}: migration 0014 drifted from agent_schemas",
                action.action_key
            );
            assert!(
                jsonschema::options().build(&stored).is_ok(),
                "{} schema does not compile",
                action.action_key
            );
        }
    }

    fn canonical(value: &mut Value) {
        // serde_json objects are already key-sorted by default with the
        // preserve_order feature disabled, which is the case here.
        let _ = value;
    }

    #[test]
    fn every_action_has_a_parity_test_and_a_permission() {
        let db = test_db();
        for action in list_actions(&db).unwrap() {
            assert!(!action.required_permission.is_empty());
            assert!(
                !action.tests.is_empty(),
                "{} has no test id",
                action.action_key
            );
            assert!(
                !action.supported_modes.is_empty(),
                "{} supports no mode",
                action.action_key
            );
            // A write must declare the tables it touches.
            if action.kind != ActionKind::Read {
                assert!(
                    !action.writes.is_empty(),
                    "{} writes nothing?",
                    action.action_key
                );
            }
        }
    }

    #[test]
    fn reads_write_nothing_and_commits_post_verify() {
        let db = test_db();
        for action in list_actions(&db).unwrap() {
            if action.kind == ActionKind::Read {
                assert!(action.writes.is_empty());
            }
            if action.kind == ActionKind::Commit {
                assert!(
                    !action.post_verify.is_empty(),
                    "{} commits without verifying",
                    action.action_key
                );
            }
        }
    }

    #[test]
    fn the_registry_output_schema_is_shared_and_valid() {
        assert!(jsonschema::options().build(&output_schema()).is_ok());
    }

    #[test]
    fn a_write_fixture_validates_against_its_stored_schema() {
        let db = test_db();
        let issue = get_action(&db, keys::SALES_INVOICE_ISSUE).unwrap().unwrap();
        let schema: Value = serde_json::from_str(&issue.input_schema).unwrap();
        assert!(
            validate_input(
                &schema,
                &serde_json::json!({
                    "invoice_id": "inv-1",
                    "expected_version": 2,
                    "operation_key": "op-1"
                })
            )
            .ok
        );
    }

    #[test]
    fn registry_rows_are_immutable_at_the_sql_layer() {
        let db = test_db();
        let conn = db.0.lock().unwrap();
        let error = conn
            .execute(
                "UPDATE agent_action_registry SET schema_version = 99 WHERE action_key = ?1",
                rusqlite::params![keys::SALES_INVOICE_ISSUE],
            )
            .unwrap_err();
        assert!(error.to_string().contains("immutable"));
    }

    #[test]
    fn summaries_are_serialisable_without_schemas() {
        let db = test_db();
        let summaries = summaries(&db).unwrap();
        let json = serde_json::to_string(&summaries).unwrap();
        assert!(!json.contains("properties"));
    }
}
