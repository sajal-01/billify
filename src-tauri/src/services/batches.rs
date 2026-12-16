// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Batch, expiry, serial and warranty tracking (B05).
//!
//! - `item_batches` is the batch master: one row per item, godown and batch
//!   number, carrying mfg / expiry dates and an optional MRP.
//! - `item_serials` is the serial register: a serial is in stock at most once,
//!   carries warranty dates, and moves between statuses as it is issued and
//!   returned.
//! - Balances are **derived** from the append-only `stock_movements` ledger,
//!   never stored, so a batch balance can never disagree with the ledger.
//! - Picking suggests first-expiry-first-out, but the issued line stores what
//!   the user actually chose.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};
use billing_core::{
    ledger::validate_iso_date,
    money_string, parse_money,
    stock::{NegativeStockPolicy, StockDirection, quantity_string},
};
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params, types::Value};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Type)]
pub struct ItemBatchDto {
    pub id: String,
    pub item_id: String,
    pub item_name: String,
    pub warehouse_id: String,
    pub warehouse_name: String,
    pub batch_no: String,
    pub mfg_date: Option<String>,
    pub expiry_date: Option<String>,
    pub mrp: String,
    /// Derived balance across the append-only ledger, in the item base unit.
    pub quantity: String,
    pub is_expired: bool,
    pub days_to_expiry: Option<i32>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CreateItemBatchInput {
    pub item_id: String,
    pub warehouse_id: Option<String>,
    pub batch_no: String,
    pub mfg_date: Option<String>,
    pub expiry_date: Option<String>,
    pub mrp: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListItemBatchesInput {
    pub item_id: Option<String>,
    pub warehouse_id: Option<String>,
    pub search: Option<String>,
    /// Include batches whose derived balance is zero.
    pub include_empty: Option<bool>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ListItemBatchesResult {
    pub batches: Vec<ItemBatchDto>,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ExpiringBatchDto {
    pub item_id: String,
    pub item_name: String,
    pub unit_code: String,
    pub warehouse_id: String,
    pub warehouse_name: String,
    pub batch_no: String,
    pub expiry_date: String,
    pub quantity: String,
    pub days_to_expiry: i32,
    pub is_expired: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct GetExpiringBatchesInput {
    /// One of 30, 60 or 90; defaults to 90.
    pub within_days: Option<u32>,
    pub warehouse_id: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ExpiringBatchesResult {
    pub within_days: u32,
    pub batches: Vec<ExpiringBatchDto>,
    pub expired_count: u32,
    pub within_30_days: u32,
    pub within_60_days: u32,
    pub within_90_days: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ItemSerialDto {
    pub id: String,
    pub item_id: String,
    pub item_name: String,
    pub serial_no: String,
    pub warehouse_id: String,
    pub warehouse_name: String,
    pub status: String,
    pub warranty_start_date: Option<String>,
    pub warranty_end_date: Option<String>,
    pub warranty_notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListItemSerialsInput {
    pub item_id: Option<String>,
    pub serial_no: Option<String>,
    pub status: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ListItemSerialsResult {
    pub serials: Vec<ItemSerialDto>,
    pub total: u32,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetSerialWarrantyInput {
    pub serial_id: String,
    pub warranty_start_date: Option<String>,
    pub warranty_end_date: Option<String>,
    pub warranty_notes: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct AssignItemStockToBatchInput {
    pub item_id: String,
    pub warehouse_id: Option<String>,
    pub batch_no: String,
    pub expiry_date: Option<String>,
    /// Quantity to pin; the whole unassigned balance when omitted.
    pub quantity: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct AssignItemStockToSerialsInput {
    pub item_id: String,
    pub warehouse_id: Option<String>,
    /// One entry per unit of on-hand stock to pin.
    pub serials: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BatchPickSuggestionDto {
    pub batch_no: String,
    pub expiry_date: Option<String>,
    pub quantity: String,
    pub is_expired: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct GetBatchPickSuggestionsInput {
    pub item_id: String,
    pub warehouse_id: Option<String>,
    pub quantity: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BatchPickSuggestionsResult {
    pub item_id: String,
    pub warehouse_id: String,
    /// Earliest-expiring batch that covers the requested quantity; None when none does.
    pub suggested_batch_no: Option<String>,
    pub suggested_expiry_date: Option<String>,
    pub batches: Vec<BatchPickSuggestionDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpiredBatchPolicy {
    Block,
    Warn,
    Allow,
}

impl ExpiredBatchPolicy {
    pub fn from_str_policy(raw: &str) -> Option<Self> {
        match raw {
            "block" => Some(Self::Block),
            "warn" => Some(Self::Warn),
            "allow" => Some(Self::Allow),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Warn => "warn",
            Self::Allow => "allow",
        }
    }
}

/// The outcome of checking a batch pick before the movement is appended.
#[derive(Debug, Clone)]
pub struct BatchPickCheck {
    pub warning: Option<String>,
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

fn load_device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

pub fn load_expired_batch_policy(conn: &Connection) -> Result<ExpiredBatchPolicy, AppError> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT expired_batch_policy FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("load_expired_batch_policy"))?;
    Ok(raw
        .as_deref()
        .and_then(ExpiredBatchPolicy::from_str_policy)
        .unwrap_or(ExpiredBatchPolicy::Warn))
}

/// Item tracking flags needed by the movement validator.
#[derive(Debug, Clone, Copy)]
pub struct ItemTrackingFlags {
    pub track_batch: bool,
    pub track_serial: bool,
    pub has_expiry: bool,
}

pub fn load_item_tracking_flags(
    conn: &Connection,
    item_id: &str,
) -> Result<ItemTrackingFlags, AppError> {
    conn.query_row(
        "SELECT track_batch, track_serial, has_expiry FROM items WHERE id = ?1",
        [item_id],
        |r| {
            Ok(ItemTrackingFlags {
                track_batch: r.get::<_, i64>(0)? != 0,
                track_serial: r.get::<_, i64>(1)? != 0,
                has_expiry: r.get::<_, i64>(2)? != 0,
            })
        },
    )
    .optional()
    .map_err(|_| AppError::internal("load_item_tracking_flags"))?
    .ok_or_else(|| field_err("item_id", "Item not found."))
}

/// Derived balance for one batch in one godown.
pub fn batch_balance_thousandths(
    conn: &Connection,
    item_id: &str,
    warehouse_id: &str,
    batch_no: &str,
) -> Result<i64, AppError> {
    conn.query_row(
        "SELECT COALESCE(SUM(
            CASE WHEN direction = 'in' THEN quantity_thousandths ELSE -quantity_thousandths END
        ), 0)
        FROM stock_movements
        WHERE item_id = ?1 AND warehouse_id = ?2 AND batch_no = ?3",
        params![item_id, warehouse_id, batch_no],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("batch_balance"))
}

/// True when this exact serial currently holds stock in the given godown.
pub fn serial_in_stock(
    conn: &Connection,
    item_id: &str,
    warehouse_id: &str,
    serial_no: &str,
) -> Result<bool, AppError> {
    let balance: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(
                CASE WHEN direction = 'in' THEN quantity_thousandths ELSE -quantity_thousandths END
            ), 0)
            FROM stock_movements
            WHERE item_id = ?1 AND warehouse_id = ?2 AND serial_no = ?3",
            params![item_id, warehouse_id, serial_no],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("serial_balance"))?;
    Ok(balance > 0)
}

/// Master row fields: id, mfg date, expiry date, MRP paise, active flag.
type BatchMasterRow = (String, Option<String>, Option<String>, i64, i64);

fn batch_row(
    conn: &Connection,
    item_id: &str,
    warehouse_id: &str,
    batch_no: &str,
) -> Result<Option<BatchMasterRow>, AppError> {
    conn.query_row(
        "SELECT id, mfg_date, expiry_date, mrp_paise, is_active
         FROM item_batches
         WHERE item_id = ?1 AND warehouse_id = ?2 AND batch_no = ?3",
        params![item_id, warehouse_id, batch_no],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )
    .optional()
    .map_err(|_| AppError::internal("batch_lookup"))
}

/// Creates the batch master row when it is missing and returns its id. Expiry
/// and MRP supplied on the document fill the master only when it is new, so a
/// receipt cannot silently rewrite an existing batch's dates.
pub fn ensure_batch_tx(
    conn: &Connection,
    item_id: &str,
    warehouse_id: &str,
    batch_no: &str,
    expiry_date: Option<&str>,
    device_id: &str,
    now: &str,
) -> Result<String, AppError> {
    let batch_no = batch_no.trim();
    if batch_no.is_empty() {
        return Err(field_err("batch_no", "Enter the batch number."));
    }
    if let Some((id, _, _, _, _)) = batch_row(conn, item_id, warehouse_id, batch_no)? {
        return Ok(id);
    }
    if let Some(exp) = expiry_date {
        validate_iso_date(exp)
            .map_err(|_| field_err("expiry_date", "Enter expiry date in YYYY-MM-DD format."))?;
    }
    let id = uuid::Uuid::now_v7().to_string();
    conn.execute(
        "INSERT INTO item_batches (
            id, item_id, warehouse_id, batch_no, mfg_date, expiry_date, mrp_paise,
            is_active, device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, NULL, ?5, 0, 1, ?6, ?7, ?7)",
        params![
            id,
            item_id,
            warehouse_id,
            batch_no,
            expiry_date,
            device_id,
            now
        ],
    )
    .map_err(|_| AppError::internal("insert_batch_master"))?;
    Ok(id)
}

/// Sets a serial's status, creating the register row when it is missing.
pub fn set_serial_status_tx(
    conn: &Connection,
    item_id: &str,
    serial_no: &str,
    warehouse_id: &str,
    status: &str,
    device_id: &str,
    now: &str,
) -> Result<(), AppError> {
    let serial_no = serial_no.trim();
    if serial_no.is_empty() {
        return Err(field_err("serial_no", "Enter the serial number."));
    }
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM item_serials WHERE item_id = ?1 AND serial_no = ?2",
            params![item_id, serial_no],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("serial_lookup"))?;
    match existing {
        Some(id) => {
            conn.execute(
                "UPDATE item_serials SET status = ?1, warehouse_id = ?2, updated_at = ?3
                 WHERE id = ?4",
                params![status, warehouse_id, now, id],
            )
            .map_err(|_| AppError::internal("serial_status_update"))?;
        }
        None => {
            conn.execute(
                "INSERT INTO item_serials (
                    id, item_id, serial_no, warehouse_id, status,
                    warranty_start_date, warranty_end_date, warranty_notes,
                    device_id, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, NULL, NULL, NULL, ?6, ?7, ?7)",
                params![
                    uuid::Uuid::now_v7().to_string(),
                    item_id,
                    serial_no,
                    warehouse_id,
                    status,
                    device_id,
                    now
                ],
            )
            .map_err(|_| AppError::internal("serial_register_insert"))?;
        }
    }
    Ok(())
}

/// Validates a batch/serial pick against the item flags, the batch master, the
/// derived batch balance and the expired-batch policy. Runs inside the caller's
/// movement transaction, before the ledger row is appended.
pub struct PickCheck<'a> {
    pub item_id: &'a str,
    pub warehouse_id: &'a str,
    pub direction: StockDirection,
    pub quantity_thousandths: i64,
    pub batch_no: Option<&'a str>,
    pub serial_no: Option<&'a str>,
    pub movement_date: &'a str,
    pub negative_stock_policy: NegativeStockPolicy,
}

pub fn validate_pick_tx(
    conn: &Connection,
    pick: PickCheck<'_>,
) -> Result<BatchPickCheck, AppError> {
    let PickCheck {
        item_id,
        warehouse_id,
        direction,
        quantity_thousandths,
        batch_no,
        serial_no,
        movement_date,
        negative_stock_policy,
    } = pick;
    let flags = load_item_tracking_flags(conn, item_id)?;
    // Items without any tracking flag keep the legacy behaviour: batch and
    // expiry text on a challan line is informational and is stored verbatim.
    if !flags.track_batch && !flags.track_serial && !flags.has_expiry {
        return Ok(BatchPickCheck { warning: None });
    }
    let batch_no = batch_no.map(str::trim).filter(|s| !s.is_empty());
    let serial_no = serial_no.map(str::trim).filter(|s| !s.is_empty());
    let mut warnings: Vec<String> = Vec::new();

    if (flags.track_batch || flags.has_expiry)
        && batch_no.is_none()
        && direction == StockDirection::Out
    {
        return Err(field_err(
            "batch_no",
            "This item is batch-tracked: choose the batch to issue.",
        ));
    }
    if flags.track_serial && serial_no.is_none() {
        return Err(field_err(
            "serial_no",
            "This item is serial-tracked: enter the serial number.",
        ));
    }

    if let Some(batch_no) = batch_no {
        let master = batch_row(conn, item_id, warehouse_id, batch_no)?;
        if master.is_none() && direction == StockDirection::Out {
            return Err(field_err(
                "batch_no",
                "That batch is not registered for this item in this godown.",
            ));
        }

        // Expiry policy applies to outward picks.
        if direction == StockDirection::Out
            && let Some(master_expiry) = master.as_ref().and_then(|m| m.2.clone())
            && let Some(ref_date) = movement_date_opt(movement_date)
            && let Ok(exp) = NaiveDate::parse_from_str(&master_expiry, "%Y-%m-%d")
            && exp < ref_date
        {
            match load_expired_batch_policy(conn)? {
                ExpiredBatchPolicy::Block => {
                    return Err(AppError {
                        code: "EXPIRED_BATCH".into(),
                        message: format!(
                            "Batch {batch_no} expired on {master_expiry} and cannot be issued."
                        ),
                        fields: None,
                    });
                }
                ExpiredBatchPolicy::Warn => warnings.push(format!(
                    "Batch {batch_no} expired on {master_expiry}; issuing an expired batch."
                )),
                ExpiredBatchPolicy::Allow => {}
            }
        }

        if direction == StockDirection::Out {
            let balance = batch_balance_thousandths(conn, item_id, warehouse_id, batch_no)?;
            if negative_stock_policy == NegativeStockPolicy::Block && balance < quantity_thousandths
            {
                return Err(AppError {
                    code: "INSUFFICIENT_BATCH_STOCK".into(),
                    message: format!(
                        "Batch {batch_no} holds {} {} but {} was requested.",
                        quantity_string(balance.max(0)),
                        "unit(s)",
                        quantity_string(quantity_thousandths)
                    ),
                    fields: None,
                });
            }
            if balance < quantity_thousandths && negative_stock_policy == NegativeStockPolicy::Warn
            {
                warnings.push(format!(
                    "Batch {batch_no} holds only {} and will go negative.",
                    quantity_string(balance.max(0))
                ));
            }
        }
    }

    if let Some(serial_no) = serial_no {
        match direction {
            StockDirection::Out => {
                if !serial_in_stock(conn, item_id, warehouse_id, serial_no)? {
                    return Err(AppError {
                        code: "SERIAL_NOT_IN_STOCK".into(),
                        message: format!(
                            "Serial {serial_no} is not in stock in this godown and cannot be issued."
                        ),
                        fields: None,
                    });
                }
                if quantity_thousandths > 1000 {
                    return Err(field_err(
                        "quantity",
                        "A serialised line issues one unit per serial number.",
                    ));
                }
            }
            StockDirection::In => {
                // Re-receiving a serial that is already in stock would hold the
                // same unit twice; a returned serial is allowed back in.
                let status: Option<String> = conn
                    .query_row(
                        "SELECT status FROM item_serials WHERE item_id = ?1 AND serial_no = ?2",
                        params![item_id, serial_no],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|_| AppError::internal("serial_status_lookup"))?;
                if status.as_deref() == Some("in_stock") {
                    return Err(AppError {
                        code: "SERIAL_ALREADY_IN_STOCK".into(),
                        message: format!(
                            "Serial {serial_no} is already in stock; it cannot be received twice."
                        ),
                        fields: None,
                    });
                }
            }
        }
    }

    Ok(BatchPickCheck {
        warning: if warnings.is_empty() {
            None
        } else {
            Some(warnings.join(" "))
        },
    })
}

/// Parses the movement date for the expiry comparison. The caller has already
/// validated it, so an unparseable value only disables the comparison.
fn movement_date_opt(raw: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok()
}

// ---------------------------------------------------------------------------
// Batch master commands
// ---------------------------------------------------------------------------

pub fn create_item_batch(
    db: &Database,
    input: CreateItemBatchInput,
) -> Result<ItemBatchDto, AppError> {
    let batch_no = input.batch_no.trim().to_owned();
    if batch_no.is_empty() {
        return Err(field_err("batch_no", "Enter the batch number."));
    }
    if batch_no.chars().count() > 64 {
        return Err(field_err(
            "batch_no",
            "Batch number must be 64 characters or fewer.",
        ));
    }
    let mfg_date = opt_trimmed(input.mfg_date);
    let expiry_date = opt_trimmed(input.expiry_date);
    for (field, value) in [("mfg_date", &mfg_date), ("expiry_date", &expiry_date)] {
        if let Some(date) = value {
            validate_iso_date(date)
                .map_err(|_| field_err(field, "Enter date in YYYY-MM-DD format."))?;
        }
    }
    if let (Some(mfg), Some(exp)) = (&mfg_date, &expiry_date)
        && exp < mfg
    {
        return Err(field_err(
            "expiry_date",
            "Expiry date cannot precede the manufacturing date.",
        ));
    }
    let mrp_paise = match opt_trimmed(input.mrp) {
        Some(raw) => parse_money(&raw).map_err(|_| field_err("mrp", "Enter a valid MRP."))?,
        None => 0,
    };

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("create_batch_tx"))?;

    let flags = load_item_tracking_flags(&tx, input.item_id.trim())?;
    if !flags.track_batch && !flags.has_expiry {
        return Err(field_err(
            "item_id",
            "Enable batch or expiry tracking on the item before adding batches.",
        ));
    }
    let (warehouse_id, _) =
        crate::services::inventory::resolve_warehouse_pub(&tx, input.warehouse_id.as_deref())?;
    if batch_row(&tx, input.item_id.trim(), &warehouse_id, &batch_no)?.is_some() {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: format!("Batch {batch_no} already exists for this item in this godown."),
            fields: None,
        });
    }
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO item_batches (
            id, item_id, warehouse_id, batch_no, mfg_date, expiry_date, mrp_paise,
            is_active, device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9, ?9)",
        params![
            id,
            input.item_id.trim(),
            warehouse_id,
            batch_no,
            mfg_date,
            expiry_date,
            mrp_paise,
            dev_id,
            now
        ],
    )
    .map_err(|_| AppError::internal("insert_item_batch"))?;

    record_audit(
        &tx,
        "item_batches",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "item_id": input.item_id.trim(),
                "warehouse_id": warehouse_id,
                "batch_no": batch_no,
                "expiry_date": expiry_date,
                "mrp_paise": mrp_paise,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_item_batch"))?;

    tx.commit()
        .map_err(|_| AppError::internal("create_batch_commit"))?;
    query_batch_by_id(&conn, &id)
}

fn query_batch_by_id(conn: &Connection, id: &str) -> Result<ItemBatchDto, AppError> {
    let today = chrono::Utc::now().date_naive();
    conn.query_row(
        "SELECT b.id, b.item_id, i.name, b.warehouse_id, w.name, b.batch_no,
                b.mfg_date, b.expiry_date, b.mrp_paise, b.is_active,
                COALESCE((
                    SELECT SUM(CASE WHEN m.direction = 'in' THEN m.quantity_thousandths
                                    ELSE -m.quantity_thousandths END)
                    FROM stock_movements m
                    WHERE m.item_id = b.item_id AND m.warehouse_id = b.warehouse_id
                      AND m.batch_no = b.batch_no
                ), 0)
         FROM item_batches b
         JOIN items i ON i.id = b.item_id
         JOIN warehouses w ON w.id = b.warehouse_id
         WHERE b.id = ?1",
        [id],
        |r| map_batch_row(r, today),
    )
    .optional()
    .map_err(|_| AppError::internal("load_item_batch"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Batch not found.".into(),
        fields: None,
    })
}

fn map_batch_row(r: &rusqlite::Row<'_>, today: NaiveDate) -> rusqlite::Result<ItemBatchDto> {
    let expiry: Option<String> = r.get(7)?;
    let (is_expired, days_to_expiry) = match expiry
        .as_deref()
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
    {
        Some(exp) => (exp < today, Some((exp - today).num_days() as i32)),
        None => (false, None),
    };
    Ok(ItemBatchDto {
        id: r.get(0)?,
        item_id: r.get(1)?,
        item_name: r.get(2)?,
        warehouse_id: r.get(3)?,
        warehouse_name: r.get(4)?,
        batch_no: r.get(5)?,
        mfg_date: r.get(6)?,
        expiry_date: expiry,
        mrp: money_string(r.get::<_, i64>(8)?),
        quantity: quantity_string(r.get::<_, i64>(10)?),
        is_expired,
        days_to_expiry,
        is_active: r.get::<_, i64>(9)? != 0,
    })
}

pub fn list_item_batches(
    db: &Database,
    input: ListItemBatchesInput,
) -> Result<ListItemBatchesResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut clauses: Vec<String> = Vec::new();
    let mut values: Vec<Value> = Vec::new();
    if let Some(item) = opt_trimmed(input.item_id) {
        values.push(Value::Text(item));
        clauses.push(format!("b.item_id = ?{}", values.len()));
    }
    if let Some(wh) = opt_trimmed(input.warehouse_id) {
        values.push(Value::Text(wh));
        clauses.push(format!("b.warehouse_id = ?{}", values.len()));
    }
    if let Some(search) = opt_trimmed(input.search) {
        values.push(Value::Text(format!("%{}%", search.replace('%', "\\%"))));
        clauses.push(format!("b.batch_no LIKE ?{} ESCAPE '\\'", values.len()));
    }
    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };
    let having_sql = if input.include_empty.unwrap_or(true) {
        String::new()
    } else {
        "HAVING balance_thou <> 0".to_owned()
    };

    let total: u32 = conn
        .query_row(
            &format!(
                "SELECT COUNT(*) FROM (
                    SELECT b.id,
                           COALESCE((SELECT SUM(CASE WHEN m.direction = 'in'
                                                      THEN m.quantity_thousandths
                                                      ELSE -m.quantity_thousandths END)
                                     FROM stock_movements m
                                     WHERE m.item_id = b.item_id
                                       AND m.warehouse_id = b.warehouse_id
                                       AND m.batch_no = b.batch_no), 0) AS balance_thou
                    FROM item_batches b
                    {where_sql}
                    {having_sql}
                 )"
            ),
            rusqlite::params_from_iter(values.iter()),
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("count_item_batches"))?;

    let today = chrono::Utc::now().date_naive();
    let limit = i64::from(input.limit.unwrap_or(100).clamp(1, 500));
    let offset = i64::from(input.offset.unwrap_or(0));
    values.push(Value::Integer(limit));
    let limit_idx = values.len();
    values.push(Value::Integer(offset));
    let offset_idx = values.len();

    let mut stmt = conn
        .prepare(&format!(
            "SELECT b.id, b.item_id, i.name, b.warehouse_id, w.name, b.batch_no,
                    b.mfg_date, b.expiry_date, b.mrp_paise, b.is_active,
                    COALESCE((SELECT SUM(CASE WHEN m.direction = 'in'
                                              THEN m.quantity_thousandths
                                              ELSE -m.quantity_thousandths END)
                              FROM stock_movements m
                              WHERE m.item_id = b.item_id
                                AND m.warehouse_id = b.warehouse_id
                                AND m.batch_no = b.batch_no), 0)
             FROM item_batches b
             JOIN items i ON i.id = b.item_id
             JOIN warehouses w ON w.id = b.warehouse_id
             {where_sql}
             {having_sql}
             ORDER BY b.expiry_date IS NULL, b.expiry_date ASC, b.batch_no ASC
             LIMIT ?{limit_idx} OFFSET ?{offset_idx}"
        ))
        .map_err(|_| AppError::internal("list_item_batches_prepare"))?;
    let batches = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            map_batch_row(r, today)
        })
        .map_err(|_| AppError::internal("list_item_batches_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_item_batches_collect"))?;
    Ok(ListItemBatchesResult { batches, total })
}

pub fn get_expiring_batches(
    db: &Database,
    input: GetExpiringBatchesInput,
) -> Result<ExpiringBatchesResult, AppError> {
    let within_days = match input.within_days.unwrap_or(90) {
        30 => 30,
        60 => 60,
        _ => 90,
    };
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let today = chrono::Utc::now().date_naive();
    let horizon = today + chrono::Duration::days(i64::from(within_days));
    let limit = i64::from(input.limit.unwrap_or(200).clamp(1, 500));

    let mut sql = String::from(
        "SELECT b.item_id, i.name, i.unit_code, b.warehouse_id, w.name, b.batch_no,
                b.expiry_date,
                COALESCE((SELECT SUM(CASE WHEN m.direction = 'in' THEN m.quantity_thousandths
                                          ELSE -m.quantity_thousandths END)
                          FROM stock_movements m
                          WHERE m.item_id = b.item_id
                            AND m.warehouse_id = b.warehouse_id
                            AND m.batch_no = b.batch_no), 0)
         FROM item_batches b
         JOIN items i ON i.id = b.item_id
         JOIN warehouses w ON w.id = b.warehouse_id
         WHERE b.is_active = 1
           AND b.expiry_date IS NOT NULL
           AND b.expiry_date <= ?1",
    );
    let mut values: Vec<Value> = vec![Value::Text(horizon.format("%Y-%m-%d").to_string())];
    if let Some(wh) = opt_trimmed(input.warehouse_id) {
        values.push(Value::Text(wh));
        sql.push_str(&format!(" AND b.warehouse_id = ?{}", values.len()));
    }
    values.push(Value::Integer(limit));
    sql.push_str(&format!(
        " ORDER BY b.expiry_date ASC LIMIT ?{}",
        values.len()
    ));

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("expiring_batches_prepare"))?;
    let mut batches: Vec<ExpiringBatchDto> = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            let expiry: String = r.get(6)?;
            let balance: i64 = r.get(7)?;
            let days = NaiveDate::parse_from_str(&expiry, "%Y-%m-%d")
                .map(|d| (d - today).num_days() as i32)
                .unwrap_or(0);
            Ok(ExpiringBatchDto {
                item_id: r.get(0)?,
                item_name: r.get(1)?,
                unit_code: r.get(2)?,
                warehouse_id: r.get(3)?,
                warehouse_name: r.get(4)?,
                batch_no: r.get(5)?,
                expiry_date: expiry,
                quantity: quantity_string(balance),
                days_to_expiry: days,
                is_expired: days < 0,
            })
        })
        .map_err(|_| AppError::internal("expiring_batches_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("expiring_batches_collect"))?;

    // Zero-balance batches are not a decision the shopkeeper needs to make.
    batches.retain(|b| b.quantity != "0" && b.quantity != "0.000");
    let expired_count = batches.iter().filter(|b| b.days_to_expiry < 0).count() as u32;
    let within_30 = batches
        .iter()
        .filter(|b| (0..=30).contains(&b.days_to_expiry))
        .count() as u32;
    let within_60 = batches
        .iter()
        .filter(|b| (0..=60).contains(&b.days_to_expiry))
        .count() as u32;
    let within_90 = batches
        .iter()
        .filter(|b| (0..=90).contains(&b.days_to_expiry))
        .count() as u32;
    Ok(ExpiringBatchesResult {
        within_days,
        batches,
        expired_count,
        within_30_days: within_30,
        within_60_days: within_60,
        within_90_days: within_90,
    })
}

pub fn get_batch_pick_suggestions(
    db: &Database,
    input: GetBatchPickSuggestionsInput,
) -> Result<BatchPickSuggestionsResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (warehouse_id, _) =
        crate::services::inventory::resolve_warehouse_pub(&conn, input.warehouse_id.as_deref())?;
    let today = chrono::Utc::now().date_naive();

    let mut stmt = conn
        .prepare(
            "SELECT b.batch_no, b.expiry_date,
                    COALESCE((
                        SELECT SUM(CASE WHEN m.direction = 'in' THEN m.quantity_thousandths
                                        ELSE -m.quantity_thousandths END)
                        FROM stock_movements m
                        WHERE m.item_id = b.item_id
                          AND m.warehouse_id = b.warehouse_id
                          AND m.batch_no = b.batch_no
                    ), 0) AS balance_thou
             FROM item_batches b
             WHERE b.item_id = ?1 AND b.warehouse_id = ?2 AND b.is_active = 1
             ORDER BY b.expiry_date IS NULL, b.expiry_date ASC, b.created_at ASC",
        )
        .map_err(|_| AppError::internal("pick_suggestions_prepare"))?;
    let mut rows: Vec<(String, Option<String>, i64)> = stmt
        .query_map(params![input.item_id.trim(), warehouse_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(|_| AppError::internal("pick_suggestions_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("pick_suggestions_collect"))?;
    rows.retain(|(_, _, balance)| *balance > 0);

    let needed = match opt_trimmed(input.quantity) {
        Some(raw) => billing_core::stock::parse_quantity_thousandths(&raw)
            .map_err(|e| field_err("quantity", &e.to_string()))?,
        None => 0,
    };
    let suggested = rows
        .iter()
        .find(|(_, _, balance)| *balance >= needed && needed > 0);

    Ok(BatchPickSuggestionsResult {
        item_id: input.item_id.trim().to_owned(),
        warehouse_id,
        suggested_batch_no: suggested.map(|(b, _, _)| b.clone()),
        suggested_expiry_date: suggested.and_then(|(_, e, _)| e.clone()),
        batches: rows
            .into_iter()
            .map(|(batch_no, expiry_date, balance)| {
                let is_expired = expiry_date
                    .as_deref()
                    .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
                    .is_some_and(|d| d < today);
                BatchPickSuggestionDto {
                    batch_no,
                    expiry_date,
                    quantity: quantity_string(balance),
                    is_expired,
                }
            })
            .collect(),
    })
}

// ---------------------------------------------------------------------------
// Serial register
// ---------------------------------------------------------------------------

fn map_serial_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ItemSerialDto> {
    Ok(ItemSerialDto {
        id: r.get(0)?,
        item_id: r.get(1)?,
        item_name: r.get(2)?,
        serial_no: r.get(3)?,
        warehouse_id: r.get(4)?,
        warehouse_name: r.get(5)?,
        status: r.get(6)?,
        warranty_start_date: r.get(7)?,
        warranty_end_date: r.get(8)?,
        warranty_notes: r.get(9)?,
    })
}

const SERIAL_SELECT_SQL: &str = "SELECT s.id, s.item_id, i.name, s.serial_no,
        s.warehouse_id, w.name, s.status, s.warranty_start_date,
        s.warranty_end_date, s.warranty_notes
 FROM item_serials s
 JOIN items i ON i.id = s.item_id
 JOIN warehouses w ON w.id = s.warehouse_id";

pub fn list_item_serials(
    db: &Database,
    input: ListItemSerialsInput,
) -> Result<ListItemSerialsResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut clauses: Vec<String> = Vec::new();
    let mut values: Vec<Value> = Vec::new();
    if let Some(item) = opt_trimmed(input.item_id) {
        values.push(Value::Text(item));
        clauses.push(format!("s.item_id = ?{}", values.len()));
    }
    if let Some(serial) = opt_trimmed(input.serial_no) {
        values.push(Value::Text(format!("%{}%", serial.replace('%', "\\%"))));
        clauses.push(format!("s.serial_no LIKE ?{} ESCAPE '\\'", values.len()));
    }
    if let Some(status) = opt_trimmed(input.status) {
        values.push(Value::Text(status));
        clauses.push(format!("s.status = ?{}", values.len()));
    }
    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    };

    let total: u32 = conn
        .query_row(
            &format!("SELECT COUNT(*) FROM item_serials s {where_sql}"),
            rusqlite::params_from_iter(values.iter()),
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("count_item_serials"))?;

    let limit = i64::from(input.limit.unwrap_or(100).clamp(1, 500));
    let offset = i64::from(input.offset.unwrap_or(0));
    values.push(Value::Integer(limit));
    let limit_idx = values.len();
    values.push(Value::Integer(offset));
    let offset_idx = values.len();

    let mut stmt = conn
        .prepare(&format!(
            "{SERIAL_SELECT_SQL} {where_sql}
             ORDER BY s.created_at DESC LIMIT ?{limit_idx} OFFSET ?{offset_idx}"
        ))
        .map_err(|_| AppError::internal("list_item_serials_prepare"))?;
    let serials = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), map_serial_row)
        .map_err(|_| AppError::internal("list_item_serials_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_item_serials_collect"))?;
    Ok(ListItemSerialsResult { serials, total })
}

pub fn set_serial_warranty(
    db: &Database,
    input: SetSerialWarrantyInput,
) -> Result<ItemSerialDto, AppError> {
    let start = opt_trimmed(input.warranty_start_date);
    let end = opt_trimmed(input.warranty_end_date);
    for (field, value) in [("warranty_start_date", &start), ("warranty_end_date", &end)] {
        if let Some(date) = value {
            validate_iso_date(date)
                .map_err(|_| field_err(field, "Enter date in YYYY-MM-DD format."))?;
        }
    }
    if let (Some(s), Some(e)) = (&start, &end)
        && e < s
    {
        return Err(field_err(
            "warranty_end_date",
            "Warranty end cannot precede its start.",
        ));
    }
    let notes = opt_trimmed(input.warranty_notes);

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("serial_warranty_tx"))?;
    let serial_id = input.serial_id.trim().to_owned();
    let before: Option<(Option<String>, Option<String>, Option<String>)> = tx
        .query_row(
            "SELECT warranty_start_date, warranty_end_date, warranty_notes
             FROM item_serials WHERE id = ?1",
            [&serial_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("serial_warranty_lookup"))?;
    let Some(before) = before else {
        return Err(field_err("serial_id", "Serial not found."));
    };
    tx.execute(
        "UPDATE item_serials SET warranty_start_date = ?1, warranty_end_date = ?2,
            warranty_notes = ?3, updated_at = ?4 WHERE id = ?5",
        params![start, end, notes, now, serial_id],
    )
    .map_err(|_| AppError::internal("serial_warranty_update"))?;
    record_audit(
        &tx,
        "item_serials",
        &serial_id,
        "update",
        Some(&dev_id),
        Some(
            &serde_json::json!({
                "warranty_start_date": before.0,
                "warranty_end_date": before.1,
                "warranty_notes": before.2,
            })
            .to_string(),
        ),
        Some(
            &serde_json::json!({
                "warranty_start_date": start,
                "warranty_end_date": end,
                "warranty_notes": notes,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_serial_warranty"))?;
    tx.commit()
        .map_err(|_| AppError::internal("serial_warranty_commit"))?;
    query_serial_by_id(&conn, &serial_id)
}

fn query_serial_by_id(conn: &Connection, id: &str) -> Result<ItemSerialDto, AppError> {
    conn.query_row(
        &format!("{SERIAL_SELECT_SQL} WHERE s.id = ?1"),
        [id],
        map_serial_row,
    )
    .optional()
    .map_err(|_| AppError::internal("load_item_serial"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Serial not found.".into(),
        fields: None,
    })
}

/// Pins existing on-hand stock into a named batch by appending a paired
/// out/in adjustment. Used when batch tracking is switched on for an item that
/// already holds stock.
pub fn assign_item_stock_to_batch(
    db: &Database,
    input: AssignItemStockToBatchInput,
) -> Result<ItemBatchDto, AppError> {
    use crate::services::inventory::{
        OutwardCostMode, RecordStockMovementParams, get_current_wac_in, get_stock_on_hand_in,
        record_stock_movement_tx,
    };

    let batch_no = input.batch_no.trim().to_owned();
    if batch_no.is_empty() {
        return Err(field_err("batch_no", "Enter the batch number."));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("assign_batch_tx"))?;
    let (warehouse_id, _) =
        crate::services::inventory::resolve_warehouse_pub(&tx, input.warehouse_id.as_deref())?;
    let item_id = input.item_id.trim().to_owned();
    // Assignment is the escape hatch that makes turning tracking on possible,
    // so it intentionally does not require the flag to be on yet. It does
    // require a stock-tracked goods item, matching every stock movement.
    let (is_service, track_stock): (i64, i64) = tx
        .query_row(
            "SELECT is_service, track_stock FROM items WHERE id = ?1",
            [&item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("assign_item_lookup"))?
        .ok_or_else(|| field_err("item_id", "Item not found."))?;
    if is_service != 0 || track_stock == 0 {
        return Err(field_err(
            "item_id",
            "Only stock-tracked goods can be assigned to a batch.",
        ));
    }

    let on_hand = get_stock_on_hand_in(&tx, &item_id, Some(&warehouse_id))?;
    let unassigned: i64 = tx
        .query_row(
            "SELECT COALESCE(SUM(CASE WHEN direction = 'in' THEN quantity_thousandths
                                      ELSE -quantity_thousandths END), 0)
             FROM stock_movements
             WHERE item_id = ?1 AND warehouse_id = ?2 AND batch_no IS NULL",
            params![item_id, warehouse_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("unassigned_stock"))?;
    let wanted = match opt_trimmed(input.quantity) {
        Some(raw) => billing_core::stock::parse_quantity_thousandths(&raw)
            .map_err(|e| field_err("quantity", &e.to_string()))?,
        None => unassigned.min(on_hand).max(0),
    };
    if wanted <= 0 {
        return Err(field_err(
            "quantity",
            "There is no unassigned stock to move into a batch.",
        ));
    }
    if wanted > unassigned {
        return Err(field_err(
            "quantity",
            "The quantity exceeds this item's unassigned stock in the godown.",
        ));
    }

    ensure_batch_tx(
        &tx,
        &item_id,
        &warehouse_id,
        &batch_no,
        input
            .expiry_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
        &dev_id,
        &now,
    )?;
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let wac = get_current_wac_in(&tx, &item_id, Some(&warehouse_id)).unwrap_or(0);
    let reason = format!("Assign opening stock to batch {batch_no}");

    record_stock_movement_tx(
        &tx,
        RecordStockMovementParams {
            item_id: &item_id,
            warehouse_id: Some(&warehouse_id),
            movement_date: &today,
            direction: StockDirection::Out,
            quantity_thousandths: wanted,
            source_doc_type: "adjustment",
            source_doc_id: None,
            source_line_id: None,
            unit_cost_paise: wac,
            outward_cost_mode: OutwardCostMode::IssueAtCurrentWac,
            reason: Some(&reason),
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
            item_id: &item_id,
            warehouse_id: Some(&warehouse_id),
            movement_date: &today,
            direction: StockDirection::In,
            quantity_thousandths: wanted,
            source_doc_type: "adjustment",
            source_doc_id: None,
            source_line_id: None,
            unit_cost_paise: wac,
            outward_cost_mode: OutwardCostMode::IssueAtCurrentWac,
            reason: Some(&reason),
            batch_no: Some(&batch_no),
            serial_no: None,
            expiry_date: input
                .expiry_date
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
            idempotency_key: None,
            device_id: &dev_id,
            now: &now,
        },
    )?;

    let batch_id: String = tx
        .query_row(
            "SELECT id FROM item_batches WHERE item_id = ?1 AND warehouse_id = ?2 AND batch_no = ?3",
            params![item_id, warehouse_id, batch_no],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("assigned_batch_id"))?;

    record_audit(
        &tx,
        "items",
        &item_id,
        "update",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "assigned_batch_no": batch_no,
                "quantity_thousandths": wanted,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_assign_batch"))?;

    tx.commit()
        .map_err(|_| AppError::internal("assign_batch_commit"))?;
    query_batch_by_id(&conn, &batch_id)
}

/// Pins existing on-hand stock to explicit serial numbers by appending a paired
/// out/in adjustment per unit. Serial tracking can only be switched on after
/// every on-hand unit has a serial, and this is that escape hatch.
pub fn assign_item_stock_to_serials(
    db: &Database,
    input: AssignItemStockToSerialsInput,
) -> Result<ListItemSerialsResult, AppError> {
    use crate::services::inventory::{
        OutwardCostMode, RecordStockMovementParams, get_current_wac_in, get_stock_on_hand_in,
        record_stock_movement_tx,
    };

    let mut serials: Vec<String> = Vec::new();
    for raw in &input.serials {
        let serial = raw.trim().to_owned();
        if serial.is_empty() {
            continue;
        }
        if serial.chars().count() > 96 {
            return Err(field_err(
                "serials",
                "A serial number must be 96 characters or fewer.",
            ));
        }
        if serials.contains(&serial) {
            return Err(field_err(
                "serials",
                "The same serial number appears twice.",
            ));
        }
        serials.push(serial);
    }
    if serials.is_empty() {
        return Err(field_err(
            "serials",
            "Enter at least one serial number to assign.",
        ));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("assign_serials_tx"))?;
    let (warehouse_id, _) =
        crate::services::inventory::resolve_warehouse_pub(&tx, input.warehouse_id.as_deref())?;
    let item_id = input.item_id.trim().to_owned();
    let (is_service, track_stock): (i64, i64) = tx
        .query_row(
            "SELECT is_service, track_stock FROM items WHERE id = ?1",
            [&item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("assign_serial_item"))?
        .ok_or_else(|| field_err("item_id", "Item not found."))?;
    if is_service != 0 || track_stock == 0 {
        return Err(field_err(
            "item_id",
            "Only stock-tracked goods can be assigned serial numbers.",
        ));
    }

    let on_hand = get_stock_on_hand_in(&tx, &item_id, Some(&warehouse_id))?;
    let unassigned: i64 = tx
        .query_row(
            "SELECT COALESCE(SUM(CASE WHEN direction = 'in' THEN quantity_thousandths
                                      ELSE -quantity_thousandths END), 0)
             FROM stock_movements
             WHERE item_id = ?1 AND warehouse_id = ?2 AND serial_no IS NULL",
            params![item_id, warehouse_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("unassigned_serial_stock"))?;
    let requested_thou = i64::try_from(serials.len())
        .unwrap_or(0)
        .saturating_mul(1000);
    if requested_thou > unassigned.min(on_hand) {
        return Err(field_err(
            "serials",
            "More serials were entered than the unassigned stock on hand.",
        ));
    }

    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let wac = get_current_wac_in(&tx, &item_id, Some(&warehouse_id)).unwrap_or(0);
    for serial in &serials {
        let already: bool = tx
            .query_row(
                "SELECT EXISTS(
                    SELECT 1 FROM item_serials WHERE item_id = ?1 AND serial_no = ?2
                 )",
                params![item_id, serial],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("serial_exists_check"))?;
        if already {
            return Err(AppError {
                code: "CONFLICT".into(),
                message: format!("Serial {serial} is already registered for this item."),
                fields: None,
            });
        }
        for direction in [StockDirection::Out, StockDirection::In] {
            record_stock_movement_tx(
                &tx,
                RecordStockMovementParams {
                    item_id: &item_id,
                    warehouse_id: Some(&warehouse_id),
                    movement_date: &today,
                    direction,
                    quantity_thousandths: 1000,
                    source_doc_type: "adjustment",
                    source_doc_id: None,
                    source_line_id: None,
                    unit_cost_paise: wac,
                    outward_cost_mode: OutwardCostMode::IssueAtCurrentWac,
                    reason: Some("Assign opening stock to serial"),
                    batch_no: None,
                    serial_no: if direction == StockDirection::In {
                        Some(serial.as_str())
                    } else {
                        None
                    },
                    expiry_date: None,
                    idempotency_key: None,
                    device_id: &dev_id,
                    now: &now,
                },
            )?;
        }
    }

    record_audit(
        &tx,
        "items",
        &item_id,
        "update",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "assigned_serials": serials,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_assign_serials"))?;

    tx.commit()
        .map_err(|_| AppError::internal("assign_serials_commit"))?;
    let mut stmt = conn
        .prepare(&format!(
            "{SERIAL_SELECT_SQL} WHERE s.item_id = ?1 AND s.status = 'in_stock'
             ORDER BY s.serial_no LIMIT 500"
        ))
        .map_err(|_| AppError::internal("assigned_serials_prepare"))?;
    let serials = stmt
        .query_map([&item_id], map_serial_row)
        .map_err(|_| AppError::internal("assigned_serials_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("assigned_serials_collect"))?;
    let total = u32::try_from(serials.len()).unwrap_or(0);
    Ok(ListItemSerialsResult { serials, total })
}
