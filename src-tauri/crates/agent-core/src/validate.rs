// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! V0: schema validation for an action input (AGENT-ROADMAP §5.1).
//!
//! `jsonschema` is already a dependency for IRP and e-way bill payloads, so the
//! agent path reuses the same validator rather than introducing a second one.
//! The result is a `CheckResult` list, never a boolean, so the UI and the trace
//! can explain exactly which field failed and why.

use jsonschema::{Draft, ValidationError};
use serde_json::Value;

use crate::envelope::CheckResult;

/// Outcome of a schema check, with one `CheckResult` per problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaValidation {
    pub ok: bool,
    pub checks: Vec<CheckResult>,
}

impl SchemaValidation {
    fn pass() -> Self {
        Self {
            ok: true,
            checks: vec![CheckResult::pass(
                "V0_SCHEMA",
                "Input matches the action schema.",
            )],
        }
    }

    fn fail(checks: Vec<CheckResult>) -> Self {
        Self { ok: false, checks }
    }
}

/// Validate `payload` against a compiled JSON Schema document.
///
/// A schema that cannot be compiled is a programming error, so it is reported as
/// a blocking check rather than panicking inside a worker thread.
pub fn validate_input(schema: &Value, payload: &Value) -> SchemaValidation {
    let validator = match jsonschema::options()
        .with_draft(Draft::Draft202012)
        .build(schema)
    {
        Ok(validator) => validator,
        Err(error) => {
            return SchemaValidation::fail(vec![CheckResult::block(
                "V0_SCHEMA_INVALID",
                format!("The action schema could not be read: {error}"),
            )]);
        }
    };

    let problems: Vec<CheckResult> = validator
        .iter_errors(payload)
        .map(|error| to_check(&error))
        .collect();

    if problems.is_empty() {
        SchemaValidation::pass()
    } else {
        SchemaValidation::fail(problems)
    }
}

fn to_check(error: &ValidationError<'_>) -> CheckResult {
    let path = error.instance_path().to_string();
    let mut check = CheckResult::block(
        "V0_SCHEMA",
        if path.is_empty() || path == "/" {
            format!("Input rejected: {error}")
        } else {
            format!("Input rejected at {path}: {error}")
        },
    );
    if !path.is_empty() {
        check.field = Some(path);
    }
    check
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema() -> Value {
        json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "required": ["party_id", "amount"],
            "additionalProperties": false,
            "properties": {
                "party_id": { "type": "string", "minLength": 1 },
                "amount": { "type": "string", "pattern": "^[0-9]+(\\.[0-9]{1,2})?$" },
                "note": { "type": ["string", "null"] }
            }
        })
    }

    #[test]
    fn a_matching_payload_passes() {
        let result = validate_input(&schema(), &json!({ "party_id": "p1", "amount": "100.00" }));
        assert!(result.ok);
        assert_eq!(result.checks.len(), 1);
        assert_eq!(
            result.checks[0].severity,
            crate::envelope::CheckSeverity::Pass
        );
    }

    #[test]
    fn a_missing_required_field_blocks_with_a_field_path() {
        let result = validate_input(&schema(), &json!({ "party_id": "p1" }));
        assert!(!result.ok);
        assert!(result.checks.iter().any(|check| {
            check.severity == crate::envelope::CheckSeverity::Block
                && check.message.contains("amount")
        }));
    }

    #[test]
    fn a_wrongly_typed_amount_blocks() {
        let result = validate_input(&schema(), &json!({ "party_id": "p1", "amount": 100 }));
        assert!(!result.ok);
        assert!(
            result
                .checks
                .iter()
                .any(|check| check.field.as_deref() == Some("/amount"))
        );
    }

    #[test]
    fn a_money_pattern_rejects_grouping_and_three_places() {
        for amount in ["1,000.00", "100.001", "₹100"] {
            let result = validate_input(&schema(), &json!({ "party_id": "p1", "amount": amount }));
            assert!(!result.ok, "{amount} should be rejected");
        }
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let result = validate_input(
            &schema(),
            &json!({ "party_id": "p1", "amount": "100.00", "sql": "DROP TABLE x" }),
        );
        assert!(!result.ok);
        assert!(
            result
                .checks
                .iter()
                .any(|check| check.message.contains("sql") || check.message.contains("additional"))
        );
    }

    #[test]
    fn an_uncompilable_schema_blocks_instead_of_panicking() {
        let result = validate_input(&json!({ "type": 42 }), &json!({}));
        assert!(!result.ok);
        assert_eq!(result.checks[0].code, "V0_SCHEMA_INVALID");
    }
}
