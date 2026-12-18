// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B14 ORD-04: expense vouchers with category, payment account, attachment and
//! an explicit ITC eligibility choice. Posting writes one balanced journal;
//! drafts have no ledger effect; posted vouchers are immutable except for a
//! governed reversal.

use crate::{
    db::Database,
    services::{
        AppError,
        accounting::{PostJournalInput, post_journal_tx},
        audit::record_audit,
    },
};
use billing_core::{
    accounting::{JournalLineSpec, system_accounts},
    money_string, parse_money,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use specta::Type;

const MAX_ATTACHMENT_CHARS: usize = 1_000_000;

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(field.to_owned(), message.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: "Some fields need attention.".into(),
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

#[derive(Debug, Clone, Serialize, Type)]
pub struct ExpenseVoucherDto {
    pub id: String,
    pub doc_number: Option<String>,
    pub voucher_date: String,
    pub financial_year_id: String,
    pub category: String,
    pub cost_centre_id: Option<String>,
    pub cost_centre_name: Option<String>,
    pub payment_account_id: String,
    pub payment_account_name: String,
    pub expense_account_id: String,
    pub expense_account_name: String,
    pub vendor_name: Option<String>,
    pub vendor_gstin: Option<String>,
    pub taxable_value: String,
    pub tax_rate_id: Option<String>,
    pub gst_rate_bps: u32,
    pub cgst: String,
    pub sgst: String,
    pub igst: String,
    pub cess: String,
    pub itc_eligibility: String,
    pub itc_reason: Option<String>,
    pub total: String,
    pub notes: Option<String>,
    pub attachment_name: Option<String>,
    pub has_attachment: bool,
    pub status: String,
    pub posted_at: Option<String>,
    pub cancelled_at: Option<String>,
    pub cancel_reason: Option<String>,
    pub journal_entry_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ExpenseVoucherInput {
    pub voucher_date: String,
    pub financial_year_id: String,
    pub category: String,
    pub cost_centre_id: Option<String>,
    /// Asset account paid from (cash / bank).
    pub payment_account_id: String,
    /// Expense account debited.
    pub expense_account_id: String,
    pub vendor_name: Option<String>,
    pub vendor_gstin: Option<String>,
    /// Taxable value as a decimal rupee string.
    pub taxable_value: String,
    pub tax_rate_id: Option<String>,
    /// `eligible` | `ineligible` | `blocked_17_5`
    pub itc_eligibility: String,
    pub itc_reason: Option<String>,
    /// Optional GST regime override: `intra_state_sgst` | `inter_state_igst`. Defaults to intra when empty.
    pub tax_regime: Option<String>,
    pub notes: Option<String>,
    pub attachment_name: Option<String>,
    /// Data URL (`data:image/...` or `data:application/pdf`) capped at 1,000,000 chars.
    pub attachment_data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ExpensePreviewDto {
    pub taxable_value: String,
    pub cgst: String,
    pub sgst: String,
    pub igst: String,
    pub cess: String,
    pub total: String,
    pub itc_eligible_tax: String,
    pub expense_charge: String,
}

struct ComputedExpense {
    business_id: String,
    taxable: i64,
    gst_rate_bps: i64,
    cgst: i64,
    sgst: i64,
    igst: i64,
    cess: i64,
    total: i64,
    itc_eligibility: String,
    itc_reason: Option<String>,
    tax_rate_id: Option<String>,
    payment_account_id: String,
    expense_account_id: String,
    cost_centre_id: Option<String>,
}

fn half_up_tax(taxable: i64, rate_bps: i64) -> i64 {
    let product = i128::from(taxable) * i128::from(rate_bps);
    // Half-up on positive values to the paisa.
    let paise = (product + 5000) / 10000;
    i64::try_from(paise).unwrap_or(0)
}

fn compute_expense(
    conn: &Connection,
    input: &ExpenseVoucherInput,
) -> Result<ComputedExpense, AppError> {
    if chrono::NaiveDate::parse_from_str(input.voucher_date.trim(), "%Y-%m-%d").is_err() {
        return Err(field_err("voucher_date", "Use YYYY-MM-DD format."));
    }
    let fy_ok: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM financial_years WHERE id = ?1 AND ?2 BETWEEN start_date AND end_date)",
            params![input.financial_year_id.trim(), input.voucher_date.trim()],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("expense_fy_check"))?;
    if !fy_ok {
        return Err(field_err(
            "voucher_date",
            "The voucher date must fall inside the selected financial year.",
        ));
    }
    let business_id: String = conn
        .query_row(
            "SELECT id FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("expense_business"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Complete business setup before recording expenses.".into(),
            fields: None,
        })?;
    let category = input.category.trim();
    if category.is_empty() || category.chars().count() > 100 {
        return Err(field_err(
            "category",
            "Enter a category (1–100 characters).",
        ));
    }
    let taxable = parse_money(input.taxable_value.trim())
        .map_err(|_| field_err("taxable_value", "Enter a valid amount."))?;
    if taxable <= 0 {
        return Err(field_err(
            "taxable_value",
            "Enter an amount greater than zero.",
        ));
    }
    let check_account = |id: &str,
                         account_type: &str,
                         field: &str,
                         label: &str|
     -> Result<(), AppError> {
        let ok: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM accounts WHERE id = ?1 AND type = ?2 AND is_active = 1)",
                params![id, account_type],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("expense_account_check"))?;
        if !ok {
            return Err(field_err(
                field,
                format!("Select an active {label} account."),
            ));
        }
        Ok(())
    };
    check_account(
        input.payment_account_id.trim(),
        "asset",
        "payment_account_id",
        "cash or bank (asset)",
    )?;
    check_account(
        input.expense_account_id.trim(),
        "expense",
        "expense_account_id",
        "expense",
    )?;
    let cost_centre_id = opt_trimmed(input.cost_centre_id.clone());
    if let Some(ref cc) = cost_centre_id {
        let ok: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM cost_centres WHERE id = ?1 AND is_active = 1)",
                [cc],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("expense_cc_check"))?;
        if !ok {
            return Err(field_err("cost_centre_id", "Select an active cost centre."));
        }
    }
    let (tax_rate_id, gst_rate_bps) = match opt_trimmed(input.tax_rate_id.clone()) {
        Some(rate_id) => {
            let rate: Option<i64> = conn
                .query_row(
                    "SELECT rate_bps FROM tax_rates WHERE id = ?1 AND is_active = 1",
                    [&rate_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|_| AppError::internal("expense_rate_lookup"))?;
            let Some(rate) = rate else {
                return Err(field_err("tax_rate_id", "Select an active GST rate."));
            };
            (Some(rate_id), rate)
        }
        None => (None, 0),
    };
    let itc = input.itc_eligibility.trim().to_ascii_lowercase();
    if !matches!(itc.as_str(), "eligible" | "ineligible" | "blocked_17_5") {
        return Err(field_err(
            "itc_eligibility",
            "Choose eligible, ineligible or blocked under 17(5).",
        ));
    }
    let itc_reason = opt_trimmed(input.itc_reason.clone());
    if itc != "eligible" && itc_reason.is_none() {
        return Err(field_err(
            "itc_reason",
            "Give a reason when ITC is ineligible or blocked.",
        ));
    }
    if let Some(att) = input.attachment_data_url.as_deref() {
        let att = att.trim();
        if !att.is_empty() {
            if att.len() > MAX_ATTACHMENT_CHARS {
                return Err(field_err(
                    "attachment_data_url",
                    "Attachment is too large (limit about 700 KB).",
                ));
            }
            let allowed = att.starts_with("data:image/png;base64,")
                || att.starts_with("data:image/jpeg;base64,")
                || att.starts_with("data:application/pdf;base64,");
            if !allowed {
                return Err(field_err(
                    "attachment_data_url",
                    "Attach a PNG, JPEG or PDF file.",
                ));
            }
        }
    }
    let regime = input
        .tax_regime
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("intra_state_sgst");
    if !matches!(regime, "intra_state_sgst" | "inter_state_igst") {
        return Err(field_err(
            "tax_regime",
            "Choose intra-state or inter-state GST.",
        ));
    }
    let tax = half_up_tax(taxable, gst_rate_bps);
    let (cgst, sgst, igst) = if gst_rate_bps == 0 {
        (0, 0, 0)
    } else if regime == "intra_state_sgst" {
        let half = tax / 2;
        (half, tax - half, 0)
    } else {
        (0, 0, tax)
    };
    let total = taxable + cgst + sgst + igst;
    Ok(ComputedExpense {
        business_id,
        taxable,
        gst_rate_bps,
        cgst,
        sgst,
        igst,
        cess: 0,
        total,
        itc_eligibility: itc,
        itc_reason,
        tax_rate_id,
        payment_account_id: input.payment_account_id.trim().to_owned(),
        expense_account_id: input.expense_account_id.trim().to_owned(),
        cost_centre_id,
    })
}

pub fn preview_expense_voucher(
    db: &Database,
    input: ExpenseVoucherInput,
) -> Result<ExpensePreviewDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let computed = compute_expense(&conn, &input)?;
    let itc_tax = if computed.itc_eligibility == "eligible" {
        computed.cgst + computed.sgst + computed.igst + computed.cess
    } else {
        0
    };
    let expense_charge = computed.total - itc_tax;
    Ok(ExpensePreviewDto {
        taxable_value: money_string(computed.taxable),
        cgst: money_string(computed.cgst),
        sgst: money_string(computed.sgst),
        igst: money_string(computed.igst),
        cess: money_string(computed.cess),
        total: money_string(computed.total),
        itc_eligible_tax: money_string(itc_tax),
        expense_charge: money_string(expense_charge),
    })
}

fn insert_draft_tx(
    tx: &Connection,
    input: &ExpenseVoucherInput,
    computed: &ComputedExpense,
    dev_id: &str,
    now: &str,
) -> Result<String, AppError> {
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO expense_vouchers (
            id, doc_number, voucher_date, financial_year_id, business_id, category,
            cost_centre_id, payment_account_id, expense_account_id, vendor_name, vendor_gstin,
            taxable_value_paise, tax_rate_id, gst_rate_bps, cgst_paise, sgst_paise, igst_paise,
            cess_paise, itc_eligibility, itc_reason, total_paise, notes, attachment_name,
            attachment_data_url, status, device_id, created_at, updated_at
         ) VALUES (
            ?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
            ?18, ?19, ?20, ?21, ?22, ?23, 'draft', ?24, ?25, ?25
         )",
        params![
            id,
            input.voucher_date.trim(),
            input.financial_year_id.trim(),
            computed.business_id,
            input.category.trim(),
            computed.cost_centre_id,
            computed.payment_account_id,
            computed.expense_account_id,
            opt_trimmed(input.vendor_name.clone()),
            opt_trimmed(input.vendor_gstin.clone()).map(|g| g.to_ascii_uppercase()),
            computed.taxable,
            computed.tax_rate_id,
            computed.gst_rate_bps,
            computed.cgst,
            computed.sgst,
            computed.igst,
            computed.cess,
            computed.itc_eligibility,
            computed.itc_reason,
            computed.total,
            opt_trimmed(input.notes.clone()),
            opt_trimmed(input.attachment_name.clone()),
            opt_trimmed(input.attachment_data_url.clone()),
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("expense_insert"))?;
    record_audit(
        tx,
        "expense_vouchers",
        &id,
        "create",
        Some(dev_id),
        None,
        Some(
            &serde_json::json!({
                "category": input.category.trim(),
                "total_paise": computed.total,
                "itc_eligibility": computed.itc_eligibility,
                "status": "draft",
            })
            .to_string(),
        ),
        dev_id,
    )
    .map_err(|_| AppError::internal("expense_audit_create"))?;
    Ok(id)
}

pub fn create_expense_voucher_draft(
    db: &Database,
    input: ExpenseVoucherInput,
) -> Result<ExpenseVoucherDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let computed = compute_expense(&conn, &input)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("expense_draft_tx"))?;
    let id = insert_draft_tx(&tx, &input, &computed, &dev_id, &now)?;
    tx.commit()
        .map_err(|_| AppError::internal("expense_draft_commit"))?;
    get_expense_voucher(&conn, &id)
}

pub fn update_expense_voucher_draft(
    db: &Database,
    id: String,
    input: ExpenseVoucherInput,
) -> Result<ExpenseVoucherDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let computed = compute_expense(&conn, &input)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("expense_update_tx"))?;
    let status: Option<String> = tx
        .query_row(
            "SELECT status FROM expense_vouchers WHERE id = ?1",
            [&id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("expense_status_lookup"))?;
    match status.as_deref() {
        None => {
            return Err(AppError {
                code: "NOT_FOUND".into(),
                message: "Expense voucher not found.".into(),
                fields: None,
            });
        }
        Some("draft") => {}
        Some(_) => {
            return Err(AppError {
                code: "IMMUTABLE_DOCUMENT".into(),
                message: "Posted or cancelled expense vouchers cannot be edited.".into(),
                fields: None,
            });
        }
    }
    tx.execute(
        "UPDATE expense_vouchers SET
            voucher_date = ?1, financial_year_id = ?2, category = ?3, cost_centre_id = ?4,
            payment_account_id = ?5, expense_account_id = ?6, vendor_name = ?7, vendor_gstin = ?8,
            taxable_value_paise = ?9, tax_rate_id = ?10, gst_rate_bps = ?11, cgst_paise = ?12,
            sgst_paise = ?13, igst_paise = ?14, cess_paise = ?15, itc_eligibility = ?16,
            itc_reason = ?17, total_paise = ?18, notes = ?19, attachment_name = ?20,
            attachment_data_url = ?21, updated_at = ?22
         WHERE id = ?23",
        params![
            input.voucher_date.trim(),
            input.financial_year_id.trim(),
            input.category.trim(),
            computed.cost_centre_id,
            computed.payment_account_id,
            computed.expense_account_id,
            opt_trimmed(input.vendor_name.clone()),
            opt_trimmed(input.vendor_gstin.clone()).map(|g| g.to_ascii_uppercase()),
            computed.taxable,
            computed.tax_rate_id,
            computed.gst_rate_bps,
            computed.cgst,
            computed.sgst,
            computed.igst,
            computed.cess,
            computed.itc_eligibility,
            computed.itc_reason,
            computed.total,
            opt_trimmed(input.notes.clone()),
            opt_trimmed(input.attachment_name.clone()),
            opt_trimmed(input.attachment_data_url.clone()),
            now,
            id,
        ],
    )
    .map_err(|_| AppError::internal("expense_update"))?;
    record_audit(
        &tx,
        "expense_vouchers",
        &id,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "total_paise": computed.total }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("expense_audit_update"))?;
    tx.commit()
        .map_err(|_| AppError::internal("expense_update_commit"))?;
    get_expense_voucher(&conn, &id)
}

fn next_expense_number(tx: &Connection, fy_id: &str) -> Result<String, AppError> {
    let series: Option<(String, String, i64)> = tx
        .query_row(
            "SELECT id, prefix, next_number FROM document_series
             WHERE financial_year_id = ?1 AND doc_type = 'expense_voucher' LIMIT 1",
            [fy_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("expense_series_lookup"))?;
    let Some((series_id, prefix, next_number)) = series else {
        return Err(field_err(
            "financial_year_id",
            "This financial year has no expense voucher series.",
        ));
    };
    let number = format!("{prefix}-{next_number:04}");
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE document_series SET next_number = next_number + 1, updated_at = ?1 WHERE id = ?2",
        params![now, series_id],
    )
    .map_err(|_| AppError::internal("expense_series_increment"))?;
    Ok(number)
}

pub fn post_expense_voucher(db: &Database, id: String) -> Result<ExpenseVoucherDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("expense_post_tx"))?;
    type ExpensePostRow = (
        String,
        String,
        String,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        String,
        String,
        Option<String>,
    );
    let row: Option<ExpensePostRow> = tx
        .query_row(
            "SELECT status, voucher_date, financial_year_id, taxable_value_paise, cgst_paise,
                    sgst_paise, igst_paise, cess_paise, total_paise, itc_eligibility,
                    expense_account_id, cost_centre_id
             FROM expense_vouchers WHERE id = ?1",
            [&id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                ))
            },
        )
        .optional()
        .map_err(|_| AppError::internal("expense_post_lookup"))?;
    let Some((
        status,
        voucher_date,
        fy_id,
        taxable,
        cgst,
        sgst,
        igst,
        cess,
        total,
        itc_eligibility,
        expense_account_id,
        cost_centre_id,
    )) = row
    else {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Expense voucher not found.".into(),
            fields: None,
        });
    };
    if status != "draft" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "Only draft expense vouchers can be posted.".into(),
            fields: None,
        });
    }
    let payment_account_id: String = tx
        .query_row(
            "SELECT payment_account_id FROM expense_vouchers WHERE id = ?1",
            [&id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("expense_payment_account"))?;
    let doc_number = next_expense_number(&tx, &fy_id)?;
    let eligible = itc_eligibility == "eligible";
    let mut lines: Vec<JournalLineSpec> = Vec::new();
    let expense_debit = if eligible { taxable } else { total };
    let mut push = |account_id: &str, debit: i64, credit: i64, desc: String| {
        let mut line = if debit > 0 {
            JournalLineSpec::debit(account_id, debit, None, desc)
        } else {
            JournalLineSpec::credit(account_id, credit, None, desc)
        };
        line.cost_centre_id = cost_centre_id.clone();
        lines.push(line);
    };
    push(
        &expense_account_id,
        expense_debit,
        0,
        format!("Expense {doc_number}"),
    );
    if eligible {
        if cgst > 0 {
            push(
                system_accounts::INPUT_CGST,
                cgst,
                0,
                format!("Input CGST ({doc_number})"),
            );
        }
        if sgst > 0 {
            push(
                system_accounts::INPUT_SGST,
                sgst,
                0,
                format!("Input SGST ({doc_number})"),
            );
        }
        if igst > 0 {
            push(
                system_accounts::INPUT_IGST,
                igst,
                0,
                format!("Input IGST ({doc_number})"),
            );
        }
        if cess > 0 {
            push(
                system_accounts::INPUT_CESS,
                cess,
                0,
                format!("Input Cess ({doc_number})"),
            );
        }
    }
    push(
        &payment_account_id,
        0,
        total,
        format!("Paid expense {doc_number}"),
    );
    let journal_id = post_journal_tx(
        &tx,
        PostJournalInput {
            entry_date: &voucher_date,
            source_doc_type: "expense_voucher",
            source_doc_id: &id,
            narration: &format!("Expense voucher {doc_number}"),
            financial_year_id: Some(&fy_id),
            reverses_entry_id: None,
            idempotency_key: Some(&format!("je:expense_voucher:{id}")),
            lines,
            device_id: &dev_id,
            now: &now,
            allow_locked_fy: false,
        },
    )?;
    tx.execute(
        "UPDATE expense_vouchers SET status = 'posted', doc_number = ?1, posted_at = ?2,
                journal_entry_id = ?3, updated_at = ?2 WHERE id = ?4",
        params![doc_number, now, journal_id, id],
    )
    .map_err(|_| AppError::internal("expense_mark_posted"))?;
    record_audit(
        &tx,
        "expense_vouchers",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": "draft" }).to_string()),
        Some(
            &serde_json::json!({
                "status": "posted",
                "doc_number": doc_number,
                "journal_entry_id": journal_id,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("expense_audit_post"))?;
    tx.commit()
        .map_err(|_| AppError::internal("expense_post_commit"))?;
    get_expense_voucher(&conn, &id)
}

pub fn cancel_expense_voucher(
    db: &Database,
    id: String,
    reason: String,
) -> Result<ExpenseVoucherDto, AppError> {
    let clean_reason = reason.trim().to_owned();
    if clean_reason.is_empty() {
        return Err(field_err("reason", "A cancellation reason is required."));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let today = now[..10].to_owned();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("expense_cancel_tx"))?;
    let row: Option<(String, String, String, Option<String>)> = tx
        .query_row(
            "SELECT status, financial_year_id, voucher_date, journal_entry_id
             FROM expense_vouchers WHERE id = ?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("expense_cancel_lookup"))?;
    let Some((status, fy_id, _voucher_date, journal_id)) = row else {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Expense voucher not found.".into(),
            fields: None,
        });
    };
    if status != "posted" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "Only posted expense vouchers can be cancelled.".into(),
            fields: None,
        });
    }
    let orig_id = journal_id.ok_or_else(|| AppError::internal("expense_cancel_no_journal"))?;
    let orig_lines: Vec<JournalLineSpec> = {
        let mut stmt = tx
            .prepare(
                "SELECT account_id, debit_paise, credit_paise, party_id, description, cost_centre_id
                 FROM journal_lines WHERE journal_entry_id = ?1 ORDER BY line_no",
            )
            .map_err(|_| AppError::internal("expense_cancel_lines_prepare"))?;
        stmt.query_map([&orig_id], |r| {
            Ok(JournalLineSpec {
                account_id: r.get(0)?,
                debit_paise: r.get(1)?,
                credit_paise: r.get(2)?,
                party_id: r.get(3)?,
                description: r.get(4)?,
                cost_centre_id: r.get(5)?,
            })
        })
        .map_err(|_| AppError::internal("expense_cancel_lines_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("expense_cancel_lines_collect"))?
    };
    let rev_lines = billing_core::accounting::invert_journal_lines(&orig_lines);
    let rev_id = post_journal_tx(
        &tx,
        PostJournalInput {
            entry_date: &today,
            source_doc_type: "expense_voucher_cancel",
            source_doc_id: &id,
            narration: &format!("Expense voucher cancellation: {clean_reason}"),
            financial_year_id: Some(&fy_id),
            reverses_entry_id: Some(&orig_id),
            idempotency_key: Some(&format!("je:expense_voucher_cancel:{id}")),
            lines: rev_lines,
            device_id: &dev_id,
            now: &now,
            allow_locked_fy: false,
        },
    )?;
    tx.execute(
        "UPDATE journal_entries SET status = 'reversed', reversed_by_entry_id = ?1,
                reversal_reason = ?2, updated_at = ?3 WHERE id = ?4",
        params![rev_id, clean_reason, now, orig_id],
    )
    .map_err(|_| AppError::internal("expense_mark_journal_reversed"))?;
    tx.execute(
        "UPDATE expense_vouchers SET status = 'cancelled', cancelled_at = ?1,
                cancel_reason = ?2, cancel_journal_entry_id = ?3, updated_at = ?1
         WHERE id = ?4",
        params![now, clean_reason, rev_id, id],
    )
    .map_err(|_| AppError::internal("expense_mark_cancelled"))?;
    record_audit(
        &tx,
        "expense_vouchers",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": "posted" }).to_string()),
        Some(
            &serde_json::json!({
                "status": "cancelled",
                "cancel_reason": clean_reason,
                "cancel_journal_entry_id": rev_id,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("expense_audit_cancel"))?;
    tx.commit()
        .map_err(|_| AppError::internal("expense_cancel_commit"))?;
    get_expense_voucher(&conn, &id)
}

const EXPENSE_SELECT: &str = "SELECT e.id, e.doc_number, e.voucher_date, e.financial_year_id,
        e.category, e.cost_centre_id, cc.name, e.payment_account_id, pa.name,
        e.expense_account_id, ea.name, e.vendor_name, e.vendor_gstin, e.taxable_value_paise,
        e.tax_rate_id, e.gst_rate_bps, e.cgst_paise, e.sgst_paise, e.igst_paise, e.cess_paise,
        e.itc_eligibility, e.itc_reason, e.total_paise, e.notes, e.attachment_name,
        e.attachment_data_url IS NOT NULL, e.status, e.posted_at, e.cancelled_at,
        e.cancel_reason, e.journal_entry_id, e.created_at, e.updated_at
     FROM expense_vouchers e
     JOIN accounts pa ON pa.id = e.payment_account_id
     JOIN accounts ea ON ea.id = e.expense_account_id
     LEFT JOIN cost_centres cc ON cc.id = e.cost_centre_id";

fn map_expense(r: &rusqlite::Row<'_>) -> rusqlite::Result<ExpenseVoucherDto> {
    Ok(ExpenseVoucherDto {
        id: r.get(0)?,
        doc_number: r.get(1)?,
        voucher_date: r.get(2)?,
        financial_year_id: r.get(3)?,
        category: r.get(4)?,
        cost_centre_id: r.get(5)?,
        cost_centre_name: r.get(6)?,
        payment_account_id: r.get(7)?,
        payment_account_name: r.get(8)?,
        expense_account_id: r.get(9)?,
        expense_account_name: r.get(10)?,
        vendor_name: r.get(11)?,
        vendor_gstin: r.get(12)?,
        taxable_value: money_string(r.get::<_, i64>(13)?),
        tax_rate_id: r.get(14)?,
        gst_rate_bps: u32::try_from(r.get::<_, i64>(15)?).unwrap_or(0),
        cgst: money_string(r.get::<_, i64>(16)?),
        sgst: money_string(r.get::<_, i64>(17)?),
        igst: money_string(r.get::<_, i64>(18)?),
        cess: money_string(r.get::<_, i64>(19)?),
        itc_eligibility: r.get(20)?,
        itc_reason: r.get(21)?,
        total: money_string(r.get::<_, i64>(22)?),
        notes: r.get(23)?,
        attachment_name: r.get(24)?,
        has_attachment: r.get::<_, i64>(25)? != 0,
        status: r.get(26)?,
        posted_at: r.get(27)?,
        cancelled_at: r.get(28)?,
        cancel_reason: r.get(29)?,
        journal_entry_id: r.get(30)?,
        created_at: r.get(31)?,
        updated_at: r.get(32)?,
    })
}

fn get_expense_voucher(conn: &Connection, id: &str) -> Result<ExpenseVoucherDto, AppError> {
    let sql = format!("{EXPENSE_SELECT} WHERE e.id = ?1");
    conn.query_row(&sql, [id], map_expense)
        .optional()
        .map_err(|_| AppError::internal("expense_get"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Expense voucher not found.".into(),
            fields: None,
        })
}

pub fn get_expense_voucher_by_id(db: &Database, id: String) -> Result<ExpenseVoucherDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    get_expense_voucher(&conn, &id)
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListExpenseVouchersInput {
    pub financial_year_id: Option<String>,
    pub status: Option<String>,
    pub category: Option<String>,
    pub cost_centre_id: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
}

pub fn list_expense_vouchers(
    db: &Database,
    input: ListExpenseVouchersInput,
) -> Result<Vec<ExpenseVoucherDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut conds: Vec<String> = Vec::new();
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(v) = opt_trimmed(input.financial_year_id) {
        conds.push("e.financial_year_id = ?".into());
        values.push(rusqlite::types::Value::Text(v));
    }
    if let Some(v) = opt_trimmed(input.status) {
        conds.push("e.status = ?".into());
        values.push(rusqlite::types::Value::Text(v));
    }
    if let Some(v) = opt_trimmed(input.category) {
        conds.push("e.category = ?".into());
        values.push(rusqlite::types::Value::Text(v));
    }
    if let Some(v) = opt_trimmed(input.cost_centre_id) {
        conds.push("e.cost_centre_id = ?".into());
        values.push(rusqlite::types::Value::Text(v));
    }
    if let Some(v) = opt_trimmed(input.date_from) {
        conds.push("e.voucher_date >= ?".into());
        values.push(rusqlite::types::Value::Text(v));
    }
    if let Some(v) = opt_trimmed(input.date_to) {
        conds.push("e.voucher_date <= ?".into());
        values.push(rusqlite::types::Value::Text(v));
    }
    let where_sql = if conds.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conds.join(" AND "))
    };
    let sql = format!(
        "{EXPENSE_SELECT} {where_sql} ORDER BY e.voucher_date DESC, e.created_at DESC, e.id DESC LIMIT 500"
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("expense_list_prepare"))?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), map_expense)
        .map_err(|_| AppError::internal("expense_list_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("expense_list_collect"))?;
    Ok(rows)
}

// ---------------------------------------------------------------------------
// Cost centre summary report (report only)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct CostCentreSummaryRowDto {
    pub cost_centre_id: Option<String>,
    pub cost_centre_name: String,
    pub sales_taxable: String,
    pub purchases_taxable: String,
    pub expenses: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CostCentreSummaryInput {
    pub financial_year_id: Option<String>,
    pub date_from: String,
    pub date_to: String,
}

pub fn get_cost_centre_summary(
    db: &Database,
    input: CostCentreSummaryInput,
) -> Result<Vec<CostCentreSummaryRowDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let fy = opt_trimmed(input.financial_year_id);
    let from = input.date_from.trim();
    let to = input.date_to.trim();
    let mut map: std::collections::BTreeMap<String, (String, i64, i64, i64)> =
        std::collections::BTreeMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT COALESCE(cc.id, ''), COALESCE(cc.name, '(No cost centre)'),
                        COALESCE(SUM(CASE WHEN d.doc_type = 'credit_note' THEN -d.total_taxable_paise
                                          ELSE d.total_taxable_paise END), 0)
                 FROM sales_invoices d
                 LEFT JOIN cost_centres cc ON cc.id = d.cost_centre_id
                 WHERE d.status = 'issued'
                   AND d.doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
                   AND d.doc_date BETWEEN ?1 AND ?2
                   AND (?3 IS NULL OR d.financial_year_id = ?3)
                 GROUP BY cc.id, cc.name",
            )
            .map_err(|_| AppError::internal("cc_summary_sales_prepare"))?;
        let rows = stmt
            .query_map(params![from, to, fy], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(|_| AppError::internal("cc_summary_sales_map"))?;
        for row in rows {
            let (id, name, total) = row.map_err(|_| AppError::internal("cc_summary_sales_row"))?;
            map.entry(id).or_insert((name, 0, 0, 0)).1 = total;
        }
    }
    {
        let mut stmt = conn
            .prepare(
                "SELECT COALESCE(cc.id, ''), COALESCE(cc.name, '(No cost centre)'),
                        COALESCE(SUM(CASE WHEN b.doc_type = 'purchase_return' THEN -b.total_taxable_paise
                                          ELSE b.total_taxable_paise END), 0)
                 FROM purchase_bills b
                 LEFT JOIN cost_centres cc
                   ON lower(trim(cc.name)) = lower(trim(COALESCE(b.cost_centre, '')))
                   OR lower(trim(COALESCE(cc.code, ''))) = lower(trim(COALESCE(b.cost_centre, '')))
                 WHERE b.status = 'posted'
                   AND b.doc_type IN ('purchase_bill', 'purchase_return')
                   AND b.bill_date BETWEEN ?1 AND ?2
                   AND (?3 IS NULL OR b.financial_year_id = ?3)
                 GROUP BY cc.id, cc.name",
            )
            .map_err(|_| AppError::internal("cc_summary_purchases_prepare"))?;
        let rows = stmt
            .query_map(params![from, to, fy], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(|_| AppError::internal("cc_summary_purchases_map"))?;
        for row in rows {
            let (id, name, total) =
                row.map_err(|_| AppError::internal("cc_summary_purchases_row"))?;
            let entry = map.entry(id).or_insert((name, 0, 0, 0));
            entry.2 = total;
        }
    }
    {
        let mut stmt = conn
            .prepare(
                "SELECT COALESCE(cc.id, ''), COALESCE(cc.name, '(No cost centre)'),
                        COALESCE(SUM(e.total_paise), 0)
                 FROM expense_vouchers e
                 LEFT JOIN cost_centres cc ON cc.id = e.cost_centre_id
                 WHERE e.status = 'posted' AND e.voucher_date BETWEEN ?1 AND ?2
                   AND (?3 IS NULL OR e.financial_year_id = ?3)
                 GROUP BY cc.id, cc.name",
            )
            .map_err(|_| AppError::internal("cc_summary_expenses_prepare"))?;
        let rows = stmt
            .query_map(params![from, to, fy], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(|_| AppError::internal("cc_summary_expenses_map"))?;
        for row in rows {
            let (id, name, total) =
                row.map_err(|_| AppError::internal("cc_summary_expenses_row"))?;
            let entry = map.entry(id).or_insert((name, 0, 0, 0));
            entry.3 = total;
        }
    }
    Ok(map
        .into_iter()
        .map(
            |(id, (name, sales, purchases, expenses))| CostCentreSummaryRowDto {
                cost_centre_id: if id.is_empty() { None } else { Some(id) },
                cost_centre_name: name,
                sales_taxable: money_string(sales),
                purchases_taxable: money_string(purchases),
                expenses: money_string(expenses),
            },
        )
        .collect())
}
