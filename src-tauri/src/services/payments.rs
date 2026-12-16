// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Payments, receipts, multi-invoice allocations, cheque status, reversals,
//! outstanding/ageing analysis, and party ledger statement services.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};
use billing_core::{
    ledger::{
        AllocationCandidate, LedgerSourceEntry, classify_ageing_bucket, compute_ageing_totals,
        compute_party_ledger, validate_iso_date, validate_payment_allocations,
    },
    money_string, parse_money,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params, types::Value};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PaymentAllocationInput {
    pub invoice_id: String,
    /// Cash/bank/UPI portion applied from this payment toward the invoice.
    pub cash_amount: String,
    /// TDS deducted by customer / withheld (adjustment). Optional decimal string, defaults to "0.00".
    pub tds_amount: Option<String>,
    /// Cash / settlement discount allowed (adjustment). Optional decimal string, defaults to "0.00".
    pub discount_allowed: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct RecordPaymentInput {
    /// `"receipt"` | `"payment"`
    pub payment_type: String,
    pub party_id: String,
    pub financial_year_id: String,
    pub series_id: Option<String>,
    /// Calendar date `YYYY-MM-DD`.
    pub payment_date: String,
    /// `"cash"` | `"bank"` | `"upi"` | `"cheque"` | `"card"` | `"other"`
    pub mode: String,
    pub reference: Option<String>,
    pub bank_account: Option<String>,
    pub cheque_number: Option<String>,
    pub cheque_date: Option<String>,
    pub amount: String,
    pub notes: Option<String>,
    pub idempotency_key: Option<String>,
    pub allocations: Vec<PaymentAllocationInput>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PaymentAllocationDto {
    pub id: String,
    pub invoice_id: String,
    pub invoice_doc_number: Option<String>,
    pub invoice_doc_date: String,
    pub cash_amount: String,
    pub tds_amount: String,
    pub discount_allowed: String,
    pub total_settled: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PaymentDto {
    pub id: String,
    pub business_id: String,
    pub financial_year_id: String,
    pub party_id: String,
    pub party_name: String,
    pub series_id: String,
    pub doc_number: String,
    pub payment_type: String,
    pub payment_date: String,
    pub mode: String,
    pub reference: Option<String>,
    pub bank_account: Option<String>,
    pub cheque_number: Option<String>,
    pub cheque_date: Option<String>,
    pub cheque_status: Option<String>,
    pub amount: String,
    pub allocated_amount: String,
    pub unallocated_amount: String,
    pub tds_amount: String,
    pub discount_allowed: String,
    pub notes: Option<String>,
    pub status: String,
    pub is_reversal: bool,
    pub reversed_payment_id: Option<String>,
    pub reversal_reason: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub allocations: Vec<PaymentAllocationDto>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PaymentSummaryDto {
    pub id: String,
    pub doc_number: String,
    pub payment_type: String,
    pub payment_date: String,
    pub party_id: String,
    pub party_name: String,
    pub mode: String,
    pub reference: Option<String>,
    pub cheque_status: Option<String>,
    pub amount: String,
    pub allocated_amount: String,
    pub unallocated_amount: String,
    pub tds_amount: String,
    pub discount_allowed: String,
    pub status: String,
    pub is_reversal: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListPaymentsInput {
    pub financial_year_id: Option<String>,
    pub party_id: Option<String>,
    /// `"all"` | `"receipt"` | `"payment"`
    pub payment_type: Option<String>,
    /// `"all"` | `"cash"` | `"bank"` | `"upi"` | `"cheque"` | `"card"` | `"other"`
    pub mode: Option<String>,
    /// `"all"` | `"posted"` | `"reversed"`
    pub status: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub unallocated_only: Option<bool>,
    pub search: Option<String>,
    pub sort_by: Option<String>,
    pub sort_dir: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ListPaymentsResult {
    pub items: Vec<PaymentSummaryDto>,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct OpenInvoiceDto {
    pub id: String,
    pub doc_number: Option<String>,
    pub doc_date: String,
    pub due_date: Option<String>,
    pub effective_due_date: String,
    pub party_id: String,
    pub party_name: String,
    pub grand_total: String,
    pub note_adjustment: String,
    pub net_collectible: String,
    pub settled_amount: String,
    pub outstanding_amount: String,
    pub days_past_due: i32,
    pub ageing_bucket: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct AgeingQueryInput {
    pub as_of_date: String,
    pub party_id: Option<String>,
    pub financial_year_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PartyAgeingSummaryDto {
    pub party_id: String,
    pub party_name: String,
    pub party_type: String,
    pub not_due: String,
    pub days_0_30: String,
    pub days_31_60: String,
    pub days_61_90: String,
    pub days_90_plus: String,
    pub total_invoiced_outstanding: String,
    pub unallocated_advance: String,
    pub net_outstanding: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AgeingReportDto {
    pub as_of_date: String,
    pub not_due: String,
    pub days_0_30: String,
    pub days_31_60: String,
    pub days_61_90: String,
    pub days_90_plus: String,
    pub total_invoiced_outstanding: String,
    pub total_unallocated_advance: String,
    pub total_net_outstanding: String,
    pub parties: Vec<PartyAgeingSummaryDto>,
    pub open_invoices: Vec<OpenInvoiceDto>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PartyLedgerInput {
    pub party_id: String,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    /// Optional construction project filter. When set, only invoices tagged to
    /// the project and payments allocated to them are shown.
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PartyLedgerLineDto {
    pub id: String,
    pub date: String,
    pub entry_kind: String,
    pub doc_number: String,
    pub description: String,
    pub reference_id: String,
    pub debit: String,
    pub credit: String,
    pub running_balance: String,
    /// `"dr"` | `"cr"`
    pub running_balance_type: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PartyLedgerDto {
    pub party_id: String,
    pub party_name: String,
    pub party_gstin: Option<String>,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub period_opening_balance: String,
    /// `"dr"` | `"cr"`
    pub period_opening_balance_type: String,
    pub total_debits: String,
    pub total_credits: String,
    pub closing_balance: String,
    /// `"dr"` | `"cr"`
    pub closing_balance_type: String,
    pub open_invoices_due: String,
    pub open_bills_due: String,
    pub unallocated_advance: String,
    pub lines: Vec<PartyLedgerLineDto>,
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

fn parse_money_field(raw: &str, field: &str) -> Result<i64, AppError> {
    parse_money(raw.trim()).map_err(|_| field_err(field, "Enter a valid decimal amount."))
}

fn signed_money_and_type(signed_paise: i64) -> (String, String) {
    if signed_paise < 0 {
        (
            money_string(signed_paise.unsigned_abs() as i64),
            "cr".into(),
        )
    } else {
        (money_string(signed_paise), "dr".into())
    }
}

fn load_device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

fn check_fy_open(
    conn: &Connection,
    fy_id: &str,
    date: &str,
    date_field: &str,
) -> Result<(String, String), AppError> {
    validate_iso_date(date).map_err(|_| field_err(date_field, "Enter a valid YYYY-MM-DD date."))?;
    let row: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT start_date, end_date, is_locked FROM financial_years WHERE id = ?1",
            [fy_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("fy_lookup"))?;
    let (start_date, end_date, is_locked) =
        row.ok_or_else(|| field_err("financial_year_id", "Financial year not found."))?;
    if is_locked != 0 {
        return Err(AppError {
            code: "FY_LOCKED".into(),
            message: "This financial year is locked and cannot be modified.".into(),
            fields: None,
        });
    }
    if date < start_date.as_str() || date > end_date.as_str() {
        return Err(field_err(
            date_field,
            &format!("Date must fall within financial year ({start_date} to {end_date})."),
        ));
    }
    Ok((start_date, end_date))
}

fn allocate_payment_number_tx(
    tx: &Connection,
    series_id: Option<&str>,
    fy_id: &str,
    payment_type: &str,
    now: &str,
) -> Result<(String, String), AppError> {
    let resolved_id: String = if let Some(sid) = series_id {
        let ok: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM document_series WHERE id = ?1 AND financial_year_id = ?2 AND doc_type = ?3)",
                params![sid, fy_id, payment_type],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("check_payment_series"))?;
        if !ok {
            return Err(field_err(
                "series_id",
                "Document series does not match FY/type.",
            ));
        }
        sid.to_owned()
    } else {
        tx.query_row(
            "SELECT id FROM document_series WHERE financial_year_id = ?1 AND doc_type = ?2 LIMIT 1",
            params![fy_id, payment_type],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("find_payment_series"))?
        .ok_or_else(|| {
            field_err(
                "series_id",
                "No document series configured for this payment type and financial year.",
            )
        })?
    };

    let (prefix, next_number): (String, i64) = tx
        .query_row(
            "SELECT prefix, next_number FROM document_series WHERE id = ?1",
            [&resolved_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::internal("read_payment_series"))?;
    let doc_number = format!("{prefix}-{next_number:04}");
    tx.execute(
        "UPDATE document_series SET next_number = next_number + 1, updated_at = ?1 WHERE id = ?2",
        params![now, resolved_id],
    )
    .map_err(|_| AppError::internal("bump_payment_series"))?;
    Ok((resolved_id, doc_number))
}

/// Computes exact invoice settlement & outstanding as of `as_of_date` (or current when None).
/// An allocation settled `<= as_of_date` counts unless its payment was reversed with reversal `payment_date <= as_of_date`.
pub(crate) fn compute_invoice_due_paise(
    conn: &Connection,
    invoice_id: &str,
    as_of_date: Option<&str>,
) -> Result<(String, i64, i64, i64, i64), AppError> {
    let inv: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT party_id, business_id, grand_total_paise
             FROM sales_invoices
             WHERE id = ?1 AND doc_type = 'sales_invoice' AND status = 'issued'",
            [invoice_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("invoice_due_lookup"))?;

    let (party_id, _business_id, grand_total_paise) = inv.ok_or_else(|| {
        field_err(
            "allocations",
            "Only issued sales invoices can receive allocations.",
        )
    })?;

    let cn_dn_adj: i64 = if let Some(cutoff) = as_of_date {
        conn.query_row(
            "SELECT COALESCE(SUM(CASE WHEN doc_type = 'debit_note' THEN grand_total_paise
                                     WHEN doc_type = 'credit_note' THEN -grand_total_paise
                                     ELSE 0 END), 0)
             FROM sales_invoices
             WHERE linked_invoice_id = ?1 AND status = 'issued' AND doc_date <= ?2",
            params![invoice_id, cutoff],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("invoice_note_adj"))?
    } else {
        conn.query_row(
            "SELECT COALESCE(SUM(CASE WHEN doc_type = 'debit_note' THEN grand_total_paise
                                     WHEN doc_type = 'credit_note' THEN -grand_total_paise
                                     ELSE 0 END), 0)
             FROM sales_invoices
             WHERE linked_invoice_id = ?1 AND status = 'issued'",
            [invoice_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("invoice_note_adj"))?
    };

    let net_collectible = (grand_total_paise + cn_dn_adj).max(0);

    let settled: i64 = if let Some(cutoff) = as_of_date {
        // Point-in-time historical outstanding excludes payments after cutoff, and restores
        // allocations whose payment was reversed after the cutoff.
        conn.query_row(
            "SELECT COALESCE(SUM(pa.amount_paise + pa.tds_paise + pa.discount_allowed_paise), 0)
             FROM payment_allocations pa
             JOIN payments p ON p.id = pa.payment_id
             LEFT JOIN payments rev ON rev.reversed_payment_id = p.id AND rev.is_reversal = 1
             WHERE pa.invoice_id = ?1
               AND p.is_reversal = 0
               AND p.payment_date <= ?2
               AND (
                 (pa.is_active = 1 AND p.status = 'posted')
                 OR (p.status = 'reversed' AND rev.payment_date > ?2)
               )",
            params![invoice_id, cutoff],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("invoice_settled_lookup"))?
    } else {
        conn.query_row(
            "SELECT COALESCE(SUM(pa.amount_paise + pa.tds_paise + pa.discount_allowed_paise), 0)
             FROM payment_allocations pa
             JOIN payments p ON p.id = pa.payment_id
             WHERE pa.invoice_id = ?1 AND pa.is_active = 1 AND p.status = 'posted' AND p.is_reversal = 0",
            [invoice_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("invoice_settled_lookup"))?
    };

    let outstanding = (net_collectible - settled).max(0);
    Ok((party_id, grand_total_paise, cn_dn_adj, settled, outstanding))
}

fn compute_purchase_bill_due_paise(
    conn: &Connection,
    bill_id: &str,
    as_of_date: Option<&str>,
) -> Result<(String, i64, i64, i64, i64), AppError> {
    let bill: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT vendor_id, business_id, vendor_payable_paise
             FROM purchase_bills
             WHERE id = ?1 AND doc_type = 'purchase_bill' AND status = 'posted'",
            [bill_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("bill_due_lookup"))?;

    let (vendor_id, _business_id, payable_paise) = bill.ok_or_else(|| {
        field_err(
            "allocations",
            "Only posted purchase bills can receive payment allocations.",
        )
    })?;

    let return_adj: i64 = if let Some(cutoff) = as_of_date {
        conn.query_row(
            "SELECT COALESCE(-SUM(vendor_payable_paise), 0)
             FROM purchase_bills
             WHERE linked_bill_id = ?1 AND doc_type = 'purchase_return' AND status = 'posted' AND bill_date <= ?2",
            params![bill_id, cutoff],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("bill_return_adj"))?
    } else {
        conn.query_row(
            "SELECT COALESCE(-SUM(vendor_payable_paise), 0)
             FROM purchase_bills
             WHERE linked_bill_id = ?1 AND doc_type = 'purchase_return' AND status = 'posted'",
            [bill_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("bill_return_adj"))?
    };

    let net_payable = (payable_paise + return_adj).max(0);

    let settled: i64 = if let Some(cutoff) = as_of_date {
        conn.query_row(
            "SELECT COALESCE(SUM(pa.amount_paise + pa.tds_paise + pa.discount_allowed_paise), 0)
             FROM payment_allocations pa
             JOIN payments p ON p.id = pa.payment_id
             LEFT JOIN payments rev ON rev.reversed_payment_id = p.id AND rev.is_reversal = 1
             WHERE pa.purchase_bill_id = ?1
               AND p.is_reversal = 0
               AND p.payment_date <= ?2
               AND (
                 (pa.is_active = 1 AND p.status = 'posted')
                 OR (p.status = 'reversed' AND rev.payment_date > ?2)
               )",
            params![bill_id, cutoff],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("bill_settled_lookup"))?
    } else {
        conn.query_row(
            "SELECT COALESCE(SUM(pa.amount_paise + pa.tds_paise + pa.discount_allowed_paise), 0)
             FROM payment_allocations pa
             JOIN payments p ON p.id = pa.payment_id
             WHERE pa.purchase_bill_id = ?1 AND pa.is_active = 1 AND p.status = 'posted' AND p.is_reversal = 0",
            [bill_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("bill_settled_lookup"))?
    };

    let outstanding = (net_payable - settled).max(0);
    Ok((vendor_id, payable_paise, return_adj, settled, outstanding))
}

struct AllocTxContext<'a> {
    payment_id: &'a str,
    payment_type: &'a str,
    party_id: &'a str,
    payment_amount_paise: i64,
    dev_id: &'a str,
    now: &'a str,
}

fn validate_and_insert_allocations_tx(
    tx: &Connection,
    ctx: &AllocTxContext<'_>,
    allocs: &[PaymentAllocationInput],
) -> Result<(i64, i64), AppError> {
    let is_vendor_payment = ctx.payment_type == "payment";
    let mut candidates = Vec::with_capacity(allocs.len());
    for (idx, row) in allocs.iter().enumerate() {
        let cash_paise =
            parse_money_field(&row.cash_amount, &format!("allocations.{idx}.cash_amount"))?;
        let tds_paise = match row.tds_amount.as_deref() {
            Some(s) if !s.trim().is_empty() => {
                parse_money_field(s, &format!("allocations.{idx}.tds_amount"))?
            }
            _ => 0,
        };
        let discount_paise = match row.discount_allowed.as_deref() {
            Some(s) if !s.trim().is_empty() => {
                parse_money_field(s, &format!("allocations.{idx}.discount_allowed"))?
            }
            _ => 0,
        };

        let (doc_party, _, _, _, outstanding) = if is_vendor_payment {
            compute_purchase_bill_due_paise(tx, &row.invoice_id, None)?
        } else {
            compute_invoice_due_paise(tx, &row.invoice_id, None)?
        };
        if doc_party != ctx.party_id {
            return Err(field_err(
                &format!("allocations.{idx}.invoice_id"),
                "Allocated document does not belong to the selected party.",
            ));
        }

        candidates.push(AllocationCandidate {
            invoice_id: row.invoice_id.clone(),
            invoice_due_paise: outstanding,
            cash_paise,
            tds_paise,
            discount_allowed_paise: discount_paise,
        });
    }

    let summary =
        validate_payment_allocations(ctx.payment_amount_paise, &candidates).map_err(|e| {
            AppError {
                code: "VALIDATION_ERROR".into(),
                message: e.to_string(),
                fields: None,
            }
        })?;

    for c in &candidates {
        let alloc_id = uuid::Uuid::now_v7().to_string();
        let (inv_col, bill_col): (Option<&str>, Option<&str>) = if is_vendor_payment {
            (None, Some(c.invoice_id.as_str()))
        } else {
            (Some(c.invoice_id.as_str()), None)
        };
        tx.execute(
            "INSERT INTO payment_allocations (
                id, payment_id, invoice_id, purchase_bill_id, amount_paise, tds_paise, discount_allowed_paise,
                is_active, device_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9, ?10)",
            params![
                alloc_id,
                ctx.payment_id,
                inv_col,
                bill_col,
                c.cash_paise,
                c.tds_paise,
                c.discount_allowed_paise,
                ctx.dev_id,
                ctx.now,
                ctx.now
            ],
        )
        .map_err(|_| AppError::internal("insert_payment_alloc"))?;
    }

    Ok((
        summary.total_tds_paise,
        summary.total_discount_allowed_paise,
    ))
}

fn query_payment_by_id(conn: &Connection, id: &str) -> Result<PaymentDto, AppError> {
    let mut header = conn
        .query_row(
            "SELECT p.id, p.business_id, p.financial_year_id, p.party_id, pt.name,
                    p.series_id, p.doc_number, p.payment_type, p.payment_date, p.mode,
                    p.reference, p.bank_account, p.cheque_number, p.cheque_date, p.cheque_status,
                    p.amount_paise, p.tds_paise, p.discount_allowed_paise, p.notes,
                    p.status, p.is_reversal, p.reversed_payment_id, p.reversal_reason,
                    p.created_at, p.updated_at,
                    COALESCE((SELECT SUM(pa.amount_paise) FROM payment_allocations pa
                              WHERE pa.payment_id = p.id AND pa.is_active = 1), 0) AS alloc_cash
             FROM payments p
             JOIN parties pt ON pt.id = p.party_id
             WHERE p.id = ?1",
            [id],
            |r| {
                let amount_paise: i64 = r.get(15)?;
                let alloc_cash_paise: i64 = r.get(25)?;
                let unallocated_paise = (amount_paise - alloc_cash_paise).max(0);
                Ok(PaymentDto {
                    id: r.get(0)?,
                    business_id: r.get(1)?,
                    financial_year_id: r.get(2)?,
                    party_id: r.get(3)?,
                    party_name: r.get(4)?,
                    series_id: r.get(5)?,
                    doc_number: r.get(6)?,
                    payment_type: r.get(7)?,
                    payment_date: r.get(8)?,
                    mode: r.get(9)?,
                    reference: r.get(10)?,
                    bank_account: r.get(11)?,
                    cheque_number: r.get(12)?,
                    cheque_date: r.get(13)?,
                    cheque_status: r.get(14)?,
                    amount: money_string(amount_paise),
                    allocated_amount: money_string(alloc_cash_paise),
                    unallocated_amount: money_string(unallocated_paise),
                    tds_amount: money_string(r.get::<_, i64>(16)?),
                    discount_allowed: money_string(r.get::<_, i64>(17)?),
                    notes: r.get(18)?,
                    status: r.get(19)?,
                    is_reversal: r.get::<_, i64>(20)? != 0,
                    reversed_payment_id: r.get(21)?,
                    reversal_reason: r.get(22)?,
                    created_at: r.get(23)?,
                    updated_at: r.get(24)?,
                    allocations: vec![],
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("get_payment"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Payment record not found.".into(),
            fields: None,
        })?;

    let mut stmt = conn
        .prepare(
            "SELECT pa.id, COALESCE(pa.invoice_id, pa.purchase_bill_id),
                    COALESCE(si.doc_number, pb.doc_number),
                    COALESCE(si.doc_date, pb.bill_date),
                    pa.amount_paise, pa.tds_paise, pa.discount_allowed_paise
             FROM payment_allocations pa
             LEFT JOIN sales_invoices si ON si.id = pa.invoice_id
             LEFT JOIN purchase_bills pb ON pb.id = pa.purchase_bill_id
             WHERE pa.payment_id = ?1 AND pa.is_active = 1
             ORDER BY COALESCE(si.doc_date, pb.bill_date) ASC, pa.created_at ASC",
        )
        .map_err(|_| AppError::internal("get_payment_allocs"))?;

    let rows = stmt
        .query_map([&header.id], |r| {
            let cash: i64 = r.get(4)?;
            let tds: i64 = r.get(5)?;
            let disc: i64 = r.get(6)?;
            Ok(PaymentAllocationDto {
                id: r.get(0)?,
                invoice_id: r.get(1)?,
                invoice_doc_number: r.get(2)?,
                invoice_doc_date: r.get(3)?,
                cash_amount: money_string(cash),
                tds_amount: money_string(tds),
                discount_allowed: money_string(disc),
                total_settled: money_string(cash + tds + disc),
            })
        })
        .map_err(|_| AppError::internal("get_payment_allocs"))?;

    for r in rows {
        header
            .allocations
            .push(r.map_err(|_| AppError::internal("get_payment_allocs"))?);
    }

    Ok(header)
}

/// Creates the optional receipt raised in the same transaction as issuing a
/// sales invoice. Returns the new payment id. The invoice must already be
/// `issued` and its grand total persisted.
#[allow(clippy::too_many_arguments)]
pub(crate) fn record_receipt_for_invoice_tx(
    tx: &Connection,
    invoice_id: &str,
    invoice_number: &str,
    party_id: &str,
    financial_year_id: &str,
    payment_date: &str,
    amount_paise: i64,
    payment_mode: &str,
    dev_id: &str,
    now: &str,
) -> Result<String, AppError> {
    if amount_paise <= 0 {
        return Err(field_err(
            "received_now",
            "Received amount must be greater than zero.",
        ));
    }
    let mode = match payment_mode.trim() {
        "cash" => "cash",
        "upi" => "upi",
        "cheque" => "cheque",
        "neft_rtgs" => "bank",
        "credit" => {
            return Err(field_err(
                "payment_mode",
                "A credit sale cannot record an amount received now.",
            ));
        }
        _ => return Err(field_err("payment_mode", "Select a valid payment mode.")),
    };

    let (business_id, grand_total_paise): (String, i64) = tx
        .query_row(
            "SELECT business_id, grand_total_paise FROM sales_invoices
             WHERE id = ?1 AND status = 'issued' AND doc_type = 'sales_invoice'",
            [invoice_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::internal("receipt_invoice_lookup"))?;
    if amount_paise > grand_total_paise {
        return Err(field_err(
            "received_now",
            "Received amount cannot exceed the invoice grand total.",
        ));
    }

    let payment_id = uuid::Uuid::now_v7().to_string();
    let (series_id, doc_number) =
        allocate_payment_number_tx(tx, None, financial_year_id, "receipt", now)?;
    let cheque_status = if mode == "cheque" {
        Some("pending")
    } else {
        None
    };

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
            NULL, NULL, ?10,
            ?11, 0, 0, ?12,
            'posted', 0, NULL, NULL,
            NULL, ?13, ?14, ?14
         )",
        params![
            payment_id,
            business_id,
            financial_year_id,
            party_id,
            series_id,
            doc_number,
            payment_date,
            mode,
            format!("Received on issue of {invoice_number}"),
            cheque_status,
            amount_paise,
            format!("Receipt on issue of {invoice_number}"),
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("insert_issue_receipt"))?;

    validate_and_insert_allocations_tx(
        tx,
        &AllocTxContext {
            payment_id: &payment_id,
            payment_type: "receipt",
            party_id,
            payment_amount_paise: amount_paise,
            dev_id,
            now,
        },
        &[PaymentAllocationInput {
            invoice_id: invoice_id.to_owned(),
            cash_amount: money_string(amount_paise),
            tds_amount: None,
            discount_allowed: None,
        }],
    )?;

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
                "allocations": 1,
                "source_invoice_id": invoice_id,
            })
            .to_string(),
        ),
        dev_id,
    )
    .map_err(|_| AppError::internal("audit_issue_receipt"))?;

    crate::services::accounting::post_payment_journal_tx(tx, &payment_id, dev_id, now, false)?;
    Ok(payment_id)
}

pub fn record_payment(db: &Database, input: RecordPaymentInput) -> Result<PaymentDto, AppError> {
    let payment_type = input.payment_type.trim().to_owned();
    if !matches!(payment_type.as_str(), "receipt" | "payment") {
        return Err(field_err("payment_type", "Select Receipt or Payment."));
    }
    let mode = input.mode.trim().to_owned();
    if !matches!(
        mode.as_str(),
        "cash" | "bank" | "upi" | "cheque" | "card" | "other"
    ) {
        return Err(field_err("mode", "Invalid payment mode."));
    }
    let amount_paise = parse_money_field(&input.amount, "amount")?;
    if amount_paise <= 0 {
        return Err(field_err(
            "amount",
            "Payment amount must be greater than zero.",
        ));
    }
    if let Some(ref chq_date) = input.cheque_date
        && !chq_date.trim().is_empty()
    {
        validate_iso_date(chq_date.trim())
            .map_err(|_| field_err("cheque_date", "Enter cheque date in YYYY-MM-DD format."))?;
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;

    if let Some(ref idem) = opt_trimmed(input.idempotency_key.clone())
        && let Some(existing_id) = conn
            .query_row(
                "SELECT id FROM payments WHERE idempotency_key = ?1",
                [idem],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|_| AppError::internal("payment_idem_lookup"))?
    {
        return query_payment_by_id(&conn, &existing_id);
    }

    let business_id: String = conn
        .query_row(
            "SELECT id FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("business_lookup"))?
        .ok_or_else(|| AppError {
            code: "PRECONDITION_FAILED".into(),
            message: "Complete business setup before recording payments.".into(),
            fields: None,
        })?;

    let party_exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM parties WHERE id = ?1 AND is_active = 1)",
            [&input.party_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("party_lookup"))?;
    if !party_exists {
        return Err(field_err("party_id", "Active party not found."));
    }

    check_fy_open(
        &conn,
        &input.financial_year_id,
        input.payment_date.trim(),
        "payment_date",
    )?;

    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let payment_id = uuid::Uuid::now_v7().to_string();

    let cheque_status = if mode == "cheque" {
        Some("pending".to_string())
    } else {
        None
    };

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("payment_tx"))?;

    let (series_id, doc_number) = allocate_payment_number_tx(
        &tx,
        input.series_id.as_deref(),
        &input.financial_year_id,
        &payment_type,
        &now,
    )?;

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
            ?7, ?8, ?9, ?10, ?11,
            ?12, ?13, ?14,
            ?15, 0, 0, ?16,
            'posted', 0, NULL, NULL,
            ?17, ?18, ?19, ?20
         )",
        params![
            payment_id,
            business_id,
            input.financial_year_id,
            input.party_id,
            series_id,
            doc_number,
            payment_type,
            input.payment_date.trim(),
            mode,
            opt_trimmed(input.reference),
            opt_trimmed(input.bank_account),
            opt_trimmed(input.cheque_number),
            opt_trimmed(input.cheque_date),
            cheque_status,
            amount_paise,
            opt_trimmed(input.notes),
            opt_trimmed(input.idempotency_key),
            dev_id,
            now,
            now
        ],
    )
    .map_err(|_| AppError::internal("insert_payment"))?;

    let (total_tds, total_disc) = validate_and_insert_allocations_tx(
        &tx,
        &AllocTxContext {
            payment_id: &payment_id,
            payment_type: &payment_type,
            party_id: &input.party_id,
            payment_amount_paise: amount_paise,
            dev_id: &dev_id,
            now: &now,
        },
        &input.allocations,
    )?;

    if total_tds > 0 || total_disc > 0 {
        tx.execute(
            "UPDATE payments SET tds_paise = ?1, discount_allowed_paise = ?2, updated_at = ?3 WHERE id = ?4",
            params![total_tds, total_disc, now, payment_id],
        )
        .map_err(|_| AppError::internal("update_payment_adjustments"))?;
    }

    record_audit(
        &tx,
        "payments",
        &payment_id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "doc_number": doc_number,
                "payment_type": payment_type,
                "amount_paise": amount_paise,
                "allocations": input.allocations.len(),
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_payment"))?;

    crate::services::accounting::post_payment_journal_tx(&tx, &payment_id, &dev_id, &now, false)?;

    tx.commit()
        .map_err(|_| AppError::internal("commit_payment"))?;
    query_payment_by_id(&conn, &payment_id)
}

pub fn edit_payment_allocations(
    db: &Database,
    payment_id: String,
    allocations: Vec<PaymentAllocationInput>,
) -> Result<PaymentDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let existing = query_payment_by_id(&conn, &payment_id)?;
    if existing.status != "posted" || existing.is_reversal {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Allocations can only be edited on active posted payments.".into(),
            fields: None,
        });
    }
    check_fy_open(
        &conn,
        &existing.financial_year_id,
        &existing.payment_date,
        "payment_date",
    )?;

    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let payment_amount_paise =
        parse_money(&existing.amount).map_err(|_| AppError::internal("amt"))?;
    let old_tds_paise =
        parse_money(&existing.tds_amount).map_err(|_| AppError::internal("old_tds"))?;
    let old_disc_paise =
        parse_money(&existing.discount_allowed).map_err(|_| AppError::internal("old_disc"))?;

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("edit_alloc_tx"))?;

    tx.execute(
        "UPDATE payment_allocations SET is_active = 0, updated_at = ?1 WHERE payment_id = ?2 AND is_active = 1",
        params![now, payment_id],
    )
    .map_err(|_| AppError::internal("deactivate_allocs"))?;

    let (total_tds, total_disc) = validate_and_insert_allocations_tx(
        &tx,
        &AllocTxContext {
            payment_id: &payment_id,
            payment_type: &existing.payment_type,
            party_id: &existing.party_id,
            payment_amount_paise,
            dev_id: &dev_id,
            now: &now,
        },
        &allocations,
    )?;

    tx.execute(
        "UPDATE payments SET tds_paise = ?1, discount_allowed_paise = ?2, updated_at = ?3 WHERE id = ?4",
        params![total_tds, total_disc, now, payment_id],
    )
    .map_err(|_| AppError::internal("update_payment_alloc_header"))?;

    record_audit(
        &tx,
        "payments",
        &payment_id,
        "update",
        Some(&dev_id),
        Some(
            &serde_json::json!({
                "allocated_amount": existing.allocated_amount,
                "alloc_count": existing.allocations.len(),
            })
            .to_string(),
        ),
        Some(
            &serde_json::json!({
                "alloc_count": allocations.len(),
                "tds_paise": total_tds,
                "discount_allowed_paise": total_disc,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_edit_allocs"))?;

    crate::services::accounting::post_payment_edit_journal_tx(
        &tx,
        &payment_id,
        old_tds_paise,
        old_disc_paise,
        &dev_id,
        &now,
    )?;

    tx.commit()
        .map_err(|_| AppError::internal("commit_edit_allocs"))?;
    query_payment_by_id(&conn, &payment_id)
}

pub fn update_cheque_status(
    db: &Database,
    payment_id: String,
    cheque_status: String,
) -> Result<PaymentDto, AppError> {
    if !matches!(cheque_status.as_str(), "pending" | "cleared") {
        return Err(field_err(
            "cheque_status",
            "Use Clear or Reverse (bounced) for cheque transitions.",
        ));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let existing = query_payment_by_id(&conn, &payment_id)?;
    if existing.mode != "cheque" || existing.status != "posted" || existing.is_reversal {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Only active cheque payments support cheque clearance updates.".into(),
            fields: None,
        });
    }
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("cheque_tx"))?;
    tx.execute(
        "UPDATE payments SET cheque_status = ?1, updated_at = ?2 WHERE id = ?3",
        params![cheque_status, now, payment_id],
    )
    .map_err(|_| AppError::internal("cheque_update"))?;
    record_audit(
        &tx,
        "payments",
        &payment_id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "cheque_status": existing.cheque_status }).to_string()),
        Some(&serde_json::json!({ "cheque_status": cheque_status }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_cheque"))?;
    tx.commit()
        .map_err(|_| AppError::internal("commit_cheque"))?;
    query_payment_by_id(&conn, &payment_id)
}

pub fn reverse_payment(
    db: &Database,
    payment_id: String,
    reversal_date: String,
    reason: String,
    mark_cheque_bounced: bool,
) -> Result<PaymentDto, AppError> {
    let clean_reason = reason.trim().to_owned();
    if clean_reason.is_empty() {
        return Err(field_err("reason", "Reversal reason is required."));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let existing = query_payment_by_id(&conn, &payment_id)?;
    if existing.status != "posted" || existing.is_reversal {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Only active non-reversal posted payments can be reversed.".into(),
            fields: None,
        });
    }
    let rev_date = reversal_date.trim().to_owned();
    check_fy_open(
        &conn,
        &existing.financial_year_id,
        &rev_date,
        "reversal_date",
    )?;
    if rev_date < existing.payment_date {
        return Err(field_err(
            "reversal_date",
            "Reversal date cannot precede the original payment date.",
        ));
    }

    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let amount_paise = parse_money(&existing.amount).map_err(|_| AppError::internal("rev_amt"))?;
    let tds_paise = parse_money(&existing.tds_amount).map_err(|_| AppError::internal("rev_tds"))?;
    let disc_paise =
        parse_money(&existing.discount_allowed).map_err(|_| AppError::internal("rev_disc"))?;

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("reverse_tx"))?;

    let (series_id, rev_doc_number) = allocate_payment_number_tx(
        &tx,
        Some(&existing.series_id),
        &existing.financial_year_id,
        &existing.payment_type,
        &now,
    )?;

    let next_cheque_status = if mark_cheque_bounced && existing.mode == "cheque" {
        Some("bounced".to_string())
    } else {
        existing.cheque_status.clone()
    };

    tx.execute(
        "UPDATE payment_allocations SET is_active = 0, updated_at = ?1 WHERE payment_id = ?2 AND is_active = 1",
        params![now, payment_id],
    )
    .map_err(|_| AppError::internal("reverse_deactivate_allocs"))?;

    tx.execute(
        "UPDATE payments
         SET status = 'reversed', reversal_reason = ?1, cheque_status = ?2, updated_at = ?3
         WHERE id = ?4",
        params![clean_reason, next_cheque_status, now, payment_id],
    )
    .map_err(|_| AppError::internal("mark_reversed"))?;

    let reversal_id = uuid::Uuid::now_v7().to_string();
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
            ?7, ?8, ?9, ?10, ?11,
            ?12, ?13, ?14,
            ?15, ?16, ?17, ?18,
            'posted', 1, ?19, ?20,
            NULL, ?21, ?22, ?23
         )",
        params![
            reversal_id,
            existing.business_id,
            existing.financial_year_id,
            existing.party_id,
            series_id,
            rev_doc_number,
            existing.payment_type,
            rev_date,
            existing.mode,
            existing.reference,
            existing.bank_account,
            existing.cheque_number,
            existing.cheque_date,
            next_cheque_status,
            amount_paise,
            tds_paise,
            disc_paise,
            Some(format!("Reversal of {}", existing.doc_number)),
            payment_id,
            clean_reason,
            dev_id,
            now,
            now
        ],
    )
    .map_err(|_| AppError::internal("insert_reversal"))?;

    record_audit(
        &tx,
        "payments",
        &payment_id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": "posted" }).to_string()),
        Some(
            &serde_json::json!({
                "status": "reversed",
                "reversal_id": reversal_id,
                "reversal_doc_number": rev_doc_number,
                "reason": clean_reason,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_reversal"))?;

    crate::services::accounting::post_payment_reversal_journal_tx(
        &tx,
        &reversal_id,
        &dev_id,
        &now,
        false,
    )?;

    tx.commit()
        .map_err(|_| AppError::internal("commit_reversal"))?;
    query_payment_by_id(&conn, &payment_id)
}

pub fn get_payment(db: &Database, id: String) -> Result<PaymentDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    query_payment_by_id(&conn, &id)
}

pub fn list_payments(
    db: &Database,
    input: ListPaymentsInput,
) -> Result<ListPaymentsResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut conditions = Vec::new();
    let mut values: Vec<Value> = Vec::new();

    if let Some(ref fy) = opt_trimmed(input.financial_year_id) {
        conditions.push("p.financial_year_id = ?".to_string());
        values.push(Value::Text(fy.clone()));
    }
    if let Some(ref pid) = opt_trimmed(input.party_id) {
        conditions.push("p.party_id = ?".to_string());
        values.push(Value::Text(pid.clone()));
    }
    if let Some(ref pt) = opt_trimmed(input.payment_type)
        && pt != "all"
    {
        conditions.push("p.payment_type = ?".to_string());
        values.push(Value::Text(pt.clone()));
    }
    if let Some(ref mode) = opt_trimmed(input.mode)
        && mode != "all"
    {
        conditions.push("p.mode = ?".to_string());
        values.push(Value::Text(mode.clone()));
    }
    if let Some(ref st) = opt_trimmed(input.status)
        && st != "all"
    {
        conditions.push("p.status = ?".to_string());
        values.push(Value::Text(st.clone()));
    }
    if let Some(ref df) = opt_trimmed(input.date_from) {
        conditions.push("p.payment_date >= ?".to_string());
        values.push(Value::Text(df.clone()));
    }
    if let Some(ref dt) = opt_trimmed(input.date_to) {
        conditions.push("p.payment_date <= ?".to_string());
        values.push(Value::Text(dt.clone()));
    }
    if input.unallocated_only.unwrap_or(false) {
        conditions.push(
            "p.status = 'posted' AND p.is_reversal = 0 AND p.amount_paise > COALESCE((SELECT SUM(pa.amount_paise) FROM payment_allocations pa WHERE pa.payment_id = p.id AND pa.is_active = 1), 0)"
                .to_string(),
        );
    }
    if let Some(ref search) = opt_trimmed(input.search) {
        let pattern = format!("%{}%", search.to_lowercase());
        conditions.push(
            "(lower(p.doc_number) LIKE ? OR lower(pt.name) LIKE ? OR lower(COALESCE(p.reference, '')) LIKE ?)"
                .to_string(),
        );
        values.push(Value::Text(pattern.clone()));
        values.push(Value::Text(pattern.clone()));
        values.push(Value::Text(pattern));
    }

    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conditions.join(" AND "))
    };

    let count_sql = format!(
        "SELECT COUNT(*) FROM payments p JOIN parties pt ON pt.id = p.party_id {where_clause}"
    );
    let total: u32 = conn
        .query_row(&count_sql, rusqlite::params_from_iter(values.iter()), |r| {
            r.get(0)
        })
        .map_err(|_| AppError::internal("count_payments"))?;

    let order_col = match input.sort_by.as_deref() {
        Some("doc_number") => "p.doc_number",
        Some("party_name") => "pt.name",
        Some("amount") => "p.amount_paise",
        Some("mode") => "p.mode",
        Some("unallocated_amount") => "MAX(p.amount_paise - allocated_paise, 0)",
        Some("status") => "p.status",
        _ => "p.payment_date",
    };
    let order_dir = if matches!(input.sort_dir.as_deref(), Some("asc" | "ASC")) {
        "ASC"
    } else {
        "DESC"
    };
    let limit = i64::from(input.limit.unwrap_or(100).clamp(1, 500));
    let offset = i64::from(input.offset.unwrap_or(0));

    let sql = format!(
        "SELECT p.id, p.doc_number, p.payment_type, p.payment_date, p.party_id, pt.name,
                p.mode, p.reference, p.cheque_status, p.amount_paise,
                COALESCE((SELECT SUM(pa.amount_paise) FROM payment_allocations pa WHERE pa.payment_id = p.id AND pa.is_active = 1), 0) AS allocated_paise,
                p.tds_paise, p.discount_allowed_paise, p.status, p.is_reversal
         FROM payments p
         JOIN parties pt ON pt.id = p.party_id
         {where_clause}
         ORDER BY {order_col} {order_dir}, p.created_at {order_dir}, p.id {order_dir}
         LIMIT ? OFFSET ?"
    );
    let mut query_vals = values;
    query_vals.push(Value::Integer(limit));
    query_vals.push(Value::Integer(offset));

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("list_payments"))?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(query_vals.iter()), |r| {
            let amt: i64 = r.get(9)?;
            let alloc: i64 = r.get(10)?;
            Ok(PaymentSummaryDto {
                id: r.get(0)?,
                doc_number: r.get(1)?,
                payment_type: r.get(2)?,
                payment_date: r.get(3)?,
                party_id: r.get(4)?,
                party_name: r.get(5)?,
                mode: r.get(6)?,
                reference: r.get(7)?,
                cheque_status: r.get(8)?,
                amount: money_string(amt),
                allocated_amount: money_string(alloc),
                unallocated_amount: money_string((amt - alloc).max(0)),
                tds_amount: money_string(r.get::<_, i64>(11)?),
                discount_allowed: money_string(r.get::<_, i64>(12)?),
                status: r.get(13)?,
                is_reversal: r.get::<_, i64>(14)? != 0,
            })
        })
        .map_err(|_| AppError::internal("list_payments"))?;

    let mut items = Vec::new();
    for r in rows {
        items.push(r.map_err(|_| AppError::internal("list_payments"))?);
    }

    Ok(ListPaymentsResult { items, total })
}

type PartyDueMap = BTreeMap<String, Vec<(String, i64)>>;

struct OpenInvoiceRow {
    id: String,
    doc_number: Option<String>,
    doc_date: String,
    due_date: Option<String>,
    party_id: String,
    party_name: String,
}

pub(crate) fn load_open_invoices_internal(
    conn: &Connection,
    as_of_date: &str,
    party_id: Option<&str>,
    fy_id: Option<&str>,
) -> Result<(Vec<OpenInvoiceDto>, PartyDueMap), AppError> {
    validate_iso_date(as_of_date)
        .map_err(|_| field_err("as_of_date", "Enter a valid YYYY-MM-DD as-of date."))?;

    let mut conds = vec![
        "si.doc_type = 'sales_invoice'".to_string(),
        "si.status = 'issued'".to_string(),
        "si.doc_date <= ?".to_string(),
    ];
    let mut vals: Vec<Value> = vec![Value::Text(as_of_date.to_string())];
    if let Some(pid) = party_id {
        conds.push("si.party_id = ?".to_string());
        vals.push(Value::Text(pid.to_string()));
    }
    if let Some(fid) = fy_id {
        conds.push("si.financial_year_id = ?".to_string());
        vals.push(Value::Text(fid.to_string()));
    }

    let sql = format!(
        "SELECT si.id, si.doc_number, si.doc_date, si.due_date, si.party_id, si.party_name_snapshot
         FROM sales_invoices si
         WHERE {}
         ORDER BY COALESCE(si.due_date, si.doc_date) ASC, si.doc_number ASC",
        conds.join(" AND ")
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("open_invoices_query"))?;
    let rows: Vec<OpenInvoiceRow> = stmt
        .query_map(rusqlite::params_from_iter(vals.iter()), |r| {
            Ok(OpenInvoiceRow {
                id: r.get(0)?,
                doc_number: r.get(1)?,
                doc_date: r.get(2)?,
                due_date: r.get(3)?,
                party_id: r.get(4)?,
                party_name: r.get(5)?,
            })
        })
        .map_err(|_| AppError::internal("open_invoices_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("open_invoices_collect"))?;

    let mut open_invoices = Vec::new();
    let mut party_due_items: PartyDueMap = BTreeMap::new();

    for row in rows {
        let OpenInvoiceRow {
            id: inv_id,
            doc_number,
            doc_date,
            due_date,
            party_id: pid,
            party_name,
        } = row;
        let (_, grand_total_paise, note_adj, settled_paise, outstanding_paise) =
            compute_invoice_due_paise(conn, &inv_id, Some(as_of_date))?;
        if outstanding_paise <= 0 {
            continue;
        }
        let eff_due = due_date.clone().unwrap_or_else(|| doc_date.clone());
        let (days_past_due, bucket) = classify_ageing_bucket(as_of_date, &eff_due)
            .map_err(|_| AppError::internal("ageing_bucket"))?;
        party_due_items
            .entry(pid.clone())
            .or_default()
            .push((eff_due.clone(), outstanding_paise));
        open_invoices.push(OpenInvoiceDto {
            id: inv_id,
            doc_number,
            doc_date,
            due_date,
            effective_due_date: eff_due,
            party_id: pid,
            party_name,
            grand_total: money_string(grand_total_paise),
            note_adjustment: money_string(note_adj),
            net_collectible: money_string((grand_total_paise + note_adj).max(0)),
            settled_amount: money_string(settled_paise),
            outstanding_amount: money_string(outstanding_paise),
            days_past_due: i32::try_from(days_past_due).unwrap_or(i32::MAX),
            ageing_bucket: bucket.as_str().into(),
        });
    }

    Ok((open_invoices, party_due_items))
}

fn compute_unallocated_advance_paise(
    conn: &Connection,
    party_id: &str,
    as_of_date: Option<&str>,
    fy_id: Option<&str>,
) -> Result<i64, AppError> {
    let mut conds = vec![
        "p.party_id = ?".to_string(),
        "p.payment_type = 'receipt'".to_string(),
        "p.is_reversal = 0".to_string(),
    ];
    let mut vals: Vec<Value> = vec![Value::Text(party_id.to_string())];
    if let Some(fid) = fy_id {
        conds.push("p.financial_year_id = ?".to_string());
        vals.push(Value::Text(fid.to_string()));
    }
    if let Some(cutoff) = as_of_date {
        conds.push("p.payment_date <= ?".to_string());
        vals.push(Value::Text(cutoff.to_string()));
        conds.push(
            "(p.status = 'posted' OR EXISTS(SELECT 1 FROM payments rev WHERE rev.reversed_payment_id = p.id AND rev.is_reversal = 1 AND rev.payment_date > ?))"
                .to_string(),
        );
        vals.push(Value::Text(cutoff.to_string()));
    } else {
        conds.push("p.status = 'posted'".to_string());
    }

    let sql = format!(
        "SELECT COALESCE(SUM(
            p.amount_paise - COALESCE((
                SELECT SUM(pa.amount_paise) FROM payment_allocations pa
                WHERE pa.payment_id = p.id AND pa.is_active = 1
            ), 0)
         ), 0)
         FROM payments p
         WHERE {}",
        conds.join(" AND ")
    );
    conn.query_row(&sql, rusqlite::params_from_iter(vals.iter()), |r| r.get(0))
        .map_err(|_| AppError::internal("unallocated_advance"))
}

pub fn list_party_open_invoices(
    db: &Database,
    party_id: String,
    as_of_date: Option<String>,
) -> Result<Vec<OpenInvoiceDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let effective_date = opt_trimmed(as_of_date).unwrap_or_else(|| "9999-12-31".to_string());
    let (invoices, _) = load_open_invoices_internal(&conn, &effective_date, Some(&party_id), None)?;
    Ok(invoices)
}

fn load_open_purchase_bills_internal(
    conn: &Connection,
    as_of_date: &str,
    vendor_id: &str,
) -> Result<Vec<OpenInvoiceDto>, AppError> {
    validate_iso_date(as_of_date)
        .map_err(|_| field_err("as_of_date", "Enter a valid YYYY-MM-DD as-of date."))?;
    let mut stmt = conn
        .prepare(
            "SELECT id, COALESCE(doc_number, vendor_invoice_no), bill_date, due_date, vendor_id, vendor_name_snapshot
             FROM purchase_bills
             WHERE doc_type = 'purchase_bill' AND status = 'posted' AND vendor_id = ?1 AND bill_date <= ?2
             ORDER BY COALESCE(due_date, bill_date) ASC, created_at ASC",
        )
        .map_err(|_| AppError::internal("open_bills_query"))?;
    let rows: Vec<OpenInvoiceRow> = stmt
        .query_map(params![vendor_id, as_of_date], |r| {
            Ok(OpenInvoiceRow {
                id: r.get(0)?,
                doc_number: r.get(1)?,
                doc_date: r.get(2)?,
                due_date: r.get(3)?,
                party_id: r.get(4)?,
                party_name: r.get(5)?,
            })
        })
        .map_err(|_| AppError::internal("open_bills_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("open_bills_collect"))?;

    let mut out = Vec::new();
    for row in rows {
        let (_, payable_paise, return_adj, settled_paise, outstanding_paise) =
            compute_purchase_bill_due_paise(conn, &row.id, Some(as_of_date))?;
        if outstanding_paise <= 0 {
            continue;
        }
        let eff_due = row.due_date.clone().unwrap_or_else(|| row.doc_date.clone());
        let (days_past_due, bucket) = classify_ageing_bucket(as_of_date, &eff_due)
            .map_err(|_| AppError::internal("bill_ageing_bucket"))?;
        out.push(OpenInvoiceDto {
            id: row.id,
            doc_number: row.doc_number,
            doc_date: row.doc_date,
            due_date: row.due_date,
            effective_due_date: eff_due,
            party_id: row.party_id,
            party_name: row.party_name,
            grand_total: money_string(payable_paise),
            note_adjustment: money_string(return_adj),
            net_collectible: money_string((payable_paise + return_adj).max(0)),
            settled_amount: money_string(settled_paise),
            outstanding_amount: money_string(outstanding_paise),
            days_past_due: i32::try_from(days_past_due).unwrap_or(i32::MAX),
            ageing_bucket: bucket.as_str().into(),
        });
    }
    Ok(out)
}

pub fn list_party_open_purchase_bills(
    db: &Database,
    party_id: String,
    as_of_date: Option<String>,
) -> Result<Vec<OpenInvoiceDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let effective_date = opt_trimmed(as_of_date).unwrap_or_else(|| "9999-12-31".to_string());
    load_open_purchase_bills_internal(&conn, &effective_date, &party_id)
}

pub fn get_outstanding_ageing(
    db: &Database,
    input: AgeingQueryInput,
) -> Result<AgeingReportDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let as_of = input.as_of_date.trim().to_owned();
    let party_filter = opt_trimmed(input.party_id);
    let fy_filter = opt_trimmed(input.financial_year_id);

    let (open_invoices, party_due_map) =
        load_open_invoices_internal(&conn, &as_of, party_filter.as_deref(), fy_filter.as_deref())?;

    let mut party_stmt = conn
        .prepare(
            "SELECT id, name, party_type FROM parties
             WHERE is_active = 1
               -- B08: the shared walk-in party is not a real customer account,
               -- so it never appears in ageing or payment reminders.
               AND is_walkin = 0
               AND (
                 is_prospect = 0
                 OR EXISTS (
                   SELECT 1 FROM sales_invoices si
                   WHERE si.party_id = parties.id
                     AND si.doc_type = 'sales_invoice'
                     AND si.status = 'issued'
                 )
               )
             ORDER BY name ASC",
        )
        .map_err(|_| AppError::internal("ageing_parties"))?;
    let all_parties: Vec<(String, String, String)> = party_stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(|_| AppError::internal("ageing_parties"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("ageing_parties"))?;

    let mut parties = Vec::new();
    let mut tot_not_due: i64 = 0;
    let mut tot_0_30: i64 = 0;
    let mut tot_31_60: i64 = 0;
    let mut tot_61_90: i64 = 0;
    let mut tot_90_plus: i64 = 0;
    let mut tot_invoiced: i64 = 0;
    let mut tot_adv: i64 = 0;

    for (pid, pname, ptype) in all_parties {
        if let Some(ref f) = party_filter
            && f != &pid
        {
            continue;
        }
        let items = party_due_map.get(&pid).map(Vec::as_slice).unwrap_or(&[]);
        let totals = compute_ageing_totals(&as_of, items.iter().map(|(d, a)| (d.as_str(), *a)))
            .map_err(|_| AppError::internal("ageing_totals"))?;
        let adv =
            compute_unallocated_advance_paise(&conn, &pid, Some(&as_of), fy_filter.as_deref())?;
        if totals.total_outstanding_paise == 0 && adv == 0 {
            continue;
        }
        tot_not_due += totals.not_due_paise;
        tot_0_30 += totals.days_0_30_paise;
        tot_31_60 += totals.days_31_60_paise;
        tot_61_90 += totals.days_61_90_paise;
        tot_90_plus += totals.days_90_plus_paise;
        tot_invoiced += totals.total_outstanding_paise;
        tot_adv += adv;

        parties.push(PartyAgeingSummaryDto {
            party_id: pid,
            party_name: pname,
            party_type: ptype,
            not_due: money_string(totals.not_due_paise),
            days_0_30: money_string(totals.days_0_30_paise),
            days_31_60: money_string(totals.days_31_60_paise),
            days_61_90: money_string(totals.days_61_90_paise),
            days_90_plus: money_string(totals.days_90_plus_paise),
            total_invoiced_outstanding: money_string(totals.total_outstanding_paise),
            unallocated_advance: money_string(adv),
            net_outstanding: money_string(totals.total_outstanding_paise - adv),
        });
    }

    Ok(AgeingReportDto {
        as_of_date: as_of,
        not_due: money_string(tot_not_due),
        days_0_30: money_string(tot_0_30),
        days_31_60: money_string(tot_31_60),
        days_61_90: money_string(tot_61_90),
        days_90_plus: money_string(tot_90_plus),
        total_invoiced_outstanding: money_string(tot_invoiced),
        total_unallocated_advance: money_string(tot_adv),
        total_net_outstanding: money_string(tot_invoiced - tot_adv),
        parties,
        open_invoices,
    })
}

pub fn get_party_ledger(
    db: &Database,
    input: PartyLedgerInput,
) -> Result<PartyLedgerDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let party_row: Option<(String, Option<String>, i64, String, i64, i64)> = conn
        .query_row(
            "SELECT name, gstin, opening_balance_paise, opening_balance_type,
                    is_prospect,
                    EXISTS(
                        SELECT 1 FROM sales_invoices si
                        WHERE si.party_id = parties.id
                          AND si.doc_type = 'sales_invoice'
                          AND si.status = 'issued'
                    )
             FROM parties WHERE id = ?1",
            [&input.party_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .optional()
        .map_err(|_| AppError::internal("ledger_party"))?;

    let (party_name, party_gstin, opening_amt_paise, opening_type, is_prospect, has_invoice) =
        party_row.ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Party not found.".into(),
            fields: None,
        })?;
    // A prospect is not a ledger party until an issued sales invoice exists.
    if is_prospect != 0 && has_invoice == 0 {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Party not found.".into(),
            fields: None,
        });
    }

    let opening_signed_paise = if opening_type == "cr" {
        -opening_amt_paise
    } else {
        opening_amt_paise
    };

    let mut source_entries: Vec<LedgerSourceEntry> = Vec::new();
    let project_filter = opt_trimmed(input.project_id);

    // 1. Issued sales invoices, debit notes, and credit notes
    let mut inv_stmt = conn
        .prepare(
            "SELECT id, doc_type, COALESCE(doc_number, id), doc_date, grand_total_paise, note_reason
             FROM sales_invoices
             WHERE party_id = ?1 AND status = 'issued'
               AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
               AND (?2 IS NULL OR EXISTS (
                   SELECT 1 FROM construction_invoice_details cid
                   WHERE cid.invoice_id = sales_invoices.id AND cid.project_id = ?2
               ))",
        )
        .map_err(|_| AppError::internal("ledger_invoices"))?;
    let inv_rows = inv_stmt
        .query_map(params![&input.party_id, project_filter.clone()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, Option<String>>(5)?,
            ))
        })
        .map_err(|_| AppError::internal("ledger_invoices"))?;

    for row in inv_rows {
        let (id, doc_type, doc_number, doc_date, total_paise, reason) =
            row.map_err(|_| AppError::internal("ledger_invoices"))?;
        let (signed_delta_paise, label) = match doc_type.as_str() {
            "credit_note" => (-total_paise, "Credit Note"),
            "debit_note" => (total_paise, "Debit Note"),
            _ => (total_paise, "Sales Invoice"),
        };
        let description = match reason {
            Some(r) if !r.trim().is_empty() => format!("{label} — {r}"),
            _ => label.to_string(),
        };
        source_entries.push(LedgerSourceEntry {
            id: id.clone(),
            date: doc_date,
            sort_order: 1,
            entry_kind: doc_type,
            doc_number,
            description,
            reference_id: id,
            signed_delta_paise,
        });
    }

    // 1b. Posted purchase bills & purchase returns (vendor payable Credits / return Debits)
    let mut pb_stmt = conn
        .prepare(
            "SELECT id, doc_type, COALESCE(doc_number, vendor_invoice_no), bill_date, vendor_payable_paise, vendor_invoice_no, return_reason
             FROM purchase_bills
             WHERE vendor_id = ?1 AND status = 'posted'
               AND doc_type IN ('purchase_bill', 'purchase_return')
               AND ?2 IS NULL",
        )
        .map_err(|_| AppError::internal("ledger_purchase_bills"))?;
    let pb_rows = pb_stmt
        .query_map(params![&input.party_id, project_filter.clone()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, Option<String>>(6)?,
            ))
        })
        .map_err(|_| AppError::internal("ledger_purchase_bills"))?;

    for row in pb_rows {
        let (id, doc_type, doc_number, bill_date, payable_paise, v_inv_no, reason) =
            row.map_err(|_| AppError::internal("ledger_purchase_bills"))?;
        let (signed_delta_paise, label) = if doc_type == "purchase_return" {
            (payable_paise, format!("Purchase Return ({v_inv_no})"))
        } else {
            (-payable_paise, format!("Purchase Bill ({v_inv_no})"))
        };
        let description = match reason {
            Some(r) if !r.trim().is_empty() => format!("{label} — {r}"),
            _ => label,
        };
        source_entries.push(LedgerSourceEntry {
            id: id.clone(),
            date: bill_date,
            sort_order: 1,
            entry_kind: doc_type,
            doc_number,
            description,
            reference_id: id,
            signed_delta_paise,
        });
    }

    // 2. Payments, receipts, settlement adjustments (TDS/discount), and reversals
    let mut pay_stmt = conn
        .prepare(
            "SELECT id, doc_number, payment_type, payment_date, mode, reference,
                    amount_paise, tds_paise, discount_allowed_paise, is_reversal, reversal_reason
             FROM payments
             WHERE party_id = ?1 AND status IN ('posted', 'reversed')
               AND (?2 IS NULL OR EXISTS (
                   SELECT 1 FROM payment_allocations pa
                   JOIN construction_invoice_details cid ON cid.invoice_id = pa.invoice_id
                   WHERE pa.payment_id = payments.id AND pa.is_active = 1
                     AND cid.project_id = ?2
               ))",
        )
        .map_err(|_| AppError::internal("ledger_payments"))?;
    let pay_rows = pay_stmt
        .query_map(params![&input.party_id, project_filter], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, i64>(8)?,
                r.get::<_, i64>(9)? != 0,
                r.get::<_, Option<String>>(10)?,
            ))
        })
        .map_err(|_| AppError::internal("ledger_payments"))?;

    for row in pay_rows {
        let (
            id,
            doc_number,
            payment_type,
            payment_date,
            mode,
            reference,
            amt_paise,
            tds_paise,
            disc_paise,
            is_reversal,
            rev_reason,
        ) = row.map_err(|_| AppError::internal("ledger_payments"))?;

        let base_sign: i64 = match (payment_type.as_str(), is_reversal) {
            ("receipt", false) => -1,
            ("receipt", true) => 1,
            ("payment", false) => 1,
            ("payment", true) => -1,
            _ => -1,
        };

        let ref_suffix = reference.map(|r| format!(" ({r})")).unwrap_or_default();
        let desc = if is_reversal {
            format!(
                "Reversal [{}]{}",
                mode.to_uppercase(),
                rev_reason.map(|r| format!(": {r}")).unwrap_or_default()
            )
        } else {
            format!(
                "{} [{}]{}",
                if payment_type == "receipt" {
                    "Receipt"
                } else {
                    "Payment"
                },
                mode.to_uppercase(),
                ref_suffix
            )
        };

        source_entries.push(LedgerSourceEntry {
            id: id.clone(),
            date: payment_date.clone(),
            sort_order: if is_reversal { 4 } else { 2 },
            entry_kind: if is_reversal {
                format!("{payment_type}_reversal")
            } else {
                payment_type.clone()
            },
            doc_number: doc_number.clone(),
            description: desc,
            reference_id: id.clone(),
            signed_delta_paise: base_sign * amt_paise,
        });

        let adj_paise = tds_paise + disc_paise;
        if adj_paise > 0 {
            source_entries.push(LedgerSourceEntry {
                id: format!("{id}-adj"),
                date: payment_date,
                sort_order: if is_reversal { 5 } else { 3 },
                entry_kind: if is_reversal {
                    "adjustment_reversal".into()
                } else {
                    "settlement_adjustment".into()
                },
                doc_number,
                description: format!(
                    "{} (TDS: {}, Disc.: {})",
                    if is_reversal {
                        "Adjustment Reversal"
                    } else {
                        "TDS / Discount Allowed"
                    },
                    money_string(tds_paise),
                    money_string(disc_paise)
                ),
                reference_id: id,
                signed_delta_paise: base_sign * adj_paise,
            });
        }
    }

    let from_opt = opt_trimmed(input.from_date);
    let to_opt = opt_trimmed(input.to_date);
    let ledger = compute_party_ledger(
        opening_signed_paise,
        from_opt.as_deref(),
        to_opt.as_deref(),
        &source_entries,
    )
    .map_err(|e| field_err("from_date", &e.to_string()))?;

    let (open_str, open_type) = signed_money_and_type(ledger.period_opening_balance_paise);
    let (close_str, close_type) = signed_money_and_type(ledger.closing_balance_paise);

    let effective_cutoff = to_opt.clone().unwrap_or_else(|| "9999-12-31".to_string());
    let (open_invoices, _) =
        load_open_invoices_internal(&conn, &effective_cutoff, Some(&input.party_id), None)?;
    let open_due_paise: i64 = open_invoices
        .iter()
        .filter_map(|inv| parse_money(&inv.outstanding_amount).ok())
        .sum();
    let open_bills = load_open_purchase_bills_internal(&conn, &effective_cutoff, &input.party_id)?;
    let open_bills_due_paise: i64 = open_bills
        .iter()
        .filter_map(|b| parse_money(&b.outstanding_amount).ok())
        .sum();
    let adv_paise =
        compute_unallocated_advance_paise(&conn, &input.party_id, to_opt.as_deref(), None)?;

    let lines = ledger
        .lines
        .into_iter()
        .map(|l| {
            let (bal_str, bal_type) = signed_money_and_type(l.running_balance_paise);
            PartyLedgerLineDto {
                id: l.id,
                date: l.date,
                entry_kind: l.entry_kind,
                doc_number: l.doc_number,
                description: l.description,
                reference_id: l.reference_id,
                debit: money_string(l.debit_paise),
                credit: money_string(l.credit_paise),
                running_balance: bal_str,
                running_balance_type: bal_type,
            }
        })
        .collect();

    Ok(PartyLedgerDto {
        party_id: input.party_id,
        party_name,
        party_gstin,
        from_date: from_opt,
        to_date: to_opt,
        period_opening_balance: open_str,
        period_opening_balance_type: open_type,
        total_debits: money_string(ledger.total_debits_paise),
        total_credits: money_string(ledger.total_credits_paise),
        closing_balance: close_str,
        closing_balance_type: close_type,
        open_invoices_due: money_string(open_due_paise),
        open_bills_due: money_string(open_bills_due_paise),
        unallocated_advance: money_string(adv_paise),
        lines,
    })
}
