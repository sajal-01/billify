// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B14 ORD-05 (old GLB-23): recurring invoices that create drafts when the
//! app opens. Schedules never issue, post or move stock; each run creates a
//! draft with an idempotency key derived from the schedule and run date.

use crate::{
    db::Database,
    services::{
        AppError,
        audit::record_audit,
        sales::{self, SalesInvoiceInput},
    },
};
use chrono::{Months, NaiveDate};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use specta::Type;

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
pub struct RecurringInvoiceDto {
    pub id: String,
    pub name: String,
    pub frequency: String,
    pub interval_count: u32,
    pub next_run_date: String,
    pub end_date: Option<String>,
    pub last_generated_date: Option<String>,
    pub is_active: bool,
    pub last_error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CreateRecurringInvoiceInput {
    pub name: String,
    /// Source invoice to copy the party, lines and terms from.
    pub source_invoice_id: String,
    /// `daily` | `weekly` | `monthly` | `quarterly` | `yearly`
    pub frequency: String,
    #[serde(default)]
    pub interval_count: Option<u32>,
    /// First run date (YYYY-MM-DD).
    pub next_run_date: String,
    pub end_date: Option<String>,
}

const RECURRING_SELECT: &str =
    "SELECT id, name, frequency, interval_count, next_run_date, end_date,
        last_generated_date, is_active, last_error, created_at, updated_at FROM recurring_invoices";

fn map_recurring(r: &rusqlite::Row<'_>) -> rusqlite::Result<RecurringInvoiceDto> {
    Ok(RecurringInvoiceDto {
        id: r.get(0)?,
        name: r.get(1)?,
        frequency: r.get(2)?,
        interval_count: u32::try_from(r.get::<_, i64>(3)?).unwrap_or(1),
        next_run_date: r.get(4)?,
        end_date: r.get(5)?,
        last_generated_date: r.get(6)?,
        is_active: r.get::<_, i64>(7)? != 0,
        last_error: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

fn query_recurring(conn: &Connection, id: &str) -> Result<RecurringInvoiceDto, AppError> {
    let sql = format!("{RECURRING_SELECT} WHERE id = ?1");
    conn.query_row(&sql, [id], map_recurring)
        .optional()
        .map_err(|_| AppError::internal("recurring_get"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Recurring invoice not found.".into(),
            fields: None,
        })
}

pub fn list_recurring_invoices(db: &Database) -> Result<Vec<RecurringInvoiceDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let sql = format!("{RECURRING_SELECT} ORDER BY next_run_date ASC, name COLLATE NOCASE");
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("recurring_list_prepare"))?;
    let rows = stmt
        .query_map([], map_recurring)
        .map_err(|_| AppError::internal("recurring_list_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("recurring_list_collect"))?;
    Ok(rows)
}

/// Builds the template JSON from an existing invoice (party, warehouse, lines,
/// terms). Only the fields needed to recreate a draft invoice are kept.
fn template_from_invoice(conn: &Connection, invoice_id: &str) -> Result<String, AppError> {
    let dto = crate::services::sales::get_invoice_for_template(conn, invoice_id)?;
    if !matches!(
        dto.doc_type.as_str(),
        "sales_invoice" | "credit_note" | "debit_note" | "proforma_invoice"
    ) {
        return Err(field_err(
            "source_invoice_id",
            "Choose a sales invoice to copy as the recurring template.",
        ));
    }
    if dto.lines.is_empty() {
        return Err(field_err(
            "source_invoice_id",
            "The source invoice has no lines.",
        ));
    }
    let lines: Vec<serde_json::Value> = dto
        .lines
        .iter()
        .map(|l| {
            serde_json::json!({
                "item_id": l.item_id,
                "quantity": l.quantity,
                "unit_code": l.unit_code_snapshot,
                "unit_price": l.unit_price,
                "discount_kind": l.discount_kind,
                "discount_value": l.discount_value,
                "discount_amount": l.discount_amount,
                "tax_inclusive": l.tax_inclusive,
                "treatment": l.treatment,
            })
        })
        .collect();
    let template = serde_json::json!({
        "party_id": dto.party_id,
        "buyer_type": dto.buyer_type,
        "supply_type": dto.supply_type,
        "place_of_supply_state_code": dto.place_of_supply_state_code,
        "warehouse_id": dto.warehouse_id,
        "payment_mode": dto.payment_mode,
        "salesman_id": dto.salesman_id,
        "cost_centre_id": dto.cost_centre_id,
        "notes": dto.notes,
        "lines": lines,
    });
    serde_json::to_string(&template).map_err(|_| AppError::internal("recurring_template"))
}

pub fn create_recurring_invoice(
    db: &Database,
    input: CreateRecurringInvoiceInput,
) -> Result<RecurringInvoiceDto, AppError> {
    let name = input.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(field_err("name", "Enter a name (1–120 characters)."));
    }
    let frequency = input.frequency.trim().to_ascii_lowercase();
    if !matches!(
        frequency.as_str(),
        "daily" | "weekly" | "monthly" | "quarterly" | "yearly"
    ) {
        return Err(field_err("frequency", "Choose a supported frequency."));
    }
    let interval = input.interval_count.unwrap_or(1).clamp(1, 365);
    let next_run = NaiveDate::parse_from_str(input.next_run_date.trim(), "%Y-%m-%d")
        .map_err(|_| field_err("next_run_date", "Use YYYY-MM-DD format."))?;
    let end_date = match opt_trimmed(input.end_date.clone()) {
        Some(raw) => {
            let d = NaiveDate::parse_from_str(&raw, "%Y-%m-%d")
                .map_err(|_| field_err("end_date", "Use YYYY-MM-DD format."))?;
            if d < next_run {
                return Err(field_err(
                    "end_date",
                    "The end date must be on or after the next run date.",
                ));
            }
            Some(d.format("%Y-%m-%d").to_string())
        }
        None => None,
    };
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let template_json = template_from_invoice(&conn, input.source_invoice_id.trim())?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("recurring_create_tx"))?;
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO recurring_invoices (
            id, name, template_json, frequency, interval_count, next_run_date, end_date,
            is_active, device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9, ?9)",
        params![
            id,
            name,
            template_json,
            frequency,
            i64::from(interval),
            next_run.format("%Y-%m-%d").to_string(),
            end_date,
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("recurring_insert"))?;
    record_audit(
        &tx,
        "recurring_invoices",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "name": name, "frequency": frequency, "next_run_date": input.next_run_date.trim() }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("recurring_create_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("recurring_create_commit"))?;
    query_recurring(&conn, &id)
}

pub fn set_recurring_invoice_active(
    db: &Database,
    id: String,
    is_active: bool,
) -> Result<RecurringInvoiceDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("recurring_active_tx"))?;
    let before = query_recurring(&tx, &id)?;
    tx.execute(
        "UPDATE recurring_invoices SET is_active = ?1, updated_at = ?2 WHERE id = ?3",
        params![i64::from(is_active), now, id],
    )
    .map_err(|_| AppError::internal("recurring_active_update"))?;
    record_audit(
        &tx,
        "recurring_invoices",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "is_active": before.is_active }).to_string()),
        Some(&serde_json::json!({ "is_active": is_active }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("recurring_active_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("recurring_active_commit"))?;
    query_recurring(&conn, &id)
}

fn add_frequency(date: NaiveDate, frequency: &str, interval: u32) -> Option<NaiveDate> {
    let n = interval.max(1);
    match frequency {
        "daily" => date.checked_add_days(chrono::Days::new(u64::from(n))),
        "weekly" => date.checked_add_days(chrono::Days::new(u64::from(n) * 7)),
        "monthly" => date.checked_add_months(Months::new(n)),
        "quarterly" => date.checked_add_months(Months::new(n * 3)),
        "yearly" => date.checked_add_months(Months::new(n * 12)),
        _ => None,
    }
}

fn financial_year_for(conn: &Connection, date: &str) -> Result<Option<String>, AppError> {
    conn.query_row(
        "SELECT id FROM financial_years WHERE ?1 BETWEEN start_date AND end_date
         ORDER BY is_active DESC LIMIT 1",
        [date],
        |r| r.get(0),
    )
    .optional()
    .map_err(|_| AppError::internal("recurring_fy"))
}

fn build_input(
    template: &serde_json::Value,
    date: &str,
    fy_id: &str,
    idempotency_key: &str,
) -> Result<SalesInvoiceInput, AppError> {
    use crate::services::gst_preview::PreviewDiscount;
    let lines = template["lines"]
        .as_array()
        .ok_or_else(|| AppError::internal("recurring_template_lines"))?;
    let mut out_lines = Vec::with_capacity(lines.len());
    for line in lines {
        let discount = match line["discount_kind"].as_str().unwrap_or("none") {
            "percent_bps" => {
                PreviewDiscount::PercentBps(line["discount_value"].as_u64().unwrap_or(0) as u32)
            }
            "amount_paise" => {
                // discount_amount is a rupee string; parse it into paise cleanly.
                let amt = line["discount_amount"].as_str().unwrap_or("0.00");
                PreviewDiscount::Amount(amt.to_owned())
            }
            _ => PreviewDiscount::None,
        };
        out_lines.push(sales::SalesInvoiceLineInput {
            item_id: line["item_id"]
                .as_str()
                .ok_or_else(|| AppError::internal("recurring_template_item"))?
                .to_owned(),
            quantity: line["quantity"].as_str().unwrap_or("1").to_owned(),
            unit_code: line["unit_code"].as_str().map(str::to_owned),
            unit_price: line["unit_price"].as_str().map(str::to_owned),
            discount,
            tax_inclusive: line["tax_inclusive"].as_bool(),
            treatment: line["treatment"].as_str().map(str::to_owned),
            is_optional: None,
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
    Ok(SalesInvoiceInput {
        doc_type: "sales_invoice".into(),
        linked_invoice_id: None,
        note_reason: None,
        series_id: None,
        doc_date: date.to_owned(),
        due_date: None,
        financial_year_id: fy_id.to_owned(),
        warehouse_id: template["warehouse_id"].as_str().map(str::to_owned),
        party_id: template["party_id"]
            .as_str()
            .ok_or_else(|| AppError::internal("recurring_template_party"))?
            .to_owned(),
        buyer_type: template["buyer_type"].as_str().map(str::to_owned),
        supply_type: template["supply_type"].as_str().map(str::to_owned),
        place_of_supply_state_code: template["place_of_supply_state_code"]
            .as_str()
            .map(str::to_owned),
        place_of_supply_reason: None,
        customer_po_no: None,
        customer_po_date: None,
        challan_ref: None,
        payment_mode: template["payment_mode"].as_str().map(str::to_owned),
        declaration_text: None,
        jurisdiction_text: None,
        cheque_note: None,
        received_now: None,
        transport: None,
        is_reverse_charge: false,
        round_off_enabled: true,
        notes: template["notes"].as_str().map(str::to_owned),
        idempotency_key: Some(idempotency_key.to_owned()),
        client_expected_grand_total: None,
        salesman_id: template["salesman_id"].as_str().map(str::to_owned),
        cost_centre_id: template["cost_centre_id"].as_str().map(str::to_owned),
        lines: out_lines,
    })
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct RecurringRunResultDto {
    pub generated_count: u32,
    pub invoice_ids: Vec<String>,
    pub errors: Vec<String>,
}

/// Creates **draft** sales invoices for every active schedule whose
/// `next_run_date <= today`, catching up missed periods (bounded to 31 runs
/// per schedule per call). Idempotent: a schedule/date pair produces at most
/// one draft, enforced both by the run table and the invoice idempotency key.
/// Nothing is issued, posted to journals or moved in stock.
pub fn generate_due_recurring_invoices(
    db: &Database,
    today: &str,
) -> Result<RecurringRunResultDto, AppError> {
    let today_date = NaiveDate::parse_from_str(today.trim(), "%Y-%m-%d")
        .map_err(|_| field_err("today", "Use YYYY-MM-DD format."))?;
    let today_norm = today_date.format("%Y-%m-%d").to_string();
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("recurring_run_tx"))?;
    let schedules: Vec<RecurringInvoiceDto> = {
        let mut stmt = tx
            .prepare(
                "SELECT id, name, frequency, interval_count, next_run_date, end_date,
                        last_generated_date, is_active, last_error, created_at, updated_at
                 FROM recurring_invoices
                 WHERE is_active = 1 AND next_run_date <= ?1
                 ORDER BY next_run_date ASC, id ASC",
            )
            .map_err(|_| AppError::internal("recurring_due_prepare"))?;
        stmt.query_map([&today_norm], map_recurring)
            .map_err(|_| AppError::internal("recurring_due_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("recurring_due_collect"))?
    };

    let mut generated_ids: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for schedule in schedules {
        let template: serde_json::Value = match serde_json::from_str(
            &tx.query_row(
                "SELECT template_json FROM recurring_invoices WHERE id = ?1",
                [&schedule.id],
                |r| r.get::<_, String>(0),
            )
            .map_err(|_| AppError::internal("recurring_template_read"))?,
        ) {
            Ok(v) => v,
            Err(_) => {
                errors.push(format!("{}: template is invalid.", schedule.name));
                continue;
            }
        };
        let mut next = match NaiveDate::parse_from_str(&schedule.next_run_date, "%Y-%m-%d") {
            Ok(d) => d,
            Err(_) => continue,
        };
        let end = schedule
            .end_date
            .as_deref()
            .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
        let mut runs = 0;
        let mut last_error: Option<String> = None;
        while next <= today_date && runs < 31 {
            if end.is_some_and(|e| next > e) {
                break;
            }
            let run_date = next.format("%Y-%m-%d").to_string();
            let already: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM recurring_invoice_runs WHERE template_id = ?1 AND run_date = ?2)",
                    params![schedule.id, run_date],
                    |r| r.get(0),
                )
                .map_err(|_| AppError::internal("recurring_run_exists"))?;
            if !already {
                let fy_id = financial_year_for(&tx, &run_date)?;
                match fy_id {
                    None => {
                        errors.push(format!(
                            "{}: no financial year covers {run_date}.",
                            schedule.name
                        ));
                        // Stop this schedule until a financial year exists.
                        break;
                    }
                    Some(fy_id) => {
                        let idem = format!("recurring:{}:{run_date}", schedule.id);
                        match build_input(&template, &run_date, &fy_id, &idem) {
                            Ok(input) => match sales::create_sales_draft_tx(&tx, input) {
                                Ok(draft) => {
                                    tx.execute(
                                            "INSERT INTO recurring_invoice_runs (id, template_id, run_date, invoice_id, created_at)
                                             VALUES (?1, ?2, ?3, ?4, ?5)",
                                            params![
                                                uuid::Uuid::now_v7().to_string(),
                                                schedule.id,
                                                run_date,
                                                draft.id,
                                                now,
                                            ],
                                        )
                                        .map_err(|_| AppError::internal("recurring_run_insert"))?;
                                    generated_ids.push(draft.id);
                                }
                                Err(err) => {
                                    last_error = Some(format!("{}: {}", run_date, err.message));
                                    errors.push(format!("{}: {}", schedule.name, err.message));
                                }
                            },
                            Err(err) => {
                                last_error = Some(err.message.clone());
                                errors.push(format!("{}: {}", schedule.name, err.message));
                            }
                        }
                    }
                }
            }
            match add_frequency(next, &schedule.frequency, schedule.interval_count) {
                Some(n) if n > next => next = n,
                _ => break,
            }
            runs += 1;
        }
        let last_generated = tx
            .query_row(
                "SELECT MAX(run_date) FROM recurring_invoice_runs WHERE template_id = ?1",
                [&schedule.id],
                |r| r.get::<_, Option<String>>(0),
            )
            .map_err(|_| AppError::internal("recurring_last_run"))?;
        let exhausted = end.is_some_and(|e| next > e);
        tx.execute(
            "UPDATE recurring_invoices
             SET next_run_date = ?1, last_generated_date = ?2, last_error = ?3,
                 is_active = CASE WHEN ?4 THEN 0 ELSE is_active END,
                 updated_at = ?5
             WHERE id = ?6",
            params![
                next.format("%Y-%m-%d").to_string(),
                last_generated,
                last_error,
                i64::from(exhausted),
                now,
                schedule.id,
            ],
        )
        .map_err(|_| AppError::internal("recurring_advance"))?;
    }
    if !generated_ids.is_empty() {
        record_audit(
            &tx,
            "recurring_invoices",
            "run",
            "create",
            Some(&dev_id),
            None,
            Some(
                &serde_json::json!({
                    "today": today_norm,
                    "generated_count": generated_ids.len(),
                })
                .to_string(),
            ),
            &dev_id,
        )
        .map_err(|_| AppError::internal("recurring_run_audit"))?;
    }
    tx.commit()
        .map_err(|_| AppError::internal("recurring_run_commit"))?;
    Ok(RecurringRunResultDto {
        generated_count: u32::try_from(generated_ids.len()).unwrap_or(0),
        invoice_ids: generated_ids,
        errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequency_advance_is_exact() {
        let d = NaiveDate::from_ymd_opt(2026, 1, 31).unwrap();
        assert_eq!(
            add_frequency(d, "daily", 2),
            NaiveDate::from_ymd_opt(2026, 2, 2)
        );
        assert_eq!(
            add_frequency(d, "weekly", 1),
            NaiveDate::from_ymd_opt(2026, 2, 7)
        );
        assert_eq!(
            add_frequency(d, "monthly", 1),
            NaiveDate::from_ymd_opt(2026, 2, 28)
        );
        assert_eq!(
            add_frequency(d, "quarterly", 1),
            NaiveDate::from_ymd_opt(2026, 4, 30)
        );
        assert_eq!(
            add_frequency(d, "yearly", 1),
            NaiveDate::from_ymd_opt(2027, 1, 31)
        );
    }
}
