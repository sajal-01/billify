// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B14 ORD-01..03: sales order pending-fulfilment report, salesman/broker
//! master with a commission report (report only, no automatic posting) and
//! cost centre / project tags.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};
use billing_core::money_string;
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

// ---------------------------------------------------------------------------
// Salesmen / brokers
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct SalesmanDto {
    pub id: String,
    pub name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub commission_rate_bps: u32,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SalesmanInput {
    pub name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    /// Commission rate in basis points (e.g. 500 = 5%).
    pub commission_rate_bps: u32,
}

fn validate_salesman(input: &SalesmanInput) -> Result<(), AppError> {
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(field_err("name", "Enter a name (1–120 characters)."));
    }
    if input.commission_rate_bps > 10_000 {
        return Err(field_err(
            "commission_rate_bps",
            "Commission rate must be between 0% and 100%.",
        ));
    }
    Ok(())
}

const SALESMAN_SELECT: &str = "SELECT id, name, phone, email, commission_rate_bps, is_active, created_at, updated_at FROM salesmen";

fn map_salesman(r: &rusqlite::Row<'_>) -> rusqlite::Result<SalesmanDto> {
    Ok(SalesmanDto {
        id: r.get(0)?,
        name: r.get(1)?,
        phone: r.get(2)?,
        email: r.get(3)?,
        commission_rate_bps: u32::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
        is_active: r.get::<_, i64>(5)? != 0,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

pub fn list_salesmen(db: &Database, active_only: bool) -> Result<Vec<SalesmanDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let sql = format!(
        "{SALESMAN_SELECT} {} ORDER BY name COLLATE NOCASE, id",
        if active_only {
            "WHERE is_active = 1"
        } else {
            ""
        }
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("salesmen_list_prepare"))?;
    let rows = stmt
        .query_map([], map_salesman)
        .map_err(|_| AppError::internal("salesmen_list_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("salesmen_list_collect"))?;
    Ok(rows)
}

fn query_salesman(conn: &Connection, id: &str) -> Result<SalesmanDto, AppError> {
    let sql = format!("{SALESMAN_SELECT} WHERE id = ?1");
    conn.query_row(&sql, [id], map_salesman)
        .optional()
        .map_err(|_| AppError::internal("salesman_get"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Salesman not found.".into(),
            fields: None,
        })
}

pub fn create_salesman(db: &Database, input: SalesmanInput) -> Result<SalesmanDto, AppError> {
    validate_salesman(&input)?;
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("salesman_create_tx"))?;
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO salesmen (id, name, phone, email, commission_rate_bps, is_active, device_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7, ?7)",
        params![
            id,
            input.name.trim(),
            opt_trimmed(input.phone),
            opt_trimmed(input.email),
            i64::from(input.commission_rate_bps),
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("salesman_insert"))?;
    record_audit(
        &tx,
        "salesmen",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "name": input.name.trim(),
                "commission_rate_bps": input.commission_rate_bps,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("salesman_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("salesman_commit"))?;
    query_salesman(&conn, &id)
}

pub fn update_salesman(
    db: &Database,
    id: String,
    input: SalesmanInput,
) -> Result<SalesmanDto, AppError> {
    validate_salesman(&input)?;
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("salesman_update_tx"))?;
    let before = query_salesman(&tx, &id)?;
    tx.execute(
        "UPDATE salesmen SET name = ?1, phone = ?2, email = ?3, commission_rate_bps = ?4, updated_at = ?5
         WHERE id = ?6",
        params![
            input.name.trim(),
            opt_trimmed(input.phone),
            opt_trimmed(input.email),
            i64::from(input.commission_rate_bps),
            now,
            id,
        ],
    )
    .map_err(|_| AppError::internal("salesman_update"))?;
    record_audit(
        &tx,
        "salesmen",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "name": before.name, "commission_rate_bps": before.commission_rate_bps }).to_string()),
        Some(&serde_json::json!({ "name": input.name.trim(), "commission_rate_bps": input.commission_rate_bps }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("salesman_update_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("salesman_update_commit"))?;
    query_salesman(&conn, &id)
}

pub fn set_salesman_active(
    db: &Database,
    id: String,
    is_active: bool,
) -> Result<SalesmanDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("salesman_active_tx"))?;
    let before = query_salesman(&tx, &id)?;
    tx.execute(
        "UPDATE salesmen SET is_active = ?1, updated_at = ?2 WHERE id = ?3",
        params![i64::from(is_active), now, id],
    )
    .map_err(|_| AppError::internal("salesman_active_update"))?;
    record_audit(
        &tx,
        "salesmen",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "is_active": before.is_active }).to_string()),
        Some(&serde_json::json!({ "is_active": is_active }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("salesman_active_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("salesman_active_commit"))?;
    query_salesman(&conn, &id)
}

// ---------------------------------------------------------------------------
// Cost centres
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct CostCentreDto {
    pub id: String,
    pub name: String,
    pub code: Option<String>,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CostCentreInput {
    pub name: String,
    pub code: Option<String>,
    /// Optional link to an existing construction project (P06).
    pub project_id: Option<String>,
}

const COST_CENTRE_SELECT: &str =
    "SELECT c.id, c.name, c.code, c.project_id, p.name, c.is_active, c.created_at, c.updated_at
     FROM cost_centres c LEFT JOIN projects p ON p.id = c.project_id";

fn map_cost_centre(r: &rusqlite::Row<'_>) -> rusqlite::Result<CostCentreDto> {
    Ok(CostCentreDto {
        id: r.get(0)?,
        name: r.get(1)?,
        code: r.get(2)?,
        project_id: r.get(3)?,
        project_name: r.get(4)?,
        is_active: r.get::<_, i64>(5)? != 0,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

pub fn list_cost_centres(db: &Database, active_only: bool) -> Result<Vec<CostCentreDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let sql = format!(
        "{COST_CENTRE_SELECT} {} ORDER BY c.name COLLATE NOCASE, c.id",
        if active_only {
            "WHERE c.is_active = 1"
        } else {
            ""
        }
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("cc_list_prepare"))?;
    let rows = stmt
        .query_map([], map_cost_centre)
        .map_err(|_| AppError::internal("cc_list_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("cc_list_collect"))?;
    Ok(rows)
}

fn query_cost_centre(conn: &Connection, id: &str) -> Result<CostCentreDto, AppError> {
    let sql = format!("{COST_CENTRE_SELECT} WHERE c.id = ?1");
    conn.query_row(&sql, [id], map_cost_centre)
        .optional()
        .map_err(|_| AppError::internal("cc_get"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Cost centre not found.".into(),
            fields: None,
        })
}

pub fn create_cost_centre(
    db: &Database,
    input: CostCentreInput,
) -> Result<CostCentreDto, AppError> {
    let name = input.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(field_err("name", "Enter a name (1–120 characters)."));
    }
    let project_id = opt_trimmed(input.project_id);
    let code = opt_trimmed(input.code);
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("cc_create_tx"))?;
    if let Some(ref pid) = project_id {
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM projects WHERE id = ?1)",
                [pid],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("cc_project_check"))?;
        if !exists {
            return Err(field_err("project_id", "Select an existing project."));
        }
    }
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO cost_centres (id, name, code, project_id, is_active, device_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?6)",
        params![id, name, code, project_id, dev_id, now],
    )
    .map_err(|_| AppError::internal("cc_insert"))?;
    record_audit(
        &tx,
        "cost_centres",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "name": name, "project_id": project_id }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("cc_audit"))?;
    tx.commit().map_err(|_| AppError::internal("cc_commit"))?;
    query_cost_centre(&conn, &id)
}

pub fn set_cost_centre_active(
    db: &Database,
    id: String,
    is_active: bool,
) -> Result<CostCentreDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("cc_active_tx"))?;
    let before = query_cost_centre(&tx, &id)?;
    tx.execute(
        "UPDATE cost_centres SET is_active = ?1, updated_at = ?2 WHERE id = ?3",
        params![i64::from(is_active), now, id],
    )
    .map_err(|_| AppError::internal("cc_active_update"))?;
    record_audit(
        &tx,
        "cost_centres",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "is_active": before.is_active }).to_string()),
        Some(&serde_json::json!({ "is_active": is_active }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("cc_active_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("cc_active_commit"))?;
    query_cost_centre(&conn, &id)
}

// ---------------------------------------------------------------------------
// Sales order pending fulfilment report (ORD-01)
// ---------------------------------------------------------------------------

type OrderHeaderRow = (
    String,
    Option<String>,
    String,
    String,
    String,
    String,
    String,
    i64,
);

#[derive(Debug, Clone, Serialize, Type)]
pub struct PendingOrderLineDto {
    pub line_no: u32,
    pub item_id: String,
    pub item_name: String,
    pub unit_code: String,
    pub ordered_qty: String,
    pub fulfilled_qty: String,
    pub pending_qty: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PendingOrderDto {
    pub id: String,
    pub doc_number: Option<String>,
    pub doc_date: String,
    pub party_id: String,
    pub party_name: String,
    pub status: String,
    pub workflow_status: String,
    pub grand_total: String,
    pub lines: Vec<PendingOrderLineDto>,
    pub has_pending: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PendingOrdersInput {
    pub financial_year_id: Option<String>,
    pub party_id: Option<String>,
}

fn qty_thousandths(raw: &str) -> i64 {
    let v = raw.trim();
    if v.is_empty() {
        return 0;
    }
    let (whole, frac) = v.split_once('.').unwrap_or((v, ""));
    let whole: i64 = whole.parse().unwrap_or(0);
    let frac: i64 = if frac.is_empty() {
        0
    } else {
        format!("{frac:0<3}")
            .chars()
            .take(3)
            .collect::<String>()
            .parse()
            .unwrap_or(0)
    };
    whole * 1000 + frac
}

fn qty_string(thousandths: i64) -> String {
    let whole = thousandths / 1000;
    let frac = thousandths % 1000;
    if frac == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{}", format!("{frac:03}").trim_end_matches('0'))
    }
}

fn converted_qty(conn: &Connection, source_line_id: &str) -> Result<i64, AppError> {
    let mut stmt = conn
        .prepare("SELECT converted_qty FROM document_line_links WHERE source_line_id = ?1")
        .map_err(|_| AppError::internal("pending_converted_prepare"))?;
    let rows = stmt
        .query_map([source_line_id], |r| r.get::<_, String>(0))
        .map_err(|_| AppError::internal("pending_converted_map"))?;
    let mut total = 0i64;
    for row in rows {
        total += qty_thousandths(&row.map_err(|_| AppError::internal("pending_converted_row"))?);
    }
    Ok(total)
}

pub fn list_pending_sales_orders(
    db: &Database,
    input: PendingOrdersInput,
) -> Result<Vec<PendingOrderDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let fy = opt_trimmed(input.financial_year_id);
    let party = opt_trimmed(input.party_id);
    let mut stmt = conn
        .prepare(
            "SELECT id, doc_number, doc_date, party_id, party_name_snapshot, status,
                    workflow_status, grand_total_paise
             FROM sales_invoices
             WHERE doc_type = 'sales_order' AND status = 'issued'
               AND workflow_status IN ('issued', 'partially_fulfilled')
               AND (?1 IS NULL OR financial_year_id = ?1)
               AND (?2 IS NULL OR party_id = ?2)
             ORDER BY doc_date ASC, doc_number ASC",
        )
        .map_err(|_| AppError::internal("pending_orders_prepare"))?;
    let headers: Vec<OrderHeaderRow> = stmt
        .query_map(params![fy, party], |r| {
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
        .map_err(|_| AppError::internal("pending_orders_map"))?
        .collect::<Result<_, _>>()
        .map_err(|_| AppError::internal("pending_orders_collect"))?;
    let mut out = Vec::with_capacity(headers.len());
    for (id, doc_number, doc_date, party_id, party_name, status, workflow_status, grand_total) in
        headers
    {
        let mut line_stmt = conn
            .prepare(
                "SELECT line_no, id, item_id, item_name_snapshot, unit_code_snapshot, quantity_str
                 FROM sales_invoice_lines WHERE invoice_id = ?1 AND is_optional = 0
                 ORDER BY line_no",
            )
            .map_err(|_| AppError::internal("pending_lines_prepare"))?;
        let line_rows: Vec<(i64, String, String, String, String, String)> = line_stmt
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
            .map_err(|_| AppError::internal("pending_lines_map"))?
            .collect::<Result<_, _>>()
            .map_err(|_| AppError::internal("pending_lines_collect"))?;
        let mut lines = Vec::with_capacity(line_rows.len());
        let mut has_pending = false;
        for (line_no, line_id, item_id, item_name, unit_code, qty) in line_rows {
            let ordered = qty_thousandths(&qty);
            let fulfilled = converted_qty(&conn, &line_id)?;
            let pending = (ordered - fulfilled).max(0);
            if pending > 0 {
                has_pending = true;
            }
            lines.push(PendingOrderLineDto {
                line_no: u32::try_from(line_no).unwrap_or(1),
                item_id,
                item_name,
                unit_code,
                ordered_qty: qty_string(ordered),
                fulfilled_qty: qty_string(fulfilled),
                pending_qty: qty_string(pending),
            });
        }
        out.push(PendingOrderDto {
            id,
            doc_number,
            doc_date,
            party_id,
            party_name,
            status,
            workflow_status,
            grand_total: money_string(grand_total),
            lines,
            has_pending,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Salesman commission report (ORD-02) — report only, never posts
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct SalesmanCommissionRowDto {
    pub salesman_id: String,
    pub salesman_name: String,
    pub commission_rate_bps: u32,
    pub document_count: u32,
    pub taxable_value: String,
    pub commission: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SalesmanCommissionReportDto {
    pub from: String,
    pub to: String,
    pub rows: Vec<SalesmanCommissionRowDto>,
    pub total_taxable: String,
    pub total_commission: String,
    pub note: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CommissionReportInput {
    pub financial_year_id: Option<String>,
    pub date_from: String,
    pub date_to: String,
    pub salesman_id: Option<String>,
}

fn round_half_up_taxable(taxable: i64, rate_bps: u32) -> i64 {
    // commission = round_half_up(taxable * rate_bps / 10000) in integer paise.
    let product = i128::from(taxable) * i128::from(rate_bps);
    let rounded = if product >= 0 {
        (product + 5000) / 10000
    } else {
        (product - 5000) / 10000
    };
    i64::try_from(rounded).unwrap_or(0)
}

pub fn get_salesman_commission_report(
    db: &Database,
    input: CommissionReportInput,
) -> Result<SalesmanCommissionReportDto, AppError> {
    if chrono::NaiveDate::parse_from_str(input.date_from.trim(), "%Y-%m-%d").is_err()
        || chrono::NaiveDate::parse_from_str(input.date_to.trim(), "%Y-%m-%d").is_err()
    {
        return Err(field_err(
            "date_from",
            "Use YYYY-MM-DD dates for the report.",
        ));
    }
    if input.date_from.trim() > input.date_to.trim() {
        return Err(field_err(
            "date_to",
            "The end date must be on or after the start date.",
        ));
    }
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let fy = opt_trimmed(input.financial_year_id);
    let salesperson = opt_trimmed(input.salesman_id);
    let mut stmt = conn
        .prepare(
            "SELECT sm.id, sm.name, sm.commission_rate_bps,
                    COUNT(*),
                    COALESCE(SUM(CASE WHEN d.doc_type = 'credit_note'
                                      THEN -d.total_taxable_paise ELSE d.total_taxable_paise END), 0)
             FROM sales_invoices d
             JOIN salesmen sm ON sm.id = d.salesman_id
             WHERE d.status = 'issued'
               AND d.doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
               AND d.doc_date BETWEEN ?1 AND ?2
               AND (?3 IS NULL OR d.financial_year_id = ?3)
               AND (?4 IS NULL OR d.salesman_id = ?4)
             GROUP BY sm.id, sm.name, sm.commission_rate_bps
             ORDER BY sm.name COLLATE NOCASE, sm.id",
        )
        .map_err(|_| AppError::internal("commission_prepare"))?;
    let rows: Vec<(String, String, i64, i64, i64)> = stmt
        .query_map(
            params![
                input.date_from.trim(),
                input.date_to.trim(),
                fy,
                salesperson
            ],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(|_| AppError::internal("commission_map"))?
        .collect::<Result<_, _>>()
        .map_err(|_| AppError::internal("commission_collect"))?;
    let mut out_rows = Vec::with_capacity(rows.len());
    let mut total_taxable = 0i64;
    let mut total_commission = 0i64;
    for (id, name, rate, count, taxable) in rows {
        let rate = u32::try_from(rate).unwrap_or(0);
        let commission = round_half_up_taxable(taxable, rate);
        total_taxable += taxable;
        total_commission += commission;
        out_rows.push(SalesmanCommissionRowDto {
            salesman_id: id,
            salesman_name: name,
            commission_rate_bps: rate,
            document_count: u32::try_from(count).unwrap_or(0),
            taxable_value: money_string(taxable),
            commission: money_string(commission),
        });
    }
    Ok(SalesmanCommissionReportDto {
        from: input.date_from.trim().to_owned(),
        to: input.date_to.trim().to_owned(),
        rows: out_rows,
        total_taxable: money_string(total_taxable),
        total_commission: money_string(total_commission),
        note: "Commission is a report only and is not posted to the books automatically.".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commission_rounds_half_up_in_paise() {
        assert_eq!(round_half_up_taxable(10_000, 500), 500);
        assert_eq!(round_half_up_taxable(1, 5000), 1);
        assert_eq!(round_half_up_taxable(1, 4999), 0);
        assert_eq!(round_half_up_taxable(-10_000, 500), -500);
        assert_eq!(qty_string(qty_thousandths("12.5")), "12.5");
        assert_eq!(qty_thousandths("0.125"), 125);
    }
}
