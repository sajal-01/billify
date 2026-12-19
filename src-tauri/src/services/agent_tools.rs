// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Tools the agent may call, and the executor that runs them.
//!
//! Two rules hold for everything here:
//!
//! 1. **Reads are scoped and cheap.** Each tool calls the same service a screen
//!    calls and returns a compact JSON payload, with money as ungrouped decimal
//!    strings. Nothing returns SQL, a path or a URL.
//! 2. **Writes are drafts, never posts.** `sales.draft.create` and
//!    `sales.draft.update` commit a draft with the normal service, attributed
//!    in the audit log to `agent:<session>`. `documents.convert` creates the
//!    next draft through P11. Issuing, cancelling, deleting, restoring and
//!    backing up are not exposed to the model; `documents.issue.request` only
//!    records a pending user confirmation.
//!
//! The executor is synchronous and called from the model worker thread, so it
//! takes the database lock only for the duration of one service call.

use crate::{
    db::Database,
    services::{
        AppError,
        documents::{ConstructionConversionInput, ConvertDocumentInput, LineQuantity},
        gst_preview::{
            InvoicePreviewInput, PreviewBuyerType, PreviewDiscount, PreviewLineInput,
            PreviewRegistrationType, PreviewTaxTreatment, calc_invoice_preview,
        },
        inventory::{ListStockSummaryInput, get_low_stock_items, get_stock_summary},
        parties::{ListPartiesInput, get_party, list_parties},
        payments::get_outstanding_ageing,
        reports::get_dashboard_as_of,
        sales::{
            ListSalesInvoicesInput, SalesInvoiceDto, SalesInvoiceInput, SalesInvoiceLineInput,
            create_sales_draft_as, get_sales_invoice, list_sales_invoices, update_sales_draft_as,
            validate_sales_input,
        },
    },
};
use agent_core::{
    ActionOutcome, CheckResult, Effect, NextAction, OutcomeStatus, RecordRef, ToolCallProposal,
    ToolSchema,
};
use chrono::Local;
use serde_json::{Value, json};

/// Limit on rows returned to the model so one call cannot flood the prompt.
const MAX_ROWS: usize = 25;

fn draft_line_properties() -> Value {
    json!({
        "item_id": { "type": "string", "minLength": 1, "maxLength": 64 },
        "quantity": { "type": "string", "pattern": "^(0|[1-9][0-9]*)(\\.[0-9]{1,3})?$" },
        "unit_price": { "type": ["string", "null"], "pattern": "^-?(0|[1-9][0-9]*)(\\.[0-9]{1,2})?$" },
        "is_optional": { "type": ["boolean", "null"] }
    })
}

/// Input schema for create and validate. One shape covers the six sales
/// document types; fields a type does not use are accepted and ignored by the
/// service, which owns the validation rules.
pub(crate) fn draft_input_schema() -> String {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["party_id", "lines"],
        "properties": {
            "operation_key": { "type": ["string", "null"], "maxLength": 128 },
            "party_id": { "type": "string", "minLength": 1, "maxLength": 64 },
            "doc_type": {
                "type": "string",
                "enum": ["sales_invoice", "credit_note", "debit_note", "quotation", "proforma_invoice", "delivery_challan"]
            },
            "doc_date": { "type": ["string", "null"], "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}$" },
            "due_date": { "type": ["string", "null"], "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}$" },
            "place_of_supply_state_code": { "type": ["string", "null"], "pattern": "^[0-9]{2}$" },
            "buyer_type": {
                "type": ["string", "null"],
                "enum": ["registered", "unregistered", "export_with_payment", "export_without_payment", "sez_with_payment", "sez_without_payment", null]
            },
            "notes": { "type": ["string", "null"], "maxLength": 2000 },
            "lines": {
                "type": "array",
                "minItems": 1,
                "maxItems": 200,
                "items": draft_line_properties()
            }
        }
    })
    .to_string()
}

pub(crate) fn draft_update_input_schema() -> String {
    let mut schema: Value =
        serde_json::from_str(&draft_input_schema()).expect("draft schema is valid JSON");
    schema["properties"]["invoice_id"] =
        json!({ "type": "string", "minLength": 1, "maxLength": 64 });
    let required = schema["required"]
        .as_array_mut()
        .expect("draft schema has required");
    // The party is carried over from the existing draft; only the id and the
    // replacement lines are mandatory for an update.
    required.retain(|value| value != "party_id");
    required.insert(0, json!("invoice_id"));
    schema.to_string()
}

/// The read tools offered to the model, in the order the prompt lists them.
pub fn tool_schemas() -> Vec<ToolSchema> {
    let mut tools = legacy_tool_schemas();
    tools.extend(crate::services::agent_tools_ext::schemas());
    tools
}

fn legacy_tool_schemas() -> Vec<ToolSchema> {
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
            name: "documents.types.list".into(),
            description: "List the document types the assistant understands, with their stored type, numbering series, statuses, conversions and whether the create tool can make them directly."
                .into(),
            input_schema: empty(),
        },
        ToolSchema {
            name: "documents.schema.get".into(),
            description: "Return the JSON schemas for creating, updating and previewing one document type. Call this before drafting so every supplied field is valid."
                .into(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["doc_type"],
                "properties": {
                    "doc_type": { "type": "string", "enum": ["sales_invoice", "credit_note", "debit_note", "quotation", "proforma_invoice", "delivery_challan", "purchase_order", "construction_invoice"] }
                }
            })
            .to_string(),
        },
        ToolSchema {
            name: "sales.preview.calculate".into(),
            description: "Price a draft with the real Rust tax engine without saving it. Resolve the party and items first. Returns line amounts, tax split, totals and amount in words as exact decimal strings; never calculate these yourself."
                .into(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["party_id", "lines"],
                "properties": {
                    "party_id": { "type": "string", "minLength": 1, "maxLength": 64 },
                    "lines": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 200,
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
        ToolSchema {
            name: "sales.draft.validate".into(),
            description: "Validate a draft through the same Rust validation the editor uses, without saving. Use it to catch a missing GSTIN, HSN, price, quantity or date before creating the draft."
                .into(),
            input_schema: draft_input_schema(),
        },
        ToolSchema {
            name: "sales.draft.update".into(),
            description: "Replace an existing DRAFT with the supplied fields. It never issues or posts. Always fetch the draft first with sales.invoice.get and keep the same doc_type."
                .into(),
            input_schema: draft_update_input_schema(),
        },
        ToolSchema {
            name: "documents.convert".into(),
            description: "Convert a source document into a fresh DRAFT of the target type using the P11 conversion service. Supported: quotation to proforma/sales invoice/construction invoice, proforma to sales invoice, issued challan to sales invoice, purchase order to vendor bill. It never issues the target."
                .into(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["source_doc_type", "source_doc_id", "target_doc_type"],
                "properties": {
                    "operation_key": { "type": ["string", "null"], "maxLength": 128 },
                    "source_doc_type": { "type": "string", "enum": ["quotation", "proforma_invoice", "delivery_challan", "purchase_order"] },
                    "source_doc_id": { "type": "string", "minLength": 1, "maxLength": 64 },
                    "target_doc_type": { "type": "string", "enum": ["sales_invoice", "proforma_invoice", "construction_invoice", "purchase_bill"] },
                    "target_doc_date": { "type": ["string", "null"], "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}$" },
                    "line_numbers": { "type": ["array", "null"], "items": { "type": "integer", "minimum": 1 } },
                    "line_quantities": {
                        "type": ["array", "null"],
                        "items": {
                            "type": "object",
                            "additionalProperties": false,
                            "required": ["line_no", "quantity"],
                            "properties": {
                                "line_no": { "type": "integer", "minimum": 1 },
                                "quantity": { "type": "string", "pattern": "^(0|[1-9][0-9]*)(\\.[0-9]{1,3})?$" }
                            }
                        }
                    },
                    "construction": {
                        "type": ["object", "null"],
                        "additionalProperties": false,
                        "required": ["project_id", "work_order_id"],
                        "properties": {
                            "project_id": { "type": "string", "minLength": 1, "maxLength": 64 },
                            "work_order_id": { "type": "string", "minLength": 1, "maxLength": 64 },
                            "bill_type": { "type": ["string", "null"], "enum": ["running", "final", "advance", "material_supply", "variation", null] }
                        }
                    }
                }
            })
            .to_string(),
        },
        ToolSchema {
            name: "documents.issue.request".into(),
            description: "Ask the user to issue a DRAFT. This does NOT issue anything: it records a pending confirmation and returns instructions. Only the user's own click in the issue dialog may issue."
                .into(),
            input_schema: json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["document_id"],
                "properties": {
                    "document_id": { "type": "string", "minLength": 1, "maxLength": 64 }
                }
            })
            .to_string(),
        },
        ToolSchema {
            name: "sales.draft.create".into(),
            description: "Create a DRAFT of a sales document (invoice, quotation, proforma or challan) from real party and item ids. It never issues or posts. Always resolve ids with parties.list and items.list first. Include quantity as a decimal string and optionally unit_price; the server recomputes every amount and returns the draft id."
                .into(),
            input_schema: draft_input_schema(),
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
    /// Set when the action needs a user approval card.
    pub approval: Option<crate::services::agent_approvals::AgentApprovalDto>,
}

/// Execute one proposal. Unknown tools and invalid arguments are observed as
/// failures, never panics: a bad call must not break the turn.
pub fn execute(db: &Database, proposal: &ToolCallProposal, session_id: &str) -> ToolObservation {
    match run(db, proposal, session_id) {
        Ok((body, summary, outcome)) => ToolObservation {
            name: proposal.action_key.clone(),
            body,
            summary,
            ok: true,
            outcome,
            approval: None,
        },
        Err(error) => failure_observation(&proposal.action_key, &error.message),
    }
}

pub(super) fn failure_observation(name: &str, message: &str) -> ToolObservation {
    ToolObservation {
        name: name.to_string(),
        body: json!({ "error": message }).to_string(),
        summary: format!("{name} failed: {message}"),
        ok: false,
        outcome: None,
        approval: None,
    }
}

/// Parse and schema-validate tool arguments.
pub fn parse_and_validate_arguments(action_key: &str, raw: &str) -> Result<Value, AppError> {
    let arguments: Value = serde_json::from_str(raw).map_err(|_| AppError {
        code: "INVALID_INPUT".into(),
        message: "The tool arguments were not valid JSON.".into(),
        fields: None,
    })?;
    if let Some(tool) = tool_schemas()
        .into_iter()
        .find(|tool| tool.name == action_key)
    {
        let schema: Value = serde_json::from_str(&tool.input_schema)
            .map_err(|_| AppError::internal("agent_tool_schema"))?;
        let validation = agent_core::validate::validate_input(&schema, &arguments);
        if !validation.ok {
            let message = validation
                .checks
                .iter()
                .map(|check| check.message.clone())
                .collect::<Vec<_>>()
                .join("; ");
            return Err(AppError {
                code: "INVALID_INPUT".into(),
                message: format!(
                    "The arguments for {action_key} did not match its schema: {message}"
                ),
                fields: None,
            });
        }
    }
    Ok(arguments)
}

/// Execute one proposal with Agent-mode enforcement.
///
/// Reads run immediately. Writes are classified from the coverage manifest and
/// evaluated against the conversation's stored mode, the owner's pins, limits,
/// the signed-in role and the pause switch. `Run` executes through the Rust
/// service; `Approve` creates an approval card bound to the exact payload and
/// record version; `Block` refuses. The mode never comes from the frontend.
pub fn execute_authorized(
    db: &Database,
    proposal: &ToolCallProposal,
    session_id: &str,
    conversation_id: Option<&str>,
) -> ToolObservation {
    execute_authorized_for_turn(db, proposal, session_id, conversation_id, None)
}

pub(super) fn execute_authorized_for_turn(
    db: &Database,
    proposal: &ToolCallProposal,
    session_id: &str,
    conversation_id: Option<&str>,
    operation_key: Option<&str>,
) -> ToolObservation {
    let mut arguments =
        match parse_and_validate_arguments(&proposal.action_key, &proposal.arguments) {
            Ok(arguments) => arguments,
            Err(error) => return failure_observation(&proposal.action_key, &error.message),
        };
    if let (Some(key), Some(object)) = (operation_key, arguments.as_object_mut()) {
        if crate::services::agent_tools_ext::is_write_tool(&proposal.action_key) {
            object.insert("operation_key".into(), Value::String(key.into()));
        }
    }
    // The legacy issue request only records a pending confirmation; it never
    // changes document state and stays available in every mode.
    if proposal.action_key == "documents.issue.request" {
        return execute(db, proposal, session_id);
    }
    let mapped = match crate::services::agent_tools_ext::action_for_write_tool(
        db,
        &proposal.action_key,
        &arguments,
    ) {
        Ok(mapped) => mapped,
        Err(error) => return failure_observation(&proposal.action_key, &error.message),
    };
    let Some((action_key, payload)) = mapped else {
        return execute(db, proposal, session_id);
    };

    let amount = amount_for_action(db, &action_key, &payload);
    let decision = match crate::services::agent_policy::authorize(
        db,
        conversation_id,
        &action_key,
        amount.as_deref(),
    ) {
        Ok(decision) => decision,
        Err(error) => return failure_observation(&proposal.action_key, &error.message),
    };
    let mode = conversation_id
        .and_then(|id| crate::services::agent_policy::get_conversation_mode(db, id).ok())
        .map(|mode| mode.mode)
        .unwrap_or_else(agent_core::AgentMode::default_mode);

    match decision {
        agent_core::ModeDecision::Block => {
            let outcome = ActionOutcome {
                status: OutcomeStatus::Rejected,
                record: None,
                effect: None,
                checks: vec![CheckResult::block(
                    "POLICY_BLOCKED",
                    "This action is blocked for the assistant. Only the user can do it.",
                )],
                operation_key: None,
                payload_hash: agent_core::payload_hash(&payload),
                next_action: NextAction::ResolveInUi,
                message: "Blocked: the assistant cannot perform this action.".into(),
            };
            ToolObservation {
                name: proposal.action_key.clone(),
                body: json!({
                    "status": "blocked",
                    "error": "This action is blocked for the assistant. Ask the user to do it.",
                    "action_key": action_key,
                })
                .to_string(),
                summary: "Blocked by agent policy".into(),
                ok: false,
                outcome: Some(outcome),
                approval: None,
            }
        }
        agent_core::ModeDecision::Approve => {
            let effect =
                crate::services::agent_tools_ext::describe_effect(db, &action_key, &payload);
            let record =
                crate::services::agent_tools_ext::record_ref_for_action(db, &action_key, &payload);
            match crate::services::agent_approvals::request_approval(
                db,
                &action_key,
                &payload,
                &effect,
                record.as_ref(),
                conversation_id,
                session_id,
                mode.as_str(),
            ) {
                Ok(approval) => {
                    let outcome = ActionOutcome {
                        status: OutcomeStatus::PendingApproval,
                        record: record.clone(),
                        effect: None,
                        checks: vec![CheckResult::pass("APPROVAL_REQUIRED", effect.clone())],
                        operation_key: payload
                            .get("operation_key")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        payload_hash: agent_core::payload_hash(&payload),
                        next_action: NextAction::RequestApproval,
                        message: format!("Waiting for the user to approve: {effect}"),
                    };
                    ToolObservation {
                        name: proposal.action_key.clone(),
                        body: json!({
                            "status": "pending_approval",
                            "approval_id": approval.id,
                            "action_key": action_key,
                            "effect": effect,
                            "expires_at": approval.expires_at,
                            "note": "Show the approval card. Nothing has run yet."
                        })
                        .to_string(),
                        summary: format!("Approval requested: {effect}"),
                        ok: true,
                        outcome: Some(outcome),
                        approval: Some(approval),
                    }
                }
                Err(error) => failure_observation(&proposal.action_key, &error.message),
            }
        }
        agent_core::ModeDecision::Run => {
            let context = crate::services::agent_execution::ExecutionContext {
                session_id,
                mode: mode.as_str(),
            };
            match crate::services::agent_execution::execute_action(
                db,
                &action_key,
                &payload,
                &context,
            ) {
                Ok(outcome) => {
                    let body = serde_json::to_string(&outcome).unwrap_or_default();
                    ToolObservation {
                        name: proposal.action_key.clone(),
                        body,
                        summary: outcome.message.clone(),
                        ok: outcome.status != OutcomeStatus::Failed,
                        outcome: Some(outcome),
                        approval: None,
                    }
                }
                Err(error) => failure_observation(&proposal.action_key, &error.message),
            }
        }
    }
}

pub(crate) fn amount_for_action(
    db: &Database,
    action_key: &str,
    payload: &Value,
) -> Option<String> {
    if let Some(amount) = payload.get("amount").and_then(Value::as_str) {
        return Some(amount.to_string());
    }
    let id = payload
        .get("invoice_id")
        .or_else(|| payload.get("bill_id"))
        .and_then(Value::as_str)?;
    match action_key {
        "sales.invoice.issue" | "sales.invoice.cancel" | "sales.draft.update" => {
            get_sales_invoice(db, id.to_string())
                .ok()
                .map(|dto| dto.grand_total)
        }
        "purchases.bill.post" | "purchases.bill.cancel" | "purchases.draft.update" => {
            crate::services::purchases::get_purchase_bill(db, id.to_string())
                .ok()
                .map(|dto| dto.grand_total)
        }
        _ => None,
    }
}

fn run(
    db: &Database,
    proposal: &ToolCallProposal,
    session_id: &str,
) -> Result<(String, String, Option<ActionOutcome>), AppError> {
    let arguments = parse_and_validate_arguments(&proposal.action_key, &proposal.arguments)?;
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
                    workflow_status: None,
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
        "documents.types.list" => Ok((
            serde_json::to_string(&crate::services::agent_documents::document_types())
                .unwrap_or_default(),
            "Listed document types".into(),
            None,
        )),
        "documents.schema.get" => {
            let doc_type = arg("doc_type").ok_or_else(|| AppError {
                code: "INVALID_INPUT".into(),
                message: "doc_type is required.".into(),
                fields: None,
            })?;
            let known = match doc_type.as_str() {
                // Notes share the sales-invoice draft shape but are not separate
                // registry cards.
                "credit_note" | "debit_note" => {
                    let note = doc_type == "credit_note";
                    crate::services::agent_documents::AgentDocumentType {
                        id: if note { "CREDIT_NOTE" } else { "DEBIT_NOTE" }.into(),
                        backend_doc_type: doc_type.clone(),
                        label: if note { "Credit Note" } else { "Debit Note" }.into(),
                        series_prefix: if note { "CN" } else { "DN" }.into(),
                        statuses: vec!["draft".into(), "issued".into(), "cancelled".into()],
                        conversions: vec![],
                        creatable: true,
                    }
                }
                "construction_invoice" => crate::services::agent_documents::document_types()
                    .into_iter()
                    .find(|t| t.id == "CONSTRUCTION_INVOICE")
                    .ok_or_else(|| AppError {
                        code: "NOT_FOUND".into(),
                        message: "Construction invoice is not registered.".into(),
                        fields: None,
                    })?,
                _ => crate::services::agent_documents::document_types()
                    .into_iter()
                    .find(|t| t.backend_doc_type == doc_type || t.id == doc_type)
                    .ok_or_else(|| AppError {
                        code: "NOT_FOUND".into(),
                        message: format!("Unknown document type {doc_type}."),
                        fields: None,
                    })?,
            };
            let body = json!({
                "document_type": known,
                "create_schema": serde_json::from_str::<Value>(&draft_input_schema()).unwrap_or(Value::Null),
                "update_schema": serde_json::from_str::<Value>(&draft_update_input_schema()).unwrap_or(Value::Null),
                "preview_schema": crate::services::agent_schemas::preview_schema(),
            });
            Ok((
                body.to_string(),
                format!("Read the schema for {}", known.label),
                None,
            ))
        }
        "sales.preview.calculate" => preview_document(db, &arguments),
        "sales.draft.validate" => validate_draft(db, &arguments),
        "sales.draft.update" => update_draft(db, &arguments, session_id),
        "documents.convert" => convert_document_tool(db, &arguments, session_id),
        "documents.issue.request" => request_issue(db, &arguments, session_id),
        "sales.draft.create" => create_draft(db, &arguments, session_id),
        other => {
            if let Some(result) =
                crate::services::agent_tools_ext::run(db, other, &arguments, session_id)
            {
                result
            } else {
                Err(AppError {
                    code: "UNKNOWN_TOOL".into(),
                    message: format!("No tool named {other}."),
                    fields: None,
                })
            }
        }
    }
}

pub(crate) fn agent_actor(session_id: &str) -> String {
    format!("agent:{session_id}")
}

fn arg_string(arguments: &Value, key: &str) -> Option<String> {
    arguments
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// Build the same `SalesInvoiceInput` the editor sends. The model supplies ids,
/// quantities and an optional price; everything else comes from the services.
pub(crate) fn build_sales_input(
    db: &Database,
    arguments: &Value,
    existing: Option<&SalesInvoiceDto>,
) -> Result<SalesInvoiceInput, AppError> {
    let doc_type = arg_string(arguments, "doc_type")
        .or_else(|| existing.map(|doc| doc.doc_type.clone()))
        .unwrap_or_else(|| "sales_invoice".into());
    if !crate::services::agent_documents::is_creatable(&doc_type) {
        return Err(AppError {
            code: "UNSUPPORTED_DOC_TYPE".into(),
            message: format!(
                "The assistant can draft invoices, credit/debit notes, quotations, proformas and challans. {doc_type} is created by conversion or in the editor."
            ),
            fields: None,
        });
    }
    let party_id = arg_string(arguments, "party_id")
        .or_else(|| existing.map(|doc| doc.party_id.clone()))
        .ok_or_else(|| AppError {
            code: "INVALID_INPUT".into(),
            message: "party_id is required. Resolve it with parties.list first.".into(),
            fields: None,
        })?;
    let financial_year_id = existing
        .map(|doc| doc.financial_year_id.clone())
        .map(Ok)
        .unwrap_or_else(|| active_scope(db).map(|scope| scope.financial_year_id))?;
    let doc_date = arg_string(arguments, "doc_date")
        .or_else(|| existing.map(|doc| doc.doc_date.clone()))
        .unwrap_or_else(|| Local::now().date_naive().to_string());
    let due_date =
        arg_string(arguments, "due_date").or_else(|| existing.and_then(|doc| doc.due_date.clone()));
    let notes =
        arg_string(arguments, "notes").or_else(|| existing.and_then(|doc| doc.notes.clone()));
    let place = arg_string(arguments, "place_of_supply_state_code")
        .or_else(|| existing.map(|doc| doc.place_of_supply_state_code.clone()));
    let buyer_type =
        arg_string(arguments, "buyer_type").or_else(|| existing.map(|doc| doc.buyer_type.clone()));

    let empty: Vec<Value> = Vec::new();
    let line_values = arguments
        .get("lines")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let mut lines = Vec::with_capacity(line_values.len());
    for line in line_values {
        let item_id = line
            .get("item_id")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError {
                code: "INVALID_INPUT".into(),
                message: "Each line needs an item_id resolved with items.list.".into(),
                fields: None,
            })?;
        let quantity = line
            .get("quantity")
            .and_then(Value::as_str)
            .unwrap_or("1")
            .to_string();
        lines.push(SalesInvoiceLineInput {
            item_id: item_id.to_string(),
            quantity,
            unit_code: None,
            unit_price: line
                .get("unit_price")
                .and_then(Value::as_str)
                .map(str::to_owned),
            discount: PreviewDiscount::None,
            tax_inclusive: None,
            treatment: None,
            is_optional: line.get("is_optional").and_then(Value::as_bool),
            packages: None,
            gross_weight: None,
            net_weight: None,
            batch_no: None,
            serial_no: None,
            expiry_date: None,
            condition_note: None,
            scheme_discount_steps: None,
        });
    }
    if lines.is_empty() {
        return Err(AppError {
            code: "INVALID_INPUT".into(),
            message: "At least one line with an item id and a quantity is required.".into(),
            fields: None,
        });
    }

    Ok(SalesInvoiceInput {
        doc_type,
        linked_invoice_id: existing.and_then(|doc| doc.linked_invoice_id.clone()),
        note_reason: existing.and_then(|doc| doc.note_reason.clone()),
        series_id: existing.map(|doc| doc.series_id.clone()),
        doc_date,
        due_date,
        financial_year_id,
        warehouse_id: existing.and_then(|doc| doc.warehouse_id.clone()),
        party_id,
        buyer_type,
        supply_type: existing.map(|doc| doc.supply_type.clone()),
        place_of_supply_state_code: place,
        place_of_supply_reason: existing.and_then(|doc| doc.place_of_supply_reason.clone()),
        customer_po_no: existing.and_then(|doc| doc.customer_po_no.clone()),
        customer_po_date: existing.and_then(|doc| doc.customer_po_date.clone()),
        challan_ref: existing.and_then(|doc| doc.challan_ref.clone()),
        payment_mode: existing.and_then(|doc| doc.payment_mode.clone()),
        declaration_text: existing.and_then(|doc| doc.declaration_text.clone()),
        jurisdiction_text: existing.and_then(|doc| doc.jurisdiction_text.clone()),
        cheque_note: existing.and_then(|doc| doc.cheque_note.clone()),
        received_now: None,
        transport: existing.and_then(|doc| doc.transport.clone()),
        is_reverse_charge: existing.map(|doc| doc.is_reverse_charge).unwrap_or(false),
        round_off_enabled: existing.map(|doc| doc.round_off_enabled).unwrap_or(true),
        notes,
        idempotency_key: None,
        client_expected_grand_total: None,
        salesman_id: None,
        cost_centre_id: None,
        lines,
    })
}

pub(crate) fn draft_outcome(dto: &SalesInvoiceDto, message: String) -> ActionOutcome {
    ActionOutcome {
        status: OutcomeStatus::Draft,
        record: Some(RecordRef {
            record_type: dto.doc_type.clone(),
            id: dto.id.clone(),
            version: 1,
            number: dto.doc_number.clone(),
            deep_link: format!("/sales/{}", dto.id),
        }),
        effect: Some(Effect {
            grand_total: dto.grand_total.clone(),
            stock_moved: false,
            journal_posted: false,
        }),
        checks: vec![CheckResult::pass(
            "DRAFT_ONLY",
            "Saved as a draft. Nothing was issued or posted.",
        )],
        operation_key: None,
        payload_hash: agent_core::payload_hash(&Value::Null),
        next_action: NextAction::ResolveInUi,
        message,
    }
}

fn create_draft(
    db: &Database,
    arguments: &Value,
    session_id: &str,
) -> Result<(String, String, Option<ActionOutcome>), AppError> {
    let input = build_sales_input(db, arguments, None)?;
    let dto = create_sales_draft_as(db, input, &agent_actor(session_id))?;
    let body = json!({
        "id": dto.id,
        "doc_type": dto.doc_type,
        "doc_number": dto.doc_number,
        "status": dto.status,
        "party": dto.party_name_snapshot,
        "grand_total": dto.grand_total,
        "created_by_agent": dto.created_by_agent,
        "note": "Draft saved. Open it to review; only the user can issue it."
    });
    let label = dto
        .doc_number
        .clone()
        .unwrap_or_else(|| dto.doc_type.clone());
    Ok((
        body.to_string(),
        format!("Created draft {label} for {}", dto.party_name_snapshot),
        Some(draft_outcome(
            &dto,
            format!(
                "Draft {label} saved for {}. Open it to review and issue; nothing was posted.",
                dto.party_name_snapshot
            ),
        )),
    ))
}

fn update_draft(
    db: &Database,
    arguments: &Value,
    session_id: &str,
) -> Result<(String, String, Option<ActionOutcome>), AppError> {
    let invoice_id = arg_string(arguments, "invoice_id").ok_or_else(|| AppError {
        code: "INVALID_INPUT".into(),
        message: "invoice_id is required. Fetch the draft first.".into(),
        fields: None,
    })?;
    let existing = get_sales_invoice(db, invoice_id.clone())?;
    if existing.status != "draft" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "Only drafts can be edited by the assistant.".into(),
            fields: None,
        });
    }
    let input = build_sales_input(db, arguments, Some(&existing))?;
    let dto = update_sales_draft_as(db, invoice_id, input, Some(&agent_actor(session_id)))?;
    let label = dto
        .doc_number
        .clone()
        .unwrap_or_else(|| dto.doc_type.clone());
    let body = json!({
        "id": dto.id,
        "doc_type": dto.doc_type,
        "doc_number": dto.doc_number,
        "status": dto.status,
        "grand_total": dto.grand_total,
        "created_by_agent": dto.created_by_agent,
    });
    Ok((
        body.to_string(),
        format!("Updated draft {label}"),
        Some(draft_outcome(
            &dto,
            format!("Draft {label} updated. Nothing was issued or posted."),
        )),
    ))
}

fn validate_draft(
    db: &Database,
    arguments: &Value,
) -> Result<(String, String, Option<ActionOutcome>), AppError> {
    let input = build_sales_input(db, arguments, None)?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    match validate_sales_input(&conn, &input) {
        Ok(()) => Ok((
            json!({ "valid": true }).to_string(),
            "Draft validation passed".into(),
            None,
        )),
        Err(error) => Ok((
            json!({
                "valid": false,
                "code": error.code,
                "message": error.message,
                "fields": error.fields,
            })
            .to_string(),
            format!("Draft validation failed: {}", error.message),
            None,
        )),
    }
}

/// Price a draft with the real engine. The model never does money arithmetic.
fn preview_document(
    db: &Database,
    arguments: &Value,
) -> Result<(String, String, Option<ActionOutcome>), AppError> {
    let party_id = arg_string(arguments, "party_id").ok_or_else(|| AppError {
        code: "INVALID_INPUT".into(),
        message: "party_id is required. Resolve it with parties.list first.".into(),
        fields: None,
    })?;
    let party = get_party(db, party_id)?;
    let (registration, supplier_state): (String, String) = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        conn.query_row(
            "SELECT registration_type, state_code FROM business_profile LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|_| AppError {
            code: "NOT_CONFIGURED".into(),
            message: "Finish business setup first.".into(),
            fields: None,
        })?
    };
    let registration_type = match registration.as_str() {
        "composition" => PreviewRegistrationType::Composition,
        "unregistered" => PreviewRegistrationType::Unregistered,
        _ => PreviewRegistrationType::Regular,
    };
    let buyer_type = if party.gstin.is_some() {
        PreviewBuyerType::Registered
    } else {
        PreviewBuyerType::Unregistered
    };
    let place = party
        .billing_state_code
        .clone()
        .unwrap_or_else(|| supplier_state.clone());
    let catalogue = crate::services::catalog::list_items(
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
    let empty: Vec<Value> = Vec::new();
    let line_values = arguments
        .get("lines")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    let mut lines = Vec::with_capacity(line_values.len());
    for line in line_values {
        let item_id = line
            .get("item_id")
            .and_then(Value::as_str)
            .ok_or_else(|| AppError {
                code: "INVALID_INPUT".into(),
                message: "Each line needs an item_id.".into(),
                fields: None,
            })?;
        let item = catalogue
            .items
            .iter()
            .find(|item| item.id == item_id)
            .ok_or_else(|| AppError {
                code: "NOT_FOUND".into(),
                message: format!("Item {item_id} was not found in the catalogue."),
                fields: None,
            })?;
        let hsn = item.hsn_sac_code.clone().ok_or_else(|| AppError {
            code: "MISSING_HSN".into(),
            message: format!(
                "{} has no HSN/SAC. Ask the user to set it on the item.",
                item.name
            ),
            fields: None,
        })?;
        lines.push(PreviewLineInput {
            hsn_sac: hsn,
            quantity: line
                .get("quantity")
                .and_then(Value::as_str)
                .unwrap_or("1")
                .to_string(),
            unit_price: line
                .get("unit_price")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| item.sale_price.clone()),
            discount: PreviewDiscount::None,
            gst_rate_bps: item.tax_rate_bps.unwrap_or(0),
            cess_bps: item.cess_bps.unwrap_or(0),
            tax_inclusive: item.tax_inclusive,
            treatment: PreviewTaxTreatment::Taxable,
            is_optional: None,
        });
    }
    let preview = calc_invoice_preview(InvoicePreviewInput {
        registration_type,
        supplier_state_code: supplier_state,
        place_of_supply_state_code: place,
        buyer_type,
        is_reverse_charge: false,
        round_off_enabled: true,
        received_now: None,
        lines,
    })?;
    Ok((
        serde_json::to_string(&preview).unwrap_or_default(),
        "Calculated the draft with the Rust tax engine".into(),
        None,
    ))
}

fn convert_document_tool(
    db: &Database,
    arguments: &Value,
    session_id: &str,
) -> Result<(String, String, Option<ActionOutcome>), AppError> {
    let source_doc_type = arg_string(arguments, "source_doc_type").ok_or_else(|| AppError {
        code: "INVALID_INPUT".into(),
        message: "source_doc_type is required.".into(),
        fields: None,
    })?;
    let source_doc_id = arg_string(arguments, "source_doc_id").ok_or_else(|| AppError {
        code: "INVALID_INPUT".into(),
        message: "source_doc_id is required.".into(),
        fields: None,
    })?;
    let target_doc_type = arg_string(arguments, "target_doc_type").ok_or_else(|| AppError {
        code: "INVALID_INPUT".into(),
        message: "target_doc_type is required.".into(),
        fields: None,
    })?;
    let target_doc_date = arg_string(arguments, "target_doc_date")
        .unwrap_or_else(|| Local::now().date_naive().to_string());
    let target_financial_year_id = active_scope(db)?.financial_year_id;
    let line_numbers = arguments
        .get("line_numbers")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_u64)
                .filter_map(|value| u32::try_from(value).ok())
                .collect()
        })
        .unwrap_or_default();
    let line_quantities = arguments
        .get("line_quantities")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(|value| {
                    Some(LineQuantity {
                        line_no: u32::try_from(value.get("line_no")?.as_u64()?).ok()?,
                        quantity: value.get("quantity")?.as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let construction = arguments
        .get("construction")
        .and_then(Value::as_object)
        .map(|value| ConstructionConversionInput {
            project_id: value
                .get("project_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            work_order_id: value
                .get("work_order_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            bill_type: value
                .get("bill_type")
                .and_then(Value::as_str)
                .map(str::to_owned),
            role_preset: None,
            bill_period_from: None,
            bill_period_to: None,
        });
    let target_id = crate::services::documents::convert_document_as(
        db,
        ConvertDocumentInput {
            source_doc_type,
            source_doc_id,
            target_doc_type: target_doc_type.clone(),
            target_doc_date,
            target_financial_year_id,
            line_numbers,
            line_quantities,
            lock_quoted_prices: false,
            construction,
        },
        Some(&agent_actor(session_id)),
    )?;

    let (record_type, deep_link, number, total) = if target_doc_type == "purchase_bill" {
        let bill = crate::services::purchases::get_purchase_bill(db, target_id.clone())?;
        (
            "purchase_bill".to_string(),
            format!("/purchases/{}", bill.id),
            bill.doc_number.clone(),
            bill.grand_total.clone(),
        )
    } else {
        let doc = get_sales_invoice(db, target_id.clone())?;
        (
            doc.doc_type.clone(),
            format!("/sales/{}", doc.id),
            doc.doc_number.clone(),
            doc.grand_total.clone(),
        )
    };
    let body = json!({
        "id": target_id,
        "target_type": target_doc_type,
        "doc_number": number,
        "grand_total": total,
        "status": "draft",
        "note": "Converted into a new draft. Nothing was issued or posted."
    });
    let label = number.clone().unwrap_or_else(|| target_doc_type.clone());
    let outcome = ActionOutcome {
        status: OutcomeStatus::Draft,
        record: Some(RecordRef {
            record_type,
            id: target_id,
            version: 1,
            number,
            deep_link,
        }),
        effect: Some(Effect {
            grand_total: total,
            stock_moved: false,
            journal_posted: false,
        }),
        checks: vec![CheckResult::pass(
            "DRAFT_ONLY",
            "Created the next draft with lineage; nothing was issued or posted.",
        )],
        operation_key: None,
        payload_hash: agent_core::payload_hash(arguments),
        next_action: NextAction::ResolveInUi,
        message: format!("Converted into draft {label}. Open it to review and issue."),
    };
    Ok((
        body.to_string(),
        format!("Converted into draft {label}"),
        Some(outcome),
    ))
}

/// Record a pending issue confirmation. This never changes the document state.
fn request_issue(
    db: &Database,
    arguments: &Value,
    session_id: &str,
) -> Result<(String, String, Option<ActionOutcome>), AppError> {
    let document_id = arg_string(arguments, "document_id").ok_or_else(|| AppError {
        code: "INVALID_INPUT".into(),
        message: "document_id is required.".into(),
        fields: None,
    })?;
    let dto = get_sales_invoice(db, document_id.clone())?;
    if dto.status != "draft" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "Only a draft can be sent for issue confirmation.".into(),
            fields: None,
        });
    }
    let (version, device_id): (i64, String) = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        let version: i64 = conn
            .query_row(
                "SELECT version FROM sales_invoices WHERE id = ?1",
                [&document_id],
                |row| row.get(0),
            )
            .unwrap_or(1);
        let device_id: String = conn
            .query_row(
                "SELECT device_id FROM device_info WHERE singleton = 1",
                [],
                |row| row.get(0),
            )
            .unwrap_or_default();
        (version, device_id)
    };
    {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        crate::services::audit::record_audit(
            &conn,
            "agent_issue_requests",
            &document_id,
            "create",
            Some(&agent_actor(session_id)),
            None,
            Some(&json!({ "requested_by": "agent", "action": "issue" }).to_string()),
            &device_id,
        )
        .map_err(|_| AppError::internal("agent_request_issue_audit"))?;
    }
    let label = dto
        .doc_number
        .clone()
        .unwrap_or_else(|| dto.doc_type.clone());
    let body = json!({
        "document_id": document_id,
        "doc_number": dto.doc_number,
        "status": dto.status,
        "issued": false,
        "instruction": "Ask the user to open the document and press Issue. Nothing has been issued."
    });
    let outcome = ActionOutcome {
        status: OutcomeStatus::PendingApproval,
        record: Some(RecordRef {
            record_type: dto.doc_type.clone(),
            id: dto.id.clone(),
            version: u32::try_from(version).unwrap_or(1),
            number: dto.doc_number.clone(),
            deep_link: format!("/sales/{}?confirmIssue=1", dto.id),
        }),
        effect: None,
        checks: vec![CheckResult::pass(
            "USER_ONLY_ISSUE",
            "The assistant cannot issue; the user must confirm in the app.",
        )],
        operation_key: None,
        payload_hash: agent_core::payload_hash(arguments),
        next_action: NextAction::RequestApproval,
        message: format!("Ask the user to open {label} and press Issue. I have not issued it."),
    };
    Ok((
        body.to_string(),
        format!("Requested issue confirmation for {label}"),
        Some(outcome),
    ))
}

pub(crate) struct Scope {
    pub financial_year_id: String,
}

/// The dashboard and ageing tools need the active financial year. The agent
/// runs in one business, so the value comes from the stored settings rather
/// than from the model.
pub(crate) fn active_scope(db: &Database) -> Result<Scope, AppError> {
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
    fn no_tool_accepts_model_supplied_totals_or_a_blocked_action() {
        let tools = tool_schemas();
        for tool in &tools {
            let schema: Value = serde_json::from_str(&tool.input_schema).unwrap();
            let properties = schema["properties"]
                .as_object()
                .cloned()
                .unwrap_or_default();
            // Computed totals and tax are never model-supplied. A payment
            // `amount` is an input decimal string validated in Rust.
            for forbidden in [
                "grand_total",
                "total",
                "total_tax",
                "tax",
                "caller",
                "password",
            ] {
                assert!(
                    !properties.contains_key(forbidden),
                    "{} accepts model-supplied {forbidden}",
                    tool.name
                );
            }
            for blocked in ["delete", "restore", "backup", "export_all_data"] {
                assert!(
                    !tool.name.contains(blocked),
                    "{} exposes a blocked action",
                    tool.name
                );
            }
        }
        // Issue and cancel exist only as sensitive writes routed through
        // policy and approvals, never as direct unguarded tools.
        for name in ["sales.invoice.issue", "sales.invoice.cancel"] {
            assert!(tools.iter().any(|tool| tool.name == name), "missing {name}");
        }
        assert!(
            tools
                .iter()
                .any(|tool| tool.name == "documents.issue.request")
        );
    }

    #[test]
    fn every_documented_tool_is_offered_to_the_model() {
        for expected in [
            "documents.types.list",
            "documents.schema.get",
            "sales.preview.calculate",
            "sales.draft.validate",
            "sales.draft.create",
            "sales.draft.update",
            "documents.convert",
            "documents.issue.request",
            "parties.list",
            "items.list",
            "sales.invoice.list",
            "sales.invoice.get",
        ] {
            assert!(
                tool_schemas().iter().any(|tool| tool.name == expected),
                "missing tool {expected}"
            );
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
            "session-test",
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
            "session-test",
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
            "session-test",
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
            "session-test",
        );
        assert!(!observation.ok);
    }
}
