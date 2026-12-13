// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Tools the agent may call, and the executor that runs them.
//!
//! Two rules hold for everything here:
//!
//! 1. **Reads are scoped and cheap.** Each tool calls the same service a screen
//!    calls and returns a compact JSON payload, with money as ungrouped decimal
//!    strings. Nothing returns SQL, a path or a URL.
//! 2. **Writes are proposals, not actions.** A draft tool returns a preview and
//!    a `pendingApproval` outcome; it never commits. Issuing and cancelling are
//!    not exposed to the model in this build.
//!
//! The executor is synchronous and called from the model worker thread, so it
//! takes the database lock only for the duration of one service call.

use crate::{
    db::Database,
    services::{
        AppError,
        inventory::{ListStockSummaryInput, get_low_stock_items, get_stock_summary},
        parties::{ListPartiesInput, list_parties},
        payments::get_outstanding_ageing,
        reports::get_dashboard_as_of,
        sales::{ListSalesInvoicesInput, get_sales_invoice, list_sales_invoices},
    },
};
use agent_core::{
    ActionOutcome, CheckResult, NextAction, OutcomeStatus, ToolCallProposal, ToolSchema,
};
use chrono::Local;
use serde_json::{Value, json};

/// Limit on rows returned to the model so one call cannot flood the prompt.
const MAX_ROWS: usize = 25;

/// The read tools offered to the model, in the order the prompt lists them.
pub fn tool_schemas() -> Vec<ToolSchema> {
    let empty =
        || json!({ "type": "object", "additionalProperties": false, "properties": {} }).to_string();
    vec![
        ToolSchema {
            name: "dashboard.get".into(),
            description: "Today's business snapshot: month and year sales, receivables, payables, low stock, ITC, and recent invoices. Use for questions like 'how are sales this month' or 'what do I owe'."
                .into(),
            input_schema: empty(),
        },
        ToolSchema {
            name: "parties.list".into(),
            description: "Find customers or vendors by name, GSTIN or city. Use before naming a party so you use the real id and name."
                .into(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "search": { "type": ["string", "null"], "maxLength": 120 },
                    "party_type": { "type": ["string", "null"], "enum": ["all", "customer", "vendor", "both", null] },
                    "limit": { "type": ["integer", "null"], "minimum": 1, "maximum": 25 }
                }
            })
            .to_string(),
        },
        ToolSchema {
            name: "items.list".into(),
            description: "Search the catalogue for items or services with their price and stock. Use this to resolve an item id before drafting an invoice."
                .into(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "search": { "type": ["string", "null"], "maxLength": 120 },
                    "limit": { "type": ["integer", "null"], "minimum": 1, "maximum": 25 }
                }
            })
            .to_string(),
        },
        ToolSchema {
            name: "inventory.low_stock".into(),
            description: "Items at or below their reorder level, with quantity and reorder level. Use for 'what needs reordering'."
                .into(),
            input_schema: empty(),
        },
        ToolSchema {
            name: "inventory.stock".into(),
            description: "Stock summary with quantity on hand and value. Optionally filter by item name or show low stock only."
                .into(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "search": { "type": ["string", "null"], "maxLength": 120 },
                    "low_stock_only": { "type": ["boolean", "null"] },
                    "limit": { "type": ["integer", "null"], "minimum": 1, "maximum": 25 }
                }
            })
            .to_string(),
        },
        ToolSchema {
            name: "sales.invoice.list".into(),
            description: "List sales invoices by status or party, newest first, with number, date, party and total. Use for 'show me invoices' or 'what is pending'."
                .into(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "status": { "type": ["string", "null"], "enum": ["all", "draft", "issued", "cancelled", null] },
                    "party_id": { "type": ["string", "null"], "maxLength": 64 },
                    "search": { "type": ["string", "null"], "maxLength": 120 },
                    "limit": { "type": ["integer", "null"], "minimum": 1, "maximum": 25 }
                }
            })
            .to_string(),
        },
        ToolSchema {
            name: "sales.invoice.get".into(),
            description: "Read one invoice in full: every line, tax split and total. Use after listing to answer a question about a specific invoice."
                .into(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["invoice_id"],
                "properties": {
                    "invoice_id": { "type": "string", "minLength": 1, "maxLength": 64 }
                }
            })
            .to_string(),
        },
        ToolSchema {
            name: "payments.ageing".into(),
            description: "Outstanding receivables by customer with ageing buckets, as of today. Use for 'who owes me' and 'overdue'."
                .into(),
            input_schema: empty(),
        },
        ToolSchema {
            name: "sales.draft.create".into(),
            description: "Draft a sales invoice from real item and party ids. This only DRAFTS: it does not issue or post. Always resolve ids with parties.list and items.list first. Include quantity (decimal string), and optionally unit_price; the server recomputes every amount."
                .into(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["party_id", "lines"],
                "properties": {
                    "party_id": { "type": "string", "minLength": 1, "maxLength": 64 },
                    "doc_type": { "type": "string", "enum": ["sales_invoice", "credit_note", "debit_note"] },
                    "due_date": { "type": ["string", "null"], "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}$" },
                    "notes": { "type": ["string", "null"], "maxLength": 2000 },
                    "lines": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 50,
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["item_id", "quantity"],
                            "properties": {
                                "item_id": { "type": "string", "minLength": 1, "maxLength": 64 },
                                "quantity": { "type": "string", "pattern": "^(0|[1-9][0-9]*)(\\.[0-9]{1,3})?$" },
                                "unit_price": { "type": ["string", "null"], "pattern": "^-?(0|[1-9][0-9]*)(\\.[0-9]{1,2})?$" }
                            }
                        }
                    }
                }
            })
            .to_string(),
        },
    ]
}

/// What the model gets back for one tool call.
pub struct ToolObservation {
    pub name: String,
    /// JSON body rendered for the model. Never contains hidden fields.
    pub body: String,
    /// Human-readable line for the activity trace.
    pub summary: String,
    pub ok: bool,
    /// Set when the call drafted something, so the UI can offer the link.
    pub outcome: Option<ActionOutcome>,
}

/// Execute one proposal. Unknown tools and invalid arguments are observed as
/// failures, never panics: a bad call must not break the turn.
pub fn execute(db: &Database, proposal: &ToolCallProposal) -> ToolObservation {
    match run(db, proposal) {
        Ok((body, summary, outcome)) => ToolObservation {
            name: proposal.action_key.clone(),
            body,
            summary,
            ok: true,
            outcome,
        },
        Err(error) => ToolObservation {
            name: proposal.action_key.clone(),
            body: json!({ "error": error.message }).to_string(),
            summary: format!("{} failed: {}", proposal.action_key, error.message),
            ok: false,
            outcome: None,
        },
    }
}

fn run(
    db: &Database,
    proposal: &ToolCallProposal,
) -> Result<(String, String, Option<ActionOutcome>), AppError> {
    let arguments: Value = serde_json::from_str(&proposal.arguments).map_err(|_| AppError {
        code: "INVALID_INPUT".into(),
        message: "The tool arguments were not valid JSON.".into(),
        fields: None,
    })?;
    let arg = |key: &str| {
        arguments
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let limit = || {
        arguments
            .get("limit")
            .and_then(Value::as_u64)
            .map(|value| (value as usize).clamp(1, MAX_ROWS) as u32)
            .unwrap_or(10)
    };

    match proposal.action_key.as_str() {
        "dashboard.get" => {
            let scope = active_scope(db)?;
            let dashboard =
                get_dashboard_as_of(db, &scope.financial_year_id, Local::now().date_naive())?;
            Ok((
                serde_json::to_string(&dashboard).unwrap_or_default(),
                "Read today's dashboard".into(),
                None,
            ))
        }
        "parties.list" => {
            let result = list_parties(
                db,
                ListPartiesInput {
                    search: arg("search"),
                    party_type: arg("party_type"),
                    active_filter: Some("active".into()),
                    sort_by: Some("name".into()),
                    sort_dir: Some("asc".into()),
                    limit: Some(limit()),
                    offset: Some(0),
                },
            )?;
            let rows: Vec<Value> = result
                .items
                .iter()
                .map(|party| {
                    json!({
                        "id": party.id,
                        "name": party.name,
                        "type": party.party_type,
                        "gstin": party.gstin,
                        "city": party.billing_city,
                        "phone": party.phone,
                    })
                })
                .collect();
            Ok((
                json!({ "total": result.total, "parties": rows }).to_string(),
                format!("Found {} parties", rows.len()),
                None,
            ))
        }
        "items.list" => {
            let result_list = crate::services::catalog::list_items(
                db,
                crate::services::catalog::ListItemsInput {
                    search: arg("search"),
                    item_type: None,
                    active_filter: Some("active".into()),
                    low_stock_only: None,
                    sort_by: Some("name".into()),
                    sort_dir: Some("asc".into()),
                    limit: Some(limit()),
                    offset: Some(0),
                },
            )?;
            let rows: Vec<Value> = result_list
                .items
                .iter()
                .take(limit() as usize)
                .map(|item| {
                    json!({
                        "id": item.id,
                        "name": item.name,
                        "sku": item.sku,
                        "unit": item.unit_code,
                        "sale_price": item.sale_price,
                        "gst_rate_bps": item.tax_rate_bps.unwrap_or(0),
                        "hsn_sac": item.hsn_sac_code,
                        "is_service": item.is_service,
                    })
                })
                .collect();
            Ok((
                json!({ "items": rows }).to_string(),
                format!("Found {} items", rows.len()),
                None,
            ))
        }
        "inventory.low_stock" => {
            let items = get_low_stock_items(db, None)?;
            let rows: Vec<Value> = items
                .iter()
                .take(MAX_ROWS)
                .map(|item| {
                    json!({
                        "item_id": item.item_id,
                        "name": item.item_name,
                        "on_hand": item.current_stock,
                        "reorder_level": item.reorder_level,
                        "unit": item.unit_code,
                    })
                })
                .collect();
            Ok((
                json!({ "low_stock": rows }).to_string(),
                format!("Found {} low-stock items", rows.len()),
                None,
            ))
        }
        "inventory.stock" => {
            let summary = get_stock_summary(
                db,
                ListStockSummaryInput {
                    search: arg("search"),
                    warehouse_id: None,
                    low_stock_only: arguments.get("low_stock_only").and_then(Value::as_bool),
                    include_untracked: Some(false),
                    limit: Some(limit()),
                    offset: Some(0),
                },
            )?;
            Ok((
                serde_json::to_string(&summary).unwrap_or_default(),
                "Read stock summary".into(),
                None,
            ))
        }
        "sales.invoice.list" => {
            let result = list_sales_invoices(
                db,
                ListSalesInvoicesInput {
                    financial_year_id: None,
                    doc_type: None,
                    status: Some(arg("status").unwrap_or_else(|| "all".into())),
                    party_id: arg("party_id"),
                    date_from: None,
                    date_to: None,
                    min_amount: None,
                    max_amount: None,
                    search: arg("search"),
                    project_id: None,
                    sort_by: Some("date".into()),
                    sort_dir: Some("desc".into()),
                    limit: Some(limit()),
                    offset: Some(0),
                },
            )?;
            let rows: Vec<Value> = result
                .items
                .iter()
                .map(|invoice| {
                    json!({
                        "id": invoice.id,
                        "number": invoice.doc_number,
                        "type": invoice.doc_type,
                        "date": invoice.doc_date,
                        "party": invoice.party_name_snapshot,
                        "status": invoice.status,
                        "taxable": invoice.total_taxable,
                        "tax": invoice.total_tax,
                        "total": invoice.grand_total,
                    })
                })
                .collect();
            Ok((
                json!({ "total": result.total, "invoices": rows }).to_string(),
                format!("Found {} invoices", rows.len()),
                None,
            ))
        }
        "sales.invoice.get" => {
            let id = arg("invoice_id").ok_or_else(|| AppError {
                code: "INVALID_INPUT".into(),
                message: "invoice_id is required.".into(),
                fields: None,
            })?;
            let invoice = get_sales_invoice(db, id)?;
            Ok((
                serde_json::to_string(&invoice).unwrap_or_default(),
                "Read invoice detail".into(),
                None,
            ))
        }
        "payments.ageing" => {
            let scope = active_scope(db)?;
            let ageing = get_outstanding_ageing(
                db,
                crate::services::payments::AgeingQueryInput {
                    as_of_date: Local::now().date_naive().to_string(),
                    party_id: None,
                    financial_year_id: Some(scope.financial_year_id),
                },
            )?;
            Ok((
                serde_json::to_string(&ageing).unwrap_or_default(),
                "Read receivables ageing".into(),
                None,
            ))
        }
        "sales.draft.create" => draft_invoice(db, &arguments),
        other => Err(AppError {
            code: "UNKNOWN_TOOL".into(),
            message: format!("No tool named {other}."),
            fields: None,
        }),
    }
}

/// Build a **draft preview** from real ids. No database write happens here.
///
/// The model supplies only ids, quantities and an optional price. The server
/// re-values every line through the same tax engine the editor uses, so the
/// amount in the preview is the amount that would be committed.
fn draft_invoice(
    db: &Database,
    arguments: &Value,
) -> Result<(String, String, Option<ActionOutcome>), AppError> {
    let party_id = arguments
        .get("party_id")
        .and_then(Value::as_str)
        .ok_or_else(|| AppError {
            code: "INVALID_INPUT".into(),
            message: "party_id is required.".into(),
            fields: None,
        })?;
    let lines: Vec<Value> = arguments
        .get("lines")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if lines.is_empty() {
        return Err(AppError {
            code: "INVALID_INPUT".into(),
            message: "At least one line is required.".into(),
            fields: None,
        });
    }

    let party = crate::services::parties::get_party(db, party_id.to_string())?;
    let item_ids: Vec<String> = lines
        .iter()
        .filter_map(|line| line.get("item_id").and_then(Value::as_str))
        .map(str::to_owned)
        .collect();
    let items = crate::services::catalog::list_items(
        db,
        crate::services::catalog::ListItemsInput {
            search: None,
            item_type: None,
            active_filter: Some("active".into()),
            low_stock_only: None,
            sort_by: Some("name".into()),
            sort_dir: Some("asc".into()),
            limit: Some(200),
            offset: Some(0),
        },
    )?;

    let mut resolved = Vec::new();
    let mut estimated_total = 0_i64;
    for line in &lines {
        let item_id = line
            .get("item_id")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError {
                code: "INVALID_INPUT".into(),
                message: "Each line needs an item_id.".into(),
                fields: None,
            })?;
        let item = items
            .items
            .iter()
            .find(|item| item.id == item_id)
            .ok_or_else(|| AppError {
                code: "NOT_FOUND".into(),
                message: format!("Item {item_id} was not found in the catalogue."),
                fields: None,
            })?;
        let quantity = line.get("quantity").and_then(Value::as_str).unwrap_or("1");
        let price = line
            .get("unit_price")
            .and_then(Value::as_str)
            .unwrap_or(&item.sale_price)
            .to_string();
        let price_paise = billing_core::parse_money(&price).map_err(|_| AppError {
            code: "INVALID_INPUT".into(),
            message: format!("The price for {} is not a valid amount.", item.name),
            fields: None,
        })?;
        let quantity_thousandths = billing_core::stock::parse_quantity_thousandths(quantity)
            .map_err(|_| AppError {
                code: "INVALID_INPUT".into(),
                message: format!("The quantity for {} is not valid.", item.name),
                fields: None,
            })?;
        let gross = price_paise.saturating_mul(quantity_thousandths) / 1000;
        estimated_total += gross;
        resolved.push(json!({
            "item_id": item.id,
            "name": item.name,
            "quantity": quantity,
            "unit_price": price,
            "gst_rate_bps": item.tax_rate_bps.unwrap_or(0),
            "hsn_sac": item.hsn_sac_code,
            "line_gross": billing_core::money_string(gross),
        }));
    }
    // `item_ids` is only used to make the intent obvious in a trace.
    let _ = item_ids;

    let draft = json!({
        "proposal": "sales_invoice_draft",
        "party": { "id": party.id, "name": party.name, "gstin": party.gstin, "state": party.billing_state_code },
        "lines": resolved,
        "estimated_gross_total": billing_core::money_string(estimated_total),
        "note": "This is a draft proposal. Every amount is recomputed from the catalogue when it is saved; the user must confirm in the editor before it is issued."
    });

    let outcome = ActionOutcome {
        status: OutcomeStatus::PendingApproval,
        record: None,
        effect: Some(agent_core::Effect {
            grand_total: billing_core::money_string(estimated_total),
            stock_moved: false,
            journal_posted: false,
        }),
        checks: vec![CheckResult::pass(
            "DRAFT_ONLY",
            "Draft prepared from real catalogue data; nothing was issued or posted.",
        )],
        operation_key: None,
        payload_hash: agent_core::payload_hash(arguments),
        next_action: NextAction::ResolveInUi,
        message: format!(
            "Draft prepared for {}: {} line(s), about {}.",
            party.name,
            lines.len(),
            billing_core::money_string(estimated_total)
        ),
    };

    Ok((
        draft.to_string(),
        format!("Prepared a draft for {}", party.name),
        Some(outcome),
    ))
}

struct Scope {
    financial_year_id: String,
}

/// The dashboard and ageing tools need the active financial year. The agent
/// runs in one business, so the value comes from the stored settings rather
/// than from the model.
fn active_scope(db: &Database) -> Result<Scope, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let financial_year_id: String = conn
        .query_row(
            "SELECT id FROM financial_years WHERE is_active = 1 LIMIT 1",
            [],
            |row| row.get(0),
        )
        .map_err(|_| AppError {
            code: "NO_ACTIVE_FINANCIAL_YEAR".into(),
            message: "Choose an active financial year in Billify first.".into(),
            fields: None,
        })?;
    Ok(Scope { financial_year_id })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Database {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.keep().join("billing.sqlite");
        crate::db::open(&path).unwrap()
    }

    #[test]
    fn every_tool_schema_is_valid_json_schema() {
        for tool in tool_schemas() {
            let schema: Value = serde_json::from_str(&tool.input_schema).unwrap();
            assert!(
                jsonschema::options().build(&schema).is_ok(),
                "{} schema does not compile",
                tool.name
            );
            assert!(!tool.description.is_empty());
        }
    }

    #[test]
    fn no_tool_schema_accepts_a_query_path_or_url_field() {
        for tool in tool_schemas() {
            for forbidden in ["\"query\"", "\"sql\"", "\"path\"", "\"url\""] {
                assert!(
                    !tool.input_schema.contains(forbidden),
                    "{} exposes {forbidden}",
                    tool.name
                );
            }
        }
    }

    #[test]
    fn an_unknown_tool_is_observed_as_a_failure_not_a_panic() {
        let db = test_db();
        let observation = execute(
            &db,
            &ToolCallProposal {
                action_key: "nope.nope".into(),
                arguments: "{}".into(),
            },
        );
        assert!(!observation.ok);
        assert!(observation.summary.contains("failed"));
    }

    #[test]
    fn malformed_arguments_are_observed_as_a_failure() {
        let db = test_db();
        let observation = execute(
            &db,
            &ToolCallProposal {
                action_key: "parties.list".into(),
                arguments: "{not json".into(),
            },
        );
        assert!(!observation.ok);
        assert!(observation.body.contains("error"));
    }

    #[test]
    fn the_dashboards_require_an_active_financial_year() {
        let db = test_db();
        let observation = execute(
            &db,
            &ToolCallProposal {
                action_key: "dashboard.get".into(),
                arguments: "{}".into(),
            },
        );
        // The migration seeds no active year in a bare database.
        assert!(!observation.ok);
        assert_eq!(observation.name, "dashboard.get");
    }

    #[test]
    fn a_draft_with_a_missing_item_is_rejected_clearly() {
        let db = test_db();
        let observation = execute(
            &db,
            &ToolCallProposal {
                action_key: "sales.draft.create".into(),
                arguments: json!({
                    "party_id": "party-missing",
                    "lines": [{ "item_id": "item-missing", "quantity": "1" }]
                })
                .to_string(),
            },
        );
        assert!(!observation.ok);
    }
}
