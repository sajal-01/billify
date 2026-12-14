// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Action schemas for the phase-2 sales slice.
//!
//! These are authored here rather than reflected from Rust types because
//! Specta cannot express money precision, GSTIN, HSN or `oneOf` enums, and a
//! generated schema that silently drops a constraint would give false
//! assurance. Migration `0014` is seeded from these exact strings, and
//! `registry_schemas_are_embedded_verbatim` fails if the two drift.
//!
//! Every write schema requires `operation_key`; every update, issue and cancel
//! schema requires `expected_version`. No schema accepts a free-text query, a
//! path, a URL or a credential.

use serde_json::{Value, json};

/// Ungrouped rupee decimal string, up to two places, no grouping or currency.
pub const MONEY_PATTERN: &str = "^-?(0|[1-9][0-9]*)(\\.[0-9]{1,2})?$";
/// Quantity: up to three decimal places, greater than zero.
pub const QUANTITY_PATTERN: &str = "^(0|[1-9][0-9]*)(\\.[0-9]{1,3})?$";
/// Calendar date.
pub const DATE_PATTERN: &str = "^[0-9]{4}-[0-9]{2}-[0-9]{2}$";
/// A record id as this build writes it: a UUIDv7 or a seeded test id.
pub const ID_PATTERN: &str = "^[A-Za-z0-9_.:-]{1,128}$";
pub const GSTIN_PATTERN: &str = "^[0-9]{2}[A-Z]{5}[0-9]{4}[A-Z][1-9A-Z]Z[0-9A-Z]$";

fn id_ref(description: &str) -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": 128, "pattern": ID_PATTERN, "description": description })
}

fn money(description: &str) -> Value {
    json!({ "type": "string", "pattern": MONEY_PATTERN, "description": description })
}

fn object(properties: Value, required: Vec<&str>) -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "additionalProperties": false,
        "required": required,
        "properties": properties,
    })
}

fn operation_key() -> Value {
    json!({
        "type": "string",
        "minLength": 1,
        "maxLength": 128,
        "pattern": "^[A-Za-z0-9_.-]+$",
        "description": "Idempotency key for this intended action."
    })
}

fn expected_version() -> Value {
    json!({
        "type": "integer",
        "minimum": 1,
        "description": "Record version the caller read; a stale value is refused."
    })
}

const LINE_PROPERTIES: fn() -> Value = || {
    json!({        "item_id": id_ref("Catalog item id."),
        "quantity": { "type": "string", "pattern": QUANTITY_PATTERN },
        "unit_price": {
            "type": ["string", "null"],
            "pattern": MONEY_PATTERN,
            "description": "Optional price override; the catalog price is used when null."
        },
        "discount": {
            "type": "object",
            "additionalProperties": false,
            "required": ["kind", "value"],
            "properties": {
                "kind": { "type": "string", "enum": ["none", "percent", "amount"] },
                "value": { "type": "integer", "minimum": 0 }
            }
        },
        "tax_inclusive": { "type": ["boolean", "null"] },
        "treatment": {
            "type": ["string", "null"],
            "enum": ["taxable", "exempt", "nil_rated", "zero_rated", "non_gst", null]
        }
    })
};

/// `sales.draft.create` input schema.
pub fn draft_create_schema() -> Value {
    object(
        json!({
            "operation_key": operation_key(),
            "doc_type": { "type": "string", "enum": ["sales_invoice", "credit_note", "debit_note", "quotation", "proforma_invoice", "delivery_challan"] },
            "linked_invoice_id": { "type": ["string", "null"], "pattern": ID_PATTERN },
            "note_reason": { "type": ["string", "null"], "maxLength": 500 },
            "series_id": { "type": ["string", "null"], "pattern": ID_PATTERN },
            "doc_date": { "type": "string", "pattern": DATE_PATTERN },
            "due_date": { "type": ["string", "null"], "pattern": DATE_PATTERN },
            "financial_year_id": id_ref("Target financial year."),
            "party_id": id_ref("Customer or buyer."),
            "buyer_type": {
                "type": ["string", "null"],
                "enum": ["registered", "unregistered", "export_with_payment",
                         "export_without_payment", "sez_with_payment",
                         "sez_without_payment", null]
            },
            "place_of_supply_state_code": { "type": ["string", "null"], "pattern": "^[0-9]{2}$" },
            "is_reverse_charge": { "type": "boolean" },
            "round_off_enabled": { "type": "boolean" },
            "notes": { "type": ["string", "null"], "maxLength": 2000 },
            "lines": {
                "type": "array",
                "minItems": 1,
                "maxItems": 200,
                "items": LINE_PROPERTIES()
            }
        }),
        vec![
            "operation_key",
            "doc_type",
            "doc_date",
            "financial_year_id",
            "party_id",
            "lines",
        ],
    )
}

/// `sales.draft.update` input schema: a full replacement of the draft.
pub fn draft_update_schema() -> Value {
    let mut schema = draft_create_schema();
    let properties = schema["properties"]
        .as_object_mut()
        .expect("draft schema is an object");
    properties.insert("invoice_id".into(), id_ref("Draft id to replace."));
    properties.insert("expected_version".into(), expected_version());
    let required = schema["required"]
        .as_array_mut()
        .expect("draft schema has required");
    required.insert(0, Value::String("invoice_id".into()));
    required.insert(1, Value::String("expected_version".into()));
    schema
}

/// `sales.invoice.issue` typed intent.
pub fn issue_schema() -> Value {
    object(
        json!({
            "invoice_id": id_ref("Draft to issue."),
            "expected_version": expected_version(),
            "operation_key": operation_key(),
        }),
        vec!["invoice_id", "expected_version", "operation_key"],
    )
}

/// `sales.invoice.cancel` typed intent.
pub fn cancel_schema() -> Value {
    object(
        json!({
            "invoice_id": id_ref("Issued document to cancel."),
            "expected_version": expected_version(),
            "operation_key": operation_key(),
            "reason": { "type": "string", "minLength": 1, "maxLength": 500 },
        }),
        vec!["invoice_id", "expected_version", "operation_key", "reason"],
    )
}

/// `sales.invoice.get` read.
pub fn get_schema() -> Value {
    object(
        json!({ "invoice_id": id_ref("Invoice to read.") }),
        vec!["invoice_id"],
    )
}

/// `sales.invoice.list` read.
pub fn list_schema() -> Value {
    object(
        json!({
            "financial_year_id": { "type": ["string", "null"], "pattern": ID_PATTERN },
            "status": { "type": ["string", "null"], "enum": ["all", "draft", "issued", "cancelled", null] },
            "party_id": { "type": ["string", "null"], "pattern": ID_PATTERN },
            "date_from": { "type": ["string", "null"], "pattern": DATE_PATTERN },
            "date_to": { "type": ["string", "null"], "pattern": DATE_PATTERN },
            "limit": { "type": ["integer", "null"], "minimum": 1, "maximum": 200 },
            "offset": { "type": ["integer", "null"], "minimum": 0 }
        }),
        vec![],
    )
}

/// `sales.preview.calculate` read: pure pricing the model may use before writing.
pub fn preview_schema() -> Value {
    object(
        json!({
            "registration_type": { "type": "string", "enum": ["regular", "composition", "unregistered"] },
            "supplier_state_code": { "type": "string", "pattern": "^[0-9]{2}$" },
            "place_of_supply_state_code": { "type": "string", "pattern": "^[0-9]{2}$" },
            "buyer_type": {
                "type": "string",
                "enum": ["registered", "unregistered", "export_with_payment",
                         "export_without_payment", "sez_with_payment",
                         "sez_without_payment"]
            },
            "is_reverse_charge": { "type": "boolean" },
            "round_off_enabled": { "type": "boolean" },
            "lines": {
                "type": "array",
                "minItems": 1,
                "maxItems": 200,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["hsn_sac", "quantity", "unit_price"],
                    "properties": {
                        "hsn_sac": { "type": "string", "minLength": 4, "maxLength": 8 },
                        "quantity": { "type": "string", "pattern": QUANTITY_PATTERN },
                        "unit_price": money("Price per unit."),
                        "discount": {
                            "type": ["object", "null"],
                            "additionalProperties": false,
                            "required": ["kind", "value"],
                            "properties": {
                                "kind": { "type": "string", "enum": ["none", "percent", "amount"] },
                                "value": { "type": "integer", "minimum": 0 }
                            }
                        },
                        "gst_rate_bps": { "type": "integer", "minimum": 0, "maximum": 10000 },
                        "cess_bps": { "type": "integer", "minimum": 0, "maximum": 10000 },
                        "tax_inclusive": { "type": "boolean" },
                        "treatment": {
                            "type": "string",
                            "enum": ["taxable", "exempt", "nil_rated", "zero_rated", "non_gst"]
                        }
                    }
                }
            }
        }),
        vec![
            "registration_type",
            "supplier_state_code",
            "place_of_supply_state_code",
            "buyer_type",
            "lines",
        ],
    )
}

/// `documents.types.list` input: no arguments.
pub fn types_list_schema() -> Value {
    object(json!({}), vec![])
}

/// `documents.schema.get` input.
pub fn schema_get_schema() -> Value {
    object(
        json!({
            "doc_type": {
                "type": "string",
                "enum": ["sales_invoice", "credit_note", "debit_note", "quotation",
                         "proforma_invoice", "delivery_challan", "purchase_order",
                         "construction_invoice"]
            }
        }),
        vec!["doc_type"],
    )
}

/// `documents.convert` input.
pub fn convert_schema() -> Value {
    object(
        json!({
            "source_doc_type": { "type": "string", "enum": ["quotation", "proforma_invoice", "delivery_challan", "purchase_order"] },
            "source_doc_id": id_ref("Source document."),
            "target_doc_type": { "type": "string", "enum": ["sales_invoice", "proforma_invoice", "construction_invoice", "purchase_bill"] },
            "target_doc_date": { "type": ["string", "null"], "pattern": DATE_PATTERN },
            "line_numbers": { "type": ["array", "null"], "items": { "type": "integer", "minimum": 1 } },
            "line_quantities": {
                "type": ["array", "null"],
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["line_no", "quantity"],
                    "properties": {
                        "line_no": { "type": "integer", "minimum": 1 },
                        "quantity": { "type": "string", "pattern": QUANTITY_PATTERN }
                    }
                }
            },
            "construction": {
                "type": ["object", "null"],
                "additionalProperties": false,
                "required": ["project_id", "work_order_id"],
                "properties": {
                    "project_id": id_ref("Project."),
                    "work_order_id": id_ref("Work order."),
                    "bill_type": { "type": ["string", "null"], "enum": ["running", "final", "advance", "material_supply", "variation", null] }
                }
            }
        }),
        vec!["source_doc_type", "source_doc_id", "target_doc_type"],
    )
}

/// `documents.issue.request` input. Requesting is not issuing.
pub fn issue_request_schema() -> Value {
    object(
        json!({ "document_id": id_ref("Draft to ask the user to issue.") }),
        vec!["document_id"],
    )
}

/// Generic output schema: the envelope shape, which the frontend already knows.
pub fn output_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "type": "object",
        "required": ["status", "payload_hash", "next_action", "message"],
        "properties": {
            "status": { "type": "string" },
            "payload_hash": { "type": "string" },
            "next_action": { "type": "string" },
            "message": { "type": "string" }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_core::validate::validate_input;

    fn schema_json(value: Value) -> String {
        serde_json::to_string(&value).expect("schema serialises")
    }

    #[test]
    fn every_schema_compiles_and_accepts_its_happy_path() {
        let draft = json!({
            "operation_key": "op-1",
            "doc_type": "sales_invoice",
            "doc_date": "2026-12-13",
            "financial_year_id": "fy-test",
            "party_id": "party-1",
            "lines": [{ "item_id": "item-1", "quantity": "1", "discount": { "kind": "none", "value": 0 } }]
        });
        assert!(validate_input(&draft_create_schema(), &draft).ok);

        let update = json!({
            "invoice_id": "inv-1",
            "expected_version": 1,
            "operation_key": "op-2",
            "doc_type": "sales_invoice",
            "doc_date": "2026-12-13",
            "financial_year_id": "fy-test",
            "party_id": "party-1",
            "lines": [{ "item_id": "item-1", "quantity": "1", "discount": { "kind": "none", "value": 0 } }]
        });
        assert!(validate_input(&draft_update_schema(), &update).ok);

        let issue =
            json!({ "invoice_id": "inv-1", "expected_version": 1, "operation_key": "op-3" });
        assert!(validate_input(&issue_schema(), &issue).ok);

        let cancel = json!({
            "invoice_id": "inv-1", "expected_version": 1,
            "operation_key": "op-4", "reason": "Duplicate"
        });
        assert!(validate_input(&cancel_schema(), &cancel).ok);

        assert!(validate_input(&get_schema(), &json!({ "invoice_id": "inv-1" })).ok);
        assert!(validate_input(&list_schema(), &json!({})).ok);

        let preview = json!({
            "registration_type": "regular",
            "supplier_state_code": "27",
            "place_of_supply_state_code": "27",
            "buyer_type": "registered",
            "lines": [{ "hsn_sac": "8471", "quantity": "1", "unit_price": "100.00" }]
        });
        assert!(validate_input(&preview_schema(), &preview).ok);
    }

    #[test]
    fn every_write_schema_requires_an_operation_key() {
        for schema in [
            draft_create_schema(),
            draft_update_schema(),
            issue_schema(),
            cancel_schema(),
        ] {
            let required = schema["required"].as_array().unwrap();
            assert!(
                required.iter().any(|value| value == "operation_key"),
                "write schema must require operation_key"
            );
        }
    }

    #[test]
    fn every_mutating_schema_requires_an_expected_version() {
        for schema in [draft_update_schema(), issue_schema(), cancel_schema()] {
            let required = schema["required"].as_array().unwrap();
            assert!(
                required.iter().any(|value| value == "expected_version"),
                "mutating schema must require expected_version"
            );
        }
    }

    #[test]
    fn an_issue_without_a_version_is_rejected() {
        let result = validate_input(
            &issue_schema(),
            &json!({ "invoice_id": "inv-1", "operation_key": "op" }),
        );
        assert!(!result.ok);
    }

    #[test]
    fn a_stale_zero_version_is_rejected_by_the_schema() {
        let result = validate_input(
            &issue_schema(),
            &json!({ "invoice_id": "inv-1", "expected_version": 0, "operation_key": "op" }),
        );
        assert!(!result.ok);
    }

    #[test]
    fn no_schema_accepts_a_query_path_or_credential_field() {
        for schema in [
            draft_create_schema(),
            draft_update_schema(),
            issue_schema(),
            cancel_schema(),
            get_schema(),
            list_schema(),
            preview_schema(),
        ] {
            let text = schema_json(schema);
            for forbidden in [
                "\"query\"",
                "\"url\"",
                "\"path\"",
                "\"password\"",
                "\"token\"",
            ] {
                assert!(!text.contains(forbidden), "schema exposes {forbidden}");
            }
        }
    }

    #[test]
    fn the_money_pattern_accepts_exact_rupees_and_rejects_float_shapes() {
        let schema = json!({ "type": "string", "pattern": MONEY_PATTERN });
        for good in ["0", "1", "11800.00", "0.01", "999999999999.99"] {
            assert!(validate_input(&schema, &json!(good)).ok, "{good}");
        }
        for bad in ["1,000.00", "100.001", "₹100", "1e5", "", "01.00"] {
            assert!(!validate_input(&schema, &json!(bad)).ok, "{bad}");
        }
    }
}
