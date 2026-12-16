// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Light manufacturing service: single-level BOMs, versioning, production feasibility
//! ("can I produce N units?"), production orders, atomic consumption/output posting,
//! and governed completion reversal.

use crate::{
    db::Database,
    services::{
        AppError,
        audit::record_audit,
        inventory::{
            OutwardCostMode, RecordStockMovementParams, get_current_wac, get_stock_on_hand,
            post_stock_movements,
        },
    },
};
use billing_core::{
    ledger::validate_iso_date,
    manufacturing::{
        BomCostComponentInput, ManufacturingMathError, calculate_production_cost_rollup,
        compute_consumed_qty_thousandths, div_round_half_up,
    },
    money_string, parse_money,
    stock::{NegativeStockPolicy, StockDirection, parse_quantity_thousandths, quantity_string},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params, types::Value};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{BTreeMap, HashSet};

// ============================================================================
// DTOs & Input Contracts
// ============================================================================

#[derive(Debug, Clone, Deserialize, Type)]
pub struct BomComponentInput {
    pub component_item_id: String,
    pub qty: String,
    pub scrap_bp: u32,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct BomInput {
    pub finished_item_id: String,
    pub notes: Option<String>,
    pub components: Vec<BomComponentInput>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BomComponentDto {
    pub id: String,
    pub line_no: u32,
    pub component_item_id: String,
    pub component_item_name: String,
    pub component_sku: Option<String>,
    pub unit_code: String,
    pub qty: String,
    pub scrap_bp: u32,
    pub current_stock: String,
    pub wac_cost: String,
    pub purchase_price: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BomDto {
    pub id: String,
    pub finished_item_id: String,
    pub finished_item_name: String,
    pub finished_sku: Option<String>,
    pub finished_unit_code: String,
    pub version: u32,
    pub is_active: bool,
    pub notes: Option<String>,
    pub is_used: bool,
    pub created_at: String,
    pub updated_at: String,
    pub components: Vec<BomComponentDto>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListBomsInput {
    pub search: Option<String>,
    pub active_only: Option<bool>,
    pub finished_item_id: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ListBomsResult {
    pub items: Vec<BomDto>,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ProductionFeasibilityComponentDto {
    pub component_item_id: String,
    pub component_item_name: String,
    pub unit_code: String,
    pub bom_qty: String,
    pub scrap_bp: u32,
    pub required_qty: String,
    pub available_qty: String,
    pub shortfall_qty: String,
    pub unit_cost: String,
    pub line_cost: String,
    pub is_cost_estimated: bool,
    pub has_zero_cost: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ProductionFeasibilityDto {
    pub finished_item_id: String,
    pub finished_item_name: String,
    pub finished_unit_code: String,
    pub bom_id: String,
    pub bom_version: u32,
    pub requested_qty: String,
    pub negative_stock_policy: String,
    pub can_produce: bool,
    pub has_shortage: bool,
    pub requires_warning_confirmation: bool,
    pub blocked_by_policy: bool,
    pub cost_estimated: bool,
    pub has_zero_cost: bool,
    pub estimated_components_cost: String,
    pub components: Vec<ProductionFeasibilityComponentDto>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ProductionOrderInput {
    pub finished_item_id: String,
    pub bom_id: Option<String>,
    pub series_id: Option<String>,
    pub financial_year_id: String,
    /// Godown that consumes components and receives finished goods. NULL selects
    /// the default godown.
    pub warehouse_id: Option<String>,
    pub planned_qty: String,
    pub start_date: String,
    pub labour_cost: String,
    pub overhead_cost: String,
    pub notes: Option<String>,
    /// Batch the finished goods go into; used when the item tracks batches.
    #[serde(default)]
    pub finished_batch_no: Option<String>,
    #[serde(default)]
    pub finished_expiry_date: Option<String>,
    pub idempotency_key: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ProductionComponentBatchInput {
    pub component_item_id: String,
    pub batch_no: String,
    pub expiry_date: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct StartProductionOrderInput {
    pub id: String,
    pub allow_negative_stock_warning: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CompleteProductionOrderInput {
    pub id: String,
    pub produced_qty: Option<String>,
    pub completion_date: String,
    pub labour_cost: Option<String>,
    pub overhead_cost: Option<String>,
    pub wastage_qty: Option<String>,
    pub wastage_notes: Option<String>,
    /// Component batches consumed, one entry per batch-tracked component.
    #[serde(default)]
    pub component_batches: Option<Vec<ProductionComponentBatchInput>>,
    /// Batch the produced goods go into; used when the item tracks batches.
    #[serde(default)]
    pub finished_batch_no: Option<String>,
    #[serde(default)]
    pub finished_expiry_date: Option<String>,
    pub allow_negative_stock_warning: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CancelProductionOrderInput {
    pub id: String,
    pub reason: String,
    pub cancellation_date: Option<String>,
    pub allow_negative_stock_warning: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListProductionOrdersInput {
    pub financial_year_id: Option<String>,
    /// `"all"` | `"draft"` | `"in_progress"` | `"completed"` | `"cancelled"`
    pub status: Option<String>,
    pub finished_item_id: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub search: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ProductionOrderComponentDto {
    pub id: String,
    pub line_no: u32,
    pub component_item_id: String,
    pub item_name_snapshot: String,
    pub unit_code_snapshot: String,
    pub bom_qty: String,
    pub scrap_bp: u32,
    pub required_qty: String,
    pub consumed_qty: String,
    pub unit_cost: String,
    pub line_cost: String,
    pub is_cost_estimated: bool,
    pub batch_no: Option<String>,
    pub expiry_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ProductionOrderSummaryDto {
    pub id: String,
    pub doc_number: Option<String>,
    pub status: String,
    pub bom_id: String,
    pub bom_version: u32,
    pub finished_item_id: String,
    pub finished_item_name: String,
    pub finished_unit_code: String,
    pub planned_qty: String,
    pub produced_qty: Option<String>,
    pub start_date: String,
    pub completion_date: Option<String>,
    pub total_cost: String,
    pub unit_cost: String,
    pub cost_estimated: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ProductionOrderDto {
    pub id: String,
    pub series_id: String,
    pub doc_number: Option<String>,
    pub status: String,
    pub bom_id: String,
    pub bom_version: u32,
    pub finished_item_id: String,
    pub finished_item_name: String,
    pub finished_sku: Option<String>,
    pub finished_unit_code: String,
    pub financial_year_id: String,
    pub warehouse_id: Option<String>,
    pub warehouse_name: Option<String>,
    pub finished_batch_no: Option<String>,
    pub finished_expiry_date: Option<String>,
    pub planned_qty: String,
    pub produced_qty: Option<String>,
    pub start_date: String,
    pub completion_date: Option<String>,
    pub labour_cost: String,
    pub overhead_cost: String,
    pub total_cost: String,
    pub unit_cost: String,
    pub rounding_remainder: String,
    pub cost_estimated: bool,
    pub wastage_qty: Option<String>,
    pub wastage_notes: Option<String>,
    pub notes: Option<String>,
    pub cancel_reason: Option<String>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub cancelled_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub components: Vec<ProductionOrderComponentDto>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ListProductionOrdersResult {
    pub items: Vec<ProductionOrderSummaryDto>,
    pub total: u32,
}

// ============================================================================
// Shared validation helpers
// ============================================================================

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

struct TrackedItemMeta {
    id: String,
}

fn load_tracked_item(
    conn: &Connection,
    item_id: &str,
    field_key: &str,
) -> Result<TrackedItemMeta, AppError> {
    let row: Option<(String, i64, i64, i64)> = conn
        .query_row(
            "SELECT id, is_active, is_service, track_stock
             FROM items WHERE id = ?1",
            [item_id.trim()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("load_mfg_item"))?;

    let Some((id, is_active, is_service, track_stock)) = row else {
        return Err(field_err(field_key, "Selected item not found."));
    };
    if is_active == 0 {
        return Err(field_err(field_key, "Selected item is inactive."));
    }
    if is_service != 0 || track_stock == 0 {
        return Err(field_err(
            field_key,
            "Manufacturing requires stock-tracked goods (services and untracked items are not supported).",
        ));
    }
    Ok(TrackedItemMeta { id })
}

fn check_fy_open_and_date(
    conn: &Connection,
    fy_id: &str,
    date_str: &str,
    date_field: &str,
) -> Result<(), AppError> {
    validate_iso_date(date_str)
        .map_err(|_| field_err(date_field, "Enter date in YYYY-MM-DD format."))?;
    let row: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT start_date, end_date, is_locked FROM financial_years WHERE id = ?1",
            [fy_id.trim()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("mfg_fy_lookup"))?;

    let (start, end, is_locked) =
        row.ok_or_else(|| field_err("financial_year_id", "Financial year not found."))?;
    if is_locked != 0 {
        return Err(AppError {
            code: "FY_LOCKED".into(),
            message: "This financial year is locked and cannot be modified.".into(),
            fields: None,
        });
    }
    if date_str < start.as_str() || date_str > end.as_str() {
        return Err(field_err(
            date_field,
            &format!("Date must fall within financial year ({start} to {end})."),
        ));
    }
    Ok(())
}

fn resolve_production_series_id(
    conn: &Connection,
    series_id: Option<&str>,
    fy_id: &str,
) -> Result<String, AppError> {
    if let Some(sid) = series_id {
        let ok: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM document_series WHERE id = ?1 AND financial_year_id = ?2 AND doc_type = 'production')",
                params![sid, fy_id],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("check_prod_series"))?;
        if ok {
            return Ok(sid.to_owned());
        }
        return Err(field_err(
            "series_id",
            "Document series does not match FY/type.",
        ));
    }
    conn.query_row(
        "SELECT id FROM document_series WHERE financial_year_id = ?1 AND doc_type = 'production' LIMIT 1",
        [fy_id],
        |r| r.get(0),
    )
    .optional()
    .map_err(|_| AppError::internal("find_prod_series"))?
    .ok_or_else(|| {
        field_err(
            "series_id",
            "No production document series configured for this financial year.",
        )
    })
}

struct ValidatedBomComponent {
    component_item_id: String,
    qty_thousandths: i64,
    scrap_bp: u32,
}

fn validate_bom_input(
    conn: &Connection,
    input: &BomInput,
) -> Result<(String, Vec<ValidatedBomComponent>, Option<String>), AppError> {
    let finished = load_tracked_item(conn, &input.finished_item_id, "finished_item_id")?;
    if input.components.is_empty() {
        return Err(field_err(
            "components",
            "Add at least one component to the BOM.",
        ));
    }

    let mut seen = HashSet::new();
    let mut validated = Vec::with_capacity(input.components.len());

    for (idx, comp) in input.components.iter().enumerate() {
        let comp_meta = load_tracked_item(
            conn,
            &comp.component_item_id,
            &format!("components.{idx}.component_item_id"),
        )?;
        if comp_meta.id == finished.id {
            return Err(field_err(
                &format!("components.{idx}.component_item_id"),
                "Component cannot be the same as the finished item.",
            ));
        }
        if !seen.insert(comp_meta.id.clone()) {
            return Err(field_err(
                &format!("components.{idx}.component_item_id"),
                "Duplicate component in the same BOM.",
            ));
        }
        let qty_thou = parse_quantity_thousandths(&comp.qty)
            .map_err(|e| field_err(&format!("components.{idx}.qty"), &e.to_string()))?;
        if qty_thou <= 0 {
            return Err(field_err(
                &format!("components.{idx}.qty"),
                "Component quantity must be greater than zero.",
            ));
        }
        if comp.scrap_bp > 10_000 {
            return Err(field_err(
                &format!("components.{idx}.scrap_bp"),
                "Scrap cannot exceed 100% (10000 bps).",
            ));
        }
        validated.push(ValidatedBomComponent {
            component_item_id: comp_meta.id,
            qty_thousandths: qty_thou,
            scrap_bp: comp.scrap_bp,
        });
    }

    Ok((finished.id, validated, opt_trimmed(input.notes.clone())))
}

// ============================================================================
// BOM queries & commands
// ============================================================================

fn query_bom_by_id(conn: &Connection, bom_id: &str) -> Result<BomDto, AppError> {
    struct BomHeaderRow {
        id: String,
        finished_item_id: String,
        finished_item_name: String,
        finished_sku: Option<String>,
        finished_unit_code: String,
        version: u32,
        is_active: bool,
        notes: Option<String>,
        is_used: bool,
        created_at: String,
        updated_at: String,
    }

    let header: Option<BomHeaderRow> = conn
        .query_row(
            "SELECT b.id, b.finished_item_id, i.name, i.sku, i.unit_code,
                    b.version, b.is_active, b.notes,
                    EXISTS(SELECT 1 FROM production_orders po WHERE po.bom_id = b.id),
                    b.created_at, b.updated_at
             FROM boms b
             JOIN items i ON i.id = b.finished_item_id
             WHERE b.id = ?1",
            [bom_id],
            |r| {
                Ok(BomHeaderRow {
                    id: r.get(0)?,
                    finished_item_id: r.get(1)?,
                    finished_item_name: r.get(2)?,
                    finished_sku: r.get(3)?,
                    finished_unit_code: r.get(4)?,
                    version: u32::try_from(r.get::<_, i64>(5)?).unwrap_or(1),
                    is_active: r.get::<_, i64>(6)? != 0,
                    notes: r.get(7)?,
                    is_used: r.get::<_, i64>(8)? != 0,
                    created_at: r.get(9)?,
                    updated_at: r.get(10)?,
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("load_bom_header"))?;

    let header = header.ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "BOM not found.".into(),
        fields: None,
    })?;

    struct BomLineRaw {
        id: String,
        line_no: u32,
        component_item_id: String,
        component_item_name: String,
        component_sku: Option<String>,
        unit_code: String,
        qty_thousandths: i64,
        scrap_bp: u32,
        purchase_price_paise: i64,
    }

    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.line_no, c.component_item_id, i.name, i.sku, i.unit_code,
                    c.qty_thousandths, c.scrap_bp, i.purchase_price_paise
             FROM bom_components c
             JOIN items i ON i.id = c.component_item_id
             WHERE c.bom_id = ?1
             ORDER BY c.line_no",
        )
        .map_err(|_| AppError::internal("load_bom_lines_prep"))?;

    let raw_lines = stmt
        .query_map([&header.id], |r| {
            Ok(BomLineRaw {
                id: r.get(0)?,
                line_no: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(1),
                component_item_id: r.get(2)?,
                component_item_name: r.get(3)?,
                component_sku: r.get(4)?,
                unit_code: r.get(5)?,
                qty_thousandths: r.get(6)?,
                scrap_bp: u32::try_from(r.get::<_, i64>(7)?).unwrap_or(0),
                purchase_price_paise: r.get(8)?,
            })
        })
        .map_err(|_| AppError::internal("load_bom_lines_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("load_bom_lines_collect"))?;

    let mut components = Vec::with_capacity(raw_lines.len());
    for line in raw_lines {
        let stock_thou = get_stock_on_hand(conn, &line.component_item_id)?;
        let wac_paise = get_current_wac(conn, &line.component_item_id)?;
        components.push(BomComponentDto {
            id: line.id,
            line_no: line.line_no,
            component_item_id: line.component_item_id,
            component_item_name: line.component_item_name,
            component_sku: line.component_sku,
            unit_code: line.unit_code,
            qty: quantity_string(line.qty_thousandths),
            scrap_bp: line.scrap_bp,
            current_stock: quantity_string(stock_thou),
            wac_cost: money_string(wac_paise),
            purchase_price: money_string(line.purchase_price_paise),
        });
    }

    Ok(BomDto {
        id: header.id,
        finished_item_id: header.finished_item_id,
        finished_item_name: header.finished_item_name,
        finished_sku: header.finished_sku,
        finished_unit_code: header.finished_unit_code,
        version: header.version,
        is_active: header.is_active,
        notes: header.notes,
        is_used: header.is_used,
        created_at: header.created_at,
        updated_at: header.updated_at,
        components,
    })
}

fn insert_bom_version_tx(
    tx: &Connection,
    finished_item_id: &str,
    components: &[ValidatedBomComponent],
    notes: Option<&str>,
    dev_id: &str,
    now: &str,
) -> Result<String, AppError> {
    tx.execute(
        "UPDATE boms SET is_active = 0, updated_at = ?1 WHERE finished_item_id = ?2 AND is_active = 1",
        params![now, finished_item_id],
    )
    .map_err(|_| AppError::internal("deactivate_prior_bom"))?;

    let next_version: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(version), 0) + 1 FROM boms WHERE finished_item_id = ?1",
            [finished_item_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("next_bom_version"))?;

    let bom_id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO boms (id, finished_item_id, version, is_active, notes, device_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, ?6)",
        params![bom_id, finished_item_id, next_version, notes, dev_id, now],
    )
    .map_err(|_| AppError::internal("insert_bom"))?;

    for (idx, comp) in components.iter().enumerate() {
        let line_no = i64::try_from(idx + 1).unwrap_or(1);
        tx.execute(
            "INSERT INTO bom_components (
                id, bom_id, line_no, component_item_id, qty_thousandths, scrap_bp,
                device_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                uuid::Uuid::now_v7().to_string(),
                bom_id,
                line_no,
                comp.component_item_id,
                comp.qty_thousandths,
                i64::from(comp.scrap_bp),
                dev_id,
                now,
            ],
        )
        .map_err(|_| AppError::internal("insert_bom_component"))?;
    }

    record_audit(
        tx,
        "boms",
        &bom_id,
        "create",
        Some(dev_id),
        None,
        Some(
            &serde_json::json!({
                "finished_item_id": finished_item_id,
                "version": next_version,
                "components_count": components.len(),
            })
            .to_string(),
        ),
        dev_id,
    )
    .map_err(|_| AppError::internal("audit_create_bom"))?;

    Ok(bom_id)
}

pub fn create_bom(db: &Database, input: BomInput) -> Result<BomDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let (finished_item_id, components, notes) = validate_bom_input(&conn, &input)?;
    let now = chrono::Utc::now().to_rfc3339();

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("create_bom_tx"))?;

    let bom_id = insert_bom_version_tx(
        &tx,
        &finished_item_id,
        &components,
        notes.as_deref(),
        &dev_id,
        &now,
    )?;

    tx.commit()
        .map_err(|_| AppError::internal("create_bom_commit"))?;
    query_bom_by_id(&conn, &bom_id)
}

pub fn update_bom(db: &Database, id: String, input: BomInput) -> Result<BomDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let existing = query_bom_by_id(&conn, &id)?;
    let (finished_item_id, components, notes) = validate_bom_input(&conn, &input)?;
    if existing.finished_item_id != finished_item_id {
        return Err(field_err(
            "finished_item_id",
            "Cannot change finished item on an existing BOM.",
        ));
    }

    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("update_bom_tx"))?;

    let is_used: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM production_orders WHERE bom_id = ?1)",
            [&id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("check_bom_used"))?;

    let resulting_id = if is_used {
        insert_bom_version_tx(
            &tx,
            &finished_item_id,
            &components,
            notes.as_deref(),
            &dev_id,
            &now,
        )?
    } else {
        tx.execute(
            "UPDATE boms SET notes = ?1, updated_at = ?2 WHERE id = ?3",
            params![notes, now, id],
        )
        .map_err(|_| AppError::internal("update_bom_header"))?;
        tx.execute("DELETE FROM bom_components WHERE bom_id = ?1", [&id])
            .map_err(|_| AppError::internal("replace_bom_components"))?;
        for (idx, comp) in components.iter().enumerate() {
            let line_no = i64::try_from(idx + 1).unwrap_or(1);
            tx.execute(
                "INSERT INTO bom_components (
                    id, bom_id, line_no, component_item_id, qty_thousandths, scrap_bp,
                    device_id, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
                params![
                    uuid::Uuid::now_v7().to_string(),
                    id,
                    line_no,
                    comp.component_item_id,
                    comp.qty_thousandths,
                    i64::from(comp.scrap_bp),
                    dev_id,
                    now,
                ],
            )
            .map_err(|_| AppError::internal("reinsert_bom_component"))?;
        }

        record_audit(
            &tx,
            "boms",
            &id,
            "update",
            Some(&dev_id),
            Some(&serde_json::json!({ "version": existing.version }).to_string()),
            Some(
                &serde_json::json!({
                    "version": existing.version,
                    "components_count": components.len(),
                })
                .to_string(),
            ),
            &dev_id,
        )
        .map_err(|_| AppError::internal("audit_update_bom"))?;

        id
    };

    tx.commit()
        .map_err(|_| AppError::internal("update_bom_commit"))?;
    query_bom_by_id(&conn, &resulting_id)
}

pub fn set_bom_active(db: &Database, id: String, is_active: bool) -> Result<BomDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let existing = query_bom_by_id(&conn, &id)?;
    let now = chrono::Utc::now().to_rfc3339();

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("toggle_bom_tx"))?;

    if is_active {
        tx.execute(
            "UPDATE boms SET is_active = 0, updated_at = ?1
             WHERE finished_item_id = ?2 AND is_active = 1 AND id != ?3",
            params![now, existing.finished_item_id, id],
        )
        .map_err(|_| AppError::internal("deactivate_sibling_boms"))?;
    }

    tx.execute(
        "UPDATE boms SET is_active = ?1, updated_at = ?2 WHERE id = ?3",
        params![i64::from(is_active), now, id],
    )
    .map_err(|_| AppError::internal("toggle_bom_update"))?;

    record_audit(
        &tx,
        "boms",
        &id,
        if is_active { "restore" } else { "delete" },
        Some(&dev_id),
        Some(&serde_json::json!({ "is_active": existing.is_active }).to_string()),
        Some(&serde_json::json!({ "is_active": is_active }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_toggle_bom"))?;

    tx.commit()
        .map_err(|_| AppError::internal("toggle_bom_commit"))?;
    query_bom_by_id(&conn, &id)
}

pub fn get_bom(db: &Database, id: String) -> Result<BomDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    query_bom_by_id(&conn, &id)
}

pub fn list_boms(db: &Database, input: ListBomsInput) -> Result<ListBomsResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;

    let mut where_clauses = Vec::new();
    let mut sql_params: Vec<Value> = Vec::new();

    if input.active_only.unwrap_or(false) {
        where_clauses.push("b.is_active = 1".to_string());
    }
    if let Some(fid) = opt_trimmed(input.finished_item_id) {
        sql_params.push(Value::Text(fid));
        where_clauses.push(format!("b.finished_item_id = ?{}", sql_params.len()));
    }
    if let Some(search) = opt_trimmed(input.search) {
        let pat = format!("%{}%", escape_like(&search));
        sql_params.push(Value::Text(pat.clone()));
        let p1 = sql_params.len();
        sql_params.push(Value::Text(pat));
        let p2 = sql_params.len();
        where_clauses.push(format!(
            "(i.name LIKE ?{p1} ESCAPE '\\' OR COALESCE(i.sku, '') LIKE ?{p2} ESCAPE '\\')"
        ));
    }

    let where_sql = if where_clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", where_clauses.join(" AND "))
    };

    let count_sql = format!(
        "SELECT COUNT(*) FROM boms b JOIN items i ON i.id = b.finished_item_id {where_sql}"
    );
    let total: u32 = conn
        .query_row(
            &count_sql,
            rusqlite::params_from_iter(sql_params.iter()),
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("count_boms"))?;

    let limit = i64::from(input.limit.unwrap_or(100).clamp(1, 500));
    let offset = i64::from(input.offset.unwrap_or(0));
    sql_params.push(Value::Integer(limit));
    let l_idx = sql_params.len();
    sql_params.push(Value::Integer(offset));
    let o_idx = sql_params.len();

    let list_sql = format!(
        "SELECT b.id FROM boms b JOIN items i ON i.id = b.finished_item_id
         {where_sql}
         ORDER BY i.name ASC, b.version DESC
         LIMIT ?{l_idx} OFFSET ?{o_idx}"
    );

    let mut stmt = conn
        .prepare(&list_sql)
        .map_err(|_| AppError::internal("list_boms_prep"))?;
    let ids = stmt
        .query_map(rusqlite::params_from_iter(sql_params.iter()), |r| {
            r.get::<_, String>(0)
        })
        .map_err(|_| AppError::internal("list_boms_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_boms_collect"))?;

    let mut items = Vec::with_capacity(ids.len());
    for bid in ids {
        items.push(query_bom_by_id(&conn, &bid)?);
    }
    Ok(ListBomsResult { items, total })
}

// ============================================================================
// Feasibility Calculator ("Can I produce N units?")
// ============================================================================

struct BomComponentCostMeta {
    component_item_id: String,
    component_item_name: String,
    unit_code: String,
    bom_qty_thou: i64,
    scrap_bp: u32,
    purchase_price_paise: i64,
}

fn load_bom_components_meta(
    conn: &Connection,
    bom_id: &str,
) -> Result<Vec<BomComponentCostMeta>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT c.component_item_id, i.name, i.unit_code,
                    c.qty_thousandths, c.scrap_bp, i.purchase_price_paise
             FROM bom_components c
             JOIN items i ON i.id = c.component_item_id
             WHERE c.bom_id = ?1
             ORDER BY c.line_no",
        )
        .map_err(|_| AppError::internal("bom_comp_meta_prep"))?;

    let rows = stmt
        .query_map([bom_id], |r| {
            Ok(BomComponentCostMeta {
                component_item_id: r.get(0)?,
                component_item_name: r.get(1)?,
                unit_code: r.get(2)?,
                bom_qty_thou: r.get(3)?,
                scrap_bp: u32::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
                purchase_price_paise: r.get(5)?,
            })
        })
        .map_err(|_| AppError::internal("bom_comp_meta_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("bom_comp_meta_collect"))?;
    Ok(rows)
}

fn compute_feasibility_for_bom(
    conn: &Connection,
    bom_id: &str,
    qty_thou: i64,
) -> Result<ProductionFeasibilityDto, AppError> {
    compute_feasibility_for_bom_in(conn, bom_id, qty_thou, None)
}

fn compute_feasibility_for_bom_in(
    conn: &Connection,
    bom_id: &str,
    qty_thou: i64,
    warehouse_id: Option<&str>,
) -> Result<ProductionFeasibilityDto, AppError> {
    let bom_hdr: Option<(String, String, String, u32)> = conn
        .query_row(
            "SELECT b.finished_item_id, i.name, i.unit_code, b.version
             FROM boms b JOIN items i ON i.id = b.finished_item_id
             WHERE b.id = ?1",
            [bom_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    u32::try_from(r.get::<_, i64>(3)?).unwrap_or(1),
                ))
            },
        )
        .optional()
        .map_err(|_| AppError::internal("feasibility_bom_hdr"))?;

    let (finished_item_id, finished_item_name, finished_unit_code, bom_version) =
        bom_hdr.ok_or_else(|| field_err("bom_id", "BOM not found."))?;

    let (policy, metas) = {
        let (wh, _) = crate::services::inventory::resolve_warehouse_pub(conn, warehouse_id)?;
        let policy = crate::services::inventory::load_negative_stock_policy_for(conn, &wh)?;
        let metas = load_bom_components_meta(conn, bom_id)?;
        (policy, metas)
    };

    let mut has_shortage = false;
    let mut cost_estimated = false;
    let mut has_zero_cost = false;
    let mut total_components_paise: i64 = 0;
    let mut out_components = Vec::with_capacity(metas.len());

    for meta in metas {
        let req_thou = compute_consumed_qty_thousandths(meta.bom_qty_thou, qty_thou, meta.scrap_bp)
            .map_err(|e| AppError {
                code: "VALIDATION_ERROR".into(),
                message: e.to_string(),
                fields: None,
            })?;
        let avail_thou = crate::services::inventory::get_stock_on_hand_in(
            conn,
            &meta.component_item_id,
            warehouse_id,
        )?;
        let shortfall_thou = (req_thou - avail_thou).max(0);
        if shortfall_thou > 0 {
            has_shortage = true;
        }

        let wac_paise = crate::services::inventory::get_current_wac_in(
            conn,
            &meta.component_item_id,
            warehouse_id,
        )?;
        let (unit_cost_paise, is_est, zero_cost) = if wac_paise > 0 {
            (wac_paise, false, false)
        } else if meta.purchase_price_paise > 0 {
            (meta.purchase_price_paise, true, false)
        } else {
            (0, false, true)
        };
        if is_est {
            cost_estimated = true;
        }
        if zero_cost {
            has_zero_cost = true;
        }

        let line_num = u128::try_from(req_thou)
            .ok()
            .and_then(|q| u128::try_from(unit_cost_paise).ok().map(|c| (q, c)))
            .and_then(|(q, c)| q.checked_mul(c))
            .unwrap_or(0);
        let line_cost_paise = i64::try_from(div_round_half_up(line_num, 1000)).unwrap_or(0);
        total_components_paise = total_components_paise.saturating_add(line_cost_paise);

        out_components.push(ProductionFeasibilityComponentDto {
            component_item_id: meta.component_item_id,
            component_item_name: meta.component_item_name,
            unit_code: meta.unit_code,
            bom_qty: quantity_string(meta.bom_qty_thou),
            scrap_bp: meta.scrap_bp,
            required_qty: quantity_string(req_thou),
            available_qty: quantity_string(avail_thou),
            shortfall_qty: quantity_string(shortfall_thou),
            unit_cost: money_string(unit_cost_paise),
            line_cost: money_string(line_cost_paise),
            is_cost_estimated: is_est,
            has_zero_cost: zero_cost,
        });
    }

    let blocked_by_policy = has_shortage && policy == NegativeStockPolicy::Block;
    let requires_warning_confirmation = has_shortage && policy == NegativeStockPolicy::Warn;
    let can_produce = !blocked_by_policy && !has_zero_cost;

    Ok(ProductionFeasibilityDto {
        finished_item_id,
        finished_item_name,
        finished_unit_code,
        bom_id: bom_id.to_owned(),
        bom_version,
        requested_qty: quantity_string(qty_thou),
        negative_stock_policy: policy.as_str().to_owned(),
        can_produce,
        has_shortage,
        requires_warning_confirmation,
        blocked_by_policy,
        cost_estimated,
        has_zero_cost,
        estimated_components_cost: money_string(total_components_paise),
        components: out_components,
    })
}

pub fn check_production_feasibility(
    db: &Database,
    finished_item_id: String,
    qty: String,
) -> Result<ProductionFeasibilityDto, AppError> {
    let qty_thou =
        parse_quantity_thousandths(&qty).map_err(|e| field_err("qty", &e.to_string()))?;
    if qty_thou <= 0 {
        return Err(field_err("qty", "Quantity must be greater than zero."));
    }

    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let active_bom_id: Option<String> = conn
        .query_row(
            "SELECT id FROM boms WHERE finished_item_id = ?1 AND is_active = 1 LIMIT 1",
            [finished_item_id.trim()],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("find_active_bom"))?;

    let bom_id = active_bom_id.ok_or_else(|| {
        field_err(
            "finished_item_id",
            "No active BOM exists for the selected finished item.",
        )
    })?;
    compute_feasibility_for_bom(&conn, &bom_id, qty_thou)
}

// ============================================================================
// Production Order Lifecycle
// ============================================================================

fn query_production_order_by_id(
    conn: &Connection,
    order_id: &str,
) -> Result<ProductionOrderDto, AppError> {
    struct OrderRow {
        id: String,
        series_id: String,
        doc_number: Option<String>,
        status: String,
        bom_id: String,
        bom_version: u32,
        finished_item_id: String,
        finished_item_name: String,
        finished_sku: Option<String>,
        finished_unit_code: String,
        financial_year_id: String,
        planned_qty_thou: i64,
        produced_qty_thou: Option<i64>,
        start_date: String,
        completion_date: Option<String>,
        labour_cost_paise: i64,
        overhead_cost_paise: i64,
        total_cost_paise: i64,
        unit_cost_paise: i64,
        rounding_remainder_paise: i64,
        cost_estimated: bool,
        wastage_qty_thou: Option<i64>,
        wastage_notes: Option<String>,
        notes: Option<String>,
        cancel_reason: Option<String>,
        started_at: Option<String>,
        completed_at: Option<String>,
        cancelled_at: Option<String>,
        created_at: String,
        updated_at: String,
        warehouse_id: Option<String>,
        warehouse_name: Option<String>,
        finished_batch_no: Option<String>,
        finished_expiry_date: Option<String>,
    }

    let row: Option<OrderRow> = conn
        .query_row(
            "SELECT po.id, po.series_id, po.doc_number, po.status, po.bom_id, po.bom_version,
                    po.finished_item_id, i.name, i.sku, i.unit_code, po.financial_year_id,
                    po.planned_qty_thousandths, po.produced_qty_thousandths, po.start_date,
                    po.completion_date, po.labour_cost_paise, po.overhead_cost_paise,
                    po.total_cost_paise, po.unit_cost_paise, po.rounding_remainder_paise,
                    po.cost_estimated, po.wastage_qty_thousandths, po.wastage_notes,
                    po.notes, po.cancel_reason, po.started_at, po.completed_at,
                    po.cancelled_at, po.created_at, po.updated_at,
                    po.warehouse_id, w.name,
                    po.finished_batch_no, po.finished_expiry_date
             FROM production_orders po
             JOIN items i ON i.id = po.finished_item_id
             LEFT JOIN warehouses w ON w.id = po.warehouse_id
             WHERE po.id = ?1",
            [order_id],
            |r| {
                Ok(OrderRow {
                    id: r.get(0)?,
                    series_id: r.get(1)?,
                    doc_number: r.get(2)?,
                    status: r.get(3)?,
                    bom_id: r.get(4)?,
                    bom_version: u32::try_from(r.get::<_, i64>(5)?).unwrap_or(1),
                    finished_item_id: r.get(6)?,
                    finished_item_name: r.get(7)?,
                    finished_sku: r.get(8)?,
                    finished_unit_code: r.get(9)?,
                    financial_year_id: r.get(10)?,
                    planned_qty_thou: r.get(11)?,
                    produced_qty_thou: r.get(12)?,
                    start_date: r.get(13)?,
                    completion_date: r.get(14)?,
                    labour_cost_paise: r.get(15)?,
                    overhead_cost_paise: r.get(16)?,
                    total_cost_paise: r.get(17)?,
                    unit_cost_paise: r.get(18)?,
                    rounding_remainder_paise: r.get(19)?,
                    cost_estimated: r.get::<_, i64>(20)? != 0,
                    wastage_qty_thou: r.get(21)?,
                    wastage_notes: r.get(22)?,
                    notes: r.get(23)?,
                    cancel_reason: r.get(24)?,
                    started_at: r.get(25)?,
                    completed_at: r.get(26)?,
                    cancelled_at: r.get(27)?,
                    created_at: r.get(28)?,
                    updated_at: r.get(29)?,
                    warehouse_id: r.get(30)?,
                    warehouse_name: r.get(31)?,
                    finished_batch_no: r.get(32)?,
                    finished_expiry_date: r.get(33)?,
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("load_production_order"))?;

    let o = row.ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Production order not found.".into(),
        fields: None,
    })?;

    let mut stmt = conn
        .prepare(
            "SELECT id, line_no, component_item_id, item_name_snapshot, unit_code_snapshot,
                    bom_qty_thousandths, scrap_bp, required_qty_thousandths,
                    consumed_qty_thousandths, unit_cost_paise, line_cost_paise, is_cost_estimated,
                    batch_no, expiry_date
             FROM production_order_components
             WHERE production_order_id = ?1
             ORDER BY line_no",
        )
        .map_err(|_| AppError::internal("load_po_comp_prep"))?;

    let mut components = stmt
        .query_map([&o.id], |r| {
            Ok(ProductionOrderComponentDto {
                id: r.get(0)?,
                line_no: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(1),
                component_item_id: r.get(2)?,
                item_name_snapshot: r.get(3)?,
                unit_code_snapshot: r.get(4)?,
                bom_qty: quantity_string(r.get(5)?),
                scrap_bp: u32::try_from(r.get::<_, i64>(6)?).unwrap_or(0),
                required_qty: quantity_string(r.get(7)?),
                consumed_qty: quantity_string(r.get(8)?),
                unit_cost: money_string(r.get(9)?),
                line_cost: money_string(r.get(10)?),
                is_cost_estimated: r.get::<_, i64>(11)? != 0,
                batch_no: r.get(12)?,
                expiry_date: r.get(13)?,
            })
        })
        .map_err(|_| AppError::internal("load_po_comp_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("load_po_comp_collect"))?;

    // For draft/in_progress orders (before completion snapshot exists), derive expected preview lines from the BOM
    if components.is_empty() {
        let feas = compute_feasibility_for_bom_in(
            conn,
            &o.bom_id,
            o.planned_qty_thou,
            o.warehouse_id.as_deref(),
        )?;
        components = feas
            .components
            .into_iter()
            .enumerate()
            .map(|(i, c)| ProductionOrderComponentDto {
                id: format!("preview-{i}"),
                line_no: u32::try_from(i + 1).unwrap_or(1),
                component_item_id: c.component_item_id,
                item_name_snapshot: c.component_item_name,
                unit_code_snapshot: c.unit_code,
                bom_qty: c.bom_qty,
                scrap_bp: c.scrap_bp,
                required_qty: c.required_qty.clone(),
                consumed_qty: c.required_qty,
                unit_cost: c.unit_cost,
                line_cost: c.line_cost,
                is_cost_estimated: c.is_cost_estimated,
                batch_no: None,
                expiry_date: None,
            })
            .collect();
    }

    Ok(ProductionOrderDto {
        id: o.id,
        series_id: o.series_id,
        doc_number: o.doc_number,
        status: o.status,
        bom_id: o.bom_id,
        bom_version: o.bom_version,
        finished_item_id: o.finished_item_id,
        finished_item_name: o.finished_item_name,
        finished_sku: o.finished_sku,
        finished_unit_code: o.finished_unit_code,
        financial_year_id: o.financial_year_id,
        planned_qty: quantity_string(o.planned_qty_thou),
        produced_qty: o.produced_qty_thou.map(quantity_string),
        start_date: o.start_date,
        completion_date: o.completion_date,
        labour_cost: money_string(o.labour_cost_paise),
        overhead_cost: money_string(o.overhead_cost_paise),
        total_cost: money_string(o.total_cost_paise),
        unit_cost: money_string(o.unit_cost_paise),
        rounding_remainder: money_string(o.rounding_remainder_paise),
        cost_estimated: o.cost_estimated,
        wastage_qty: o.wastage_qty_thou.map(quantity_string),
        wastage_notes: o.wastage_notes,
        notes: o.notes,
        cancel_reason: o.cancel_reason,
        started_at: o.started_at,
        completed_at: o.completed_at,
        cancelled_at: o.cancelled_at,
        created_at: o.created_at,
        updated_at: o.updated_at,
        warehouse_id: o.warehouse_id,
        warehouse_name: o.warehouse_name,
        finished_batch_no: o.finished_batch_no,
        finished_expiry_date: o.finished_expiry_date,
        components,
    })
}

struct ValidatedOrderDraft {
    series_id: String,
    bom_id: String,
    bom_version: u32,
    finished_item_id: String,
    planned_qty_thou: i64,
    labour_paise: i64,
    overhead_paise: i64,
    notes: Option<String>,
    warehouse_id: String,
}

fn validate_production_draft(
    conn: &Connection,
    input: &ProductionOrderInput,
) -> Result<ValidatedOrderDraft, AppError> {
    check_fy_open_and_date(
        conn,
        &input.financial_year_id,
        input.start_date.trim(),
        "start_date",
    )?;
    let finished = load_tracked_item(conn, &input.finished_item_id, "finished_item_id")?;

    let (bom_id, bom_finished_id, bom_version, bom_active): (String, String, u32, bool) =
        if let Some(bid) = opt_trimmed(input.bom_id.clone()) {
            conn.query_row(
                "SELECT id, finished_item_id, version, is_active FROM boms WHERE id = ?1",
                [&bid],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        u32::try_from(r.get::<_, i64>(2)?).unwrap_or(1),
                        r.get::<_, i64>(3)? != 0,
                    ))
                },
            )
            .optional()
            .map_err(|_| AppError::internal("lookup_draft_bom"))?
            .ok_or_else(|| field_err("bom_id", "Selected BOM not found."))?
        } else {
            conn.query_row(
                "SELECT id, finished_item_id, version, is_active FROM boms
                 WHERE finished_item_id = ?1 AND is_active = 1 LIMIT 1",
                [&finished.id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        u32::try_from(r.get::<_, i64>(2)?).unwrap_or(1),
                        r.get::<_, i64>(3)? != 0,
                    ))
                },
            )
            .optional()
            .map_err(|_| AppError::internal("lookup_active_bom"))?
            .ok_or_else(|| {
                field_err(
                    "finished_item_id",
                    "Create an active BOM for this item before creating a production order.",
                )
            })?
        };

    if bom_finished_id != finished.id {
        return Err(field_err(
            "bom_id",
            "BOM finished item must match production order finished item.",
        ));
    }
    if !bom_active {
        return Err(field_err("bom_id", "Selected BOM version is inactive."));
    }

    let planned_qty_thou = parse_quantity_thousandths(&input.planned_qty)
        .map_err(|e| field_err("planned_qty", &e.to_string()))?;
    if planned_qty_thou <= 0 {
        return Err(field_err(
            "planned_qty",
            "Planned quantity must be greater than zero.",
        ));
    }

    let labour_paise = parse_money(input.labour_cost.trim())
        .map_err(|_| field_err("labour_cost", "Invalid labour cost."))?;
    if labour_paise < 0 {
        return Err(field_err("labour_cost", "Labour cost cannot be negative."));
    }
    let overhead_paise = parse_money(input.overhead_cost.trim())
        .map_err(|_| field_err("overhead_cost", "Invalid overhead cost."))?;
    if overhead_paise < 0 {
        return Err(field_err(
            "overhead_cost",
            "Overhead cost cannot be negative.",
        ));
    }

    let series_id = resolve_production_series_id(
        conn,
        opt_trimmed(input.series_id.clone()).as_deref(),
        &input.financial_year_id,
    )?;

    let (warehouse_id, _) = crate::services::inventory::resolve_warehouse_pub(
        conn,
        opt_trimmed(input.warehouse_id.clone()).as_deref(),
    )?;

    Ok(ValidatedOrderDraft {
        series_id,
        bom_id,
        bom_version,
        finished_item_id: finished.id,
        planned_qty_thou,
        labour_paise,
        overhead_paise,
        notes: opt_trimmed(input.notes.clone()),
        warehouse_id,
    })
}

pub fn create_production_order_draft(
    db: &Database,
    input: ProductionOrderInput,
) -> Result<ProductionOrderDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    if let Some(idem) = opt_trimmed(input.idempotency_key.clone()) {
        let existing_id: Option<String> = conn
            .query_row(
                "SELECT id FROM production_orders WHERE idempotency_key = ?1",
                [&idem],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| AppError::internal("po_idem_check"))?;
        if let Some(id) = existing_id {
            return query_production_order_by_id(&conn, &id);
        }
    }

    let v = validate_production_draft(&conn, &input)?;
    let now = chrono::Utc::now().to_rfc3339();
    let id = uuid::Uuid::now_v7().to_string();
    let idem = opt_trimmed(input.idempotency_key);

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("create_po_tx"))?;

    tx.execute(
        "INSERT INTO production_orders (
            id, series_id, status, bom_id, bom_version, finished_item_id, financial_year_id,
            planned_qty_thousandths, start_date, labour_cost_paise, overhead_cost_paise,
            notes, idempotency_key, device_id, created_at, updated_at, warehouse_id,
            finished_batch_no, finished_expiry_date
         ) VALUES (?1, ?2, 'draft', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14, ?15,
                   ?16, ?17)",
        params![
            id,
            v.series_id,
            v.bom_id,
            i64::from(v.bom_version),
            v.finished_item_id,
            input.financial_year_id.trim(),
            v.planned_qty_thou,
            input.start_date.trim(),
            v.labour_paise,
            v.overhead_paise,
            v.notes,
            idem,
            dev_id,
            now,
            v.warehouse_id,
            opt_trimmed(input.finished_batch_no.clone()),
            opt_trimmed(input.finished_expiry_date.clone()),
        ],
    )
    .map_err(|_| AppError::internal("insert_po_draft"))?;

    record_audit(
        &tx,
        "production_orders",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "status": "draft",
                "finished_item_id": v.finished_item_id,
                "planned_qty_thousandths": v.planned_qty_thou,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_create_po"))?;

    tx.commit()
        .map_err(|_| AppError::internal("create_po_commit"))?;
    query_production_order_by_id(&conn, &id)
}

pub fn update_production_order_draft(
    db: &Database,
    id: String,
    input: ProductionOrderInput,
) -> Result<ProductionOrderDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let existing = query_production_order_by_id(&conn, &id)?;
    if existing.status != "draft" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Only draft production orders can be edited.".into(),
            fields: None,
        });
    }

    let v = validate_production_draft(&conn, &input)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("update_po_tx"))?;

    tx.execute(
        "UPDATE production_orders SET
            series_id = ?1, bom_id = ?2, bom_version = ?3, finished_item_id = ?4,
            financial_year_id = ?5, planned_qty_thousandths = ?6, start_date = ?7,
            labour_cost_paise = ?8, overhead_cost_paise = ?9, notes = ?10, updated_at = ?11,
            warehouse_id = ?13, finished_batch_no = ?14, finished_expiry_date = ?15
         WHERE id = ?12",
        params![
            v.series_id,
            v.bom_id,
            i64::from(v.bom_version),
            v.finished_item_id,
            input.financial_year_id.trim(),
            v.planned_qty_thou,
            input.start_date.trim(),
            v.labour_paise,
            v.overhead_paise,
            v.notes,
            now,
            id,
            v.warehouse_id,
            opt_trimmed(input.finished_batch_no.clone()),
            opt_trimmed(input.finished_expiry_date.clone()),
        ],
    )
    .map_err(|_| AppError::internal("update_po_exec"))?;

    record_audit(
        &tx,
        "production_orders",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "planned_qty": existing.planned_qty }).to_string()),
        Some(&serde_json::json!({ "planned_qty_thousandths": v.planned_qty_thou }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_update_po"))?;

    tx.commit()
        .map_err(|_| AppError::internal("update_po_commit"))?;
    query_production_order_by_id(&conn, &id)
}

fn check_shortage_policy_gate(
    feas: &ProductionFeasibilityDto,
    allow_warn: bool,
) -> Result<(), AppError> {
    if feas.blocked_by_policy {
        let first_short = feas
            .components
            .iter()
            .find(|c| c.shortfall_qty != "0")
            .map(|c| {
                format!(
                    "{} (need {} {}, available {})",
                    c.component_item_name, c.required_qty, c.unit_code, c.available_qty
                )
            })
            .unwrap_or_default();
        return Err(AppError {
            code: "INSUFFICIENT_STOCK".into(),
            message: format!(
                "Insufficient component stock under strict 'block' policy: {first_short}."
            ),
            fields: None,
        });
    }
    if feas.requires_warning_confirmation && !allow_warn {
        return Err(AppError {
            code: "NEGATIVE_STOCK_WARNING".into(),
            message: "Component stock is insufficient and will go negative under 'warn' policy. Confirm to proceed.".into(),
            fields: None,
        });
    }
    Ok(())
}

pub fn start_production_order(
    db: &Database,
    input: StartProductionOrderInput,
) -> Result<ProductionOrderDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let existing = query_production_order_by_id(&conn, &input.id)?;
    if existing.status != "draft" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "Only draft production orders can be started.".into(),
            fields: None,
        });
    }
    check_fy_open_and_date(
        &conn,
        &existing.financial_year_id,
        &existing.start_date,
        "start_date",
    )?;

    let planned_thou = parse_quantity_thousandths(&existing.planned_qty)
        .map_err(|_| AppError::internal("start_po_qty"))?;
    let feas = compute_feasibility_for_bom_in(
        &conn,
        &existing.bom_id,
        planned_thou,
        existing.warehouse_id.as_deref(),
    )?;
    check_shortage_policy_gate(&feas, input.allow_negative_stock_warning)?;

    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("start_po_tx"))?;

    let (prefix, next_number): (String, i64) = tx
        .query_row(
            "SELECT prefix, next_number FROM document_series WHERE id = ?1",
            [&existing.series_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::internal("alloc_prod_series_read"))?;
    let doc_number = format!("{prefix}-{next_number:04}");

    tx.execute(
        "UPDATE document_series SET next_number = next_number + 1, updated_at = ?1 WHERE id = ?2",
        params![now, existing.series_id],
    )
    .map_err(|_| AppError::internal("alloc_prod_series_bump"))?;

    tx.execute(
        "UPDATE production_orders SET doc_number = ?1, status = 'in_progress', started_at = ?2, updated_at = ?2
         WHERE id = ?3",
        params![doc_number, now, input.id],
    )
    .map_err(|_| AppError::internal("start_po_update"))?;

    record_audit(
        &tx,
        "production_orders",
        &input.id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": "draft" }).to_string()),
        Some(&serde_json::json!({ "status": "in_progress", "doc_number": doc_number }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_start_po"))?;

    tx.commit()
        .map_err(|_| AppError::internal("start_po_commit"))?;
    query_production_order_by_id(&conn, &input.id)
}

pub type BeforeCommitHook<'a> = &'a dyn Fn(&Connection) -> Result<(), AppError>;

/// Completes an `in_progress` production order atomically inside a single transaction,
/// with an optional internal test hook executed before commit to verify full rollback.
pub fn complete_production_order_with_hook(
    db: &Database,
    input: CompleteProductionOrderInput,
    before_commit_hook: Option<BeforeCommitHook<'_>>,
) -> Result<ProductionOrderDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let existing = query_production_order_by_id(&conn, &input.id)?;
    if existing.status != "in_progress" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "Only in-progress production orders can be completed.".into(),
            fields: None,
        });
    }

    check_fy_open_and_date(
        &conn,
        &existing.financial_year_id,
        input.completion_date.trim(),
        "completion_date",
    )?;
    if input.completion_date.trim() < existing.start_date.as_str() {
        return Err(field_err(
            "completion_date",
            "Completion date cannot precede the order start date.",
        ));
    }

    let planned_thou = parse_quantity_thousandths(&existing.planned_qty)
        .map_err(|_| AppError::internal("complete_planned_qty"))?;
    let produced_str =
        opt_trimmed(input.produced_qty).unwrap_or_else(|| existing.planned_qty.clone());
    let produced_thou = parse_quantity_thousandths(&produced_str)
        .map_err(|e| field_err("produced_qty", &e.to_string()))?;
    if produced_thou <= 0 {
        return Err(field_err(
            "produced_qty",
            "Produced quantity must be greater than zero.",
        ));
    }

    let labour_paise = match opt_trimmed(input.labour_cost) {
        Some(s) => parse_money(&s).map_err(|_| field_err("labour_cost", "Invalid labour cost."))?,
        None => parse_money(&existing.labour_cost)
            .map_err(|_| AppError::internal("existing_labour_cost"))?,
    };
    if labour_paise < 0 {
        return Err(field_err("labour_cost", "Labour cost cannot be negative."));
    }
    let overhead_paise = match opt_trimmed(input.overhead_cost) {
        Some(s) => {
            parse_money(&s).map_err(|_| field_err("overhead_cost", "Invalid overhead cost."))?
        }
        None => parse_money(&existing.overhead_cost)
            .map_err(|_| AppError::internal("existing_overhead_cost"))?,
    };
    if overhead_paise < 0 {
        return Err(field_err(
            "overhead_cost",
            "Overhead cost cannot be negative.",
        ));
    }

    let wastage_thou = match opt_trimmed(input.wastage_qty) {
        Some(s) => Some(
            parse_quantity_thousandths(&s).map_err(|e| field_err("wastage_qty", &e.to_string()))?,
        ),
        None => None,
    };
    let wastage_notes = opt_trimmed(input.wastage_notes);

    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("complete_po_tx"))?;

    let (order_wh, _) =
        crate::services::inventory::resolve_warehouse_pub(&tx, existing.warehouse_id.as_deref())?;
    let policy = crate::services::inventory::load_negative_stock_policy_for(&tx, &order_wh)?;
    let metas = load_bom_components_meta(&tx, &existing.bom_id)?;
    let mut cost_inputs = Vec::with_capacity(metas.len());
    let mut available_by_comp = Vec::with_capacity(metas.len());

    for meta in &metas {
        let avail = crate::services::inventory::get_stock_on_hand_in(
            &tx,
            &meta.component_item_id,
            Some(&order_wh),
        )?;
        let wac = crate::services::inventory::get_current_wac_in(
            &tx,
            &meta.component_item_id,
            Some(&order_wh),
        )?;
        available_by_comp.push(avail);
        cost_inputs.push(BomCostComponentInput {
            bom_qty_thou: meta.bom_qty_thou,
            scrap_bp: meta.scrap_bp,
            wac_paise: wac,
            purchase_price_paise: meta.purchase_price_paise,
        });
    }

    let rollup = calculate_production_cost_rollup(
        produced_thou,
        labour_paise,
        overhead_paise,
        &cost_inputs,
    )
    .map_err(|err| match err {
        ManufacturingMathError::ZeroComponentCost { index } => {
            let name = metas
                .get(index)
                .map(|m| m.component_item_name.as_str())
                .unwrap_or("Component");
            field_err(
                &format!("components.{index}.component_item_id"),
                &format!(
                    "Cannot complete production: {name} has zero weighted average cost and zero purchase price."
                ),
            )
        }
        other => AppError {
            code: "VALIDATION_ERROR".into(),
            message: other.to_string(),
            fields: None,
        },
    })?;

    // Explicit warn check before creating movements
    if policy == NegativeStockPolicy::Warn && !input.allow_negative_stock_warning {
        for (idx, line_res) in rollup.lines.iter().enumerate() {
            if available_by_comp[idx] < line_res.consumed_qty_thou {
                return Err(AppError {
                    code: "NEGATIVE_STOCK_WARNING".into(),
                    message: format!(
                        "Completing production will drop {} below zero. Confirm to proceed.",
                        metas[idx].component_item_name
                    ),
                    fields: None,
                });
            }
        }
    }

    let comp_date = input.completion_date.trim().to_owned();

    // B05: a component batch may be supplied per component item; the same
    // batch is used for every consume movement of that component.
    let mut component_batches: std::collections::BTreeMap<String, (String, Option<String>)> =
        std::collections::BTreeMap::new();
    if let Some(entries) = input.component_batches.as_ref() {
        for entry in entries {
            let batch_no = entry.batch_no.trim();
            if batch_no.is_empty() {
                continue;
            }
            if let Some(exp) = entry
                .expiry_date
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                billing_core::ledger::validate_iso_date(exp).map_err(|_| {
                    field_err(
                        "component_batches.expiry_date",
                        "Use YYYY-MM-DD format for the expiry date.",
                    )
                })?;
            }
            component_batches.insert(
                entry.component_item_id.trim().to_owned(),
                (
                    batch_no.to_owned(),
                    entry
                        .expiry_date
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned),
                ),
            );
        }
    }
    let finished_batch_no =
        opt_trimmed(input.finished_batch_no.clone()).or_else(|| existing.finished_batch_no.clone());
    let finished_expiry_date = opt_trimmed(input.finished_expiry_date.clone())
        .or_else(|| existing.finished_expiry_date.clone());

    let mut snapshot_ids = Vec::with_capacity(metas.len());
    let mut movements: Vec<RecordStockMovementParams<'_>> = Vec::with_capacity(metas.len() + 1);

    for (idx, meta) in metas.iter().enumerate() {
        let line_res = &rollup.lines[idx];
        let required_thou =
            compute_consumed_qty_thousandths(meta.bom_qty_thou, planned_thou, meta.scrap_bp)
                .map_err(|_| AppError::internal("po_req_qty"))?;
        let snap_id = uuid::Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO production_order_components (
                id, production_order_id, line_no, component_item_id,
                item_name_snapshot, unit_code_snapshot, bom_qty_thousandths, scrap_bp,
                required_qty_thousandths, consumed_qty_thousandths, unit_cost_paise,
                line_cost_paise, is_cost_estimated, batch_no, expiry_date,
                device_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?17)",
            params![
                snap_id,
                input.id,
                i64::try_from(idx + 1).unwrap_or(1),
                meta.component_item_id,
                meta.component_item_name,
                meta.unit_code,
                meta.bom_qty_thou,
                i64::from(meta.scrap_bp),
                required_thou,
                line_res.consumed_qty_thou,
                line_res.unit_cost_paise,
                line_res.line_cost_paise,
                i64::from(line_res.is_estimated),
                component_batches
                    .get(&meta.component_item_id)
                    .map(|(batch, _)| batch.clone()),
                component_batches
                    .get(&meta.component_item_id)
                    .and_then(|(_, exp)| exp.clone()),
                dev_id,
                now,
            ],
        )
        .map_err(|_| AppError::internal("insert_po_comp_snap"))?;
        snapshot_ids.push(snap_id);
    }

    for (idx, meta) in metas.iter().enumerate() {
        movements.push(RecordStockMovementParams {
            item_id: &meta.component_item_id,
            warehouse_id: Some(&order_wh),
            movement_date: &comp_date,
            direction: StockDirection::Out,
            quantity_thousandths: rollup.lines[idx].consumed_qty_thou,
            source_doc_type: "production_consume",
            source_doc_id: Some(&input.id),
            source_line_id: Some(&snapshot_ids[idx]),
            unit_cost_paise: 0,
            outward_cost_mode: OutwardCostMode::IssueAtCurrentWac,
            reason: existing.doc_number.as_deref(),
            batch_no: component_batches
                .get(&meta.component_item_id)
                .map(|(batch, _)| batch.as_str()),
            serial_no: None,
            expiry_date: component_batches
                .get(&meta.component_item_id)
                .and_then(|(_, exp)| exp.as_deref()),
            idempotency_key: None,
            device_id: &dev_id,
            now: &now,
        });
    }

    // Output finished goods into stock at calculated finished-goods unit cost
    movements.push(RecordStockMovementParams {
        item_id: &existing.finished_item_id,
        warehouse_id: Some(&order_wh),
        movement_date: &comp_date,
        direction: StockDirection::In,
        quantity_thousandths: produced_thou,
        source_doc_type: "production_output",
        source_doc_id: Some(&input.id),
        source_line_id: None,
        unit_cost_paise: rollup.unit_cost_paise,
        outward_cost_mode: OutwardCostMode::IssueAtCurrentWac,
        reason: existing.doc_number.as_deref(),
        batch_no: finished_batch_no.as_deref(),
        serial_no: None,
        expiry_date: finished_expiry_date.as_deref(),
        idempotency_key: None,
        device_id: &dev_id,
        now: &now,
    });

    post_stock_movements(&tx, &movements)?;

    tx.execute(
        "UPDATE production_orders SET
            status = 'completed', produced_qty_thousandths = ?1, completion_date = ?2,
            labour_cost_paise = ?3, overhead_cost_paise = ?4, total_cost_paise = ?5,
            unit_cost_paise = ?6, rounding_remainder_paise = ?7, cost_estimated = ?8,
            wastage_qty_thousandths = ?9, wastage_notes = ?10, completed_at = ?11, updated_at = ?11,
            finished_batch_no = ?13, finished_expiry_date = ?14
         WHERE id = ?12",
        params![
            produced_thou,
            comp_date,
            labour_paise,
            overhead_paise,
            rollup.total_cost_paise,
            rollup.unit_cost_paise,
            rollup.rounding_remainder_paise,
            i64::from(rollup.cost_estimated),
            wastage_thou,
            wastage_notes,
            now,
            input.id,
            finished_batch_no,
            finished_expiry_date,
        ],
    )
    .map_err(|_| AppError::internal("complete_po_update"))?;

    record_audit(
        &tx,
        "production_orders",
        &input.id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": "in_progress" }).to_string()),
        Some(
            &serde_json::json!({
                "status": "completed",
                "produced_qty_thousandths": produced_thou,
                "total_cost_paise": rollup.total_cost_paise,
                "unit_cost_paise": rollup.unit_cost_paise,
                "cost_estimated": rollup.cost_estimated,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_complete_po"))?;

    crate::services::accounting::post_production_completion_journal_tx(
        &tx, &input.id, &dev_id, &now, false,
    )?;

    if let Some(hook) = before_commit_hook {
        hook(&tx)?;
    }

    tx.commit()
        .map_err(|_| AppError::internal("complete_po_commit"))?;
    query_production_order_by_id(&conn, &input.id)
}

pub fn complete_production_order(
    db: &Database,
    input: CompleteProductionOrderInput,
) -> Result<ProductionOrderDto, AppError> {
    complete_production_order_with_hook(db, input, None)
}

pub fn cancel_production_order(
    db: &Database,
    input: CancelProductionOrderInput,
) -> Result<ProductionOrderDto, AppError> {
    let reason = input.reason.trim().to_owned();
    if reason.is_empty() {
        return Err(field_err("reason", "Cancellation reason is required."));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let existing = query_production_order_by_id(&conn, &input.id)?;
    if existing.status == "cancelled" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Production order is already cancelled.".into(),
            fields: None,
        });
    }

    let cancel_date = opt_trimmed(input.cancellation_date)
        .or_else(|| existing.completion_date.clone())
        .unwrap_or_else(|| existing.start_date.clone());
    check_fy_open_and_date(
        &conn,
        &existing.financial_year_id,
        &cancel_date,
        "cancellation_date",
    )?;

    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("cancel_po_tx"))?;

    if existing.status == "completed" {
        struct OrigMove {
            item_id: String,
            direction: String,
            qty_thou: i64,
            line_id: Option<String>,
            unit_cost_paise: i64,
            batch_no: Option<String>,
            serial_no: Option<String>,
            expiry_date: Option<String>,
        }
        let mut stmt = tx
            .prepare(
                "SELECT item_id, direction, quantity_thousandths, source_line_id, unit_cost_paise,
                        batch_no, serial_no, expiry_date
                 FROM stock_movements
                 WHERE source_doc_id = ?1
                   AND source_doc_type IN ('production_consume', 'production_output')
                 ORDER BY rowid",
            )
            .map_err(|_| AppError::internal("po_cancel_mov_prep"))?;

        let orig = stmt
            .query_map([&input.id], |r| {
                Ok(OrigMove {
                    item_id: r.get(0)?,
                    direction: r.get(1)?,
                    qty_thou: r.get(2)?,
                    line_id: r.get(3)?,
                    unit_cost_paise: r.get(4)?,
                    batch_no: r.get(5)?,
                    serial_no: r.get(6)?,
                    expiry_date: r.get(7)?,
                })
            })
            .map_err(|_| AppError::internal("po_cancel_mov_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("po_cancel_mov_collect"))?;

        let (order_wh, _) = crate::services::inventory::resolve_warehouse_pub(
            &tx,
            existing.warehouse_id.as_deref(),
        )?;
        let policy = crate::services::inventory::load_negative_stock_policy_for(&tx, &order_wh)?;
        if policy == NegativeStockPolicy::Warn && !input.allow_negative_stock_warning {
            for m in &orig {
                if m.direction == "in"
                    && crate::services::inventory::get_stock_on_hand_in(
                        &tx,
                        &m.item_id,
                        Some(&order_wh),
                    )? < m.qty_thou
                {
                    return Err(AppError {
                        code: "NEGATIVE_STOCK_WARNING".into(),
                        message: "Cancelling this completed order will drop finished-goods stock below zero because units were already consumed or sold. Confirm to proceed.".into(),
                        fields: None,
                    });
                }
            }
        }

        let mut rev_moves = Vec::with_capacity(orig.len());
        for m in &orig {
            let (reverse_dir, outward_mode) = if m.direction == "in" {
                (StockDirection::Out, OutwardCostMode::ReverseReceipt)
            } else {
                (StockDirection::In, OutwardCostMode::IssueAtCurrentWac)
            };
            rev_moves.push(RecordStockMovementParams {
                item_id: &m.item_id,
                warehouse_id: Some(&order_wh),
                movement_date: &cancel_date,
                direction: reverse_dir,
                quantity_thousandths: m.qty_thou,
                source_doc_type: "production_reversal",
                source_doc_id: Some(&input.id),
                source_line_id: m.line_id.as_deref(),
                unit_cost_paise: m.unit_cost_paise,
                outward_cost_mode: outward_mode,
                reason: Some(&reason),
                batch_no: m.batch_no.as_deref(),
                serial_no: m.serial_no.as_deref(),
                expiry_date: m.expiry_date.as_deref(),
                idempotency_key: None,
                device_id: &dev_id,
                now: &now,
            });
        }
        post_stock_movements(&tx, &rev_moves)?;
    }

    tx.execute(
        "UPDATE production_orders SET status = 'cancelled', cancelled_at = ?1, cancel_reason = ?2, updated_at = ?1
         WHERE id = ?3",
        params![now, reason, input.id],
    )
    .map_err(|_| AppError::internal("cancel_po_update"))?;

    record_audit(
        &tx,
        "production_orders",
        &input.id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": existing.status }).to_string()),
        Some(
            &serde_json::json!({
                "status": "cancelled",
                "cancel_reason": reason,
                "doc_number": existing.doc_number,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_cancel_po"))?;

    if existing.status == "completed" {
        crate::services::accounting::post_production_cancel_journal_tx(
            &tx,
            &input.id,
            &cancel_date,
            &reason,
            &dev_id,
            &now,
            false,
        )?;
    }

    tx.commit()
        .map_err(|_| AppError::internal("cancel_po_commit"))?;
    query_production_order_by_id(&conn, &input.id)
}

pub fn get_production_order(db: &Database, id: String) -> Result<ProductionOrderDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    query_production_order_by_id(&conn, &id)
}

pub fn list_production_orders(
    db: &Database,
    input: ListProductionOrdersInput,
) -> Result<ListProductionOrdersResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;

    let mut where_clauses = Vec::new();
    let mut sql_params: Vec<Value> = Vec::new();

    if let Some(fy) = opt_trimmed(input.financial_year_id) {
        sql_params.push(Value::Text(fy));
        where_clauses.push(format!("po.financial_year_id = ?{}", sql_params.len()));
    }
    if let Some(st) = opt_trimmed(input.status)
        && st != "all"
    {
        if !matches!(
            st.as_str(),
            "draft" | "in_progress" | "completed" | "cancelled"
        ) {
            return Err(field_err("status", "Invalid status filter."));
        }
        sql_params.push(Value::Text(st));
        where_clauses.push(format!("po.status = ?{}", sql_params.len()));
    }
    if let Some(fid) = opt_trimmed(input.finished_item_id) {
        sql_params.push(Value::Text(fid));
        where_clauses.push(format!("po.finished_item_id = ?{}", sql_params.len()));
    }
    if let Some(df) = opt_trimmed(input.date_from) {
        validate_iso_date(&df)
            .map_err(|_| field_err("date_from", "Enter date_from in YYYY-MM-DD format."))?;
        sql_params.push(Value::Text(df));
        where_clauses.push(format!("po.start_date >= ?{}", sql_params.len()));
    }
    if let Some(dt) = opt_trimmed(input.date_to) {
        validate_iso_date(&dt)
            .map_err(|_| field_err("date_to", "Enter date_to in YYYY-MM-DD format."))?;
        sql_params.push(Value::Text(dt));
        where_clauses.push(format!("po.start_date <= ?{}", sql_params.len()));
    }
    if let Some(search) = opt_trimmed(input.search) {
        let pat = format!("%{}%", escape_like(&search));
        sql_params.push(Value::Text(pat.clone()));
        let p1 = sql_params.len();
        sql_params.push(Value::Text(pat.clone()));
        let p2 = sql_params.len();
        sql_params.push(Value::Text(pat));
        let p3 = sql_params.len();
        where_clauses.push(format!(
            "(COALESCE(po.doc_number, '') LIKE ?{p1} ESCAPE '\\' OR i.name LIKE ?{p2} ESCAPE '\\' OR COALESCE(i.sku, '') LIKE ?{p3} ESCAPE '\\')"
        ));
    }

    let where_sql = if where_clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", where_clauses.join(" AND "))
    };

    let count_sql = format!(
        "SELECT COUNT(*) FROM production_orders po JOIN items i ON i.id = po.finished_item_id {where_sql}"
    );
    let total: u32 = conn
        .query_row(
            &count_sql,
            rusqlite::params_from_iter(sql_params.iter()),
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("count_po"))?;

    let limit = i64::from(input.limit.unwrap_or(100).clamp(1, 500));
    let offset = i64::from(input.offset.unwrap_or(0));
    sql_params.push(Value::Integer(limit));
    let l_idx = sql_params.len();
    sql_params.push(Value::Integer(offset));
    let o_idx = sql_params.len();

    let list_sql = format!(
        "SELECT po.id, po.doc_number, po.status, po.bom_id, po.bom_version,
                po.finished_item_id, i.name, i.unit_code,
                po.planned_qty_thousandths, po.produced_qty_thousandths,
                po.start_date, po.completion_date,
                po.total_cost_paise, po.unit_cost_paise, po.cost_estimated, po.created_at
         FROM production_orders po
         JOIN items i ON i.id = po.finished_item_id
         {where_sql}
         ORDER BY po.start_date DESC, po.rowid DESC
         LIMIT ?{l_idx} OFFSET ?{o_idx}"
    );

    let mut stmt = conn
        .prepare(&list_sql)
        .map_err(|_| AppError::internal("list_po_prep"))?;
    let items = stmt
        .query_map(rusqlite::params_from_iter(sql_params.iter()), |r| {
            Ok(ProductionOrderSummaryDto {
                id: r.get(0)?,
                doc_number: r.get(1)?,
                status: r.get(2)?,
                bom_id: r.get(3)?,
                bom_version: u32::try_from(r.get::<_, i64>(4)?).unwrap_or(1),
                finished_item_id: r.get(5)?,
                finished_item_name: r.get(6)?,
                finished_unit_code: r.get(7)?,
                planned_qty: quantity_string(r.get(8)?),
                produced_qty: r.get::<_, Option<i64>>(9)?.map(quantity_string),
                start_date: r.get(10)?,
                completion_date: r.get(11)?,
                total_cost: money_string(r.get(12)?),
                unit_cost: money_string(r.get(13)?),
                cost_estimated: r.get::<_, i64>(14)? != 0,
                created_at: r.get(15)?,
            })
        })
        .map_err(|_| AppError::internal("list_po_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_po_collect"))?;

    Ok(ListProductionOrdersResult { items, total })
}
