// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! POS counter billing (B08).
//!
//! The counter is a **second screen over the same issue service**, never a
//! second billing engine. A checkout is one `Immediate` transaction:
//!
//! 1. create (or reuse, by idempotency key) the draft;
//! 2. issue it through [`crate::services::sales::issue_sales_invoice_tx`], so
//!    numbering, stock, tax and the journal are the ordinary path;
//! 3. write every tender as a posted `receipt` in `payments`, allocated to the
//!    new bill, plus a `pos_tenders` join row.
//!
//! Any failure rolls the whole sale back: no bill exists without its payment,
//! and no payment exists without its bill. All amounts are integer paise; the
//! frontend never does the arithmetic.
//!
//! Shifts and cash variance are deliberately absent; they move to B08b.

use crate::{
    db::Database,
    services::{
        AppError,
        audit::record_audit,
        sales::{SalesInvoiceDto, SalesInvoiceInput, SalesInvoiceLineInput},
    },
};
use billing_core::money_string;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use specta::Type;

/// The shared counter identity created by migration 0032.
pub const WALKIN_PARTY_ID: &str = "party-walkin";

const TENDER_MODES: [&str; 4] = ["cash", "card", "upi", "bank"];

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PosTenderInput {
    /// `"cash"` | `"card"` | `"upi"` | `"bank"`. Credit is not a tender: an
    /// unpaid balance is simply the invoice's balance due.
    pub mode: String,
    /// Decimal rupee string.
    pub amount: String,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PosCheckoutInput {
    /// Stops a double submit billing twice: a repeat returns the first bill.
    pub idempotency_key: String,
    pub doc_date: String,
    pub financial_year_id: String,
    /// Defaults to the shared walk-in party. A named customer may be chosen
    /// before issue, which is the normal case for a known buyer.
    pub party_id: Option<String>,
    pub warehouse_id: Option<String>,
    pub series_id: Option<String>,
    pub lines: Vec<SalesInvoiceLineInput>,
    pub tenders: Vec<PosTenderInput>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PosTenderDto {
    pub payment_id: String,
    pub mode: String,
    pub amount: String,
    pub reference: Option<String>,
    pub doc_number: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PosCheckoutResult {
    pub invoice: SalesInvoiceDto,
    pub tenders: Vec<PosTenderDto>,
    pub grand_total: String,
    pub tendered: String,
    pub change_due: String,
    pub credit_due: String,
    pub is_walkin: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PosHeldCartDto {
    pub id: String,
    pub label: String,
    pub party_id: Option<String>,
    pub party_name: Option<String>,
    pub item_count: u32,
    pub running_total: String,
    pub created_at: String,
    pub cart_json: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct HoldCartInput {
    pub label: String,
    pub party_id: Option<String>,
    pub item_count: u32,
    pub running_total: String,
    pub cart_json: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PosUpiQrResult {
    pub upi_id: String,
    pub amount: String,
    pub doc_number: Option<String>,
}

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(field.to_owned(), message.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: "Some fields need attention.".into(),
        fields: Some(fields),
    }
}

fn load_device_id(conn: &Connection) -> Result<String, AppError> {
    // The device identity is the singleton row in `device_info`, not `app_meta`.
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

/// Runs one complete counter sale atomically. See the module docs.
pub fn checkout(db: &Database, input: PosCheckoutInput) -> Result<PosCheckoutResult, AppError> {
    let key = input.idempotency_key.trim().to_owned();
    if key.is_empty() {
        return Err(field_err(
            "idempotency_key",
            "A checkout needs an idempotency key.",
        ));
    }
    if input.lines.is_empty() {
        return Err(field_err("lines", "Add at least one item before checkout."));
    }
    if input.tenders.is_empty() {
        return Err(field_err(
            "tenders",
            "Enter at least one payment mode before checkout.",
        ));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;

    // A repeat submit returns the first bill instead of billing twice.
    if let Some(existing) = lookup_checkout(&conn, &key)? {
        return Ok(existing);
    }

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("pos_checkout_tx"))?;

    // Re-check inside the transaction: two rapid submits can both pass the
    // read above before either commits.
    if let Some(existing) = lookup_checkout(&tx, &key)? {
        tx.commit()
            .map_err(|_| AppError::internal("pos_checkout_commit"))?;
        return Ok(existing);
    }

    let dev_id = load_device_id(&tx)?;
    let now = chrono::Utc::now().to_rfc3339();

    let party_id = input
        .party_id
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .unwrap_or(WALKIN_PARTY_ID)
        .to_owned();
    let is_walkin = party_id == WALKIN_PARTY_ID;

    // Resolve the party's registration once: a walk-in (or any party without a
    // GSTIN) is a B2C, unregistered buyer.
    let party_has_gstin: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM parties
                           WHERE id = ?1 AND is_active = 1 AND gstin IS NOT NULL)",
            [&party_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("pos_party_lookup"))?;
    let (buyer_type, supply_type) = if party_has_gstin {
        ("registered", "b2b")
    } else {
        ("unregistered", "b2c")
    };

    if is_walkin {
        for tender in &input.tenders {
            if tender.mode.trim() == "credit" {
                return Err(field_err(
                    "tenders",
                    "A walk-in counter sale cannot be on credit. Take payment now or choose a named customer.",
                ));
            }
        }
    }

    let due_date = input.doc_date.clone();
    let draft = crate::services::sales::create_sales_draft_tx(
        &tx,
        SalesInvoiceInput {
            doc_type: "sales_invoice".into(),
            linked_invoice_id: None,
            note_reason: None,
            series_id: input.series_id.clone(),
            doc_date: input.doc_date.trim().to_owned(),
            due_date: Some(due_date),
            financial_year_id: input.financial_year_id.clone(),
            warehouse_id: input.warehouse_id.clone(),
            party_id: party_id.clone(),
            buyer_type: Some(buyer_type.into()),
            supply_type: Some(supply_type.into()),
            place_of_supply_state_code: None,
            place_of_supply_reason: None,
            customer_po_no: None,
            customer_po_date: None,
            challan_ref: None,
            payment_mode: None,
            declaration_text: None,
            jurisdiction_text: None,
            cheque_note: None,
            received_now: None,
            transport: None,
            is_reverse_charge: false,
            round_off_enabled: true,
            notes: input.notes.clone(),
            idempotency_key: Some(format!("{key}:draft")),
            client_expected_grand_total: None,
            salesman_id: None,
            cost_centre_id: None,
            lines: input.lines,
        },
    )?;

    // Issue through the ordinary path so numbering, stock, tax and the journal
    // are never reimplemented for the counter.
    let invoice = crate::services::sales::issue_sales_invoice_tx(&tx, &draft.id)?;
    let grand_total_paise = billing_core::parse_money(&invoice.grand_total)
        .map_err(|_| AppError::internal("pos_grand_total_parse"))?;

    let invoice_number = invoice
        .doc_number
        .clone()
        .ok_or_else(|| AppError::internal("pos_doc_number_missing"))?;

    // Validate every tender before writing any of them.
    let mut tenders: Vec<(String, i64, Option<String>)> = Vec::with_capacity(input.tenders.len());
    let mut tendered_paise: i64 = 0;
    for (idx, tender) in input.tenders.iter().enumerate() {
        let mode = tender.mode.trim().to_owned();
        if !TENDER_MODES.contains(&mode.as_str()) {
            return Err(field_err(
                &format!("tenders.{idx}.mode"),
                "Use cash, card, UPI or bank.",
            ));
        }
        let amount = billing_core::parse_money(tender.amount.trim())
            .map_err(|_| field_err(&format!("tenders.{idx}.amount"), "Enter a valid amount."))?;
        if amount <= 0 {
            return Err(field_err(
                &format!("tenders.{idx}.amount"),
                "A tender must be greater than zero.",
            ));
        }
        tendered_paise = tendered_paise.saturating_add(amount);
        tenders.push((mode, amount, tender.reference.clone()));
    }

    // i64::saturating_sub only clamps at the type bounds, not at zero, so a
    // plain `a - b` is the correct way to take the positive part of a
    // difference here. `change` and `credit` are never both non-zero.
    let change_paise = (tendered_paise - grand_total_paise).max(0);
    let credit_paise = (grand_total_paise - tendered_paise).max(0);

    // Record each tender as a posted receipt allocated to this bill. The
    // allocation is capped at the bill total; any excess is change, not income.
    let checkout_id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO pos_checkouts (
            id, idempotency_key, invoice_id, party_id, receipt_total_paise,
            grand_total_paise, change_paise, credit_paise, device_id, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            checkout_id,
            key,
            invoice.id,
            party_id,
            tendered_paise,
            grand_total_paise,
            change_paise,
            credit_paise,
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("pos_checkout_insert"))?;

    let mut written: Vec<PosTenderDto> = Vec::with_capacity(tenders.len());
    for (position, (mode, amount_paise, reference)) in tenders.into_iter().enumerate() {
        // Every tender gets a payment row so the drawer reconciles, even the
        // part that is handed back as change (which allocates nothing). The
        // helper allocates against the live due, so earlier tenders in a split
        // are already accounted for.
        let (payment_id, payment_number) = write_tender_tx(
            &tx,
            &checkout_id,
            &party_id,
            &input.financial_year_id,
            &invoice,
            &invoice_number,
            &mode,
            amount_paise,
            reference.as_deref(),
            position,
            &dev_id,
            &now,
        )?;
        written.push(PosTenderDto {
            payment_id,
            mode,
            amount: money_string(amount_paise),
            reference,
            doc_number: payment_number,
        });
    }

    record_audit(
        &tx,
        "pos_checkouts",
        &checkout_id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "invoice_id": invoice.id,
                "invoice_number": invoice_number,
                "tendered_paise": tendered_paise,
                "change_paise": change_paise,
                "credit_paise": credit_paise,
                "tenders": written.len(),
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_pos_checkout"))?;

    tx.commit()
        .map_err(|_| AppError::internal("pos_checkout_commit"))?;

    Ok(PosCheckoutResult {
        grand_total: money_string(grand_total_paise),
        tendered: money_string(tendered_paise),
        change_due: money_string(change_paise),
        credit_due: money_string(credit_paise),
        is_walkin,
        invoice,
        tenders: written,
    })
}

/// Writes one posted receipt and its tender row inside the checkout transaction.
#[allow(clippy::too_many_arguments)]
fn write_tender_tx(
    tx: &Transaction<'_>,
    checkout_id: &str,
    party_id: &str,
    financial_year_id: &str,
    invoice: &SalesInvoiceDto,
    invoice_number: &str,
    mode: &str,
    amount_paise: i64,
    reference: Option<&str>,
    position: usize,
    dev_id: &str,
    now: &str,
) -> Result<(String, String), AppError> {
    let business_id: String = tx
        .query_row(
            "SELECT business_id FROM sales_invoices WHERE id = ?1",
            [&invoice.id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("pos_receipt_business"))?;

    let payment_id = uuid::Uuid::now_v7().to_string();
    let (series_id, doc_number) = allocate_receipt_number_tx(tx, financial_year_id, now)?;

    tx.execute(
        "INSERT INTO payments (
            id, business_id, financial_year_id, party_id, series_id, doc_number,
            payment_type, payment_date, mode, reference, bank_account,
            cheque_number, cheque_date, cheque_status,
            amount_paise, tds_paise, discount_allowed_paise, notes,
            status, is_reversal, reversed_payment_id, reversal_reason,
            idempotency_key, device_id, created_at, updated_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            'receipt', ?7, ?8, ?9, NULL,
            NULL, NULL, NULL,
            ?10, 0, 0, ?11,
            'posted', 0, NULL, NULL,
            NULL, ?12, ?13, ?13
         )",
        params![
            payment_id,
            business_id,
            financial_year_id,
            party_id,
            series_id,
            doc_number,
            invoice.doc_date,
            mode,
            reference,
            amount_paise,
            format!("POS tender on {invoice_number}"),
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("pos_insert_receipt"))?;

    // Allocate only up to what is still due at this point in the transaction.
    // Earlier tenders in a split have already settled part of the bill, and an
    // allocation may never exceed the live due.
    let (_, _, _, _, outstanding) =
        crate::services::payments::compute_invoice_due_paise(tx, &invoice.id, None)?;
    let allocate = amount_paise.min(outstanding).max(0);
    if allocate > 0 {
        tx.execute(
            "INSERT INTO payment_allocations (
                id, payment_id, invoice_id, amount_paise, tds_paise,
                discount_allowed_paise, is_active, device_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, 0, 0, 1, ?5, ?6, ?6)",
            params![
                uuid::Uuid::now_v7().to_string(),
                payment_id,
                invoice.id,
                allocate,
                dev_id,
                now,
            ],
        )
        .map_err(|_| AppError::internal("pos_insert_allocation"))?;
    }

    tx.execute(
        "INSERT INTO pos_tenders (
            id, checkout_id, payment_id, mode, amount_paise, reference, position,
            device_id, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            uuid::Uuid::now_v7().to_string(),
            checkout_id,
            payment_id,
            mode,
            amount_paise,
            reference,
            i64::try_from(position).unwrap_or(0),
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("pos_insert_tender"))?;

    record_audit(
        tx,
        "payments",
        &payment_id,
        "create",
        Some(dev_id),
        None,
        Some(
            &serde_json::json!({
                "doc_number": doc_number,
                "payment_type": "receipt",
                "amount_paise": amount_paise,
                "allocated_paise": allocate,
                "source": "pos",
                "invoice_id": invoice.id,
            })
            .to_string(),
        ),
        dev_id,
    )
    .map_err(|_| AppError::internal("audit_pos_tender"))?;

    crate::services::accounting::post_payment_journal_tx(tx, &payment_id, dev_id, now, false)?;

    Ok((payment_id, doc_number))
}

fn allocate_receipt_number_tx(
    tx: &Connection,
    financial_year_id: &str,
    now: &str,
) -> Result<(String, String), AppError> {
    let (series_id, prefix, next_number): (String, String, i64) = tx
        .query_row(
            "SELECT id, prefix, next_number FROM document_series
             WHERE financial_year_id = ?1 AND doc_type = 'receipt' LIMIT 1",
            [financial_year_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("pos_receipt_series"))?
        .ok_or_else(|| {
            field_err(
                "series_id",
                "No receipt series is configured for this financial year.",
            )
        })?;
    tx.execute(
        "UPDATE document_series SET next_number = next_number + 1, updated_at = ?1 WHERE id = ?2",
        params![now, series_id],
    )
    .map_err(|_| AppError::internal("pos_receipt_series_increment"))?;
    Ok((series_id, format!("{prefix}-{next_number:04}")))
}

/// Loads a previously completed checkout for a repeated idempotency key.
fn lookup_checkout(conn: &Connection, key: &str) -> Result<Option<PosCheckoutResult>, AppError> {
    let row: Option<(String, String, i64, i64, i64, i64, String)> = conn
        .query_row(
            "SELECT invoice_id, party_id, receipt_total_paise, grand_total_paise,
                    change_paise, credit_paise, id
             FROM pos_checkouts WHERE idempotency_key = ?1",
            [key],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional()
        .map_err(|_| AppError::internal("pos_checkout_lookup"))?;

    let Some((invoice_id, party_id, tendered, grand_total, change, credit, checkout_id)) = row
    else {
        return Ok(None);
    };

    let invoice = crate::services::sales::query_invoice_by_id(conn, &invoice_id)?;

    let mut stmt = conn
        .prepare(
            "SELECT t.payment_id, t.mode, t.amount_paise, t.reference, p.doc_number
             FROM pos_tenders t JOIN payments p ON p.id = t.payment_id
             WHERE t.checkout_id = ?1 ORDER BY t.position",
        )
        .map_err(|_| AppError::internal("pos_tender_list_prepare"))?;
    let tenders = stmt
        .query_map([&checkout_id], |r| {
            Ok(PosTenderDto {
                payment_id: r.get(0)?,
                mode: r.get(1)?,
                amount: money_string(r.get(2)?),
                reference: r.get(3)?,
                doc_number: r.get(4)?,
            })
        })
        .map_err(|_| AppError::internal("pos_tender_list"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("pos_tender_list_collect"))?;

    Ok(Some(PosCheckoutResult {
        invoice,
        tenders,
        grand_total: money_string(grand_total),
        tendered: money_string(tendered),
        change_due: money_string(change),
        credit_due: money_string(credit),
        is_walkin: party_id == WALKIN_PARTY_ID,
    }))
}

// ---------------------------------------------------------------------------
// Held carts
// ---------------------------------------------------------------------------

pub fn hold_cart(db: &Database, input: HoldCartInput) -> Result<PosHeldCartDto, AppError> {
    let label = input.label.trim().to_owned();
    if label.is_empty() {
        return Err(field_err("label", "Give the held cart a name."));
    }
    if input.cart_json.trim().is_empty() {
        return Err(field_err("cart_json", "The cart is empty."));
    }
    let running_total = billing_core::parse_money(input.running_total.trim())
        .map_err(|_| field_err("running_total", "Enter a valid total."))?;
    if running_total < 0 {
        return Err(field_err("running_total", "The total cannot be negative."));
    }

    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let id = uuid::Uuid::now_v7().to_string();

    conn.execute(
        "INSERT INTO pos_held_carts (
            id, label, party_id, cart_json, item_count, running_total_paise,
            device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        params![
            id,
            label,
            input.party_id,
            input.cart_json,
            i64::from(input.item_count),
            running_total,
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("pos_hold_cart"))?;

    Ok(PosHeldCartDto {
        id,
        label,
        party_id: input.party_id,
        party_name: None,
        item_count: input.item_count,
        running_total: money_string(running_total),
        created_at: now,
        cart_json: String::new(),
    })
}

pub fn list_held_carts(db: &Database) -> Result<Vec<PosHeldCartDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.label, c.party_id, p.name, c.item_count,
                    c.running_total_paise, c.created_at, c.cart_json
             FROM pos_held_carts c LEFT JOIN parties p ON p.id = c.party_id
             ORDER BY c.created_at DESC",
        )
        .map_err(|_| AppError::internal("pos_list_carts_prepare"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok(PosHeldCartDto {
                id: r.get(0)?,
                label: r.get(1)?,
                party_id: r.get(2)?,
                party_name: r.get(3)?,
                item_count: u32::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
                running_total: money_string(r.get(5)?),
                created_at: r.get(6)?,
                cart_json: r.get(7)?,
            })
        })
        .map_err(|_| AppError::internal("pos_list_carts"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("pos_list_carts_collect"))?;
    Ok(rows)
}

pub fn delete_held_cart(db: &Database, id: String) -> Result<(), AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let removed = conn
        .execute("DELETE FROM pos_held_carts WHERE id = ?1", [id])
        .map_err(|_| AppError::internal("pos_delete_cart"))?;
    if removed == 0 {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Held cart not found.".into(),
            fields: None,
        });
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// UPI
// ---------------------------------------------------------------------------

/// Returns the data needed to render an amount-exact UPI QR for a draft or
/// issued bill. **This writes nothing**: a UPI payment is recorded only when
/// the cashier confirms it as a tender during checkout.
pub fn upi_qr(db: &Database, invoice_id: String) -> Result<PosUpiQrResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let upi_id: Option<String> = conn
        .query_row(
            "SELECT bank_upi_id FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("pos_upi_lookup"))?
        .flatten();
    let Some(upi_id) = upi_id
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
    else {
        return Err(field_err(
            "bank_upi_id",
            "Add a UPI ID to the business profile before taking UPI payments.",
        ));
    };

    let (grand_total, doc_number): (i64, Option<String>) = conn
        .query_row(
            "SELECT grand_total_paise, doc_number FROM sales_invoices WHERE id = ?1",
            [&invoice_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("pos_upi_invoice"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Bill not found.".into(),
            fields: None,
        })?;

    Ok(PosUpiQrResult {
        upi_id,
        amount: money_string(grand_total),
        doc_number,
    })
}
