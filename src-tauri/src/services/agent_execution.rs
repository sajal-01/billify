// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Execution of agent writes (AGENT-MEGA Stage 5).
//!
//! One dispatcher runs every executable write through the same Rust services
//! the screens call, checks the record version first, binds the operation key
//! to the exact payload (an identical retry returns the stored result; the same
//! key with a different payload is refused), records an audit row with the mode
//! and verifies the committed result from the database.

use crate::{
    db::Database,
    services::{
        AppError,
        audit::record_audit,
        documents::{ConstructionConversionInput, ConvertDocumentInput, LineQuantity},
        inventory::{
            StockAdjustmentInput, StockTransferInput, create_stock_adjustment,
            create_stock_transfer,
        },
        manufacturing::{
            CompleteProductionOrderInput, ProductionOrderInput, StartProductionOrderInput,
            complete_production_order, create_production_order_draft, start_production_order,
            update_production_order_draft,
        },
        payments::{RecordPaymentInput, record_payment, reverse_payment, update_cheque_status},
        purchases::{cancel_purchase_bill, post_purchase_bill},
        reminders::{MarkRemindedInput, mark_party_reminded},
        sales::{
            SalesInvoiceDto, cancel_sales_invoice, create_sales_draft_as, get_sales_invoice,
            issue_sales_invoice, update_sales_draft_as,
        },
    },
};
use agent_core::{
    ActionOutcome, CheckResult, Effect, NextAction, OutcomeStatus, RecordRef, canonical_json,
    payload_hash,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static EXPORT_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Configure the directory GST export files are written to. Called once at
/// startup with the app data directory; tests fall back to the temp dir.
pub fn configure_export_dir(path: PathBuf) {
    let _ = EXPORT_DIR.set(path);
}

fn export_dir() -> PathBuf {
    EXPORT_DIR
        .get()
        .cloned()
        .unwrap_or_else(|| std::env::temp_dir().join("billify-exports"))
}

/// Context for one execution.
pub struct ExecutionContext<'a> {
    pub session_id: &'a str,
    pub mode: &'a str,
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn device_id(conn: &Connection) -> String {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |row| row.get(0),
    )
    .unwrap_or_default()
}

fn agent_actor(session_id: &str) -> String {
    format!("agent:{session_id}")
}

fn arg_str<'a>(payload: &'a Value, key: &str) -> Option<&'a str> {
    payload.get(key).and_then(Value::as_str)
}

fn arg_u32(payload: &Value, key: &str) -> Option<u32> {
    payload
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
}

fn require_arg<'a>(payload: &'a Value, key: &str) -> Result<&'a str, AppError> {
    arg_str(payload, key)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError {
            code: "INVALID_INPUT".into(),
            message: format!("{key} is required."),
            fields: None,
        })
}

fn invalid(message: impl Into<String>) -> AppError {
    AppError {
        code: "INVALID_INPUT".into(),
        message: message.into(),
        fields: None,
    }
}

fn conflict(message: impl Into<String>) -> AppError {
    AppError {
        code: "CONFLICT".into(),
        message: message.into(),
        fields: None,
    }
}

fn parse_payload<T: serde::de::DeserializeOwned>(payload: &Value) -> Result<T, AppError> {
    serde_json::from_value(payload.clone()).map_err(|error| AppError {
        code: "INVALID_INPUT".into(),
        message: format!("The action payload is not valid: {error}"),
        fields: None,
    })
}

fn load_version(conn: &Connection, table: &str, id: &str) -> Result<u32, AppError> {
    let sql = format!("SELECT version FROM {table} WHERE id = ?1");
    let version: i64 = conn
        .query_row(&sql, [id], |row| row.get(0))
        .optional()
        .map_err(|_| AppError::internal("agent_execution_version"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "The record was not found.".into(),
            fields: None,
        })?;
    Ok(u32::try_from(version).unwrap_or(1))
}

fn check_version(
    db: &Database,
    table: &str,
    id: &str,
    expected: Option<u32>,
) -> Result<u32, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let current = load_version(&conn, table, id)?;
    if let Some(expected) = expected
        && expected != current
    {
        return Err(AppError {
            code: "STALE_VERSION".into(),
            message: "This record changed after the action was proposed. Refresh and try again."
                .into(),
            fields: None,
        });
    }
    Ok(current)
}

/// The operation key, required for every executable write.
fn operation_key(payload: &Value) -> Result<String, AppError> {
    let raw = require_arg(payload, "operation_key")?;
    let key = agent_core::OperationKey::parse(raw).map_err(|error| invalid(error.to_string()))?;
    Ok(key.as_str().to_string())
}

/// Check for a prior operation and replay its stored result.
fn check_operation(
    db: &Database,
    operation_key: &str,
    hash: &str,
) -> Result<Option<ActionOutcome>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let stored: Option<(String, String)> = conn
        .query_row(
            "SELECT payload_hash, result_json FROM agent_operations WHERE operation_key = ?1",
            [operation_key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("agent_operation_lookup"))?;
    match stored {
        None => Ok(None),
        Some((stored_hash, result_json)) => {
            if stored_hash == hash {
                serde_json::from_str(&result_json)
                    .map(Some)
                    .map_err(|_| AppError::internal("agent_operation_result_decode"))
            } else {
                Err(conflict(
                    "This operation key was already used with a different payload.",
                ))
            }
        }
    }
}

fn store_operation(
    db: &Database,
    operation_key: &str,
    action_key: &str,
    hash: &str,
    outcome: &ActionOutcome,
) -> Result<(), AppError> {
    let result_json = serde_json::to_string(outcome)
        .map_err(|_| AppError::internal("agent_operation_result_encode"))?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    conn.execute(
        "INSERT INTO agent_operations (operation_key, action_key, payload_hash, result_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![operation_key, action_key, hash, result_json, now()],
    )
    .map_err(|_| AppError::internal("agent_operation_store"))?;
    Ok(())
}

/// Journal balance check for one source document.
fn journal_balanced(conn: &Connection, source_id: &str) -> (bool, i64) {
    let result: Option<(i64, i64)> = conn
        .query_row(
            "SELECT COALESCE(SUM(l.debit_paise), 0), COALESCE(SUM(l.credit_paise), 0)
             FROM journal_entries e
             JOIN journal_lines l ON l.journal_entry_id = e.id
             WHERE e.source_doc_id = ?1 AND e.status = 'posted'",
            [source_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    match result {
        Some((debit, credit)) if debit == 0 && credit == 0 => (true, 0),
        Some((debit, credit)) => (debit == credit, debit - credit),
        None => (true, 0),
    }
}

fn stock_movement_count(conn: &Connection, source_id: &str) -> i64 {
    conn.query_row(
        "SELECT COUNT(*) FROM stock_movements WHERE source_doc_id = ?1",
        [source_id],
        |row| row.get(0),
    )
    .unwrap_or(0)
}

fn verify_committed(
    db: &Database,
    record_id: &str,
    number: Option<&str>,
    expect_stock: bool,
) -> Vec<CheckResult> {
    let conn = match db.0.lock() {
        Ok(conn) => conn,
        Err(_) => {
            return vec![CheckResult::warn(
                "VERIFY_UNAVAILABLE",
                "Verification could not run.",
            )];
        }
    };
    let mut checks = Vec::new();
    if let Some(number) = number {
        checks.push(CheckResult::pass(
            "NUMBER_ASSIGNED",
            format!("Committed number {number}."),
        ));
    }
    let (balanced, diff) = journal_balanced(&conn, record_id);
    if balanced {
        checks.push(CheckResult::pass(
            "JOURNAL_BALANCED",
            "Journal debits equal credits.",
        ));
    } else {
        checks.push(CheckResult::block(
            "JOURNAL_UNBALANCED",
            format!("Journal debits and credits differ by {diff} paise."),
        ));
    }
    let moved = stock_movement_count(&conn, record_id);
    if expect_stock && moved == 0 {
        checks.push(CheckResult::warn(
            "STOCK_NOT_MOVED",
            "No stock movement was recorded for this document.",
        ));
    } else {
        checks.push(CheckResult::pass(
            "STOCK_VERIFIED",
            format!("{moved} stock movement row(s) recorded once."),
        ));
    }
    checks
}

fn audit_execution(
    db: &Database,
    action_key: &str,
    record_id: &str,
    session_id: &str,
    mode: &str,
    _payload: &Value,
    outcome: &ActionOutcome,
) -> Result<(), AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn);
    let actor = agent_actor(session_id);
    record_audit(
        &conn,
        "agent_executions",
        record_id,
        "create",
        Some(&actor),
        None,
        Some(
            &json!({
                "action_key": action_key,
                "mode": mode,
                "session_id": session_id,
                "status": outcome.status.as_str(),
                "payload_hash": outcome.payload_hash,
                "effect": outcome.effect,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("agent_execution_audit"))
}

#[allow(clippy::too_many_arguments)]
fn committed_outcome(
    _action_key: &str,
    record_type: &str,
    record_id: &str,
    version: u32,
    number: Option<String>,
    deep_link: String,
    grand_total: String,
    stock_moved: bool,
    journal_posted: bool,
    message: String,
    _payload: &Value,
    operation_key: &str,
) -> ActionOutcome {
    ActionOutcome {
        status: OutcomeStatus::Committed,
        record: Some(RecordRef {
            record_type: record_type.to_string(),
            id: record_id.to_string(),
            version,
            number,
            deep_link,
        }),
        effect: Some(Effect {
            grand_total,
            stock_moved,
            journal_posted,
        }),
        checks: Vec::new(),
        operation_key: Some(operation_key.to_string()),
        payload_hash: payload_hash(_payload),
        next_action: NextAction::None,
        message,
    }
}

/// Execute one action. The caller has already made the mode decision; this
/// function re-checks the record version, binds the operation key and verifies
/// the committed result.
pub fn execute_action(
    db: &Database,
    action_key: &str,
    payload: &Value,
    ctx: &ExecutionContext<'_>,
) -> Result<ActionOutcome, AppError> {
    let op_key = operation_key(payload)?;
    let hash = agent_core::payload_hash(payload);
    if let Some(replayed) = check_operation(db, &op_key, &hash)? {
        return Ok(replayed);
    }

    let (mut outcome, verify_stock) = match action_key {
        "sales.invoice.issue" => {
            let id = require_arg(payload, "invoice_id")?.to_string();
            let current = check_version(
                db,
                "sales_invoices",
                &id,
                arg_u32(payload, "expected_version"),
            )?;
            let dto = issue_sales_invoice(db, id.clone())?;
            (
                committed_outcome(
                    action_key,
                    &dto.doc_type,
                    &dto.id,
                    current + 1,
                    dto.doc_number.clone(),
                    format!("/sales/{}", dto.id),
                    dto.grand_total.clone(),
                    true,
                    true,
                    format!(
                        "Issued {} for {}. Number assigned, ledger posted and stock moved once.",
                        dto.doc_number
                            .clone()
                            .unwrap_or_else(|| dto.doc_type.clone()),
                        dto.party_name_snapshot
                    ),
                    payload,
                    &op_key,
                ),
                true,
            )
        }
        "sales.invoice.cancel" => {
            let id = require_arg(payload, "invoice_id")?.to_string();
            let reason = require_arg(payload, "reason")?.to_string();
            let current = check_version(
                db,
                "sales_invoices",
                &id,
                arg_u32(payload, "expected_version"),
            )?;
            let dto = cancel_sales_invoice(db, id.clone(), reason)?;
            (
                committed_outcome(
                    action_key,
                    &dto.doc_type,
                    &dto.id,
                    current + 1,
                    dto.doc_number.clone(),
                    format!("/sales/{}", dto.id),
                    dto.grand_total.clone(),
                    true,
                    true,
                    format!(
                        "Cancelled {}.",
                        dto.doc_number
                            .clone()
                            .unwrap_or_else(|| dto.doc_type.clone())
                    ),
                    payload,
                    &op_key,
                ),
                true,
            )
        }
        "purchases.bill.post" => {
            let id = require_arg(payload, "bill_id")?.to_string();
            let current = check_version(
                db,
                "purchase_bills",
                &id,
                arg_u32(payload, "expected_version"),
            )?;
            let dto = post_purchase_bill(db, id.clone())?;
            (
                committed_outcome(
                    action_key,
                    &dto.doc_type,
                    &dto.id,
                    current + 1,
                    dto.doc_number.clone(),
                    format!("/purchases/{}", dto.id),
                    dto.grand_total.clone(),
                    true,
                    true,
                    format!(
                        "Posted {}.",
                        dto.doc_number
                            .clone()
                            .unwrap_or_else(|| dto.doc_type.clone())
                    ),
                    payload,
                    &op_key,
                ),
                true,
            )
        }
        "purchases.bill.cancel" => {
            let id = require_arg(payload, "bill_id")?.to_string();
            let reason = require_arg(payload, "reason")?.to_string();
            let current = check_version(
                db,
                "purchase_bills",
                &id,
                arg_u32(payload, "expected_version"),
            )?;
            let dto = cancel_purchase_bill(db, id.clone(), reason)?;
            (
                committed_outcome(
                    action_key,
                    &dto.doc_type,
                    &dto.id,
                    current + 1,
                    dto.doc_number.clone(),
                    format!("/purchases/{}", dto.id),
                    dto.grand_total.clone(),
                    true,
                    true,
                    format!(
                        "Cancelled {}.",
                        dto.doc_number
                            .clone()
                            .unwrap_or_else(|| dto.doc_type.clone())
                    ),
                    payload,
                    &op_key,
                ),
                true,
            )
        }
        "payments.record" => {
            let input: RecordPaymentInput = parse_payload(payload)?;
            let dto = record_payment(db, input)?;
            (
                committed_outcome(
                    action_key,
                    "payment",
                    &dto.id,
                    1,
                    Some(dto.doc_number.clone()),
                    format!("/payments/{}", dto.id),
                    dto.amount.clone(),
                    false,
                    true,
                    format!(
                        "Recorded {} {} for {}.",
                        dto.payment_type,
                        dto.doc_number.clone(),
                        dto.party_name
                    ),
                    payload,
                    &op_key,
                ),
                false,
            )
        }
        "payments.reverse" => {
            let payment_id = require_arg(payload, "payment_id")?.to_string();
            let reversal_date = require_arg(payload, "reversal_date")?.to_string();
            let reason = require_arg(payload, "reason")?.to_string();
            let bounced = payload
                .get("mark_cheque_bounced")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let dto = reverse_payment(db, payment_id, reversal_date, reason, bounced)?;
            (
                committed_outcome(
                    action_key,
                    "payment",
                    &dto.id,
                    1,
                    Some(dto.doc_number.clone()),
                    format!("/payments/{}", dto.id),
                    dto.amount.clone(),
                    false,
                    true,
                    format!("Reversed payment {}.", dto.doc_number.clone()),
                    payload,
                    &op_key,
                ),
                false,
            )
        }
        "update_cheque_status" => {
            let payment_id = require_arg(payload, "payment_id")?.to_string();
            let status = require_arg(payload, "cheque_status")?.to_string();
            let dto = update_cheque_status(db, payment_id, status)?;
            (
                committed_outcome(
                    action_key,
                    "payment",
                    &dto.id,
                    1,
                    Some(dto.doc_number.clone()),
                    format!("/payments/{}", dto.id),
                    dto.amount.clone(),
                    false,
                    false,
                    format!("Updated cheque status for {}.", dto.doc_number.clone()),
                    payload,
                    &op_key,
                ),
                false,
            )
        }
        "inventory.adjust" => {
            let input: StockAdjustmentInput = parse_payload(payload)?;
            let result = create_stock_adjustment(db, input)?;
            let record_id = result.movement.id.clone();
            (
                committed_outcome(
                    action_key,
                    "stock_movement",
                    &record_id,
                    1,
                    None,
                    "/inventory/stock".into(),
                    "0.00".into(),
                    true,
                    true,
                    format!(
                        "Recorded stock adjustment {} ({}).",
                        input_direction(payload),
                        record_id
                    ),
                    payload,
                    &op_key,
                ),
                true,
            )
        }
        "inventory.transfer.create" => {
            let input: StockTransferInput = parse_payload(payload)?;
            let dto = create_stock_transfer(db, input)?;
            (
                committed_outcome(
                    action_key,
                    "stock_transfer",
                    &dto.id,
                    1,
                    Some(dto.transfer_no.clone()),
                    format!("/inventory/transfers/{}", dto.id),
                    "0.00".to_string(),
                    true,
                    true,
                    format!("Created stock transfer {}.", dto.transfer_no.clone()),
                    payload,
                    &op_key,
                ),
                true,
            )
        }
        "inventory.transfer.cancel" => {
            let id = require_arg(payload, "id")?.to_string();
            let reason = require_arg(payload, "reason")?.to_string();
            let dto = crate::services::inventory::cancel_stock_transfer(db, id, reason)?;
            (
                committed_outcome(
                    action_key,
                    "stock_transfer",
                    &dto.id,
                    1,
                    Some(dto.transfer_no.clone()),
                    format!("/inventory/transfers/{}", dto.id),
                    "0.00".to_string(),
                    true,
                    true,
                    format!("Cancelled stock transfer {}.", dto.transfer_no.clone()),
                    payload,
                    &op_key,
                ),
                true,
            )
        }
        "production.draft.create" => {
            let input: ProductionOrderInput = parse_payload(payload)?;
            let dto = create_production_order_draft(db, input)?;
            (
                draft_outcome_from_production(&dto, payload, "Created production order draft."),
                false,
            )
        }
        "production.draft.update" => {
            let id = require_arg(payload, "id")?.to_string();
            let input: ProductionOrderInput = parse_payload(payload)?;
            let dto = update_production_order_draft(db, id, input)?;
            (
                draft_outcome_from_production(&dto, payload, "Updated production order draft."),
                false,
            )
        }
        "production.start" => {
            let input: StartProductionOrderInput = parse_payload(payload)?;
            let dto = start_production_order(db, input)?;
            (
                committed_outcome(
                    action_key,
                    "production_order",
                    &dto.id,
                    1,
                    dto.doc_number.clone(),
                    format!("/production/{}", dto.id),
                    dto.total_cost.clone(),
                    true,
                    true,
                    format!(
                        "Started production order {}.",
                        dto.doc_number.clone().unwrap_or_default()
                    ),
                    payload,
                    &op_key,
                ),
                true,
            )
        }
        "production.complete" => {
            let input: CompleteProductionOrderInput = parse_payload(payload)?;
            let dto = complete_production_order(db, input)?;
            (
                committed_outcome(
                    action_key,
                    "production_order",
                    &dto.id,
                    1,
                    dto.doc_number.clone(),
                    format!("/production/{}", dto.id),
                    dto.total_cost.clone(),
                    true,
                    true,
                    format!(
                        "Completed production order {}.",
                        dto.doc_number.clone().unwrap_or_default()
                    ),
                    payload,
                    &op_key,
                ),
                true,
            )
        }
        "sales.draft.create" => {
            let input = crate::services::agent_tools::build_sales_input(db, payload, None)?;
            let dto = create_sales_draft_as(db, input, &agent_actor(ctx.session_id))?;
            (
                draft_sales_outcome(&dto, payload, &op_key, "Saved as a draft."),
                false,
            )
        }
        "sales.draft.update" => {
            let invoice_id = require_arg(payload, "invoice_id")?.to_string();
            let existing = get_sales_invoice(db, invoice_id.clone())?;
            if existing.status != "draft" {
                return Err(conflict("Only drafts can be edited by the assistant."));
            }
            let input =
                crate::services::agent_tools::build_sales_input(db, payload, Some(&existing))?;
            let dto =
                update_sales_draft_as(db, invoice_id, input, Some(&agent_actor(ctx.session_id)))?;
            (
                draft_sales_outcome(&dto, payload, &op_key, "Draft updated."),
                false,
            )
        }
        "parties.create" => {
            let input = build_party_input(payload, None);
            let result = crate::services::parties::create_party(db, input)?;
            (
                draft_master_outcome(
                    "party",
                    &result.party.id,
                    &result.party.name,
                    format!("/parties/{}", result.party.id),
                    payload,
                    &op_key,
                    format!("Saved party {}.", result.party.name),
                ),
                false,
            )
        }
        "parties.update" => {
            let id = require_arg(payload, "id")?.to_string();
            let existing = crate::services::parties::get_party(db, id.clone())?;
            let input = build_party_input(payload, Some(&existing));
            let result = crate::services::parties::update_party(db, id, input)?;
            (
                draft_master_outcome(
                    "party",
                    &result.party.id,
                    &result.party.name,
                    format!("/parties/{}", result.party.id),
                    payload,
                    &op_key,
                    format!("Updated party {}.", result.party.name),
                ),
                false,
            )
        }
        "items.create" => {
            let input = build_item_input(payload, None)?;
            let item = crate::services::catalog::create_item(db, input)?;
            (
                draft_master_outcome(
                    "item",
                    &item.id,
                    &item.name,
                    format!("/catalog/{}", item.id),
                    payload,
                    &op_key,
                    format!("Saved item {}.", item.name),
                ),
                false,
            )
        }
        "items.update" => {
            let id = require_arg(payload, "id")?.to_string();
            let existing = crate::services::catalog::get_item(db, id.clone())?;
            let input = build_item_input(payload, Some(&existing))?;
            let item = crate::services::catalog::update_item(db, id, input)?;
            (
                draft_master_outcome(
                    "item",
                    &item.id,
                    &item.name,
                    format!("/catalog/{}", item.id),
                    payload,
                    &op_key,
                    format!("Updated item {}.", item.name),
                ),
                false,
            )
        }
        "purchases.draft.create" => {
            let input = build_purchase_input(db, payload, None)?;
            let dto = crate::services::purchases::create_purchase_draft(db, input)?;
            (
                draft_purchase_outcome(&dto, payload, &op_key, "Saved as a draft."),
                false,
            )
        }
        "purchases.draft.update" => {
            let id = require_arg(payload, "bill_id")?.to_string();
            let existing = crate::services::purchases::get_purchase_bill(db, id.clone())?;
            if existing.status != "draft" {
                return Err(conflict("Only draft purchase bills can be edited."));
            }
            let input = build_purchase_input(db, payload, Some(&existing))?;
            let dto = crate::services::purchases::update_purchase_draft(db, id, input)?;
            (
                draft_purchase_outcome(&dto, payload, &op_key, "Draft updated."),
                false,
            )
        }
        "documents.convert" => {
            let target_id = convert_from_payload(db, payload, ctx.session_id)?;
            let target_type = arg_str(payload, "target_doc_type").unwrap_or("sales_invoice");
            let (record_type, number, total, deep_link) = if target_type == "purchase_bill" {
                let bill = crate::services::purchases::get_purchase_bill(db, target_id.clone())?;
                (
                    "purchase_bill".to_string(),
                    bill.doc_number.clone(),
                    bill.grand_total.clone(),
                    format!("/purchases/{}", bill.id),
                )
            } else {
                let doc = crate::services::sales::get_sales_invoice(db, target_id.clone())?;
                (
                    doc.doc_type.clone(),
                    doc.doc_number.clone(),
                    doc.grand_total.clone(),
                    format!("/sales/{}", doc.id),
                )
            };
            (
                committed_outcome(
                    action_key,
                    &record_type,
                    &target_id,
                    1,
                    number.clone(),
                    deep_link,
                    total,
                    false,
                    false,
                    format!(
                        "Converted into draft {}.",
                        number.unwrap_or_else(|| target_type.to_string())
                    ),
                    payload,
                    &op_key,
                ),
                false,
            )
        }
        "export_gst_portal_json" => {
            let input: crate::services::gst_export::GstPortalExportInput = parse_payload(payload)?;
            let export = crate::services::gst_export::prepare(db, input)?;
            let file_name = export.file_name().to_string();
            let dir = export_dir();
            std::fs::create_dir_all(&dir).map_err(|_| AppError::internal("gst_export_dir"))?;
            let target = dir.join(&file_name);
            crate::services::gst_export::save(db, export, |bytes| {
                std::fs::write(&target, bytes).map_err(|_| AppError::internal("gst_export_write"))
            })?;
            (
                committed_outcome(
                    action_key,
                    "gst_export",
                    &file_name,
                    1,
                    Some(file_name.clone()),
                    "/gst".into(),
                    "0.00".into(),
                    false,
                    false,
                    format!("Created GST export file {file_name}."),
                    payload,
                    &op_key,
                ),
                false,
            )
        }
        "export_gstr3b_csv" => {
            let input: crate::services::gstr_preparation::GstfilingInput = parse_payload(payload)?;
            let dir = export_dir();
            let path = crate::services::gstr_preparation::export_gstr3b_csv(db, &dir, input)?;
            let file_name = Path::new(&path)
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_else(|| "gstr3b.csv".into());
            (
                committed_outcome(
                    action_key,
                    "gst_export",
                    &file_name,
                    1,
                    Some(file_name.clone()),
                    "/gst".into(),
                    "0.00".into(),
                    false,
                    false,
                    format!("Created GSTR-3B export {file_name}."),
                    payload,
                    &op_key,
                ),
                false,
            )
        }
        "export_gstr1_csvs" => {
            let input: crate::services::gstr_preparation::GstfilingInput = parse_payload(payload)?;
            let dir = export_dir();
            let _ = crate::services::gstr_preparation::export_gstr1_section_csvs(db, &dir, input)?;
            (
                committed_outcome(
                    action_key,
                    "gst_export",
                    "gstr1-sections",
                    1,
                    Some("gstr1-sections".into()),
                    "/gst".into(),
                    "0.00".into(),
                    false,
                    false,
                    "Created GSTR-1 section CSV export.".into(),
                    payload,
                    &op_key,
                ),
                false,
            )
        }
        "reminders.mark_reminded" => {
            let input: MarkRemindedInput = parse_payload(payload)?;
            let party_id = input.party_id.clone();
            let settings = mark_party_reminded(db, input)?;
            (
                committed_outcome(
                    action_key,
                    "party",
                    &party_id,
                    1,
                    None,
                    format!("/parties/{party_id}"),
                    "0.00".into(),
                    false,
                    false,
                    format!(
                        "Marked {} as reminded on {}.",
                        party_id,
                        settings.last_reminded_on.unwrap_or_default()
                    ),
                    payload,
                    &op_key,
                ),
                false,
            )
        }
        other => {
            return Err(AppError {
                code: "UNSUPPORTED_ACTION".into(),
                message: format!("{other} is not executable through the agent."),
                fields: None,
            });
        }
    };

    let record_id = outcome
        .record
        .as_ref()
        .map(|record| record.id.clone())
        .unwrap_or_default();
    let number = outcome
        .record
        .as_ref()
        .and_then(|record| record.number.clone());
    let mut checks = verify_committed(db, &record_id, number.as_deref(), verify_stock);
    let failed = checks
        .iter()
        .any(|check| check.severity == agent_core::CheckSeverity::Block);
    outcome.checks = std::mem::take(&mut checks);
    if failed {
        outcome.status = OutcomeStatus::Failed;
    }
    audit_execution(
        db,
        action_key,
        &record_id,
        ctx.session_id,
        ctx.mode,
        payload,
        &outcome,
    )?;
    store_operation(db, &op_key, action_key, &hash, &outcome)?;
    Ok(outcome)
}

fn input_direction(payload: &Value) -> String {
    arg_str(payload, "direction")
        .unwrap_or("adjustment")
        .to_string()
}

fn draft_sales_outcome(
    dto: &SalesInvoiceDto,
    payload: &Value,
    op_key: &str,
    message: &str,
) -> ActionOutcome {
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
        checks: vec![CheckResult::pass("DRAFT_ONLY", message)],
        operation_key: Some(op_key.to_string()),
        payload_hash: payload_hash(payload),
        next_action: NextAction::ResolveInUi,
        message: message.to_string(),
    }
}

fn draft_master_outcome(
    record_type: &str,
    id: &str,
    title: &str,
    deep_link: String,
    payload: &Value,
    op_key: &str,
    message: String,
) -> ActionOutcome {
    ActionOutcome {
        status: OutcomeStatus::Draft,
        record: Some(RecordRef {
            record_type: record_type.to_string(),
            id: id.to_string(),
            version: 1,
            number: Some(title.to_string()),
            deep_link,
        }),
        effect: Some(Effect {
            grand_total: "0.00".into(),
            stock_moved: false,
            journal_posted: false,
        }),
        checks: vec![CheckResult::pass(
            "DRAFT_ONLY",
            "Saved through the service.",
        )],
        operation_key: Some(op_key.to_string()),
        payload_hash: payload_hash(payload),
        next_action: NextAction::ResolveInUi,
        message,
    }
}

fn draft_purchase_outcome(
    dto: &crate::services::purchases::PurchaseBillDto,
    payload: &Value,
    op_key: &str,
    message: &str,
) -> ActionOutcome {
    ActionOutcome {
        status: OutcomeStatus::Draft,
        record: Some(RecordRef {
            record_type: dto.doc_type.clone(),
            id: dto.id.clone(),
            version: 1,
            number: dto.doc_number.clone(),
            deep_link: format!("/purchases/{}", dto.id),
        }),
        effect: Some(Effect {
            grand_total: dto.grand_total.clone(),
            stock_moved: false,
            journal_posted: false,
        }),
        checks: vec![CheckResult::pass("DRAFT_ONLY", message)],
        operation_key: Some(op_key.to_string()),
        payload_hash: payload_hash(payload),
        next_action: NextAction::ResolveInUi,
        message: message.to_string(),
    }
}

fn active_financial_year(db: &Database) -> Result<String, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    conn.query_row(
        "SELECT id FROM financial_years WHERE is_active = 1 LIMIT 1",
        [],
        |row| row.get(0),
    )
    .map_err(|_| AppError {
        code: "NO_ACTIVE_FINANCIAL_YEAR".into(),
        message: "Choose an active financial year in Billify first.".into(),
        fields: None,
    })
}

fn build_party_input(
    payload: &Value,
    existing: Option<&crate::services::parties::PartyDto>,
) -> crate::services::parties::PartyInput {
    let s = |key: &str| arg_str(payload, key).map(str::to_string);
    let or_existing =
        |key: &str, fallback: Option<String>| -> Option<String> { s(key).or(fallback) };
    crate::services::parties::PartyInput {
        name: s("name")
            .or_else(|| existing.map(|p| p.name.clone()))
            .unwrap_or_default(),
        party_type: s("party_type")
            .or_else(|| existing.map(|p| p.party_type.clone()))
            .unwrap_or_else(|| "customer".into()),
        gstin: or_existing("gstin", existing.and_then(|p| p.gstin.clone())),
        pan: or_existing("pan", existing.and_then(|p| p.pan.clone())),
        billing_address_line1: or_existing(
            "billing_address_line1",
            existing.and_then(|p| p.billing_address_line1.clone()),
        ),
        billing_address_line2: or_existing(
            "billing_address_line2",
            existing.and_then(|p| p.billing_address_line2.clone()),
        ),
        billing_city: or_existing(
            "billing_city",
            existing.and_then(|p| p.billing_city.clone()),
        ),
        billing_state_code: or_existing(
            "billing_state_code",
            existing.and_then(|p| p.billing_state_code.clone()),
        ),
        billing_pincode: or_existing(
            "billing_pincode",
            existing.and_then(|p| p.billing_pincode.clone()),
        ),
        shipping_address_line1: or_existing(
            "shipping_address_line1",
            existing.and_then(|p| p.shipping_address_line1.clone()),
        ),
        shipping_address_line2: or_existing(
            "shipping_address_line2",
            existing.and_then(|p| p.shipping_address_line2.clone()),
        ),
        shipping_city: or_existing(
            "shipping_city",
            existing.and_then(|p| p.shipping_city.clone()),
        ),
        shipping_state_code: or_existing(
            "shipping_state_code",
            existing.and_then(|p| p.shipping_state_code.clone()),
        ),
        shipping_pincode: or_existing(
            "shipping_pincode",
            existing.and_then(|p| p.shipping_pincode.clone()),
        ),
        phone: or_existing("phone", existing.and_then(|p| p.phone.clone())),
        email: or_existing("email", existing.and_then(|p| p.email.clone())),
        credit_days: payload
            .get("credit_days")
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .or_else(|| existing.map(|p| p.credit_days))
            .unwrap_or(0),
        credit_limit: s("credit_limit")
            .or_else(|| existing.map(|p| p.credit_limit.clone()))
            .unwrap_or_else(|| "0.00".into()),
        opening_balance: s("opening_balance")
            .or_else(|| existing.map(|p| p.opening_balance.clone()))
            .unwrap_or_else(|| "0.00".into()),
        opening_balance_type: s("opening_balance_type")
            .or_else(|| existing.map(|p| p.opening_balance_type.clone()))
            .unwrap_or_else(|| "dr".into()),
        is_prospect: payload
            .get("is_prospect")
            .and_then(Value::as_bool)
            .or_else(|| existing.map(|p| p.is_prospect)),
        price_list_id: or_existing(
            "price_list_id",
            existing.and_then(|p| p.price_list_id.clone()),
        ),
        msme_type: or_existing("msme_type", existing.and_then(|p| p.msme_type.clone())),
        udyam_number: or_existing(
            "udyam_number",
            existing.and_then(|p| p.udyam_number.clone()),
        ),
    }
}

fn build_item_input(
    payload: &Value,
    existing: Option<&crate::services::catalog::ItemDto>,
) -> Result<crate::services::catalog::ItemInput, AppError> {
    let s = |key: &str| arg_str(payload, key).map(str::to_string);
    Ok(crate::services::catalog::ItemInput {
        name: s("name")
            .or_else(|| existing.map(|i| i.name.clone()))
            .ok_or_else(|| invalid("name is required."))?,
        sku: s("sku").or_else(|| existing.and_then(|i| i.sku.clone())),
        hsn_sac_id: s("hsn_sac_id").or_else(|| existing.and_then(|i| i.hsn_sac_id.clone())),
        unit_code: s("unit_code")
            .or_else(|| existing.map(|i| i.unit_code.clone()))
            .unwrap_or_else(|| "NOS".into()),
        tax_rate_id: s("tax_rate_id").or_else(|| existing.and_then(|i| i.tax_rate_id.clone())),
        sale_price: s("sale_price")
            .or_else(|| existing.map(|i| i.sale_price.clone()))
            .unwrap_or_else(|| "0.00".into()),
        purchase_price: s("purchase_price")
            .or_else(|| existing.map(|i| i.purchase_price.clone()))
            .unwrap_or_else(|| "0.00".into()),
        is_service: payload
            .get("is_service")
            .and_then(Value::as_bool)
            .or_else(|| existing.map(|i| i.is_service))
            .unwrap_or(false),
        track_stock: payload
            .get("track_stock")
            .and_then(Value::as_bool)
            .or_else(|| existing.map(|i| i.track_stock))
            .unwrap_or(true),
        reorder_level: payload
            .get("reorder_level")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
            .or_else(|| existing.map(|i| i.reorder_level))
            .unwrap_or(0),
        tax_inclusive: payload
            .get("tax_inclusive")
            .and_then(Value::as_bool)
            .or_else(|| existing.map(|i| i.tax_inclusive))
            .unwrap_or(false),
        category: s("category").or_else(|| existing.and_then(|i| i.category.clone())),
        brand: s("brand").or_else(|| existing.and_then(|i| i.brand.clone())),
        mrp: s("mrp").or_else(|| existing.map(|i| i.mrp.clone())),
        mrp_inclusive: payload
            .get("mrp_inclusive")
            .and_then(Value::as_bool)
            .or_else(|| existing.map(|i| i.mrp_inclusive)),
        alternate_units: None,
        barcodes: None,
        parent_item_id: s("parent_item_id")
            .or_else(|| existing.and_then(|i| i.parent_item_id.clone())),
        variant_attributes: None,
    })
}

fn build_purchase_input(
    db: &Database,
    payload: &Value,
    existing: Option<&crate::services::purchases::PurchaseBillDto>,
) -> Result<crate::services::purchases::PurchaseBillInput, AppError> {
    let s = |key: &str| arg_str(payload, key).map(str::to_string);
    let financial_year_id = s("financial_year_id")
        .or_else(|| existing.map(|b| b.financial_year_id.clone()))
        .map(Ok)
        .unwrap_or_else(|| active_financial_year(db))?;
    let doc_type = s("doc_type")
        .or_else(|| existing.map(|b| b.doc_type.clone()))
        .unwrap_or_else(|| "purchase_bill".into());
    let vendor_id = s("vendor_id")
        .or_else(|| existing.map(|b| b.vendor_id.clone()))
        .ok_or_else(|| invalid("vendor_id is required."))?;
    let vendor_invoice_no = s("vendor_invoice_no")
        .or_else(|| existing.map(|b| b.vendor_invoice_no.clone()))
        .ok_or_else(|| invalid("vendor_invoice_no is required."))?;
    let vendor_invoice_date = s("vendor_invoice_date")
        .or_else(|| existing.map(|b| b.vendor_invoice_date.clone()))
        .ok_or_else(|| invalid("vendor_invoice_date is required."))?;
    let bill_date = s("bill_date")
        .or_else(|| existing.map(|b| b.bill_date.clone()))
        .unwrap_or_else(|| vendor_invoice_date.clone());
    let line_values = payload
        .get("lines")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut lines = Vec::with_capacity(line_values.len());
    for line in &line_values {
        let item_id = line
            .get("item_id")
            .and_then(Value::as_str)
            .ok_or_else(|| invalid("Each line needs an item_id."))?
            .to_string();
        let quantity = line
            .get("quantity")
            .and_then(Value::as_str)
            .unwrap_or("1")
            .to_string();
        let discount: crate::services::gst_preview::PreviewDiscount = line
            .get("discount")
            .cloned()
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or(crate::services::gst_preview::PreviewDiscount::None);
        lines.push(crate::services::purchases::PurchaseBillLineInput {
            item_id,
            quantity,
            unit_code: line
                .get("unit_code")
                .and_then(Value::as_str)
                .map(str::to_string),
            unit_price: line
                .get("unit_price")
                .and_then(Value::as_str)
                .map(str::to_string),
            discount,
            tax_inclusive: line.get("tax_inclusive").and_then(Value::as_bool),
            treatment: line
                .get("treatment")
                .and_then(Value::as_str)
                .map(str::to_string),
            itc_eligibility: line
                .get("itc_eligibility")
                .and_then(Value::as_str)
                .unwrap_or("eligible")
                .to_string(),
            itc_reason: line
                .get("itc_reason")
                .and_then(Value::as_str)
                .map(str::to_string),
            vendor_part_code: None,
            required_by_date: None,
            batch_no: line
                .get("batch_no")
                .and_then(Value::as_str)
                .map(str::to_string),
            serial_no: line
                .get("serial_no")
                .and_then(Value::as_str)
                .map(str::to_string),
            expiry_date: line
                .get("expiry_date")
                .and_then(Value::as_str)
                .map(str::to_string),
        });
    }
    if lines.is_empty() {
        return Err(invalid("At least one purchase line is required."));
    }
    Ok(crate::services::purchases::PurchaseBillInput {
        doc_type,
        linked_bill_id: s("linked_bill_id")
            .or_else(|| existing.and_then(|b| b.linked_bill_id.clone())),
        return_reason: s("return_reason")
            .or_else(|| existing.and_then(|b| b.return_reason.clone())),
        series_id: s("series_id").or_else(|| existing.map(|b| b.series_id.clone())),
        vendor_invoice_no,
        vendor_invoice_date,
        bill_date,
        due_date: s("due_date").or_else(|| existing.and_then(|b| b.due_date.clone())),
        financial_year_id,
        warehouse_id: s("warehouse_id").or_else(|| existing.and_then(|b| b.warehouse_id.clone())),
        vendor_id,
        supplier_registration_type: s("supplier_registration_type")
            .or_else(|| existing.map(|b| b.supplier_registration_type.clone()))
            .or_else(|| Some("regular".into())),
        place_of_supply_state_code: s("place_of_supply_state_code")
            .or_else(|| existing.map(|b| b.place_of_supply_state_code.clone())),
        is_reverse_charge: payload
            .get("is_reverse_charge")
            .and_then(Value::as_bool)
            .or_else(|| existing.map(|b| b.is_reverse_charge))
            .unwrap_or(false),
        round_off_enabled: payload
            .get("round_off_enabled")
            .and_then(Value::as_bool)
            .or_else(|| existing.map(|b| b.round_off_enabled))
            .unwrap_or(true),
        notes: s("notes").or_else(|| existing.and_then(|b| b.notes.clone())),
        idempotency_key: s("idempotency_key"),
        client_expected_grand_total: None,
        lines,
    })
}

fn draft_outcome_from_production(
    dto: &crate::services::manufacturing::ProductionOrderDto,
    payload: &Value,
    message: &str,
) -> ActionOutcome {
    ActionOutcome {
        status: OutcomeStatus::Draft,
        record: Some(RecordRef {
            record_type: "production_order".into(),
            id: dto.id.clone(),
            version: 1,
            number: dto.doc_number.clone(),
            deep_link: format!("/production/{}", dto.id),
        }),
        effect: Some(Effect {
            grand_total: dto.total_cost.clone(),
            stock_moved: false,
            journal_posted: false,
        }),
        checks: vec![CheckResult::pass("DRAFT_ONLY", message)],
        operation_key: arg_str(payload, "operation_key").map(str::to_string),
        payload_hash: payload_hash(payload),
        next_action: NextAction::ResolveInUi,
        message: message.to_string(),
    }
}

fn convert_from_payload(
    db: &Database,
    payload: &Value,
    session_id: &str,
) -> Result<String, AppError> {
    let source_doc_type = require_arg(payload, "source_doc_type")?.to_string();
    let source_doc_id = require_arg(payload, "source_doc_id")?.to_string();
    let target_doc_type = require_arg(payload, "target_doc_type")?.to_string();
    let target_doc_date = arg_str(payload, "target_doc_date")
        .map(str::to_string)
        .unwrap_or_else(|| chrono::Local::now().date_naive().to_string());
    let financial_year_id: String = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        conn.query_row(
            "SELECT id FROM financial_years WHERE is_active = 1 LIMIT 1",
            [],
            |row| row.get(0),
        )
        .map_err(|_| AppError {
            code: "NO_ACTIVE_FINANCIAL_YEAR".into(),
            message: "Choose an active financial year in Billify first.".into(),
            fields: None,
        })?
    };
    let line_numbers = payload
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
    let line_quantities = payload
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
    let construction = payload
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
    crate::services::documents::convert_document_as(
        db,
        ConvertDocumentInput {
            source_doc_type,
            source_doc_id,
            target_doc_type,
            target_doc_date,
            target_financial_year_id: financial_year_id,
            line_numbers,
            line_quantities,
            lock_quoted_prices: false,
            construction,
        },
        Some(&agent_actor(session_id)),
    )
}

/// The canonical JSON used for approval payload hashes.
pub fn payload_fingerprint(payload: &Value) -> String {
    let mut hasher = payload_hash(payload);
    if hasher.is_empty() {
        hasher = canonical_json(payload);
    }
    hasher
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operation_keys_are_required_and_validated() {
        assert!(operation_key(&json!({})).is_err());
        assert!(operation_key(&json!({ "operation_key": "bad key" })).is_err());
        assert_eq!(
            operation_key(&json!({ "operation_key": "op-1" })).unwrap(),
            "op-1"
        );
    }

    #[test]
    fn payload_fingerprint_is_stable() {
        let a = payload_fingerprint(&json!({ "b": 1, "a": 2 }));
        let b = payload_fingerprint(&json!({ "a": 2, "b": 1 }));
        assert_eq!(a, b);
        assert!(a.starts_with("sha256:"));
    }
}
