// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Inventory & append-only stock movement ledger service.
//!
//! - All stock changes (opening stock, sales, credit/debit notes, purchases,
//!   purchase returns, manual adjustments, cancellations) flow through
//!   `record_stock_movement_tx` inside the caller's SQLite transaction.
//! - Valuation uses weighted average cost (WAC) with integer paise & thousandths
//!   (pure math in `billing_core::stock`).
//! - Negative stock policy (`block` | `warn` | `allow`) is enforced per business profile.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};
use billing_core::{
    ledger::validate_iso_date,
    money_string, parse_money,
    stock::{
        NegativeStockPolicy, StockDirection, check_negative_stock, parse_quantity_thousandths,
        quantity_string, reverse_weighted_average_cost, stock_valuation_paise,
        weighted_average_cost,
    },
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params, types::Value};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Type)]
pub struct WarehouseDto {
    pub id: String,
    pub name: String,
    pub code: String,
    pub address: Option<String>,
    /// GSTIN of the godown when it belongs to a different registration.
    pub gstin: Option<String>,
    /// `block` | `warn` | `allow`; NULL inherits the business profile.
    pub negative_stock_policy: Option<String>,
    pub is_default: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct WarehouseInput {
    pub name: String,
    pub code: String,
    pub address: Option<String>,
    pub gstin: Option<String>,
    /// `block` | `warn` | `allow`; empty/None inherits the business policy.
    pub negative_stock_policy: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct StockTransferLineInput {
    pub item_id: String,
    pub quantity: String,
    /// Optional alternate unit; the base unit when omitted.
    pub unit_code: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct StockTransferInput {
    pub transfer_date: String,
    pub financial_year_id: String,
    pub from_warehouse_id: String,
    pub to_warehouse_id: String,
    pub notes: Option<String>,
    pub lines: Vec<StockTransferLineInput>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StockTransferLineDto {
    pub id: String,
    pub line_no: u32,
    pub item_id: String,
    pub item_name_snapshot: String,
    pub unit_code_snapshot: String,
    pub quantity: String,
    /// Quantity expressed in the item base unit, in thousandths.
    pub base_quantity_thousandths: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StockTransferDto {
    pub id: String,
    pub transfer_no: String,
    pub transfer_date: String,
    pub financial_year_id: String,
    pub from_warehouse_id: String,
    pub from_warehouse_name: String,
    pub to_warehouse_id: String,
    pub to_warehouse_name: String,
    pub status: String,
    pub notes: Option<String>,
    pub cancel_reason: Option<String>,
    pub cancelled_at: Option<String>,
    pub created_at: String,
    pub lines: Vec<StockTransferLineDto>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StockTransferSummaryDto {
    pub id: String,
    pub transfer_no: String,
    pub transfer_date: String,
    pub from_warehouse_name: String,
    pub to_warehouse_name: String,
    pub status: String,
    pub line_count: u32,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListStockTransfersInput {
    pub financial_year_id: Option<String>,
    pub warehouse_id: Option<String>,
    pub status: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ListStockTransfersResult {
    pub transfers: Vec<StockTransferSummaryDto>,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StockSummaryItemDto {
    pub item_id: String,
    pub item_name: String,
    pub sku: Option<String>,
    pub hsn_sac_code: Option<String>,
    pub unit_code: String,
    pub warehouse_id: String,
    pub warehouse_name: String,
    pub track_stock: bool,
    pub track_batch: bool,
    pub track_serial: bool,
    pub has_expiry: bool,
    pub reorder_level: u32,
    pub current_stock: String,
    pub wac_cost: String,
    pub stock_value: String,
    pub is_low_stock: bool,
    pub last_movement_date: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListStockSummaryInput {
    pub search: Option<String>,
    pub warehouse_id: Option<String>,
    pub low_stock_only: Option<bool>,
    pub include_untracked: Option<bool>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ListStockSummaryResult {
    pub items: Vec<StockSummaryItemDto>,
    pub total: u32,
    pub total_stock_value: String,
    pub low_stock_count: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StockMovementDto {
    pub id: String,
    pub item_id: String,
    pub item_name: String,
    pub unit_code: String,
    pub warehouse_id: String,
    pub warehouse_name: String,
    pub movement_date: String,
    pub direction: String,
    pub quantity: String,
    pub source_doc_type: String,
    pub source_doc_id: Option<String>,
    pub source_doc_number: Option<String>,
    pub source_line_id: Option<String>,
    pub unit_cost: String,
    pub running_stock: String,
    pub running_wac: String,
    pub reason: Option<String>,
    pub batch_no: Option<String>,
    pub serial_no: Option<String>,
    pub expiry_date: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ItemStockLedgerInput {
    pub item_id: String,
    pub warehouse_id: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ItemStockLedgerResult {
    pub item: StockSummaryItemDto,
    pub movements: Vec<StockMovementDto>,
    pub total: u32,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct StockAdjustmentInput {
    pub item_id: String,
    pub warehouse_id: Option<String>,
    pub movement_date: String,
    /// `"in"` | `"out"`
    pub direction: String,
    pub quantity: String,
    /// Optional unit cost for `"in"` adjustment; defaults to current WAC or catalog purchase price.
    pub unit_cost: Option<String>,
    pub reason: String,
    pub batch_no: Option<String>,
    pub serial_no: Option<String>,
    pub expiry_date: Option<String>,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct OpeningStockInput {
    pub item_id: String,
    pub warehouse_id: Option<String>,
    pub as_of_date: String,
    pub quantity: String,
    /// Optional unit cost; defaults to catalog purchase price.
    pub unit_cost: Option<String>,
    pub notes: Option<String>,
    pub batch_no: Option<String>,
    pub serial_no: Option<String>,
    pub expiry_date: Option<String>,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StockMutationResult {
    pub movement: StockMovementDto,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct NegativeStockPolicyDto {
    pub policy: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct UpdateItemTrackingFlagsInput {
    pub item_id: String,
    pub track_batch: bool,
    pub track_serial: bool,
    pub has_expiry: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutwardCostMode {
    /// Ordinary outward dispatch (sales invoice, debit note, outward adjustment): leaves WAC unchanged.
    IssueAtCurrentWac,
    /// Reversal of an inward purchase receipt (purchase bill cancel, purchase return): unwinds WAC.
    ReverseReceipt,
}

#[derive(Debug, Clone)]
pub struct RecordStockMovementParams<'a> {
    pub item_id: &'a str,
    pub warehouse_id: Option<&'a str>,
    pub movement_date: &'a str,
    pub direction: StockDirection,
    pub quantity_thousandths: i64,
    pub source_doc_type: &'a str,
    pub source_doc_id: Option<&'a str>,
    pub source_line_id: Option<&'a str>,
    /// Provided for inward receipts or purchase reversals; ignored for `IssueAtCurrentWac`.
    pub unit_cost_paise: i64,
    pub outward_cost_mode: OutwardCostMode,
    pub reason: Option<&'a str>,
    pub batch_no: Option<&'a str>,
    pub serial_no: Option<&'a str>,
    pub expiry_date: Option<&'a str>,
    pub idempotency_key: Option<&'a str>,
    pub device_id: &'a str,
    pub now: &'a str,
}

#[derive(Debug, Clone)]
pub struct StockMovementRecorded {
    pub movement_id: String,
    pub unit_cost_paise: i64,
    pub running_stock_thousandths: i64,
    pub running_wac_paise: i64,
    pub warning: Option<String>,
}

#[derive(Debug, Clone)]
pub enum SalesStockEvent {
    Issued {
        invoice_id: String,
        doc_type: String,
        doc_date: String,
        device_id: String,
        now: String,
    },
    Cancelled {
        invoice_id: String,
        doc_type: String,
        doc_date: String,
        reason: String,
        device_id: String,
        now: String,
    },
}

#[derive(Debug, Clone)]
pub enum PurchaseStockEvent {
    BillPosted {
        bill_id: String,
        doc_type: String,
        bill_date: String,
        device_id: String,
        now: String,
    },
    BillCancelled {
        bill_id: String,
        doc_type: String,
        bill_date: String,
        reason: String,
        device_id: String,
        now: String,
    },
}

fn field_err(field: &str, msg: &str) -> AppError {
    let mut fields = BTreeMap::new();
    fields.insert(field.into(), msg.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: msg.into(),
        fields: Some(fields),
    }
}

fn opt_trimmed(v: Option<String>) -> Option<String> {
    v.and_then(|s| {
        let t = s.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_owned())
        }
    })
}

fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn load_device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

fn resolve_warehouse(
    conn: &Connection,
    warehouse_id: Option<&str>,
) -> Result<(String, String), AppError> {
    if let Some(wid) = warehouse_id {
        let clean = wid.trim();
        let row: Option<(String, String)> = conn
            .query_row(
                "SELECT id, name FROM warehouses WHERE id = ?1 AND is_active = 1",
                [clean],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("lookup_warehouse"))?;
        return row.ok_or_else(|| field_err("warehouse_id", "Active warehouse not found."));
    }

    let default_wh: Option<(String, String)> = conn
        .query_row(
            "SELECT id, name FROM warehouses WHERE is_default = 1 AND is_active = 1 LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("default_warehouse"))?;
    default_wh.ok_or_else(|| AppError::internal("no_default_warehouse"))
}

/// Public wrapper so document workflow code can resolve the default warehouse.
pub(crate) fn resolve_warehouse_pub(
    conn: &Connection,
    warehouse_id: Option<&str>,
) -> Result<(String, String), AppError> {
    resolve_warehouse(conn, warehouse_id)
}

/// Resolves a document's godown from its header column, falling back to the
/// default godown when the document predates the godown selector or left it
/// blank. Returns the godown id and, when the document row exists, its stored id.
pub(crate) fn resolve_warehouse_for_document(
    conn: &Connection,
    table: &str,
    document_id: &str,
) -> Result<(String, String), AppError> {
    let sql = format!("SELECT warehouse_id FROM {table} WHERE id = ?1");
    let stored: Option<Option<String>> = conn
        .query_row(&sql, [document_id], |r| r.get(0))
        .optional()
        .map_err(|_| AppError::internal("document_warehouse"))?;
    let chosen = stored.flatten();
    resolve_warehouse(conn, chosen.as_deref())
}

/// Resolves the policy for one godown, falling back to the business profile.
pub(crate) fn load_negative_stock_policy_for(
    conn: &Connection,
    warehouse_id: &str,
) -> Result<NegativeStockPolicy, AppError> {
    let override_policy: Option<Option<String>> = conn
        .query_row(
            "SELECT negative_stock_policy FROM warehouses WHERE id = ?1",
            [warehouse_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("load_godown_neg_stock_policy"))?;
    if let Some(Some(raw)) = override_policy
        && let Some(policy) = NegativeStockPolicy::from_str_policy(&raw)
    {
        return Ok(policy);
    }
    load_negative_stock_policy(conn)
}

pub fn load_negative_stock_policy(conn: &Connection) -> Result<NegativeStockPolicy, AppError> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT negative_stock_policy FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("load_neg_stock_policy"))?;
    Ok(raw
        .as_deref()
        .and_then(NegativeStockPolicy::from_str_policy)
        .unwrap_or(NegativeStockPolicy::Warn))
}

fn load_current_stock_and_wac(
    conn: &Connection,
    item_id: &str,
    warehouse_id: &str,
) -> Result<(i64, i64), AppError> {
    let current_stock: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(
                CASE WHEN direction = 'in' THEN quantity_thousandths ELSE -quantity_thousandths END
            ), 0)
            FROM stock_movements
            WHERE item_id = ?1 AND warehouse_id = ?2",
            params![item_id, warehouse_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("sum_stock_movements"))?;

    let current_wac: i64 = conn
        .query_row(
            "SELECT running_wac_paise FROM stock_movements
             WHERE item_id = ?1 AND warehouse_id = ?2
             ORDER BY rowid DESC LIMIT 1",
            params![item_id, warehouse_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("latest_wac"))?
        .unwrap_or(0);

    Ok((current_stock, current_wac))
}

/// Query current stock on hand (integer thousandths) for an item in the active default warehouse
/// inside a caller-provided SQLite transaction/connection.
pub fn get_stock_on_hand(tx: &Connection, item_id: &str) -> Result<i64, AppError> {
    let (wh_id, _) = resolve_warehouse(tx, None)?;
    let (stock_thou, _) = load_current_stock_and_wac(tx, item_id.trim(), &wh_id)?;
    Ok(stock_thou)
}

/// Stock on hand in a specific godown. `warehouse_id = None` keeps the default.
pub(crate) fn get_stock_on_hand_in(
    conn: &Connection,
    item_id: &str,
    warehouse_id: Option<&str>,
) -> Result<i64, AppError> {
    let (wh_id, _) = resolve_warehouse(conn, warehouse_id)?;
    let (stock_thou, _) = load_current_stock_and_wac(conn, item_id.trim(), &wh_id)?;
    Ok(stock_thou)
}

/// Weighted average cost per base unit in a specific godown.
pub(crate) fn get_current_wac_in(
    conn: &Connection,
    item_id: &str,
    warehouse_id: Option<&str>,
) -> Result<i64, AppError> {
    let (wh_id, _) = resolve_warehouse(conn, warehouse_id)?;
    let (_, wac_paise) = load_current_stock_and_wac(conn, item_id.trim(), &wh_id)?;
    Ok(wac_paise)
}

/// Query current weighted average cost (integer paise per unit) for an item in the active default
/// warehouse inside a caller-provided SQLite transaction/connection.
pub fn get_current_wac(tx: &Connection, item_id: &str) -> Result<i64, AppError> {
    let (wh_id, _) = resolve_warehouse(tx, None)?;
    let (_, wac_paise) = load_current_stock_and_wac(tx, item_id.trim(), &wh_id)?;
    Ok(wac_paise)
}

fn check_movement_date_not_locked(tx: &Connection, movement_date: &str) -> Result<(), AppError> {
    let in_locked_fy: bool = tx
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM financial_years
                WHERE is_locked = 1 AND ?1 >= start_date AND ?1 <= end_date
             )",
            [movement_date],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("check_stock_fy_lock"))?;
    if in_locked_fy {
        return Err(AppError {
            code: "FY_LOCKED".into(),
            message: "This financial year is locked and cannot accept stock movements.".into(),
            fields: None,
        });
    }
    Ok(())
}

/// Core transactional ledger append routine. Must execute inside an active transaction.
pub fn record_stock_movement_tx(
    tx: &Connection,
    params: RecordStockMovementParams<'_>,
) -> Result<StockMovementRecorded, AppError> {
    if params.quantity_thousandths <= 0 {
        return Err(field_err("quantity", "Quantity must be greater than zero."));
    }
    validate_iso_date(params.movement_date)
        .map_err(|_| field_err("movement_date", "Enter date in YYYY-MM-DD format."))?;
    if let Some(exp) = params.expiry_date {
        validate_iso_date(exp)
            .map_err(|_| field_err("expiry_date", "Enter expiry date in YYYY-MM-DD format."))?;
    }
    check_movement_date_not_locked(tx, params.movement_date)?;

    if let Some(idem) = params.idempotency_key {
        let existing: Option<(String, i64, i64, i64)> = tx
            .query_row(
                "SELECT id, unit_cost_paise, running_stock_thousandths, running_wac_paise
                 FROM stock_movements WHERE idempotency_key = ?1",
                [idem],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("stock_idempotency"))?;
        if let Some((id, unit_cost_paise, stock, wac)) = existing {
            return Ok(StockMovementRecorded {
                movement_id: id,
                unit_cost_paise,
                running_stock_thousandths: stock,
                running_wac_paise: wac,
                warning: None,
            });
        }
    }

    let item_meta: Option<(String, String, i64, i64)> = tx
        .query_row(
            "SELECT name, unit_code, is_service, track_stock FROM items WHERE id = ?1",
            [params.item_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("stock_item_lookup"))?;
    let (item_name, unit_code, is_service, track_stock) =
        item_meta.ok_or_else(|| field_err("item_id", "Item not found."))?;
    if is_service != 0 || track_stock == 0 {
        return Err(field_err(
            "item_id",
            "Stock movements apply only to stock-tracked goods.",
        ));
    }

    let (warehouse_id, _wh_name) = resolve_warehouse(tx, params.warehouse_id)?;
    let (current_stock, current_wac) =
        load_current_stock_and_wac(tx, params.item_id, &warehouse_id)?;
    let policy = load_negative_stock_policy_for(tx, &warehouse_id)?;

    let (effective_unit_cost, new_stock, new_wac, warning) = match params.direction {
        StockDirection::In => {
            let cost = params.unit_cost_paise.max(0);
            let next_stock = current_stock
                .checked_add(params.quantity_thousandths)
                .ok_or_else(|| AppError::internal("stock_overflow"))?;
            let next_wac = weighted_average_cost(
                current_stock,
                current_wac,
                params.quantity_thousandths,
                cost,
            )
            .unwrap_or(0);
            (cost, next_stock, next_wac, None)
        }
        StockDirection::Out => {
            let chk = check_negative_stock(current_stock, params.quantity_thousandths, policy)
                .map_err(|_| AppError {
                    code: "INSUFFICIENT_STOCK".into(),
                    message: format!(
                        "Insufficient stock for {item_name}: available {} {unit_code}, requested {} {unit_code}.",
                        quantity_string(current_stock),
                        quantity_string(params.quantity_thousandths),
                    ),
                    fields: None,
                })?;

            let warn_msg = if chk.warning {
                Some(format!(
                    "Negative stock warning for {item_name}: resulting stock is {} {unit_code}.",
                    quantity_string(chk.resulting_stock_thou)
                ))
            } else {
                None
            };

            let (cost, next_wac) = match params.outward_cost_mode {
                OutwardCostMode::IssueAtCurrentWac => {
                    let w = if chk.resulting_stock_thou > 0 {
                        current_wac
                    } else {
                        0
                    };
                    (current_wac.max(0), w)
                }
                OutwardCostMode::ReverseReceipt => {
                    let rev_cost = params.unit_cost_paise.max(0);
                    let w = reverse_weighted_average_cost(
                        current_stock,
                        current_wac,
                        params.quantity_thousandths,
                        rev_cost,
                    )
                    .unwrap_or(0);
                    (rev_cost, w)
                }
            };

            (cost, chk.resulting_stock_thou, next_wac, warn_msg)
        }
    };

    let movement_id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO stock_movements (
            id, item_id, warehouse_id, movement_date, direction, quantity_thousandths,
            source_doc_type, source_doc_id, source_line_id,
            unit_cost_paise, running_stock_thousandths, running_wac_paise,
            reason, batch_no, serial_no, expiry_date, idempotency_key, device_id, created_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
        params![
            movement_id,
            params.item_id,
            warehouse_id,
            params.movement_date,
            params.direction.as_str(),
            params.quantity_thousandths,
            params.source_doc_type,
            params.source_doc_id,
            params.source_line_id,
            effective_unit_cost,
            new_stock,
            new_wac,
            params.reason,
            params.batch_no,
            params.serial_no,
            params.expiry_date,
            params.idempotency_key,
            params.device_id,
            params.now,
        ],
    )
    .map_err(|_| AppError::internal("insert_stock_movement"))?;

    record_audit(
        tx,
        "stock_movements",
        &movement_id,
        "create",
        Some(params.device_id),
        None,
        Some(
            &serde_json::json!({
                "item_id": params.item_id,
                "warehouse_id": warehouse_id,
                "movement_date": params.movement_date,
                "direction": params.direction.as_str(),
                "quantity_thousandths": params.quantity_thousandths,
                "source_doc_type": params.source_doc_type,
                "source_doc_id": params.source_doc_id,
                "unit_cost_paise": effective_unit_cost,
                "running_stock_thousandths": new_stock,
                "running_wac_paise": new_wac,
                "reason": params.reason,
            })
            .to_string(),
        ),
        params.device_id,
    )
    .map_err(|_| AppError::internal("audit_stock_movement"))?;

    Ok(StockMovementRecorded {
        movement_id,
        unit_cost_paise: effective_unit_cost,
        running_stock_thousandths: new_stock,
        running_wac_paise: new_wac,
        warning,
    })
}

/// Post one or more stock movements atomically inside a caller-provided SQLite transaction.
/// Delegates each entry to `record_stock_movement_tx` (FY lock, `negative_stock_policy`,
/// WAC valuation, and `audit_log`).
pub fn post_stock_movements(
    tx: &Connection,
    movements: &[RecordStockMovementParams<'_>],
) -> Result<Vec<StockMovementRecorded>, AppError> {
    let mut results = Vec::with_capacity(movements.len());
    for movement in movements {
        results.push(record_stock_movement_tx(tx, movement.clone())?);
    }
    Ok(results)
}

/// Transactional hook invoked inside `sales.rs` when issuing or cancelling sales documents.
pub fn apply_sales_stock_hook(
    tx: &Connection,
    event: &SalesStockEvent,
) -> Result<Vec<String>, AppError> {
    let mut warnings = Vec::new();
    match event {
        SalesStockEvent::Issued {
            invoice_id,
            doc_type,
            doc_date,
            device_id,
            now,
        } => {
            let mut stmt = tx
                .prepare(
                    "SELECT l.id, l.item_id, l.quantity_str, l.is_service_snapshot,
                            i.track_stock, i.purchase_price_paise,
                            l.base_quantity_thousandths, l.unit_conversion_ratio_thousandths
                     FROM sales_invoice_lines l
                     JOIN items i ON i.id = l.item_id
                     WHERE l.invoice_id = ?1
                     ORDER BY l.line_no",
                )
                .map_err(|_| AppError::internal("sales_stock_lines"))?;

            type SalesLineTuple = (String, String, String, i64, i64, i64, i64, i64);
            let lines: Vec<SalesLineTuple> = stmt
                .query_map([invoice_id], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                })
                .map_err(|_| AppError::internal("sales_stock_lines_map"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| AppError::internal("sales_stock_lines_collect"))?;

            for (
                line_id,
                item_id,
                qty_str,
                is_service,
                track_stock,
                purchase_price_paise,
                base_qty_thousandths,
                ratio_thousandths,
            ) in lines
            {
                if is_service != 0 || track_stock == 0 {
                    continue;
                }
                // Stock is held in the item's base unit. Issued lines store the
                // exact base quantity; legacy rows fall back to quantity × ratio.
                let qty_thou = if base_qty_thousandths > 0 {
                    base_qty_thousandths
                } else {
                    let qty = parse_quantity_thousandths(&qty_str)
                        .map_err(|_| AppError::internal("sales_line_qty_parse"))?;
                    let ratio = if ratio_thousandths > 0 {
                        ratio_thousandths
                    } else {
                        1000
                    };
                    (i128::from(qty) * i128::from(ratio) / 1000) as i64
                };

                let direction = if doc_type == "credit_note" {
                    StockDirection::In
                } else {
                    StockDirection::Out
                };

                let (wh_id, _) = resolve_warehouse_for_document(tx, "sales_invoices", invoice_id)?;
                let (_, current_wac) = load_current_stock_and_wac(tx, &item_id, &wh_id)?;
                let inward_cost = if current_wac > 0 {
                    current_wac
                } else {
                    purchase_price_paise
                };

                let res = record_stock_movement_tx(
                    tx,
                    RecordStockMovementParams {
                        item_id: &item_id,
                        warehouse_id: Some(&wh_id),
                        movement_date: doc_date,
                        direction,
                        quantity_thousandths: qty_thou,
                        source_doc_type: doc_type,
                        source_doc_id: Some(invoice_id),
                        source_line_id: Some(&line_id),
                        unit_cost_paise: inward_cost,
                        outward_cost_mode: OutwardCostMode::IssueAtCurrentWac,
                        reason: None,
                        batch_no: None,
                        serial_no: None,
                        expiry_date: None,
                        idempotency_key: None,
                        device_id,
                        now,
                    },
                )?;
                if let Some(w) = res.warning {
                    warnings.push(w);
                }
            }
        }
        SalesStockEvent::Cancelled {
            invoice_id,
            doc_type,
            doc_date,
            reason,
            device_id,
            now,
        } => {
            let mut stmt = tx
                .prepare(
                    "SELECT item_id, warehouse_id, direction, quantity_thousandths,
                            source_line_id, unit_cost_paise
                     FROM stock_movements
                     WHERE source_doc_type = ?1 AND source_doc_id = ?2
                     ORDER BY rowid",
                )
                .map_err(|_| AppError::internal("sales_cancel_stock_lookup"))?;

            let orig: Vec<(String, String, String, i64, Option<String>, i64)> = stmt
                .query_map(params![doc_type, invoice_id], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                })
                .map_err(|_| AppError::internal("sales_cancel_stock_map"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| AppError::internal("sales_cancel_stock_collect"))?;

            let cancel_type = format!("{doc_type}_cancel");
            for (item_id, wh_id, orig_dir, qty_thou, line_id, orig_cost) in orig {
                let reverse_dir = if orig_dir == "out" {
                    StockDirection::In
                } else {
                    StockDirection::Out
                };
                let outward_mode = if orig_dir == "in" {
                    OutwardCostMode::ReverseReceipt
                } else {
                    OutwardCostMode::IssueAtCurrentWac
                };
                let res = record_stock_movement_tx(
                    tx,
                    RecordStockMovementParams {
                        item_id: &item_id,
                        warehouse_id: Some(&wh_id),
                        movement_date: doc_date,
                        direction: reverse_dir,
                        quantity_thousandths: qty_thou,
                        source_doc_type: &cancel_type,
                        source_doc_id: Some(invoice_id),
                        source_line_id: line_id.as_deref(),
                        unit_cost_paise: orig_cost,
                        outward_cost_mode: outward_mode,
                        reason: Some(reason),
                        batch_no: None,
                        serial_no: None,
                        expiry_date: None,
                        idempotency_key: None,
                        device_id,
                        now,
                    },
                )?;
                if let Some(w) = res.warning {
                    warnings.push(w);
                }
            }
        }
    }
    Ok(warnings)
}

/// Transactional hook invoked inside `purchases.rs` when posting or cancelling vendor bills/returns.
pub fn apply_purchase_stock_hook(
    tx: &Connection,
    event: &PurchaseStockEvent,
) -> Result<Vec<String>, AppError> {
    let mut warnings = Vec::new();
    match event {
        PurchaseStockEvent::BillPosted {
            bill_id,
            doc_type,
            bill_date,
            device_id,
            now,
        } => {
            let mut stmt = tx
                .prepare(
                    "SELECT l.id, l.item_id, l.quantity_str, l.is_service_snapshot,
                            l.taxable_value_paise, l.total_tax_paise, l.itc_eligibility,
                            i.track_stock, l.base_quantity_thousandths,
                            l.unit_conversion_ratio_thousandths
                     FROM purchase_bill_lines l
                     JOIN items i ON i.id = l.item_id
                     WHERE l.bill_id = ?1
                     ORDER BY l.line_no",
                )
                .map_err(|_| AppError::internal("purchase_stock_lines"))?;

            let (bill_wh, _) = resolve_warehouse_for_document(tx, "purchase_bills", bill_id)?;

            struct PurchaseHookLine {
                line_id: String,
                item_id: String,
                qty_str: String,
                is_service: i64,
                taxable_paise: i64,
                total_tax_paise: i64,
                itc_elig: String,
                track_stock: i64,
                base_qty_thousandths: i64,
                ratio_thousandths: i64,
            }

            let lines: Vec<PurchaseHookLine> = stmt
                .query_map([bill_id], |r| {
                    Ok(PurchaseHookLine {
                        line_id: r.get(0)?,
                        item_id: r.get(1)?,
                        qty_str: r.get(2)?,
                        is_service: r.get(3)?,
                        taxable_paise: r.get(4)?,
                        total_tax_paise: r.get(5)?,
                        itc_elig: r.get(6)?,
                        track_stock: r.get(7)?,
                        base_qty_thousandths: r.get(8)?,
                        ratio_thousandths: r.get(9)?,
                    })
                })
                .map_err(|_| AppError::internal("purchase_stock_lines_map"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| AppError::internal("purchase_stock_lines_collect"))?;

            for line in lines {
                if line.is_service != 0 || line.track_stock == 0 {
                    continue;
                }
                let qty_thou = if line.base_qty_thousandths > 0 {
                    line.base_qty_thousandths
                } else {
                    let qty = parse_quantity_thousandths(&line.qty_str)
                        .map_err(|_| AppError::internal("purchase_line_qty_parse"))?;
                    let ratio = if line.ratio_thousandths > 0 {
                        line.ratio_thousandths
                    } else {
                        1000
                    };
                    (i128::from(qty) * i128::from(ratio) / 1000) as i64
                };

                // Non-creditable tax becomes part of inventory landed cost; recoverable ITC does not.
                let effective_cost_paise = if line.itc_elig == "eligible" {
                    line.taxable_paise
                } else {
                    line.taxable_paise + line.total_tax_paise
                };
                let unit_cost_paise = i64::try_from(
                    (i128::from(effective_cost_paise.max(0)) * 1000) / i128::from(qty_thou),
                )
                .unwrap_or(0);

                let (direction, outward_mode) = if doc_type == "purchase_return" {
                    (StockDirection::Out, OutwardCostMode::ReverseReceipt)
                } else {
                    (StockDirection::In, OutwardCostMode::IssueAtCurrentWac)
                };

                let res = record_stock_movement_tx(
                    tx,
                    RecordStockMovementParams {
                        item_id: &line.item_id,
                        warehouse_id: Some(&bill_wh),
                        movement_date: bill_date,
                        direction,
                        quantity_thousandths: qty_thou,
                        source_doc_type: doc_type,
                        source_doc_id: Some(bill_id),
                        source_line_id: Some(&line.line_id),
                        unit_cost_paise,
                        outward_cost_mode: outward_mode,
                        reason: None,
                        batch_no: None,
                        serial_no: None,
                        expiry_date: None,
                        idempotency_key: None,
                        device_id,
                        now,
                    },
                )?;
                if let Some(w) = res.warning {
                    warnings.push(w);
                }
            }
        }
        PurchaseStockEvent::BillCancelled {
            bill_id,
            doc_type,
            bill_date,
            reason,
            device_id,
            now,
        } => {
            let mut stmt = tx
                .prepare(
                    "SELECT item_id, warehouse_id, direction, quantity_thousandths,
                            source_line_id, unit_cost_paise
                     FROM stock_movements
                     WHERE source_doc_type = ?1 AND source_doc_id = ?2
                     ORDER BY rowid",
                )
                .map_err(|_| AppError::internal("purchase_cancel_stock_lookup"))?;

            let orig: Vec<(String, String, String, i64, Option<String>, i64)> = stmt
                .query_map(params![doc_type, bill_id], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                })
                .map_err(|_| AppError::internal("purchase_cancel_stock_map"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| AppError::internal("purchase_cancel_stock_collect"))?;

            let cancel_type = format!("{doc_type}_cancel");
            for (item_id, wh_id, orig_dir, qty_thou, line_id, orig_cost) in orig {
                let (reverse_dir, outward_mode) = if orig_dir == "in" {
                    (StockDirection::Out, OutwardCostMode::ReverseReceipt)
                } else {
                    (StockDirection::In, OutwardCostMode::IssueAtCurrentWac)
                };
                let res = record_stock_movement_tx(
                    tx,
                    RecordStockMovementParams {
                        item_id: &item_id,
                        warehouse_id: Some(&wh_id),
                        movement_date: bill_date,
                        direction: reverse_dir,
                        quantity_thousandths: qty_thou,
                        source_doc_type: &cancel_type,
                        source_doc_id: Some(bill_id),
                        source_line_id: line_id.as_deref(),
                        unit_cost_paise: orig_cost,
                        outward_cost_mode: outward_mode,
                        reason: Some(reason),
                        batch_no: None,
                        serial_no: None,
                        expiry_date: None,
                        idempotency_key: None,
                        device_id,
                        now,
                    },
                )?;
                if let Some(w) = res.warning {
                    warnings.push(w);
                }
            }
        }
    }
    Ok(warnings)
}

fn query_movement_by_id(conn: &Connection, id: &str) -> Result<StockMovementDto, AppError> {
    conn.query_row(
        "SELECT
            m.id, m.item_id, i.name, i.unit_code, m.warehouse_id, w.name,
            m.movement_date, m.direction, m.quantity_thousandths, m.source_doc_type,
            m.source_doc_id,
            COALESCE(si.doc_number, pb.doc_number),
            m.source_line_id, m.unit_cost_paise, m.running_stock_thousandths,
            m.running_wac_paise, m.reason, m.batch_no, m.serial_no, m.expiry_date, m.created_at
         FROM stock_movements m
         JOIN items i ON i.id = m.item_id
         JOIN warehouses w ON w.id = m.warehouse_id
         LEFT JOIN sales_invoices si
            ON m.source_doc_type IN ('sales_invoice', 'sales_invoice_cancel', 'credit_note', 'credit_note_cancel', 'debit_note', 'debit_note_cancel')
            AND si.id = m.source_doc_id
         LEFT JOIN purchase_bills pb
            ON m.source_doc_type IN ('purchase_bill', 'purchase_bill_cancel', 'purchase_return', 'purchase_return_cancel')
            AND pb.id = m.source_doc_id
         WHERE m.id = ?1",
        [id],
        |r| {
            Ok(StockMovementDto {
                id: r.get(0)?,
                item_id: r.get(1)?,
                item_name: r.get(2)?,
                unit_code: r.get(3)?,
                warehouse_id: r.get(4)?,
                warehouse_name: r.get(5)?,
                movement_date: r.get(6)?,
                direction: r.get(7)?,
                quantity: quantity_string(r.get(8)?),
                source_doc_type: r.get(9)?,
                source_doc_id: r.get(10)?,
                source_doc_number: r.get(11)?,
                source_line_id: r.get(12)?,
                unit_cost: money_string(r.get(13)?),
                running_stock: quantity_string(r.get(14)?),
                running_wac: money_string(r.get(15)?),
                reason: r.get(16)?,
                batch_no: r.get(17)?,
                serial_no: r.get(18)?,
                expiry_date: r.get(19)?,
                created_at: r.get(20)?,
            })
        },
    )
    .map_err(|_| AppError::internal("load_stock_movement"))
}

pub fn list_warehouses(db: &Database) -> Result<Vec<WarehouseDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    list_warehouses_conn(&conn, true)
}

/// Lists godowns, optionally including inactive ones, for the master screen.
pub fn list_warehouses_conn_pub(
    conn: &Connection,
    active_only: bool,
) -> Result<Vec<WarehouseDto>, AppError> {
    list_warehouses_conn(conn, active_only)
}

fn list_warehouses_conn(
    conn: &Connection,
    active_only: bool,
) -> Result<Vec<WarehouseDto>, AppError> {
    let filter = if active_only {
        "WHERE is_active = 1"
    } else {
        ""
    };
    let sql = format!(
        "SELECT id, name, code, address, gstin, negative_stock_policy, is_default, is_active
         FROM warehouses {filter} ORDER BY is_default DESC, name ASC"
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("list_warehouses"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok(WarehouseDto {
                id: r.get(0)?,
                name: r.get(1)?,
                code: r.get(2)?,
                address: r.get(3)?,
                gstin: r.get(4)?,
                negative_stock_policy: r.get(5)?,
                is_default: r.get::<_, i64>(6)? != 0,
                is_active: r.get::<_, i64>(7)? != 0,
            })
        })
        .map_err(|_| AppError::internal("list_warehouses_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_warehouses_collect"))?;
    Ok(rows)
}

/// Normalized godown fields: name, code, address, GSTIN, negative-stock policy.
type NormalizedGodown = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn normalize_godown_input(input: &WarehouseInput) -> Result<NormalizedGodown, AppError> {
    let name = input.name.trim().to_owned();
    if name.is_empty() {
        return Err(field_err("name", "Godown name is required."));
    }
    let code = input.code.trim().to_uppercase();
    if code.is_empty() {
        return Err(field_err("code", "Godown code is required."));
    }
    let address = opt_trimmed(input.address.clone());
    let gstin = match opt_trimmed(input.gstin.clone()) {
        Some(g) => {
            let upper = g.to_uppercase();
            billing_core::gstin::validate_gstin(&upper)
                .map_err(|_| field_err("gstin", "Enter a valid GSTIN."))?;
            Some(upper)
        }
        None => None,
    };
    let policy = match opt_trimmed(input.negative_stock_policy.clone()) {
        Some(p) => {
            if NegativeStockPolicy::from_str_policy(&p).is_none() {
                return Err(field_err(
                    "negative_stock_policy",
                    "Policy must be 'block', 'warn', 'allow', or empty to inherit.",
                ));
            }
            Some(p)
        }
        None => None,
    };
    Ok((name, code, address, gstin, policy))
}

pub fn create_warehouse(db: &Database, input: WarehouseInput) -> Result<WarehouseDto, AppError> {
    let (name, code, address, gstin, policy) = normalize_godown_input(&input)?;
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("create_godown_tx"))?;

    if input.is_default {
        tx.execute(
            "UPDATE warehouses SET is_default = 0, updated_at = ?1 WHERE is_default = 1",
            [&now],
        )
        .map_err(|_| AppError::internal("clear_default_godown"))?;
    }

    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO warehouses (
            id, name, code, address, gstin, negative_stock_policy,
            is_default, is_active, device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9, ?9)",
        params![
            id,
            name,
            code,
            address,
            gstin,
            policy,
            i64::from(input.is_default),
            dev_id,
            now,
        ],
    )
    .map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            field_err("code", "Godown name or code is already in use.")
        } else {
            AppError::internal("insert_godown")
        }
    })?;

    record_audit(
        &tx,
        "warehouses",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({ "name": name, "code": code, "is_default": input.is_default })
                .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_create_godown"))?;

    tx.commit()
        .map_err(|_| AppError::internal("create_godown_commit"))?;
    let all = list_warehouses_conn(&conn, false)?;
    all.into_iter()
        .find(|w| w.id == id)
        .ok_or_else(|| AppError::internal("created_godown_not_found"))
}

pub fn update_warehouse(
    db: &Database,
    id: String,
    input: WarehouseInput,
) -> Result<WarehouseDto, AppError> {
    let (name, code, address, gstin, policy) = normalize_godown_input(&input)?;
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("update_godown_tx"))?;

    let existing: Option<(i64, i64)> = tx
        .query_row(
            "SELECT is_default, is_active FROM warehouses WHERE id = ?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("load_godown"))?;
    let (was_default, was_active) = existing.ok_or_else(|| field_err("id", "Godown not found."))?;
    let was_default = was_default != 0;

    if was_default && !input.is_default {
        return Err(field_err(
            "is_default",
            "Select another godown as the default before clearing this one.",
        ));
    }
    if input.is_default && was_active == 0 {
        return Err(field_err(
            "is_default",
            "An inactive godown cannot be the default.",
        ));
    }
    if input.is_default && !was_default {
        tx.execute(
            "UPDATE warehouses SET is_default = 0, updated_at = ?1 WHERE is_default = 1",
            [&now],
        )
        .map_err(|_| AppError::internal("clear_default_godown"))?;
    }

    tx.execute(
        "UPDATE warehouses SET name = ?1, code = ?2, address = ?3, gstin = ?4,
            negative_stock_policy = ?5, is_default = ?6, updated_at = ?7
         WHERE id = ?8",
        params![
            name,
            code,
            address,
            gstin,
            policy,
            i64::from(input.is_default),
            now,
            id,
        ],
    )
    .map_err(|e| {
        if e.to_string().contains("UNIQUE") {
            field_err("code", "Godown name or code is already in use.")
        } else {
            AppError::internal("update_godown")
        }
    })?;

    record_audit(
        &tx,
        "warehouses",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "is_default": was_default }).to_string()),
        Some(
            &serde_json::json!({
                "name": name, "code": code, "is_default": input.is_default
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_update_godown"))?;

    tx.commit()
        .map_err(|_| AppError::internal("update_godown_commit"))?;
    let all = list_warehouses_conn(&conn, false)?;
    all.into_iter()
        .find(|w| w.id == id)
        .ok_or_else(|| AppError::internal("updated_godown_not_found"))
}

/// Deactivates a godown. The default godown cannot be deactivated because every
/// document without an explicit godown resolves to it. Hard delete stays blocked
/// by the `warehouses_no_delete` trigger.
pub fn set_warehouse_active(
    db: &Database,
    id: String,
    is_active: bool,
) -> Result<WarehouseDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("godown_active_tx"))?;

    let existing: Option<(i64, i64)> = tx
        .query_row(
            "SELECT is_default, is_active FROM warehouses WHERE id = ?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("load_godown"))?;
    let (is_default, prev_active) = existing.ok_or_else(|| field_err("id", "Godown not found."))?;
    if is_default != 0 && !is_active {
        return Err(field_err(
            "is_active",
            "The default godown cannot be deactivated. Set another godown as default first.",
        ));
    }

    tx.execute(
        "UPDATE warehouses SET is_active = ?1, updated_at = ?2 WHERE id = ?3",
        params![i64::from(is_active), now, id],
    )
    .map_err(|_| AppError::internal("godown_active_update"))?;

    record_audit(
        &tx,
        "warehouses",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "is_active": prev_active != 0 }).to_string()),
        Some(&serde_json::json!({ "is_active": is_active }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_godown_active"))?;

    tx.commit()
        .map_err(|_| AppError::internal("godown_active_commit"))?;
    let all = list_warehouses_conn(&conn, false)?;
    all.into_iter()
        .find(|w| w.id == id)
        .ok_or_else(|| AppError::internal("updated_godown_not_found"))
}

pub fn get_stock_summary(
    db: &Database,
    input: ListStockSummaryInput,
) -> Result<ListStockSummaryResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (wh_id, wh_name) = resolve_warehouse(&conn, opt_trimmed(input.warehouse_id).as_deref())?;

    let mut where_clauses = vec![
        "i.is_active = 1".to_string(),
        "i.is_service = 0".to_string(),
    ];
    let mut sql_params: Vec<Value> = vec![Value::Text(wh_id.clone())];

    if !input.include_untracked.unwrap_or(false) {
        where_clauses.push("i.track_stock = 1".to_string());
    }
    if let Some(search) = opt_trimmed(input.search) {
        let pat = format!("%{}%", escape_like(&search));
        sql_params.push(Value::Text(pat.clone()));
        let p_idx = sql_params.len();
        sql_params.push(Value::Text(pat.clone()));
        let p2_idx = sql_params.len();
        sql_params.push(Value::Text(pat));
        let p3_idx = sql_params.len();
        where_clauses.push(format!(
            "(i.name LIKE ?{p_idx} ESCAPE '\\' OR COALESCE(i.sku, '') LIKE ?{p2_idx} ESCAPE '\\' OR COALESCE(h.code, '') LIKE ?{p3_idx} ESCAPE '\\')"
        ));
    }
    if input.low_stock_only.unwrap_or(false) {
        where_clauses.push(
            "i.track_stock = 1 AND i.reorder_level > 0 AND COALESCE((SELECT SUM(CASE WHEN m.direction = 'in' THEN m.quantity_thousandths ELSE -m.quantity_thousandths END) FROM stock_movements m WHERE m.item_id = i.id AND m.warehouse_id = ?1), 0) <= (i.reorder_level * 1000)".to_string(),
        );
    }

    let where_sql = where_clauses.join(" AND ");

    let sql = format!(
        "SELECT
            i.id, i.name, i.sku, h.code, i.unit_code,
            i.track_stock, i.track_batch, i.track_serial, i.has_expiry, i.reorder_level,
            COALESCE((
                SELECT SUM(CASE WHEN m.direction = 'in' THEN m.quantity_thousandths ELSE -m.quantity_thousandths END)
                FROM stock_movements m
                WHERE m.item_id = i.id AND m.warehouse_id = ?1
            ), 0) AS qty_thou,
            COALESCE((
                SELECT m.running_wac_paise
                FROM stock_movements m
                WHERE m.item_id = i.id AND m.warehouse_id = ?1
                ORDER BY m.rowid DESC LIMIT 1
            ), 0) AS wac_paise,
            (
                SELECT MAX(m.movement_date)
                FROM stock_movements m
                WHERE m.item_id = i.id AND m.warehouse_id = ?1
            ) AS last_date
         FROM items i
         LEFT JOIN hsn_sac_master h ON h.id = i.hsn_sac_id
         WHERE {where_sql}
         ORDER BY i.name ASC"
    );

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("stock_summary_query"))?;
    let all_rows = stmt
        .query_map(rusqlite::params_from_iter(sql_params.iter()), |r| {
            let track_stock = r.get::<_, i64>(5)? != 0;
            let reorder_level = u32::try_from(r.get::<_, i64>(9)?).unwrap_or(0);
            let qty_thou: i64 = r.get(10)?;
            let wac_paise: i64 = r.get(11)?;
            let value_paise = stock_valuation_paise(qty_thou, wac_paise);
            let is_low_stock =
                track_stock && reorder_level > 0 && qty_thou <= i64::from(reorder_level) * 1000;
            Ok((
                StockSummaryItemDto {
                    item_id: r.get(0)?,
                    item_name: r.get(1)?,
                    sku: r.get(2)?,
                    hsn_sac_code: r.get(3)?,
                    unit_code: r.get(4)?,
                    warehouse_id: wh_id.clone(),
                    warehouse_name: wh_name.clone(),
                    track_stock,
                    track_batch: r.get::<_, i64>(6)? != 0,
                    track_serial: r.get::<_, i64>(7)? != 0,
                    has_expiry: r.get::<_, i64>(8)? != 0,
                    reorder_level,
                    current_stock: quantity_string(qty_thou),
                    wac_cost: money_string(wac_paise),
                    stock_value: money_string(value_paise),
                    is_low_stock,
                    last_movement_date: r.get(12)?,
                },
                value_paise,
                is_low_stock,
            ))
        })
        .map_err(|_| AppError::internal("stock_summary_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("stock_summary_collect"))?;

    let total = u32::try_from(all_rows.len()).unwrap_or(u32::MAX);
    let mut total_value_paise: i64 = 0;
    let mut low_stock_count: u32 = 0;
    for (_, val, is_low) in &all_rows {
        total_value_paise = total_value_paise.saturating_add(*val);
        if *is_low {
            low_stock_count += 1;
        }
    }

    let offset = usize::try_from(input.offset.unwrap_or(0)).unwrap_or(0);
    let limit = usize::try_from(input.limit.unwrap_or(200).clamp(1, 500)).unwrap_or(200);
    let paged = all_rows
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|(dto, _, _)| dto)
        .collect();

    Ok(ListStockSummaryResult {
        items: paged,
        total,
        total_stock_value: money_string(total_value_paise),
        low_stock_count,
    })
}

pub fn get_low_stock_items(
    db: &Database,
    warehouse_id: Option<String>,
) -> Result<Vec<StockSummaryItemDto>, AppError> {
    let summary = get_stock_summary(
        db,
        ListStockSummaryInput {
            search: None,
            warehouse_id,
            low_stock_only: Some(true),
            include_untracked: Some(false),
            limit: Some(500),
            offset: Some(0),
        },
    )?;
    Ok(summary.items)
}

pub fn get_item_stock_ledger(
    db: &Database,
    input: ItemStockLedgerInput,
) -> Result<ItemStockLedgerResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (wh_id, wh_name) = resolve_warehouse(&conn, opt_trimmed(input.warehouse_id).as_deref())?;

    struct LedgerItemRow {
        item_id: String,
        item_name: String,
        sku: Option<String>,
        hsn_sac_code: Option<String>,
        unit_code: String,
        track_stock: bool,
        track_batch: bool,
        track_serial: bool,
        has_expiry: bool,
        reorder_level: u32,
        last_movement_date: Option<String>,
    }

    let item_row: Option<LedgerItemRow> = conn
        .query_row(
            "SELECT i.id, i.name, i.sku, h.code, i.unit_code,
                    i.track_stock, i.track_batch, i.track_serial, i.has_expiry, i.reorder_level,
                    (SELECT MAX(m.movement_date) FROM stock_movements m WHERE m.item_id = i.id AND m.warehouse_id = ?2)
             FROM items i
             LEFT JOIN hsn_sac_master h ON h.id = i.hsn_sac_id
             WHERE i.id = ?1",
            params![input.item_id, wh_id],
            |r| {
                Ok(LedgerItemRow {
                    item_id: r.get(0)?,
                    item_name: r.get(1)?,
                    sku: r.get(2)?,
                    hsn_sac_code: r.get(3)?,
                    unit_code: r.get(4)?,
                    track_stock: r.get::<_, i64>(5)? != 0,
                    track_batch: r.get::<_, i64>(6)? != 0,
                    track_serial: r.get::<_, i64>(7)? != 0,
                    has_expiry: r.get::<_, i64>(8)? != 0,
                    reorder_level: u32::try_from(r.get::<_, i64>(9)?).unwrap_or(0),
                    last_movement_date: r.get(10)?,
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("ledger_item_lookup"))?;

    let row = item_row.ok_or_else(|| field_err("item_id", "Item not found."))?;
    let (current_thou, current_wac) = load_current_stock_and_wac(&conn, &row.item_id, &wh_id)?;
    let value_paise = stock_valuation_paise(current_thou, current_wac);
    let item_id = row.item_id.clone();
    let item_summary = StockSummaryItemDto {
        item_id: row.item_id,
        item_name: row.item_name,
        sku: row.sku,
        hsn_sac_code: row.hsn_sac_code,
        unit_code: row.unit_code,
        warehouse_id: wh_id.clone(),
        warehouse_name: wh_name,
        track_stock: row.track_stock,
        track_batch: row.track_batch,
        track_serial: row.track_serial,
        has_expiry: row.has_expiry,
        reorder_level: row.reorder_level,
        current_stock: quantity_string(current_thou),
        wac_cost: money_string(current_wac),
        stock_value: money_string(value_paise),
        is_low_stock: row.track_stock
            && row.reorder_level > 0
            && current_thou <= i64::from(row.reorder_level) * 1000,
        last_movement_date: row.last_movement_date,
    };

    let mut where_clauses = vec![
        "m.item_id = ?1".to_string(),
        "m.warehouse_id = ?2".to_string(),
    ];
    let mut sql_params: Vec<Value> = vec![Value::Text(item_id), Value::Text(wh_id)];

    if let Some(fd) = opt_trimmed(input.from_date) {
        validate_iso_date(&fd)
            .map_err(|_| field_err("from_date", "Enter from_date in YYYY-MM-DD format."))?;
        sql_params.push(Value::Text(fd));
        where_clauses.push(format!("m.movement_date >= ?{}", sql_params.len()));
    }
    if let Some(td) = opt_trimmed(input.to_date) {
        validate_iso_date(&td)
            .map_err(|_| field_err("to_date", "Enter to_date in YYYY-MM-DD format."))?;
        sql_params.push(Value::Text(td));
        where_clauses.push(format!("m.movement_date <= ?{}", sql_params.len()));
    }

    let where_sql = where_clauses.join(" AND ");
    let count_sql = format!("SELECT COUNT(*) FROM stock_movements m WHERE {where_sql}");
    let total: u32 = conn
        .query_row(
            &count_sql,
            rusqlite::params_from_iter(sql_params.iter()),
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("ledger_count"))?;

    let limit = i64::from(input.limit.unwrap_or(100).clamp(1, 500));
    let offset = i64::from(input.offset.unwrap_or(0));
    sql_params.push(Value::Integer(limit));
    let limit_idx = sql_params.len();
    sql_params.push(Value::Integer(offset));
    let offset_idx = sql_params.len();

    let list_sql = format!(
        "SELECT
            m.id, m.item_id, i.name, i.unit_code, m.warehouse_id, w.name,
            m.movement_date, m.direction, m.quantity_thousandths, m.source_doc_type,
            m.source_doc_id,
            COALESCE(si.doc_number, pb.doc_number),
            m.source_line_id, m.unit_cost_paise, m.running_stock_thousandths,
            m.running_wac_paise, m.reason, m.batch_no, m.serial_no, m.expiry_date, m.created_at
         FROM stock_movements m
         JOIN items i ON i.id = m.item_id
         JOIN warehouses w ON w.id = m.warehouse_id
         LEFT JOIN sales_invoices si
            ON m.source_doc_type IN ('sales_invoice', 'sales_invoice_cancel', 'credit_note', 'credit_note_cancel', 'debit_note', 'debit_note_cancel')
            AND si.id = m.source_doc_id
         LEFT JOIN purchase_bills pb
            ON m.source_doc_type IN ('purchase_bill', 'purchase_bill_cancel', 'purchase_return', 'purchase_return_cancel')
            AND pb.id = m.source_doc_id
         WHERE {where_sql}
         ORDER BY m.movement_date DESC, m.rowid DESC
         LIMIT ?{limit_idx} OFFSET ?{offset_idx}"
    );

    let mut stmt = conn
        .prepare(&list_sql)
        .map_err(|_| AppError::internal("ledger_list"))?;
    let movements = stmt
        .query_map(rusqlite::params_from_iter(sql_params.iter()), |r| {
            Ok(StockMovementDto {
                id: r.get(0)?,
                item_id: r.get(1)?,
                item_name: r.get(2)?,
                unit_code: r.get(3)?,
                warehouse_id: r.get(4)?,
                warehouse_name: r.get(5)?,
                movement_date: r.get(6)?,
                direction: r.get(7)?,
                quantity: quantity_string(r.get(8)?),
                source_doc_type: r.get(9)?,
                source_doc_id: r.get(10)?,
                source_doc_number: r.get(11)?,
                source_line_id: r.get(12)?,
                unit_cost: money_string(r.get(13)?),
                running_stock: quantity_string(r.get(14)?),
                running_wac: money_string(r.get(15)?),
                reason: r.get(16)?,
                batch_no: r.get(17)?,
                serial_no: r.get(18)?,
                expiry_date: r.get(19)?,
                created_at: r.get(20)?,
            })
        })
        .map_err(|_| AppError::internal("ledger_list_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("ledger_list_collect"))?;

    Ok(ItemStockLedgerResult {
        item: item_summary,
        movements,
        total,
    })
}

pub fn create_stock_adjustment(
    db: &Database,
    input: StockAdjustmentInput,
) -> Result<StockMutationResult, AppError> {
    let reason = input.reason.trim().to_owned();
    if reason.is_empty() {
        return Err(field_err("reason", "Adjustment reason is required."));
    }
    let direction = match input.direction.trim() {
        "in" => StockDirection::In,
        "out" => StockDirection::Out,
        _ => return Err(field_err("direction", "Direction must be 'in' or 'out'.")),
    };
    let qty_thou = parse_quantity_thousandths(&input.quantity)
        .map_err(|e| field_err("quantity", &e.to_string()))?;
    if qty_thou <= 0 {
        return Err(field_err("quantity", "Quantity must be greater than zero."));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("stock_adjust_tx"))?;

    let wh_opt = opt_trimmed(input.warehouse_id);
    let (wh_id, _) = resolve_warehouse(&tx, wh_opt.as_deref())?;
    let (_, current_wac) = load_current_stock_and_wac(&tx, &input.item_id, &wh_id)?;
    let item_purchase_paise: i64 = tx
        .query_row(
            "SELECT purchase_price_paise FROM items WHERE id = ?1",
            [&input.item_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("adjust_item_cost"))?
        .ok_or_else(|| field_err("item_id", "Item not found."))?;

    let unit_cost_paise = match opt_trimmed(input.unit_cost) {
        Some(c) => parse_money(&c).map_err(|_| field_err("unit_cost", "Invalid unit cost."))?,
        None => {
            if current_wac > 0 {
                current_wac
            } else {
                item_purchase_paise
            }
        }
    };

    let batch_no = opt_trimmed(input.batch_no);
    let serial_no = opt_trimmed(input.serial_no);
    let expiry_date = opt_trimmed(input.expiry_date);
    let idem = opt_trimmed(input.idempotency_key);

    let recorded = record_stock_movement_tx(
        &tx,
        RecordStockMovementParams {
            item_id: input.item_id.trim(),
            warehouse_id: Some(&wh_id),
            movement_date: input.movement_date.trim(),
            direction,
            quantity_thousandths: qty_thou,
            source_doc_type: "adjustment",
            source_doc_id: None,
            source_line_id: None,
            unit_cost_paise,
            outward_cost_mode: OutwardCostMode::IssueAtCurrentWac,
            reason: Some(&reason),
            batch_no: batch_no.as_deref(),
            serial_no: serial_no.as_deref(),
            expiry_date: expiry_date.as_deref(),
            idempotency_key: idem.as_deref(),
            device_id: &dev_id,
            now: &now,
        },
    )?;

    crate::services::accounting::post_stock_movement_journal_tx(
        &tx,
        &recorded.movement_id,
        &dev_id,
        &now,
        false,
    )?;

    tx.commit()
        .map_err(|_| AppError::internal("stock_adjust_commit"))?;

    let movement = query_movement_by_id(&conn, &recorded.movement_id)?;
    Ok(StockMutationResult {
        movement,
        warning: recorded.warning,
    })
}

pub fn set_opening_stock(
    db: &Database,
    input: OpeningStockInput,
) -> Result<StockMutationResult, AppError> {
    let qty_thou = parse_quantity_thousandths(&input.quantity)
        .map_err(|e| field_err("quantity", &e.to_string()))?;
    if qty_thou <= 0 {
        return Err(field_err(
            "quantity",
            "Opening quantity must be greater than zero.",
        ));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("opening_stock_tx"))?;

    let wh_opt = opt_trimmed(input.warehouse_id);
    let (wh_id, _) = resolve_warehouse(&tx, wh_opt.as_deref())?;

    let already_has_opening: bool = tx
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM stock_movements
                WHERE item_id = ?1 AND warehouse_id = ?2 AND source_doc_type = 'opening_stock'
             )",
            params![input.item_id.trim(), wh_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("check_opening_stock"))?;
    if already_has_opening {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Opening stock has already been recorded for this item and warehouse. Use Stock Adjustment for subsequent changes.".into(),
            fields: None,
        });
    }

    let item_purchase_paise: i64 = tx
        .query_row(
            "SELECT purchase_price_paise FROM items WHERE id = ?1",
            [input.item_id.trim()],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("opening_item_cost"))?
        .ok_or_else(|| field_err("item_id", "Item not found."))?;

    let unit_cost_paise = match opt_trimmed(input.unit_cost) {
        Some(c) => parse_money(&c).map_err(|_| field_err("unit_cost", "Invalid unit cost."))?,
        None => item_purchase_paise,
    };

    let notes = opt_trimmed(input.notes);
    let batch_no = opt_trimmed(input.batch_no);
    let serial_no = opt_trimmed(input.serial_no);
    let expiry_date = opt_trimmed(input.expiry_date);
    let idem = opt_trimmed(input.idempotency_key);

    let recorded = record_stock_movement_tx(
        &tx,
        RecordStockMovementParams {
            item_id: input.item_id.trim(),
            warehouse_id: Some(&wh_id),
            movement_date: input.as_of_date.trim(),
            direction: StockDirection::In,
            quantity_thousandths: qty_thou,
            source_doc_type: "opening_stock",
            source_doc_id: None,
            source_line_id: None,
            unit_cost_paise,
            outward_cost_mode: OutwardCostMode::IssueAtCurrentWac,
            reason: notes.as_deref().or(Some("Opening stock balance")),
            batch_no: batch_no.as_deref(),
            serial_no: serial_no.as_deref(),
            expiry_date: expiry_date.as_deref(),
            idempotency_key: idem.as_deref(),
            device_id: &dev_id,
            now: &now,
        },
    )?;

    crate::services::accounting::post_stock_movement_journal_tx(
        &tx,
        &recorded.movement_id,
        &dev_id,
        &now,
        false,
    )?;

    tx.commit()
        .map_err(|_| AppError::internal("opening_stock_commit"))?;

    let movement = query_movement_by_id(&conn, &recorded.movement_id)?;
    Ok(StockMutationResult {
        movement,
        warning: recorded.warning,
    })
}

pub fn get_negative_stock_policy(db: &Database) -> Result<NegativeStockPolicyDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let policy = load_negative_stock_policy(&conn)?;
    Ok(NegativeStockPolicyDto {
        policy: policy.as_str().to_owned(),
    })
}

pub fn set_negative_stock_policy(
    db: &Database,
    policy: String,
) -> Result<NegativeStockPolicyDto, AppError> {
    let parsed = NegativeStockPolicy::from_str_policy(&policy)
        .ok_or_else(|| field_err("policy", "Policy must be 'block', 'warn', or 'allow'."))?;

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("neg_policy_tx"))?;

    let biz: Option<(String, String)> = tx
        .query_row(
            "SELECT id, negative_stock_policy FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("neg_policy_lookup"))?;

    let (biz_id, prev_policy) = biz.ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Complete business setup before configuring inventory settings.".into(),
        fields: None,
    })?;

    tx.execute(
        "UPDATE business_profile SET negative_stock_policy = ?1, updated_at = ?2 WHERE id = ?3",
        params![parsed.as_str(), now, biz_id],
    )
    .map_err(|_| AppError::internal("neg_policy_update"))?;

    record_audit(
        &tx,
        "business_profile",
        &biz_id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "negative_stock_policy": prev_policy }).to_string()),
        Some(&serde_json::json!({ "negative_stock_policy": parsed.as_str() }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_neg_policy"))?;

    tx.commit()
        .map_err(|_| AppError::internal("neg_policy_commit"))?;
    Ok(NegativeStockPolicyDto {
        policy: parsed.as_str().to_owned(),
    })
}

pub fn update_item_tracking_flags(
    db: &Database,
    input: UpdateItemTrackingFlagsInput,
) -> Result<StockSummaryItemDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("tracking_flags_tx"))?;

    let prev: Option<(i64, i64, i64, i64)> = tx
        .query_row(
            "SELECT is_service, track_batch, track_serial, has_expiry FROM items WHERE id = ?1",
            [input.item_id.trim()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("tracking_flags_lookup"))?;
    let (is_service, p_batch, p_serial, p_expiry) =
        prev.ok_or_else(|| field_err("item_id", "Item not found."))?;
    if is_service != 0 && (input.track_batch || input.track_serial || input.has_expiry) {
        return Err(field_err(
            "item_id",
            "Services cannot enable batch, serial, or expiry tracking.",
        ));
    }

    tx.execute(
        "UPDATE items SET track_batch = ?1, track_serial = ?2, has_expiry = ?3, updated_at = ?4 WHERE id = ?5",
        params![
            i64::from(input.track_batch),
            i64::from(input.track_serial),
            i64::from(input.has_expiry),
            now,
            input.item_id.trim(),
        ],
    )
    .map_err(|_| AppError::internal("tracking_flags_update"))?;

    record_audit(
        &tx,
        "items",
        input.item_id.trim(),
        "update",
        Some(&dev_id),
        Some(
            &serde_json::json!({
                "track_batch": p_batch != 0,
                "track_serial": p_serial != 0,
                "has_expiry": p_expiry != 0,
            })
            .to_string(),
        ),
        Some(
            &serde_json::json!({
                "track_batch": input.track_batch,
                "track_serial": input.track_serial,
                "has_expiry": input.has_expiry,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_tracking_flags"))?;

    tx.commit()
        .map_err(|_| AppError::internal("tracking_flags_commit"))?;
    drop(conn);

    let ledger = get_item_stock_ledger(
        db,
        ItemStockLedgerInput {
            item_id: input.item_id,
            warehouse_id: None,
            from_date: None,
            to_date: None,
            limit: Some(1),
            offset: Some(0),
        },
    )?;
    Ok(ledger.item)
}

// ============================================================================
// Stock transfers between godowns (B04)
// ============================================================================

/// The GSTIN a godown files under. A godown without its own GSTIN inherits the
/// active business registration.
fn effective_gstin(conn: &Connection, warehouse_id: &str) -> Result<Option<String>, AppError> {
    let own: Option<Option<String>> = conn
        .query_row(
            "SELECT gstin FROM warehouses WHERE id = ?1",
            [warehouse_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("godown_gstin"))?;
    if let Some(Some(g)) = own {
        return Ok(Some(g));
    }
    conn.query_row(
        "SELECT gstin FROM business_profile WHERE is_active = 1 LIMIT 1",
        [],
        |r| r.get(0),
    )
    .optional()
    .map_err(|_| AppError::internal("business_gstin"))
    .map(|v| v.flatten())
}

fn next_transfer_no(conn: &Connection, financial_year_id: &str) -> Result<String, AppError> {
    let last: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(CAST(substr(transfer_no, 5) AS INTEGER)), 0)
             FROM stock_transfers WHERE financial_year_id = ?1",
            [financial_year_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("transfer_number"))?;
    Ok(format!("TRF-{:04}", last + 1))
}

pub fn create_stock_transfer(
    db: &Database,
    input: StockTransferInput,
) -> Result<StockTransferDto, AppError> {
    let from_id = input.from_warehouse_id.trim().to_owned();
    let to_id = input.to_warehouse_id.trim().to_owned();
    if from_id.is_empty() || to_id.is_empty() {
        return Err(field_err(
            "from_warehouse_id",
            "Select both the source and destination godown.",
        ));
    }
    if from_id == to_id {
        return Err(field_err(
            "to_warehouse_id",
            "Source and destination godown must be different.",
        ));
    }
    if input.lines.is_empty() {
        return Err(field_err("lines", "Add at least one item to transfer."));
    }
    validate_iso_date(input.transfer_date.trim())
        .map_err(|_| field_err("transfer_date", "Enter date in YYYY-MM-DD format."))?;

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("transfer_tx"))?;

    resolve_warehouse(&tx, Some(&from_id))?;
    resolve_warehouse(&tx, Some(&to_id))?;
    let from_gstin = effective_gstin(&tx, &from_id)?;
    let to_gstin = effective_gstin(&tx, &to_id)?;
    if from_gstin != to_gstin {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Stock transfers between godowns with different GSTINs are not supported. Use a delivery challan and a purchase bill instead.".into(),
            fields: None,
        });
    }

    let transfer_no = next_transfer_no(&tx, input.financial_year_id.trim())?;
    let transfer_id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO stock_transfers (
            id, transfer_no, transfer_date, financial_year_id,
            from_warehouse_id, to_warehouse_id, status, notes,
            device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'posted', ?7, ?8, ?9, ?9)",
        params![
            transfer_id,
            transfer_no,
            input.transfer_date.trim(),
            input.financial_year_id.trim(),
            from_id,
            to_id,
            opt_trimmed(input.notes),
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("insert_stock_transfer"))?;

    for (idx, line) in input.lines.iter().enumerate() {
        let qty_thou = parse_quantity_thousandths(&line.quantity)
            .map_err(|e| field_err("quantity", &e.to_string()))?;
        if qty_thou <= 0 {
            return Err(field_err("quantity", "Quantity must be greater than zero."));
        }
        let item_meta: Option<(String, String)> = tx
            .query_row(
                "SELECT name, unit_code FROM items WHERE id = ?1 AND is_active = 1 AND track_stock = 1",
                [line.item_id.trim()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("transfer_item_lookup"))?;
        let (item_name, unit_code) = item_meta
            .ok_or_else(|| field_err("item_id", "Select an active stock-tracked item."))?;

        let (_, source_wac) = load_current_stock_and_wac(&tx, line.item_id.trim(), &from_id)?;

        let line_id = uuid::Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO stock_transfer_lines (
                id, transfer_id, line_no, item_id, item_name_snapshot,
                unit_code_snapshot, quantity_str, quantity_thousandths,
                device_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
            params![
                line_id,
                transfer_id,
                i64::try_from(idx + 1).unwrap_or(1),
                line.item_id.trim(),
                item_name,
                unit_code,
                line.quantity.trim(),
                qty_thou,
                dev_id,
                now,
            ],
        )
        .map_err(|_| AppError::internal("insert_transfer_line"))?;

        record_stock_movement_tx(
            &tx,
            RecordStockMovementParams {
                item_id: line.item_id.trim(),
                warehouse_id: Some(&from_id),
                movement_date: input.transfer_date.trim(),
                direction: StockDirection::Out,
                quantity_thousandths: qty_thou,
                source_doc_type: "stock_transfer",
                source_doc_id: Some(&transfer_id),
                source_line_id: Some(&line_id),
                unit_cost_paise: source_wac.max(0),
                outward_cost_mode: OutwardCostMode::IssueAtCurrentWac,
                reason: Some(&format!("Transfer {transfer_no}")),
                batch_no: None,
                serial_no: None,
                expiry_date: None,
                idempotency_key: None,
                device_id: &dev_id,
                now: &now,
            },
        )?;
        record_stock_movement_tx(
            &tx,
            RecordStockMovementParams {
                item_id: line.item_id.trim(),
                warehouse_id: Some(&to_id),
                movement_date: input.transfer_date.trim(),
                direction: StockDirection::In,
                quantity_thousandths: qty_thou,
                source_doc_type: "stock_transfer",
                source_doc_id: Some(&transfer_id),
                source_line_id: Some(&line_id),
                unit_cost_paise: source_wac.max(0),
                outward_cost_mode: OutwardCostMode::IssueAtCurrentWac,
                reason: Some(&format!("Transfer {transfer_no}")),
                batch_no: None,
                serial_no: None,
                expiry_date: None,
                idempotency_key: None,
                device_id: &dev_id,
                now: &now,
            },
        )?;
    }

    record_audit(
        &tx,
        "stock_transfers",
        &transfer_id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "transfer_no": transfer_no,
                "from": from_id,
                "to": to_id,
                "lines": input.lines.len(),
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_stock_transfer"))?;

    tx.commit()
        .map_err(|_| AppError::internal("transfer_commit"))?;
    // The connection lock is held for the whole function; query the committed
    // row through a connection-scoped helper instead of re-locking `db`.
    query_stock_transfer(&conn, &transfer_id)
}

pub fn get_stock_transfer(db: &Database, id: String) -> Result<StockTransferDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    query_stock_transfer(&conn, &id)
}

fn query_stock_transfer(conn: &Connection, id: &str) -> Result<StockTransferDto, AppError> {
    let header: Option<StockTransferDto> = conn
        .query_row(
            "SELECT t.id, t.transfer_no, t.transfer_date, t.financial_year_id,
                    t.from_warehouse_id, fw.name, t.to_warehouse_id, tw.name,
                    t.status, t.notes, t.cancel_reason, t.cancelled_at, t.created_at
             FROM stock_transfers t
             JOIN warehouses fw ON fw.id = t.from_warehouse_id
             JOIN warehouses tw ON tw.id = t.to_warehouse_id
             WHERE t.id = ?1",
            [&id],
            |r| {
                Ok(StockTransferDto {
                    id: r.get(0)?,
                    transfer_no: r.get(1)?,
                    transfer_date: r.get(2)?,
                    financial_year_id: r.get(3)?,
                    from_warehouse_id: r.get(4)?,
                    from_warehouse_name: r.get(5)?,
                    to_warehouse_id: r.get(6)?,
                    to_warehouse_name: r.get(7)?,
                    status: r.get(8)?,
                    notes: r.get(9)?,
                    cancel_reason: r.get(10)?,
                    cancelled_at: r.get(11)?,
                    created_at: r.get(12)?,
                    lines: vec![],
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("load_stock_transfer"))?;
    let mut header = header.ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Stock transfer not found.".into(),
        fields: None,
    })?;

    let mut stmt = conn
        .prepare(
            "SELECT id, line_no, item_id, item_name_snapshot, unit_code_snapshot,
                    quantity_str, quantity_thousandths
             FROM stock_transfer_lines WHERE transfer_id = ?1 ORDER BY line_no",
        )
        .map_err(|_| AppError::internal("transfer_lines_prepare"))?;
    header.lines = stmt
        .query_map([&id], |r| {
            Ok(StockTransferLineDto {
                id: r.get(0)?,
                line_no: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(1),
                item_id: r.get(2)?,
                item_name_snapshot: r.get(3)?,
                unit_code_snapshot: r.get(4)?,
                quantity: r.get(5)?,
                base_quantity_thousandths: u32::try_from(r.get::<_, i64>(6)?).unwrap_or(0),
            })
        })
        .map_err(|_| AppError::internal("transfer_lines_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("transfer_lines_collect"))?;
    Ok(header)
}

pub fn list_stock_transfers(
    db: &Database,
    input: ListStockTransfersInput,
) -> Result<ListStockTransfersResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut clauses: Vec<String> = Vec::new();
    let mut values: Vec<Value> = Vec::new();
    if let Some(fy) = opt_trimmed(input.financial_year_id) {
        values.push(Value::Text(fy));
        clauses.push(format!("t.financial_year_id = ?{}", values.len()));
    }
    if let Some(wh) = opt_trimmed(input.warehouse_id) {
        values.push(Value::Text(wh.clone()));
        let a = values.len();
        values.push(Value::Text(wh));
        let b = values.len();
        clauses.push(format!(
            "(t.from_warehouse_id = ?{a} OR t.to_warehouse_id = ?{b})"
        ));
    }
    if let Some(status) = opt_trimmed(input.status) {
        values.push(Value::Text(status));
        clauses.push(format!("t.status = ?{}", values.len()));
    }
    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };

    let total: u32 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM stock_transfers t {where_sql}"),
            rusqlite::params_from_iter(values.iter()),
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("count_stock_transfers"))?;

    let limit = i64::from(input.limit.unwrap_or(50).clamp(1, 200));
    let offset = i64::from(input.offset.unwrap_or(0));
    values.push(Value::Integer(limit));
    let limit_idx = values.len();
    values.push(Value::Integer(offset));
    let offset_idx = values.len();

    let mut stmt = conn
        .prepare(&format!(
            "SELECT t.id, t.transfer_no, t.transfer_date, fw.name, tw.name, t.status,
                    (SELECT COUNT(*) FROM stock_transfer_lines l WHERE l.transfer_id = t.id)
             FROM stock_transfers t
             JOIN warehouses fw ON fw.id = t.from_warehouse_id
             JOIN warehouses tw ON tw.id = t.to_warehouse_id
             {where_sql}
             ORDER BY t.transfer_date DESC, t.created_at DESC
             LIMIT ?{limit_idx} OFFSET ?{offset_idx}"
        ))
        .map_err(|_| AppError::internal("list_stock_transfers_prepare"))?;
    let transfers = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            Ok(StockTransferSummaryDto {
                id: r.get(0)?,
                transfer_no: r.get(1)?,
                transfer_date: r.get(2)?,
                from_warehouse_name: r.get(3)?,
                to_warehouse_name: r.get(4)?,
                status: r.get(5)?,
                line_count: u32::try_from(r.get::<_, i64>(6)?).unwrap_or(0),
            })
        })
        .map_err(|_| AppError::internal("list_stock_transfers_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_stock_transfers_collect"))?;

    Ok(ListStockTransfersResult { transfers, total })
}

pub fn cancel_stock_transfer(
    db: &Database,
    id: String,
    reason: String,
) -> Result<StockTransferDto, AppError> {
    let cancel_reason = reason.trim().to_owned();
    if cancel_reason.is_empty() {
        return Err(field_err("reason", "Cancellation reason is required."));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("cancel_transfer_tx"))?;

    let header: Option<(String, String)> = tx
        .query_row(
            "SELECT status, transfer_date FROM stock_transfers WHERE id = ?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("load_transfer_for_cancel"))?;
    let (status, transfer_date) =
        header.ok_or_else(|| field_err("id", "Stock transfer not found."))?;
    if status != "posted" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "Only a posted stock transfer can be cancelled.".into(),
            fields: None,
        });
    }

    let mut stmt = tx
        .prepare(
            "SELECT item_id, warehouse_id, direction, quantity_thousandths,
                    source_line_id, unit_cost_paise
             FROM stock_movements
             WHERE source_doc_type = 'stock_transfer' AND source_doc_id = ?1
             ORDER BY rowid",
        )
        .map_err(|_| AppError::internal("transfer_movements_prepare"))?;
    let originals: Vec<(String, String, String, i64, Option<String>, i64)> = stmt
        .query_map([&id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .map_err(|_| AppError::internal("transfer_movements_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("transfer_movements_collect"))?;
    drop(stmt);

    for (item_id, warehouse_id, direction, qty_thou, line_id, unit_cost_paise) in originals {
        let (reverse_dir, mode) = if direction == "out" {
            (StockDirection::In, OutwardCostMode::ReverseReceipt)
        } else {
            (StockDirection::Out, OutwardCostMode::IssueAtCurrentWac)
        };
        record_stock_movement_tx(
            &tx,
            RecordStockMovementParams {
                item_id: &item_id,
                warehouse_id: Some(&warehouse_id),
                movement_date: &transfer_date,
                direction: reverse_dir,
                quantity_thousandths: qty_thou,
                source_doc_type: "stock_transfer_cancel",
                source_doc_id: Some(&id),
                source_line_id: line_id.as_deref(),
                unit_cost_paise,
                outward_cost_mode: mode,
                reason: Some(&cancel_reason),
                batch_no: None,
                serial_no: None,
                expiry_date: None,
                idempotency_key: None,
                device_id: &dev_id,
                now: &now,
            },
        )?;
    }

    tx.execute(
        "UPDATE stock_transfers SET status = 'cancelled', cancel_reason = ?1,
            cancelled_at = ?2, updated_at = ?2 WHERE id = ?3",
        params![cancel_reason, now, id],
    )
    .map_err(|_| AppError::internal("mark_transfer_cancelled"))?;

    record_audit(
        &tx,
        "stock_transfers",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": "posted" }).to_string()),
        Some(&serde_json::json!({ "status": "cancelled", "reason": cancel_reason }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_cancel_transfer"))?;

    tx.commit()
        .map_err(|_| AppError::internal("cancel_transfer_commit"))?;
    query_stock_transfer(&conn, &id)
}
