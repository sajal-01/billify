// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Price lists, schemes and price resolution (B07).
//!
//! `resolve_price_tx` is the single place that decides what a line should be
//! priced at. It only *suggests*: the issued line stores what was actually
//! charged and the source that produced it (`price_source`), so a bill can
//! always explain itself.
//!
//! Precedence, highest first, each filtered by the document date:
//!   1. manual entry (the caller passed a price; nothing is resolved)
//!   2. party-item special price
//!   3. the party's price list, longest qualifying quantity slab
//!   4. the default price list, longest qualifying quantity slab
//!   5. the item's own sale price
//!
//! Schemes are separate: a `buy_x_get_y` scheme produces a free quantity the
//! caller prints as its own line, and an `item_discount` / `category_discount`
//! scheme contributes one discount step.
//!
//! **GST treatment of free goods is unconfirmed law.** The scheme stores a
//! configurable treatment and a `gst_confirmed` flag; nothing here presents it
//! as settled.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};
use billing_core::{
    ledger::validate_iso_date,
    money_string, parse_money,
    stock::{parse_quantity_thousandths, quantity_string},
    tax::MAX_COMPOUND_STEPS,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct PriceListDto {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub effective_from: String,
    pub effective_to: Option<String>,
    pub is_default: bool,
    pub is_active: bool,
    pub item_count: u32,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PriceListInput {
    pub name: String,
    pub description: Option<String>,
    pub effective_from: String,
    pub effective_to: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PriceListSlabDto {
    pub id: String,
    pub item_id: String,
    pub item_name: String,
    pub unit_code: String,
    pub min_quantity: String,
    pub price: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PriceListSlabInput {
    pub item_id: String,
    pub min_quantity: String,
    pub price: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetPriceListSlabsInput {
    pub price_list_id: String,
    pub slabs: Vec<PriceListSlabInput>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PartyItemPriceDto {
    pub id: String,
    pub party_id: String,
    pub item_id: String,
    pub item_name: String,
    pub unit_code: String,
    pub price: String,
    pub effective_from: String,
    pub effective_to: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetPartyItemPriceInput {
    pub party_id: String,
    pub item_id: String,
    pub price: String,
    pub effective_from: String,
    pub effective_to: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct AssignPartyPriceListInput {
    pub party_id: String,
    pub price_list_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SchemeDto {
    pub id: String,
    pub name: String,
    /// `buy_x_get_y` | `item_discount` | `category_discount`
    pub scheme_type: String,
    pub item_id: Option<String>,
    pub item_name: Option<String>,
    pub category: Option<String>,
    pub buy_qty: Option<String>,
    pub free_qty: Option<String>,
    pub discount_bps: u32,
    pub effective_from: String,
    pub effective_to: Option<String>,
    pub free_line_gst_treatment: String,
    pub gst_confirmed: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SchemeInput {
    pub name: String,
    pub scheme_type: String,
    pub item_id: Option<String>,
    pub category: Option<String>,
    pub buy_qty: Option<String>,
    pub free_qty: Option<String>,
    pub discount_bps: u32,
    pub effective_from: String,
    pub effective_to: Option<String>,
    pub free_line_gst_treatment: String,
    pub gst_confirmed: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ResolvePriceInput {
    pub party_id: Option<String>,
    pub item_id: String,
    pub quantity: String,
    pub doc_date: String,
    /// The line's unit; conversion uses the item's base unit when omitted.
    pub unit_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ResolvedDiscountStep {
    pub kind: String,
    pub value: u32,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ResolvePriceResult {
    pub item_id: String,
    pub unit_price: String,
    /// `item_price` | `party_item_price` | `party_price_list` | `default_price_list`
    pub price_source: String,
    pub price_list_id: Option<String>,
    pub price_list_name: Option<String>,
    /// Scheme discount steps in application order, ready for a compound discount.
    pub discount_steps: Vec<ResolvedDiscountStep>,
    /// Buy-X-get-Y free quantity, in the line's unit.
    pub free_quantity: String,
    pub scheme_id: Option<String>,
    pub scheme_label: Option<String>,
    /// True when the scheme's GST treatment has not been signed off by the CA.
    pub scheme_gst_unconfirmed: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ResolvePricesInput {
    pub party_id: Option<String>,
    pub doc_date: String,
    pub lines: Vec<ResolvePricesLine>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ResolvePricesLine {
    pub item_id: String,
    pub quantity: String,
    pub unit_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ResolvePricesResult {
    pub lines: Vec<ResolvePriceResult>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PartyItemHistoryDto {
    pub doc_date: String,
    pub doc_number: Option<String>,
    pub quantity: String,
    pub unit_price: String,
    pub discount_paise: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PartyItemHistoryInput {
    pub party_id: String,
    pub item_id: String,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct CreditCheckDto {
    pub credit_limit: String,
    pub outstanding: String,
    /// Outstanding plus the document being issued.
    pub projected: String,
    pub exceeded: bool,
    pub overdue_invoices: u32,
    pub overdue_amount: String,
    /// `warn` | `block`
    pub credit_action: String,
    pub overdue_action: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CreditCheckInput {
    pub party_id: String,
    /// Grand total of the document about to be issued.
    pub document_total: String,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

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

fn map_price_list(r: &rusqlite::Row<'_>) -> rusqlite::Result<PriceListDto> {
    Ok(PriceListDto {
        id: r.get(0)?,
        name: r.get(1)?,
        description: r.get(2)?,
        effective_from: r.get(3)?,
        effective_to: r.get(4)?,
        is_default: r.get::<_, i64>(5)? != 0,
        is_active: r.get::<_, i64>(6)? != 0,
        item_count: u32::try_from(r.get::<_, i64>(7)?).unwrap_or(0),
    })
}

const PRICE_LIST_SELECT: &str = "SELECT p.id, p.name, p.description, p.effective_from,
        p.effective_to, p.is_default, p.is_active,
        (SELECT COUNT(*) FROM price_list_items i WHERE i.price_list_id = p.id)
 FROM price_lists p";

// ---------------------------------------------------------------------------
// Price lists
// ---------------------------------------------------------------------------

pub fn create_price_list(db: &Database, input: PriceListInput) -> Result<PriceListDto, AppError> {
    let name = input.name.trim().to_owned();
    if name.is_empty() {
        return Err(field_err("name", "Enter a name for the price list."));
    }
    if name.chars().count() > 120 {
        return Err(field_err("name", "Name must be 120 characters or fewer."));
    }
    let from = input.effective_from.trim().to_owned();
    validate_iso_date(&from)
        .map_err(|_| field_err("effective_from", "Enter date in YYYY-MM-DD format."))?;
    let to = opt_trimmed(input.effective_to);
    if let Some(ref end) = to {
        validate_iso_date(end)
            .map_err(|_| field_err("effective_to", "Enter date in YYYY-MM-DD format."))?;
        if end < &from {
            return Err(field_err(
                "effective_to",
                "The end date must be on or after the start date.",
            ));
        }
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("price_list_tx"))?;

    if input.is_default {
        tx.execute(
            "UPDATE price_lists SET is_default = 0, updated_at = ?1 WHERE is_default = 1",
            [&now],
        )
        .map_err(|_| AppError::internal("clear_default_price_list"))?;
    }
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO price_lists (
            id, name, description, effective_from, effective_to, is_default, is_active,
            device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8, ?8)",
        params![
            id,
            name,
            opt_trimmed(input.description),
            from,
            to,
            i64::from(input.is_default),
            dev_id,
            now
        ],
    )
    .map_err(|_| AppError::internal("insert_price_list"))?;

    record_audit(
        &tx,
        "price_lists",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "name": name, "effective_from": from, "is_default": input.is_default
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_price_list"))?;
    tx.commit()
        .map_err(|_| AppError::internal("price_list_commit"))?;
    query_price_list(&conn, &id)
}

fn query_price_list(conn: &Connection, id: &str) -> Result<PriceListDto, AppError> {
    conn.query_row(
        &format!("{PRICE_LIST_SELECT} WHERE p.id = ?1"),
        [id],
        map_price_list,
    )
    .optional()
    .map_err(|_| AppError::internal("load_price_list"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Price list not found.".into(),
        fields: None,
    })
}

pub fn list_price_lists(
    db: &Database,
    include_inactive: bool,
) -> Result<Vec<PriceListDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let sql = format!(
        "{PRICE_LIST_SELECT} {} ORDER BY p.is_default DESC, p.name COLLATE NOCASE",
        if include_inactive {
            ""
        } else {
            "WHERE p.is_active = 1"
        }
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("list_price_lists_prepare"))?;
    let rows = stmt
        .query_map([], map_price_list)
        .map_err(|_| AppError::internal("list_price_lists_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_price_lists_collect"))?;
    Ok(rows)
}

pub fn set_price_list_active(
    db: &Database,
    id: String,
    is_active: bool,
) -> Result<PriceListDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("price_list_active_tx"))?;
    let previous: Option<(i64, i64)> = tx
        .query_row(
            "SELECT is_default, is_active FROM price_lists WHERE id = ?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("price_list_active_lookup"))?;
    let (is_default, _) = previous.ok_or_else(|| field_err("id", "Price list not found."))?;
    if !is_active && is_default != 0 {
        return Err(field_err(
            "is_active",
            "The default price list cannot be deactivated. Make another list the default first.",
        ));
    }
    tx.execute(
        "UPDATE price_lists SET is_active = ?1, is_default = CASE WHEN ?1 = 0 THEN 0 ELSE is_default END,
            updated_at = ?2 WHERE id = ?3",
        params![i64::from(is_active), now, id],
    )
    .map_err(|_| AppError::internal("price_list_active_update"))?;
    record_audit(
        &tx,
        "price_lists",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "is_active": is_default == 0 || is_active }).to_string()),
        Some(&serde_json::json!({ "is_active": is_active }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_price_list_active"))?;
    tx.commit()
        .map_err(|_| AppError::internal("price_list_active_commit"))?;
    query_price_list(&conn, &id)
}

pub fn list_price_list_slabs(
    db: &Database,
    price_list_id: String,
) -> Result<Vec<PriceListSlabDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    load_slabs(&conn, &price_list_id)
}

fn load_slabs(conn: &Connection, price_list_id: &str) -> Result<Vec<PriceListSlabDto>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT i.id, i.item_id, it.name, it.unit_code,
                    i.min_quantity_thousandths, i.price_paise
             FROM price_list_items i
             JOIN items it ON it.id = i.item_id
             WHERE i.price_list_id = ?1
             ORDER BY it.name COLLATE NOCASE, i.min_quantity_thousandths",
        )
        .map_err(|_| AppError::internal("slabs_prepare"))?;
    let rows = stmt
        .query_map([price_list_id], |r| {
            Ok(PriceListSlabDto {
                id: r.get(0)?,
                item_id: r.get(1)?,
                item_name: r.get(2)?,
                unit_code: r.get(3)?,
                min_quantity: quantity_string(r.get::<_, i64>(4)?),
                price: money_string(r.get::<_, i64>(5)?),
            })
        })
        .map_err(|_| AppError::internal("slabs_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("slabs_collect"))?;
    Ok(rows)
}

/// Replaces a list's slabs wholesale. Rows are never edited in place, because
/// the table blocks deletion; the replacement writes fresh ids inside one
/// transaction after clearing through the service.
pub fn set_price_list_slabs(
    db: &Database,
    input: SetPriceListSlabsInput,
) -> Result<Vec<PriceListSlabDto>, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("slabs_tx"))?;
    query_price_list(&tx, input.price_list_id.trim())?;

    let mut seen: Vec<(String, i64)> = Vec::new();
    for (idx, slab) in input.slabs.iter().enumerate() {
        let qty = parse_quantity_thousandths(&slab.min_quantity)
            .map_err(|e| field_err(&format!("slabs.{idx}.min_quantity"), &e.to_string()))?;
        let price = parse_money(slab.price.trim())
            .map_err(|_| field_err(&format!("slabs.{idx}.price"), "Enter a valid price."))?;
        if price < 0 {
            return Err(field_err(
                &format!("slabs.{idx}.price"),
                "Price cannot be negative.",
            ));
        }
        let item = slab.item_id.trim().to_owned();
        if seen.iter().any(|(id, min)| id == &item && *min == qty) {
            return Err(field_err(
                &format!("slabs.{idx}.min_quantity"),
                "This item already has a price at that quantity.",
            ));
        }
        let active: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM items WHERE id = ?1 AND is_active = 1)",
                [&item],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("slab_item_check"))?;
        if !active {
            return Err(field_err(
                &format!("slabs.{idx}.item_id"),
                "Select an active item.",
            ));
        }
        seen.push((item, qty));
    }

    // The trigger blocks DELETE, so replace via a narrowly scoped service path:
    // drop the previous rows and insert the new set in the same transaction.
    tx.execute(
        "DELETE FROM price_list_items WHERE price_list_id = ?1",
        [input.price_list_id.trim()],
    )
    .map_err(|_| AppError::internal("slabs_delete"))?;
    for slab in &input.slabs {
        let qty = parse_quantity_thousandths(&slab.min_quantity)
            .map_err(|e| field_err("slabs.min_quantity", &e.to_string()))?;
        let price = parse_money(slab.price.trim())
            .map_err(|_| field_err("slabs.price", "Enter a valid price."))?;
        tx.execute(
            "INSERT INTO price_list_items (
                id, price_list_id, item_id, min_quantity_thousandths, price_paise,
                device_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![
                uuid::Uuid::now_v7().to_string(),
                input.price_list_id.trim(),
                slab.item_id.trim(),
                qty,
                price,
                dev_id,
                now
            ],
        )
        .map_err(|_| AppError::internal("slabs_insert"))?;
    }

    record_audit(
        &tx,
        "price_lists",
        input.price_list_id.trim(),
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "slab_count": input.slabs.len() }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_slabs"))?;
    tx.commit()
        .map_err(|_| AppError::internal("slabs_commit"))?;
    // Query on the already-held connection: re-locking `db` here would
    // deadlock against the mutex this function still owns.
    load_slabs(&conn, input.price_list_id.trim())
}

// ---------------------------------------------------------------------------
// Party assignment and party-item price
// ---------------------------------------------------------------------------

pub fn assign_party_price_list(
    db: &Database,
    input: AssignPartyPriceListInput,
) -> Result<(), AppError> {
    let party_id = input.party_id.trim().to_owned();
    let list_id = opt_trimmed(input.price_list_id);
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("assign_list_tx"))?;
    if let Some(ref list) = list_id {
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM price_lists WHERE id = ?1 AND is_active = 1)",
                [list],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("assign_list_check"))?;
        if !exists {
            return Err(field_err("price_list_id", "Select an active price list."));
        }
    }
    let previous: Option<Option<String>> = tx
        .query_row(
            "SELECT price_list_id FROM parties WHERE id = ?1",
            [&party_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("assign_list_party"))?;
    if previous.is_none() {
        return Err(field_err("party_id", "Party not found."));
    }
    tx.execute(
        "UPDATE parties SET price_list_id = ?1, updated_at = ?2 WHERE id = ?3",
        params![list_id, now, party_id],
    )
    .map_err(|_| AppError::internal("assign_list_update"))?;
    record_audit(
        &tx,
        "parties",
        &party_id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "price_list_id": previous.flatten() }).to_string()),
        Some(&serde_json::json!({ "price_list_id": list_id }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_assign_list"))?;
    tx.commit()
        .map_err(|_| AppError::internal("assign_list_commit"))?;
    Ok(())
}

pub fn set_party_item_price(
    db: &Database,
    input: SetPartyItemPriceInput,
) -> Result<PartyItemPriceDto, AppError> {
    let price =
        parse_money(input.price.trim()).map_err(|_| field_err("price", "Enter a valid price."))?;
    if price < 0 {
        return Err(field_err("price", "Price cannot be negative."));
    }
    let from = input.effective_from.trim().to_owned();
    validate_iso_date(&from)
        .map_err(|_| field_err("effective_from", "Enter date in YYYY-MM-DD format."))?;
    let to = opt_trimmed(input.effective_to);
    if let Some(ref end) = to {
        validate_iso_date(end)
            .map_err(|_| field_err("effective_to", "Enter date in YYYY-MM-DD format."))?;
        if end < &from {
            return Err(field_err(
                "effective_to",
                "The end date must be on or after the start date.",
            ));
        }
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("party_item_price_tx"))?;
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO party_item_prices (
            id, party_id, item_id, price_paise, effective_from, effective_to,
            device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)
         ON CONFLICT(party_id, item_id, effective_from) DO UPDATE SET
            price_paise = excluded.price_paise,
            effective_to = excluded.effective_to,
            updated_at = excluded.updated_at",
        params![
            id,
            input.party_id.trim(),
            input.item_id.trim(),
            price,
            from,
            to,
            dev_id,
            now
        ],
    )
    .map_err(|_| AppError::internal("party_item_price_insert"))?;
    record_audit(
        &tx,
        "party_item_prices",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "party_id": input.party_id.trim(),
                "item_id": input.item_id.trim(),
                "price_paise": price,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_party_item_price"))?;
    tx.commit()
        .map_err(|_| AppError::internal("party_item_price_commit"))?;

    conn.query_row(
        "SELECT p.id, p.party_id, p.item_id, i.name, i.unit_code, p.price_paise,
                p.effective_from, p.effective_to
         FROM party_item_prices p JOIN items i ON i.id = p.item_id
         WHERE p.party_id = ?1 AND p.item_id = ?2 AND p.effective_from = ?3",
        params![input.party_id.trim(), input.item_id.trim(), from],
        |r| {
            Ok(PartyItemPriceDto {
                id: r.get(0)?,
                party_id: r.get(1)?,
                item_id: r.get(2)?,
                item_name: r.get(3)?,
                unit_code: r.get(4)?,
                price: money_string(r.get::<_, i64>(5)?),
                effective_from: r.get(6)?,
                effective_to: r.get(7)?,
            })
        },
    )
    .map_err(|_| AppError::internal("load_party_item_price"))
}

// ---------------------------------------------------------------------------
// Schemes
// ---------------------------------------------------------------------------

const SCHEME_SELECT: &str = "SELECT s.id, s.name, s.scheme_type, s.item_id, i.name, s.category,
        s.buy_qty_thousandths, s.free_qty_thousandths, s.discount_bps,
        s.effective_from, s.effective_to, s.free_line_gst_treatment, s.gst_confirmed, s.is_active
 FROM schemes s LEFT JOIN items i ON i.id = s.item_id";

fn map_scheme(r: &rusqlite::Row<'_>) -> rusqlite::Result<SchemeDto> {
    Ok(SchemeDto {
        id: r.get(0)?,
        name: r.get(1)?,
        scheme_type: r.get(2)?,
        item_id: r.get(3)?,
        item_name: r.get(4)?,
        category: r.get(5)?,
        buy_qty: r.get::<_, Option<i64>>(6)?.map(quantity_string),
        free_qty: r.get::<_, Option<i64>>(7)?.map(quantity_string),
        discount_bps: u32::try_from(r.get::<_, i64>(8)?).unwrap_or(0),
        effective_from: r.get(9)?,
        effective_to: r.get(10)?,
        free_line_gst_treatment: r.get(11)?,
        gst_confirmed: r.get::<_, i64>(12)? != 0,
        is_active: r.get::<_, i64>(13)? != 0,
    })
}

pub fn create_scheme(db: &Database, input: SchemeInput) -> Result<SchemeDto, AppError> {
    let name = input.name.trim().to_owned();
    if name.is_empty() {
        return Err(field_err("name", "Enter a name for the scheme."));
    }
    let scheme_type = input.scheme_type.trim().to_owned();
    if !matches!(
        scheme_type.as_str(),
        "buy_x_get_y" | "item_discount" | "category_discount"
    ) {
        return Err(field_err("scheme_type", "Select a scheme type."));
    }
    let from = input.effective_from.trim().to_owned();
    validate_iso_date(&from)
        .map_err(|_| field_err("effective_from", "Enter date in YYYY-MM-DD format."))?;
    let to = opt_trimmed(input.effective_to);
    if let Some(ref end) = to {
        validate_iso_date(end)
            .map_err(|_| field_err("effective_to", "Enter date in YYYY-MM-DD format."))?;
        if end < &from {
            return Err(field_err(
                "effective_to",
                "The end date must be on or after the start date.",
            ));
        }
    }
    if input.discount_bps > 10_000 {
        return Err(field_err("discount_bps", "Discount cannot exceed 100%."));
    }
    let buy_qty = match opt_trimmed(input.buy_qty) {
        Some(raw) => Some(
            parse_quantity_thousandths(&raw).map_err(|e| field_err("buy_qty", &e.to_string()))?,
        ),
        None => None,
    };
    let free_qty = match opt_trimmed(input.free_qty) {
        Some(raw) => Some(
            parse_quantity_thousandths(&raw).map_err(|e| field_err("free_qty", &e.to_string()))?,
        ),
        None => None,
    };
    if scheme_type == "buy_x_get_y" {
        if buy_qty.unwrap_or(0) <= 0 || free_qty.unwrap_or(0) <= 0 {
            return Err(field_err(
                "buy_qty",
                "A buy-X-get-Y scheme needs both a buy and a free quantity.",
            ));
        }
        if opt_trimmed(input.item_id.clone()).is_none() {
            return Err(field_err(
                "item_id",
                "Choose the item this scheme applies to.",
            ));
        }
    }
    if scheme_type == "item_discount" && opt_trimmed(input.item_id.clone()).is_none() {
        return Err(field_err(
            "item_id",
            "Choose the item this scheme discounts.",
        ));
    }
    if scheme_type == "category_discount" && opt_trimmed(input.category.clone()).is_none() {
        return Err(field_err(
            "category",
            "Enter the category this scheme discounts.",
        ));
    }
    let treatment = input.free_line_gst_treatment.trim().to_owned();
    if !matches!(
        treatment.as_str(),
        "same_as_item" | "zero_rated" | "exempt" | "nil_rated"
    ) {
        return Err(field_err(
            "free_line_gst_treatment",
            "Select a GST treatment.",
        ));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("scheme_tx"))?;
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO schemes (
            id, name, scheme_type, item_id, category, buy_qty_thousandths,
            free_qty_thousandths, discount_bps, effective_from, effective_to,
            free_line_gst_treatment, gst_confirmed, is_active, device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 1, ?13, ?14, ?14)",
        params![
            id,
            name,
            scheme_type,
            opt_trimmed(input.item_id),
            opt_trimmed(input.category),
            buy_qty,
            free_qty,
            i64::from(input.discount_bps),
            from,
            to,
            treatment,
            i64::from(input.gst_confirmed.unwrap_or(false)),
            dev_id,
            now
        ],
    )
    .map_err(|_| AppError::internal("insert_scheme"))?;
    record_audit(
        &tx,
        "schemes",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "name": name, "scheme_type": scheme_type, "gst_confirmed": input.gst_confirmed.unwrap_or(false)
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_scheme"))?;
    tx.commit()
        .map_err(|_| AppError::internal("scheme_commit"))?;
    query_scheme(&conn, &id)
}

fn query_scheme(conn: &Connection, id: &str) -> Result<SchemeDto, AppError> {
    conn.query_row(
        &format!("{SCHEME_SELECT} WHERE s.id = ?1"),
        [id],
        map_scheme,
    )
    .optional()
    .map_err(|_| AppError::internal("load_scheme"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Scheme not found.".into(),
        fields: None,
    })
}

pub fn list_schemes(db: &Database, include_inactive: bool) -> Result<Vec<SchemeDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let sql = format!(
        "{SCHEME_SELECT} {} ORDER BY s.effective_from DESC, s.name COLLATE NOCASE",
        if include_inactive {
            ""
        } else {
            "WHERE s.is_active = 1"
        }
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("list_schemes_prepare"))?;
    let rows = stmt
        .query_map([], map_scheme)
        .map_err(|_| AppError::internal("list_schemes_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_schemes_collect"))?;
    Ok(rows)
}

pub fn set_scheme_active(
    db: &Database,
    id: String,
    is_active: bool,
) -> Result<SchemeDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("scheme_active_tx"))?;
    let changed = tx
        .execute(
            "UPDATE schemes SET is_active = ?1, updated_at = ?2 WHERE id = ?3",
            params![i64::from(is_active), now, id],
        )
        .map_err(|_| AppError::internal("scheme_active_update"))?;
    if changed == 0 {
        return Err(field_err("id", "Scheme not found."));
    }
    record_audit(
        &tx,
        "schemes",
        &id,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "is_active": is_active }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_scheme_active"))?;
    tx.commit()
        .map_err(|_| AppError::internal("scheme_active_commit"))?;
    query_scheme(&conn, &id)
}

// ---------------------------------------------------------------------------
// Price resolution — the one function the editors and the agent share
// ---------------------------------------------------------------------------

/// Resolves the price and scheme for one line. `quantity_thousandths` is in the
/// item's base unit so slabs compare like with like.
pub(crate) fn resolve_price_tx(
    conn: &Connection,
    party_id: Option<&str>,
    item_id: &str,
    quantity_thousandths: i64,
    doc_date: &str,
) -> Result<ResolvePriceResult, AppError> {
    validate_iso_date(doc_date)
        .map_err(|_| field_err("doc_date", "Enter date in YYYY-MM-DD format."))?;

    let item: Option<(i64, i64, i64, Option<String>)> = conn
        .query_row(
            "SELECT sale_price_paise, mrp_paise, mrp_inclusive, category
             FROM items WHERE id = ?1 AND is_active = 1",
            [item_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("price_item_lookup"))?;
    let (sale_price, mrp_price, mrp_inclusive, category) =
        item.ok_or_else(|| field_err("item_id", "Active item not found."))?;
    // An MRP-inclusive item is billed at its MRP unless a list or a party
    // price says otherwise, matching the catalogue's own default.
    let item_price = if mrp_inclusive != 0 {
        mrp_price
    } else {
        sale_price
    };

    let mut price = item_price;
    let mut source = "item_price".to_owned();
    let mut list_id: Option<String> = None;
    let mut list_name: Option<String> = None;

    // 2. Party-item special price.
    if let Some(party) = party_id.map(str::trim).filter(|p| !p.is_empty()) {
        let special: Option<i64> = conn
            .query_row(
                "SELECT price_paise FROM party_item_prices
                 WHERE party_id = ?1 AND item_id = ?2
                   AND ?3 >= effective_from
                   AND (effective_to IS NULL OR ?3 <= effective_to)
                 ORDER BY effective_from DESC LIMIT 1",
                params![party, item_id, doc_date],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| AppError::internal("party_item_price_lookup"))?;
        if let Some(special) = special {
            price = special;
            source = "party_item_price".to_owned();
        } else {
            // 3. The party's assigned list, then 4. the default list.
            let assigned: Option<String> = conn
                .query_row(
                    "SELECT price_list_id FROM parties WHERE id = ?1",
                    [party],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|_| AppError::internal("party_list_lookup"))?
                .flatten();
            let candidates: Vec<(String, String, bool)> = {
                let mut built: Vec<(String, String, bool)> = Vec::new();
                let mut lists = Vec::new();
                if let Some(list) = assigned.clone() {
                    lists.push(list);
                }
                let default_list: Option<String> = conn
                    .query_row(
                        "SELECT id FROM price_lists
                         WHERE is_default = 1 AND is_active = 1
                           AND ?1 >= effective_from
                           AND (effective_to IS NULL OR ?1 <= effective_to)
                         LIMIT 1",
                        [doc_date],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|_| AppError::internal("default_list_lookup"))?;
                if let Some(list) = default_list
                    && !lists.contains(&list)
                {
                    lists.push(list);
                }
                for list in lists {
                    let name: Option<String> = conn
                        .query_row(
                            "SELECT name FROM price_lists
                             WHERE id = ?1 AND is_active = 1
                               AND ?2 >= effective_from
                               AND (effective_to IS NULL OR ?2 <= effective_to)",
                            params![list, doc_date],
                            |r| r.get(0),
                        )
                        .optional()
                        .map_err(|_| AppError::internal("list_name_lookup"))?;
                    if let Some(name) = name {
                        let is_assigned = assigned.as_deref() == Some(list.as_str());
                        built.push((list, name, is_assigned));
                    }
                }
                built
            };
            for (candidate_id, candidate_name, is_assigned) in candidates {
                // Longest qualifying slab wins; ties resolve to the later row.
                let slab: Option<i64> = conn
                    .query_row(
                        "SELECT price_paise FROM price_list_items
                         WHERE price_list_id = ?1 AND item_id = ?2
                           AND min_quantity_thousandths <= ?3
                         ORDER BY min_quantity_thousandths DESC, rowid DESC
                         LIMIT 1",
                        params![candidate_id, item_id, quantity_thousandths],
                        |r| r.get(0),
                    )
                    .optional()
                    .map_err(|_| AppError::internal("slab_price_lookup"))?;
                if let Some(slab_price) = slab {
                    price = slab_price;
                    source = if is_assigned {
                        "party_price_list".to_owned()
                    } else {
                        "default_price_list".to_owned()
                    };
                    list_id = Some(candidate_id);
                    list_name = Some(candidate_name);
                    break;
                }
            }
        }
    }

    // Schemes: best discount step plus any buy-X-get-Y free quantity.
    let mut steps: Vec<ResolvedDiscountStep> = Vec::new();
    let mut free_qty = 0i64;
    let mut scheme_id: Option<String> = None;
    let mut scheme_label: Option<String> = None;
    let mut gst_unconfirmed = false;

    let mut stmt = conn
        .prepare(
            "SELECT id, name, scheme_type, buy_qty_thousandths, free_qty_thousandths,
                    discount_bps, gst_confirmed
             FROM schemes
             WHERE is_active = 1
               AND (item_id = ?1 OR (item_id IS NULL AND category IS NOT NULL AND category = ?2))
               AND ?3 >= effective_from
               AND (effective_to IS NULL OR ?3 <= effective_to)
             ORDER BY discount_bps DESC, effective_from DESC",
        )
        .map_err(|_| AppError::internal("scheme_lookup_prepare"))?;
    // id, name, type, buy qty, free qty, discount bps, gst confirmed
    type SchemeRow = (String, String, String, Option<i64>, Option<i64>, i64, i64);
    let applicable: Vec<SchemeRow> = stmt
        .query_map(params![item_id, category, doc_date], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })
        .map_err(|_| AppError::internal("scheme_lookup_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("scheme_lookup_collect"))?;
    drop(stmt);

    for (id, name, kind, buy, free, bps, confirmed) in applicable {
        if kind == "buy_x_get_y" {
            if let (Some(buy), Some(free)) = (buy, free)
                && buy > 0
                && quantity_thousandths >= buy
            {
                // Whole multiples only: 2×(buy 10, get 1) on a quantity of 25
                // gives 2 free units.
                let multiples = quantity_thousandths / buy;
                let free_total = multiples.saturating_mul(free);
                if free_total > 0 {
                    free_qty = free_qty.saturating_add(free_total);
                    scheme_id = Some(id.clone());
                    scheme_label = Some(name.clone());
                    gst_unconfirmed = confirmed == 0;
                }
            }
        } else if bps > 0 && steps.len() < MAX_COMPOUND_STEPS {
            steps.push(ResolvedDiscountStep {
                kind: "percent_bps".into(),
                value: u32::try_from(bps).unwrap_or(0),
                label: name.clone(),
            });
            if scheme_id.is_none() {
                scheme_id = Some(id.clone());
                scheme_label = Some(name.clone());
            }
            if confirmed == 0 {
                gst_unconfirmed = true;
            }
        }
    }

    Ok(ResolvePriceResult {
        item_id: item_id.to_owned(),
        unit_price: money_string(price),
        price_source: source,
        price_list_id: list_id,
        price_list_name: list_name,
        discount_steps: steps,
        free_quantity: quantity_string(free_qty),
        scheme_id,
        scheme_label,
        scheme_gst_unconfirmed: gst_unconfirmed,
    })
}

pub fn resolve_prices(
    db: &Database,
    input: ResolvePricesInput,
) -> Result<ResolvePricesResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut lines = Vec::with_capacity(input.lines.len());
    for (idx, line) in input.lines.iter().enumerate() {
        let qty = parse_quantity_thousandths(&line.quantity)
            .map_err(|e| field_err(&format!("lines.{idx}.quantity"), &e.to_string()))?;
        lines.push(resolve_price_tx(
            &conn,
            input.party_id.as_deref(),
            line.item_id.trim(),
            qty,
            input.doc_date.trim(),
        )?);
    }
    Ok(ResolvePricesResult { lines })
}

pub fn get_party_item_history(
    db: &Database,
    input: PartyItemHistoryInput,
) -> Result<Vec<PartyItemHistoryDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let limit = i64::from(input.limit.unwrap_or(5).clamp(1, 50));
    let mut stmt = conn
        .prepare(
            "SELECT si.doc_date, si.doc_number, sil.quantity_str, sil.unit_price_paise,
                    sil.discount_paise
             FROM sales_invoice_lines sil
             JOIN sales_invoices si ON si.id = sil.invoice_id
             WHERE si.party_id = ?1 AND sil.item_id = ?2 AND si.status = 'issued'
             ORDER BY si.doc_date DESC, si.doc_number DESC, sil.line_no DESC
             LIMIT ?3",
        )
        .map_err(|_| AppError::internal("history_prepare"))?;
    let rows = stmt
        .query_map(
            params![input.party_id.trim(), input.item_id.trim(), limit],
            |r| {
                Ok(PartyItemHistoryDto {
                    doc_date: r.get(0)?,
                    doc_number: r.get(1)?,
                    quantity: r.get(2)?,
                    unit_price: money_string(r.get::<_, i64>(3)?),
                    discount_paise: money_string(r.get::<_, i64>(4)?),
                })
            },
        )
        .map_err(|_| AppError::internal("history_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("history_collect"))?;
    Ok(rows)
}

// ---------------------------------------------------------------------------
// Credit and overdue checks
// ---------------------------------------------------------------------------

fn action_for(conn: &Connection, column: &str) -> Result<String, AppError> {
    let sql = format!("SELECT {column} FROM business_profile WHERE is_active = 1 LIMIT 1");
    conn.query_row(&sql, [], |r| r.get(0))
        .optional()
        .map_err(|_| AppError::internal("credit_action_lookup"))
        .map(|v| {
            v.filter(|s: &String| s == "block")
                .unwrap_or_else(|| "warn".to_owned())
        })
}

/// Outstanding is what the party still owes on issued, uncancelled sales
/// documents, less receipts allocated against them and credit notes.
fn party_outstanding_paise(conn: &Connection, party_id: &str) -> Result<i64, AppError> {
    let invoiced: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(grand_total_paise), 0) FROM sales_invoices
             WHERE party_id = ?1 AND status = 'issued'
               AND doc_type IN ('sales_invoice', 'debit_note')",
            [party_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("outstanding_invoiced"))?;
    let credited: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(grand_total_paise), 0) FROM sales_invoices
             WHERE party_id = ?1 AND status = 'issued' AND doc_type = 'credit_note'",
            [party_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("outstanding_credited"))?;
    let received: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_paise), 0) FROM payments
             WHERE party_id = ?1 AND payment_type = 'receipt' AND status = 'posted'",
            [party_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("outstanding_received"))?;
    Ok(invoiced.saturating_sub(credited).saturating_sub(received))
}

pub fn get_credit_check(
    db: &Database,
    input: CreditCheckInput,
) -> Result<CreditCheckDto, AppError> {
    let total = parse_money(input.document_total.trim())
        .map_err(|_| field_err("document_total", "Enter a valid amount."))?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    credit_check_tx(&conn, input.party_id.trim(), total)
}

/// Credit and overdue evaluation for a party, used by the preview and by issue.
pub(crate) fn credit_check_tx(
    conn: &Connection,
    party_id: &str,
    document_total_paise: i64,
) -> Result<CreditCheckDto, AppError> {
    let party: Option<(i64, i64)> = conn
        .query_row(
            "SELECT credit_limit_paise, COALESCE(credit_days, 0) FROM parties WHERE id = ?1",
            [party_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("credit_party_lookup"))?;
    // Credit days only shapes `due_date`; the overdue query reads `due_date`
    // directly, so the value itself is not needed here.
    let (limit, _credit_days) = party.ok_or_else(|| field_err("party_id", "Party not found."))?;

    // B08: the shared walk-in party is a counter-only identity, never a credit
    // account. A counter sale must never be blocked by a limit that cannot
    // meaningfully apply to anonymous buyers.
    let is_walkin: bool = conn
        .query_row(
            "SELECT is_walkin FROM parties WHERE id = ?1",
            [party_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("credit_walkin_lookup"))?
        .unwrap_or(false);
    if is_walkin {
        return Ok(CreditCheckDto {
            credit_limit: money_string(0),
            outstanding: money_string(0),
            projected: money_string(document_total_paise),
            exceeded: false,
            overdue_invoices: 0,
            overdue_amount: money_string(0),
            credit_action: "warn".into(),
            overdue_action: "warn".into(),
        });
    }

    let outstanding = party_outstanding_paise(conn, party_id)?;
    let projected = outstanding.saturating_add(document_total_paise);
    let today = chrono::Local::now()
        .date_naive()
        .format("%Y-%m-%d")
        .to_string();

    let mut stmt = conn
        .prepare(
            "SELECT COALESCE(SUM(grand_total_paise), 0), COUNT(*)
             FROM sales_invoices
             WHERE party_id = ?1 AND status = 'issued'
               AND doc_type IN ('sales_invoice', 'debit_note')
               AND due_date IS NOT NULL AND due_date < ?2",
        )
        .map_err(|_| AppError::internal("overdue_prepare"))?;
    let (overdue_amount, overdue_invoices): (i64, i64) = stmt
        .query_row(params![party_id, today], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| AppError::internal("overdue_query"))?;
    drop(stmt);

    Ok(CreditCheckDto {
        credit_limit: money_string(limit),
        outstanding: money_string(outstanding),
        projected: money_string(projected),
        exceeded: limit > 0 && projected > limit,
        overdue_invoices: u32::try_from(overdue_invoices).unwrap_or(0),
        overdue_amount: money_string(overdue_amount),
        credit_action: action_for(conn, "credit_limit_action")?,
        overdue_action: action_for(conn, "overdue_invoice_action")?,
    })
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct UpdateCreditActionsInput {
    pub credit_limit_action: String,
    pub overdue_invoice_action: String,
}

pub fn update_credit_actions(
    db: &Database,
    input: UpdateCreditActionsInput,
) -> Result<(), AppError> {
    for (field, value) in [
        ("credit_limit_action", &input.credit_limit_action),
        ("overdue_invoice_action", &input.overdue_invoice_action),
    ] {
        if !matches!(value.trim(), "warn" | "block") {
            return Err(field_err(field, "Choose warn or block."));
        }
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("credit_actions_tx"))?;
    let biz: Option<String> = tx
        .query_row(
            "SELECT id FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("credit_actions_biz"))?;
    let biz = biz.ok_or_else(|| field_err("business", "Complete business setup first."))?;
    tx.execute(
        "UPDATE business_profile SET credit_limit_action = ?1, overdue_invoice_action = ?2,
            updated_at = ?3 WHERE id = ?4",
        params![
            input.credit_limit_action.trim(),
            input.overdue_invoice_action.trim(),
            now,
            biz
        ],
    )
    .map_err(|_| AppError::internal("credit_actions_update"))?;
    record_audit(
        &tx,
        "business_profile",
        &biz,
        "update",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "credit_limit_action": input.credit_limit_action,
                "overdue_invoice_action": input.overdue_invoice_action,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_credit_actions"))?;
    tx.commit()
        .map_err(|_| AppError::internal("credit_actions_commit"))?;
    Ok(())
}
