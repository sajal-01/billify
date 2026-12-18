// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B15: Profitability by bill, party, item and godown (using the cost recorded
//! at sale time on `stock_movements.unit_cost_paise` for each issued line),
//! top/slow sellers, cash-versus-credit sales, payment-mode summary, MSME
//! payables ageing (flagged "Confirm with CA") and CSV/XLSX exports.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit, xlsx_writer::XlsxSheet},
};
use billing_core::{
    money_string,
    stock::{parse_quantity_thousandths, quantity_string},
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{BTreeMap, HashMap};

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = BTreeMap::new();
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

fn round_half_up_ratio(numerator: i128, denominator: i128) -> i64 {
    if denominator == 0 {
        return 0;
    }
    let negative = (numerator < 0) != (denominator < 0);
    let n = numerator.unsigned_abs();
    let d = denominator.unsigned_abs();
    let rounded = (n + d / 2) / d;
    let value = i64::try_from(rounded).unwrap_or(i64::MAX);
    if negative { -value } else { value }
}

struct ResolvedPeriod {
    fy: Option<String>,
    from: String,
    to: String,
}

fn resolve_period(
    conn: &Connection,
    fy: Option<&str>,
    date_from: Option<&str>,
    date_to: Option<&str>,
    default_to_today: bool,
) -> Result<ResolvedPeriod, AppError> {
    let validate = |value: &str, field: &str| -> Result<(), AppError> {
        chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
            .map(|_| ())
            .map_err(|_| field_err(field, "Use a YYYY-MM-DD date."))
    };
    if let Some(v) = date_from {
        validate(v, "date_from")?;
    }
    if let Some(v) = date_to {
        validate(v, "date_to")?;
    }
    if let (Some(a), Some(b)) = (date_from, date_to)
        && a > b
    {
        return Err(field_err(
            "date_to",
            "The end date must be on or after the start date.",
        ));
    }
    let (fy_from, fy_to) = match fy {
        Some(id) => {
            let row: Option<(String, String)> = conn
                .query_row(
                    "SELECT start_date, end_date FROM financial_years WHERE id = ?1",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok();
            let Some((start, end)) = row else {
                return Err(field_err(
                    "financial_year_id",
                    "Choose an existing financial year.",
                ));
            };
            (start, end)
        }
        None => ("0001-01-01".to_owned(), "9999-12-31".to_owned()),
    };
    let today = chrono::Local::now()
        .date_naive()
        .format("%Y-%m-%d")
        .to_string();
    let from = date_from.map_or_else(|| fy_from.clone(), str::to_owned);
    let to = match date_to {
        Some(v) => v.to_owned(),
        None if default_to_today => today.min(fy_to.clone()),
        None => fy_to.clone(),
    };
    if from > to {
        return Err(field_err(
            "date_to",
            "The end date must be on or after the start date.",
        ));
    }
    Ok(ResolvedPeriod {
        fy: fy.map(str::to_owned),
        from,
        to,
    })
}

// ---------------------------------------------------------------------------
// Profitability (MIS-01)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ProfitabilityInput {
    pub financial_year_id: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    /// `bill` | `party` | `item` | `godown`
    pub group_by: String,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ProfitabilityRowDto {
    pub key: String,
    pub label: String,
    pub detail: String,
    pub document_count: u32,
    pub line_count: u32,
    pub costed_line_count: u32,
    pub cost_coverage_bps: u32,
    pub quantity: String,
    pub revenue: String,
    pub cost: String,
    pub gross_profit: String,
    pub margin_bps: i32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ProfitabilityReportDto {
    pub group_by: String,
    pub from: String,
    pub to: String,
    pub rows: Vec<ProfitabilityRowDto>,
    pub total_revenue: String,
    pub total_cost: String,
    pub total_gross_profit: String,
    pub total_margin_bps: i32,
    /// Signed taxable value of credit notes (returns reduce revenue).
    pub returns_revenue: String,
    /// Signed cost recorded for credit notes (returns reversal of COGS).
    pub returns_cost: String,
    pub revenue_register_total: String,
    pub revenue_difference: String,
    pub cogs_journal_total: String,
    pub cogs_difference: String,
    pub notes: Vec<String>,
}

struct ProfitLine {
    invoice_id: String,
    doc_type: String,
    doc_number: String,
    doc_date: String,
    party_id: String,
    party_name: String,
    warehouse_id: String,
    item_id: String,
    item_name: String,
    sku: String,
    quantity_thou: i64,
    revenue: i64,
    cost: i64,
    has_cost: bool,
}

struct ProfitAgg {
    key: String,
    label: String,
    detail: String,
    documents: std::collections::HashSet<String>,
    line_count: u32,
    costed_line_count: u32,
    quantity_thou: i64,
    revenue: i64,
    cost: i64,
}

pub fn get_profitability_report(
    db: &Database,
    input: ProfitabilityInput,
) -> Result<ProfitabilityReportDto, AppError> {
    let group_by = input.group_by.trim().to_lowercase();
    if !matches!(group_by.as_str(), "bill" | "party" | "item" | "godown") {
        return Err(field_err(
            "group_by",
            "Choose bill, party, item, or godown.",
        ));
    }
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let period = resolve_period(
        &conn,
        opt_trimmed(input.financial_year_id).as_deref(),
        opt_trimmed(input.date_from).as_deref(),
        opt_trimmed(input.date_to).as_deref(),
        false,
    )?;
    let mut warehouses: HashMap<String, String> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, name FROM warehouses")
            .map_err(|_| AppError::internal("profit_warehouses"))?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|_| AppError::internal("profit_warehouses_map"))?;
        for row in rows {
            let (id, name) = row.map_err(|_| AppError::internal("profit_warehouses_row"))?;
            warehouses.insert(id, name);
        }
    }
    let mut lines: BTreeMap<String, ProfitLine> = BTreeMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT i.id, i.doc_type, COALESCE(i.doc_number, ''), i.doc_date,
                        i.party_id, i.party_name_snapshot, COALESCE(i.warehouse_id, ''),
                        l.id, l.item_id, l.item_name_snapshot,
                        COALESCE(l.item_sku_snapshot, ''), l.quantity_str,
                        l.taxable_value_paise,
                        m.warehouse_id, m.quantity_thousandths, m.unit_cost_paise
                 FROM sales_invoices i
                 JOIN sales_invoice_lines l ON l.invoice_id = i.id AND l.is_optional = 0
                 LEFT JOIN stock_movements m INDEXED BY idx_stock_movements_source_line
                   ON m.source_line_id = l.id
                  AND m.source_doc_type = i.doc_type
                  AND m.source_doc_id = i.id
                 WHERE i.status = 'issued'
                   AND i.doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
                   AND i.doc_date BETWEEN ?1 AND ?2
                   AND (?3 IS NULL OR i.financial_year_id = ?3)
                 ORDER BY i.doc_date, COALESCE(i.doc_number, ''), i.id, l.line_no, m.rowid",
            )
            .map_err(|_| AppError::internal("profit_query_prepare"))?;
        type ProfitRow = (
            String, // invoice id
            String, // doc type
            String, // doc number
            String, // doc date
            String, // party id
            String, // party name
            String, // invoice warehouse id
            String, // line id
            String, // item id
            String, // item name
            String, // sku
            String, // quantity str
            i64,    // taxable paise
            Option<String>,
            Option<i64>,
            Option<i64>,
        );
        let rows: Vec<ProfitRow> = stmt
            .query_map(params![period.from, period.to, period.fy], |r| {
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
                    r.get(12)?,
                    r.get(13)?,
                    r.get(14)?,
                    r.get(15)?,
                ))
            })
            .map_err(|_| AppError::internal("profit_query_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("profit_query_collect"))?;
        for (
            invoice_id,
            doc_type,
            doc_number,
            doc_date,
            party_id,
            party_name,
            warehouse_id,
            line_id,
            item_id,
            item_name,
            sku,
            quantity_str,
            taxable,
            movement_wh,
            movement_qty,
            movement_cost,
        ) in rows
        {
            let sign: i64 = if doc_type == "credit_note" { -1 } else { 1 };
            let effective_wh = if warehouse_id.is_empty() {
                movement_wh.unwrap_or_default()
            } else {
                warehouse_id
            };
            let entry = lines.entry(line_id).or_insert_with(|| ProfitLine {
                invoice_id,
                doc_type,
                doc_number,
                doc_date,
                party_id,
                party_name,
                warehouse_id: effective_wh,
                item_id,
                item_name,
                sku,
                quantity_thou: 0,
                revenue: 0,
                cost: 0,
                has_cost: false,
            });
            let moved_qty = movement_qty.unwrap_or(0);
            let moved_cost = movement_cost.unwrap_or(0);
            if moved_qty > 0 && moved_cost >= 0 {
                // floor(quantity_thousandths * unit_cost_paise / 1000) in i128.
                let cost = (i128::from(moved_qty) * i128::from(moved_cost)) / 1000;
                let cost = i64::try_from(cost).unwrap_or(i64::MAX);
                entry.cost += sign * cost;
                entry.has_cost = true;
            }
            entry.revenue += sign * taxable;
            entry.quantity_thou += sign * parse_quantity_thousandths(&quantity_str).unwrap_or(0);
        }
    }

    let mut aggs: BTreeMap<String, ProfitAgg> = BTreeMap::new();
    for line in lines.values() {
        let (key, label, detail) = match group_by.as_str() {
            "bill" => (
                line.invoice_id.clone(),
                line.doc_number.clone(),
                format!("{} {}", line.doc_type.replace('_', " "), line.doc_date),
            ),
            "party" => (
                line.party_id.clone(),
                line.party_name.clone(),
                String::new(),
            ),
            "item" => (
                line.item_id.clone(),
                line.item_name.clone(),
                line.sku.clone(),
            ),
            _ => (
                line.warehouse_id.clone(),
                warehouses
                    .get(&line.warehouse_id)
                    .cloned()
                    .unwrap_or_else(|| "Unassigned godown".to_owned()),
                String::new(),
            ),
        };
        let entry = aggs.entry(key.clone()).or_insert_with(|| ProfitAgg {
            key,
            label,
            detail,
            documents: std::collections::HashSet::new(),
            line_count: 0,
            costed_line_count: 0,
            quantity_thou: 0,
            revenue: 0,
            cost: 0,
        });
        entry.documents.insert(line.invoice_id.clone());
        entry.line_count += 1;
        if line.has_cost {
            entry.costed_line_count += 1;
        }
        entry.quantity_thou += line.quantity_thou;
        entry.revenue += line.revenue;
        entry.cost += line.cost;
    }

    let mut total_revenue = 0i64;
    let mut total_cost = 0i64;
    let mut returns_revenue = 0i64;
    let mut returns_cost = 0i64;
    for line in lines.values() {
        total_revenue += line.revenue;
        total_cost += line.cost;
        if line.doc_type == "credit_note" {
            returns_revenue += line.revenue;
            returns_cost += line.cost;
        }
    }
    let total_gross_profit = total_revenue - total_cost;
    let total_margin_bps = round_half_up_ratio(
        i128::from(total_gross_profit) * 10_000,
        i128::from(total_revenue),
    );

    let mut rows: Vec<ProfitabilityRowDto> = aggs
        .into_values()
        .map(|agg| {
            let profit = agg.revenue - agg.cost;
            let margin_bps =
                round_half_up_ratio(i128::from(profit) * 10_000, i128::from(agg.revenue));
            let coverage_bps = if agg.line_count == 0 {
                0
            } else {
                i64::from(agg.costed_line_count) * 10_000 / i64::from(agg.line_count)
            };
            ProfitabilityRowDto {
                key: agg.key,
                label: agg.label,
                detail: agg.detail,
                document_count: u32::try_from(agg.documents.len()).unwrap_or(0),
                line_count: agg.line_count,
                costed_line_count: agg.costed_line_count,
                cost_coverage_bps: u32::try_from(coverage_bps).unwrap_or(0),
                quantity: quantity_string(agg.quantity_thou),
                revenue: money_string(agg.revenue),
                cost: money_string(agg.cost),
                gross_profit: money_string(profit),
                margin_bps: i32::try_from(margin_bps).unwrap_or(if margin_bps < 0 {
                    i32::MIN
                } else {
                    i32::MAX
                }),
            }
        })
        .collect();
    if group_by == "bill" {
        rows.sort_by(|a, b| (&a.detail, &a.label).cmp(&(&b.detail, &b.label)));
    } else {
        rows.sort_by(|a, b| {
            b.revenue
                .cmp(&a.revenue)
                .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
        });
    }
    if let Some(limit) = input.limit.filter(|n| *n > 0) {
        rows.truncate(limit as usize);
    }

    let revenue_register_total: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(CASE WHEN doc_type = 'credit_note'
                                      THEN -total_taxable_paise ELSE total_taxable_paise END), 0)
             FROM sales_invoices
             WHERE status = 'issued'
               AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
               AND doc_date BETWEEN ?1 AND ?2
               AND (?3 IS NULL OR financial_year_id = ?3)",
            params![period.from, period.to, period.fy],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("profit_register_total"))?;
    let cogs_journal_total: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(jl.debit_paise - jl.credit_paise), 0)
             FROM journal_lines jl JOIN journal_entries je ON je.id = jl.journal_entry_id
             WHERE jl.account_id = 'acct-5000'
               AND je.entry_date BETWEEN ?1 AND ?2
               AND je.source_doc_type IN ('sales_invoice', 'credit_note', 'debit_note',
                                          'sales_invoice_cancel', 'credit_note_cancel', 'debit_note_cancel')",
            params![period.from, period.to],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("profit_cogs_total"))?;

    Ok(ProfitabilityReportDto {
        group_by: group_by.clone(),
        from: period.from,
        to: period.to,
        rows,
        total_revenue: money_string(total_revenue),
        total_cost: money_string(total_cost),
        total_gross_profit: money_string(total_gross_profit),
        total_margin_bps: i32::try_from(total_margin_bps)
            .unwrap_or(if total_margin_bps < 0 { i32::MIN } else { i32::MAX }),
        returns_revenue: money_string(returns_revenue),
        returns_cost: money_string(returns_cost),
        revenue_register_total: money_string(revenue_register_total),
        revenue_difference: money_string(total_revenue - revenue_register_total),
        cogs_journal_total: money_string(cogs_journal_total),
        cogs_difference: money_string(total_cost - cogs_journal_total),
        notes: vec![
            "Revenue is the signed taxable value of issued sales invoices, credit notes and debit notes; quotations, proformas, challans and orders are excluded.".into(),
            "Cost uses the cost recorded at sale time on each issued line's stock movement (unit_cost_paise at issue); service and non-stock lines have no cost snapshot and are counted in cost coverage only.".into(),
            "Credit notes are costed at the weighted-average cost recorded when the stock returned (which matches the COGS reversal posted to the journal); the cost total equals the COGS ledger movement for the period.".into(),
        ],
    })
}

// ---------------------------------------------------------------------------
// Top and slow sellers (MIS-02)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Type)]
pub struct TopSlowInput {
    pub financial_year_id: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub window_days: Option<u32>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SellerRowDto {
    pub item_id: String,
    pub item_name: String,
    pub sku: Option<String>,
    pub quantity: String,
    pub revenue: String,
    pub stock_quantity: String,
    pub stock_value: String,
    pub last_sold_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct TopSlowSellersDto {
    pub from: String,
    pub to: String,
    pub window_from: String,
    pub window_to: String,
    pub top_sellers: Vec<SellerRowDto>,
    pub slow_sellers: Vec<SellerRowDto>,
    pub notes: Vec<String>,
}

pub fn get_top_slow_sellers(
    db: &Database,
    input: TopSlowInput,
) -> Result<TopSlowSellersDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let period = resolve_period(
        &conn,
        opt_trimmed(input.financial_year_id).as_deref(),
        opt_trimmed(input.date_from).as_deref(),
        opt_trimmed(input.date_to).as_deref(),
        true,
    )?;
    let period_from = period.from.clone();
    let period_to = period.to.clone();
    let window_days = input.window_days.unwrap_or(90).clamp(1, 3650);
    let to_date = chrono::NaiveDate::parse_from_str(&period_to, "%Y-%m-%d")
        .map_err(|_| field_err("date_to", "Use a YYYY-MM-DD date."))?;
    let window_from = (to_date - chrono::Duration::days(i64::from(window_days) - 1))
        .format("%Y-%m-%d")
        .to_string();
    let limit = input.limit.unwrap_or(10).clamp(1, 200) as usize;

    let mut items: HashMap<String, (String, String, Option<String>)> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT id, name, unit_code, sku FROM items")
            .map_err(|_| AppError::internal("sellers_items"))?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            })
            .map_err(|_| AppError::internal("sellers_items_map"))?;
        for row in rows {
            let (id, name, _unit, sku) =
                row.map_err(|_| AppError::internal("sellers_items_row"))?;
            items.insert(id.clone(), (id, name, sku));
        }
    }

    // Net quantity and revenue per item in the report period.
    let mut net: HashMap<String, (i64, i64)> = HashMap::new();
    // Net quantity and revenue per item in the slow-seller window.
    let mut window_net: HashMap<String, (i64, i64)> = HashMap::new();
    let mut last_sold: HashMap<String, String> = HashMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT l.item_id, l.quantity_str, l.taxable_value_paise, i.doc_type,
                        i.doc_date, i.status, i.doc_type
                 FROM sales_invoice_lines l
                 JOIN sales_invoices i ON i.id = l.invoice_id
                 WHERE i.status = 'issued'
                   AND i.doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
                   AND l.is_optional = 0
                   AND i.doc_date <= ?1",
            )
            .map_err(|_| AppError::internal("sellers_sales_prepare"))?;
        let rows = stmt
            .query_map(params![period_to], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(|_| AppError::internal("sellers_sales_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("sellers_sales_collect"))?;
        for (item_id, qty_str, taxable, doc_type, doc_date) in rows {
            let sign = if doc_type == "credit_note" { -1 } else { 1 };
            let qty = parse_quantity_thousandths(&qty_str).unwrap_or(0) * sign;
            if doc_date >= period_from && doc_date <= period_to {
                let e = net.entry(item_id.clone()).or_insert((0, 0));
                e.0 += qty;
                e.1 += sign * taxable;
            }
            if doc_date >= window_from && doc_date <= period_to {
                let e = window_net.entry(item_id.clone()).or_insert((0, 0));
                e.0 += qty;
                e.1 += sign * taxable;
            }
            if doc_type == "sales_invoice" {
                let entry = last_sold.entry(item_id).or_insert_with(|| doc_date.clone());
                if doc_date > *entry {
                    *entry = doc_date.clone();
                }
            }
        }
    }

    // Stock on hand and value at the period end (latest running row per
    // item + godown on or before the date).
    let mut stock: HashMap<String, (i64, i64)> = HashMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT item_id, SUM(running_stock_thousandths),
                        SUM((running_stock_thousandths * running_wac_paise) / 1000)
                 FROM (
                    SELECT item_id, warehouse_id, running_stock_thousandths, running_wac_paise,
                           ROW_NUMBER() OVER (
                             PARTITION BY item_id, warehouse_id ORDER BY rowid DESC
                           ) AS rn
                    FROM stock_movements
                    WHERE movement_date <= ?1
                 )
                 WHERE rn = 1
                 GROUP BY item_id
                 HAVING SUM(running_stock_thousandths) > 0",
            )
            .map_err(|_| AppError::internal("sellers_stock_prepare"))?;
        let rows = stmt
            .query_map(params![period_to], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(|_| AppError::internal("sellers_stock_map"))?;
        for row in rows {
            let (item_id, qty, val) = row.map_err(|_| AppError::internal("sellers_stock_row"))?;
            stock.insert(item_id, (qty, val));
        }
    }

    let make_row = |item_id: &str, values: (i64, i64), include_stock: bool| -> SellerRowDto {
        let (name, sku) = items
            .get(item_id)
            .map(|(_, name, sku)| (name.clone(), sku.clone()))
            .unwrap_or_else(|| (item_id.to_owned(), None));
        let (stock_qty, stock_val) = stock.get(item_id).copied().unwrap_or((0, 0));
        let _ = include_stock;
        SellerRowDto {
            item_id: item_id.to_owned(),
            item_name: name,
            sku,
            quantity: quantity_string(values.0),
            revenue: money_string(values.1),
            stock_quantity: quantity_string(stock_qty),
            stock_value: money_string(stock_val),
            last_sold_date: last_sold.get(item_id).cloned(),
        }
    };

    let mut top: Vec<(i64, String, (i64, i64))> = net
        .iter()
        .map(|(item_id, values)| (values.1, item_id.clone(), *values))
        .collect();
    top.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.2.0.cmp(&a.2.0)));
    let top_sellers: Vec<SellerRowDto> = top
        .into_iter()
        .take(limit)
        .map(|(_, item_id, values)| make_row(&item_id, values, false))
        .collect();

    let mut slow: Vec<(i64, String, (i64, i64))> = stock
        .iter()
        .filter(|(item_id, (qty, _))| {
            *qty > 0
                && window_net
                    .get(*item_id)
                    .map(|(q, rev)| *q <= 0 && *rev <= 0)
                    .unwrap_or(true)
        })
        .map(|(item_id, (_qty, value))| (*value, item_id.clone(), (0, 0)))
        .collect();
    slow.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let slow_sellers: Vec<SellerRowDto> = slow
        .into_iter()
        .take(limit)
        .map(|(_, item_id, _)| {
            let values = window_net.get(&item_id).copied().unwrap_or((0, 0));
            make_row(&item_id, values, true)
        })
        .collect();

    Ok(TopSlowSellersDto {
        from: period.from,
        to: period.to,
        window_from,
        window_to: period_to,
        top_sellers,
        slow_sellers,
        notes: vec![
            "Top sellers are ranked by net taxable revenue in the selected period, net of credit notes.".into(),
            format!("Slow sellers are items with stock on hand at the period end and no net sales in the last {window_days} days of the period; they are ranked by stock value."),
            "Stock on hand uses the latest append-only stock movement per item and godown up to the period end.".into(),
        ],
    })
}

// ---------------------------------------------------------------------------
// Cash vs credit and payment-mode summaries (MIS-02)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SalesSummaryInput {
    pub financial_year_id: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct CashCreditSummaryDto {
    pub from: String,
    pub to: String,
    pub cash_count: u32,
    pub cash_taxable: String,
    pub cash_total: String,
    pub credit_count: u32,
    pub credit_taxable: String,
    pub credit_total: String,
    pub total_count: u32,
    pub total_taxable: String,
    pub total_total: String,
    pub cash_share_bps: i32,
    pub credit_share_bps: i32,
    pub notes: Vec<String>,
}

pub fn get_cash_credit_sales_summary(
    db: &Database,
    input: SalesSummaryInput,
) -> Result<CashCreditSummaryDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let period = resolve_period(
        &conn,
        opt_trimmed(input.financial_year_id).as_deref(),
        opt_trimmed(input.date_from).as_deref(),
        opt_trimmed(input.date_to).as_deref(),
        true,
    )?;
    let mut stmt = conn
        .prepare(
            "SELECT CASE WHEN payment_mode IS NULL OR payment_mode = 'credit'
                         THEN 'credit' ELSE 'cash' END AS basis,
                    COUNT(*),
                    COALESCE(SUM(CASE WHEN doc_type = 'credit_note'
                                      THEN -total_taxable_paise ELSE total_taxable_paise END), 0),
                    COALESCE(SUM(CASE WHEN doc_type = 'credit_note'
                                      THEN -grand_total_paise ELSE grand_total_paise END), 0)
             FROM sales_invoices
             WHERE status = 'issued'
               AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
               AND doc_date BETWEEN ?1 AND ?2
               AND (?3 IS NULL OR financial_year_id = ?3)
             GROUP BY basis",
        )
        .map_err(|_| AppError::internal("cash_credit_prepare"))?;
    let rows = stmt
        .query_map(params![period.from, period.to, period.fy], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })
        .map_err(|_| AppError::internal("cash_credit_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("cash_credit_collect"))?;
    let (mut cash_count, mut cash_taxable, mut cash_total) = (0i64, 0i64, 0i64);
    let (mut credit_count, mut credit_taxable, mut credit_total) = (0i64, 0i64, 0i64);
    for (basis, count, taxable, total) in rows {
        if basis == "cash" {
            cash_count = count;
            cash_taxable = taxable;
            cash_total = total;
        } else {
            credit_count = count;
            credit_taxable = taxable;
            credit_total = total;
        }
    }
    let total_count = cash_count + credit_count;
    let total_taxable = cash_taxable + credit_taxable;
    let total_total = cash_total + credit_total;
    Ok(CashCreditSummaryDto {
        from: period.from,
        to: period.to,
        cash_count: u32::try_from(cash_count).unwrap_or(0),
        cash_taxable: money_string(cash_taxable),
        cash_total: money_string(cash_total),
        credit_count: u32::try_from(credit_count).unwrap_or(0),
        credit_taxable: money_string(credit_taxable),
        credit_total: money_string(credit_total),
        total_count: u32::try_from(total_count).unwrap_or(0),
        total_taxable: money_string(total_taxable),
        total_total: money_string(total_total),
        cash_share_bps: i32::try_from(round_half_up_ratio(
            i128::from(cash_total) * 10_000,
            i128::from(total_total),
        ))
        .unwrap_or(0),
        credit_share_bps: i32::try_from(round_half_up_ratio(
            i128::from(credit_total) * 10_000,
            i128::from(total_total),
        ))
        .unwrap_or(0),
        notes: vec![
            "Cash basis groups cash, UPI, cheque and NEFT/RTGS invoice payment modes; credit groups the credit mode and invoices with no payment mode recorded.".into(),
            "Amounts are net of credit notes; shares are of the total invoice value in basis points.".into(),
        ],
    })
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PaymentModeRowDto {
    pub mode: String,
    pub receipt_count: u32,
    pub receipt_amount: String,
    pub payment_count: u32,
    pub payment_amount: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PaymentModeSummaryDto {
    pub from: String,
    pub to: String,
    pub rows: Vec<PaymentModeRowDto>,
    pub total_receipts: String,
    pub total_payments: String,
    pub notes: Vec<String>,
}

pub fn get_payment_mode_summary(
    db: &Database,
    input: SalesSummaryInput,
) -> Result<PaymentModeSummaryDto, AppError> {
    let modes = ["cash", "bank", "upi", "cheque", "card", "other"];
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let period = resolve_period(
        &conn,
        opt_trimmed(input.financial_year_id).as_deref(),
        opt_trimmed(input.date_from).as_deref(),
        opt_trimmed(input.date_to).as_deref(),
        true,
    )?;
    let mut stmt = conn
        .prepare(
            "SELECT mode, payment_type, COUNT(*), COALESCE(SUM(amount_paise), 0)
             FROM payments
             WHERE status = 'posted' AND is_reversal = 0
               AND payment_date BETWEEN ?1 AND ?2
               AND (?3 IS NULL OR financial_year_id = ?3)
             GROUP BY mode, payment_type",
        )
        .map_err(|_| AppError::internal("payment_mode_prepare"))?;
    let rows = stmt
        .query_map(params![period.from, period.to, period.fy], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })
        .map_err(|_| AppError::internal("payment_mode_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("payment_mode_collect"))?;
    let mut map: BTreeMap<String, (i64, i64, i64, i64)> = BTreeMap::new();
    for (mode, payment_type, count, amount) in rows {
        let e = map.entry(mode).or_insert((0, 0, 0, 0));
        if payment_type == "receipt" {
            e.0 += count;
            e.1 += amount;
        } else {
            e.2 += count;
            e.3 += amount;
        }
    }
    let mut out_rows = Vec::new();
    let mut total_receipts = 0i64;
    let mut total_payments = 0i64;
    for mode in modes {
        let (rc, ra, pc, pa) = map.get(mode).copied().unwrap_or((0, 0, 0, 0));
        total_receipts += ra;
        total_payments += pa;
        out_rows.push(PaymentModeRowDto {
            mode: mode.to_owned(),
            receipt_count: u32::try_from(rc).unwrap_or(0),
            receipt_amount: money_string(ra),
            payment_count: u32::try_from(pc).unwrap_or(0),
            payment_amount: money_string(pa),
        });
    }
    // Include any unexpected legacy mode so totals never silently drop it.
    for (mode, (rc, ra, pc, pa)) in &map {
        if !modes.contains(&mode.as_str()) {
            total_receipts += ra;
            total_payments += pa;
            out_rows.push(PaymentModeRowDto {
                mode: mode.clone(),
                receipt_count: u32::try_from(*rc).unwrap_or(0),
                receipt_amount: money_string(*ra),
                payment_count: u32::try_from(*pc).unwrap_or(0),
                payment_amount: money_string(*pa),
            });
        }
    }
    Ok(PaymentModeSummaryDto {
        from: period.from,
        to: period.to,
        rows: out_rows,
        total_receipts: money_string(total_receipts),
        total_payments: money_string(total_payments),
        notes: vec![
            "Posted non-reversed receipts and payments grouped by mode; reversed and draft payments are excluded.".into(),
        ],
    })
}

// ---------------------------------------------------------------------------
// MSME payables ageing (MIS-03)
// ---------------------------------------------------------------------------

const MSME_NOTICE: &str = "Confirm with CA: payment-period rules under the MSMED Act (45 days where a written agreement exists, otherwise 15 days) and the applicable limit must be confirmed with your CA. Days outstanding are counted from the bill date.";

#[derive(Debug, Clone, Serialize, Type)]
pub struct MsmeSettingsDto {
    pub limit_days: u32,
    pub updated_by: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetMsmeSettingsInput {
    pub limit_days: u32,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct MsmeAgeingInput {
    pub as_of_date: String,
    pub limit_days: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct MsmePayableRowDto {
    pub vendor_id: String,
    pub vendor_name: String,
    pub vendor_gstin: Option<String>,
    pub msme_type: String,
    pub udyam_number: Option<String>,
    pub bill_id: String,
    pub bill_number: String,
    pub bill_date: String,
    pub due_date: Option<String>,
    pub outstanding: String,
    pub days_outstanding: i32,
    pub limit_days: u32,
    pub days_overdue: i32,
    pub bucket: String,
    pub amount_exceeding_limit: String,
    pub confirm_with_ca: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct MsmeVendorTotalDto {
    pub vendor_id: String,
    pub vendor_name: String,
    pub msme_type: String,
    pub udyam_number: Option<String>,
    pub bill_count: u32,
    pub outstanding: String,
    pub amount_exceeding_limit: String,
    pub max_days_overdue: i32,
    pub confirm_with_ca: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct MsmeBucketDto {
    pub bucket: String,
    pub label: String,
    pub amount: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct MsmePayablesAgeingDto {
    pub as_of_date: String,
    pub limit_days: u32,
    pub confirm_with_ca: bool,
    pub notice: String,
    pub rows: Vec<MsmePayableRowDto>,
    pub vendors: Vec<MsmeVendorTotalDto>,
    pub buckets: Vec<MsmeBucketDto>,
    pub total_outstanding: String,
    pub total_exceeding_limit: String,
}

fn load_msme_settings_conn(conn: &Connection) -> Result<MsmeSettingsDto, AppError> {
    conn.query_row(
        "SELECT limit_days, updated_by, updated_at FROM msme_report_settings WHERE singleton = 1",
        [],
        |r| {
            Ok(MsmeSettingsDto {
                limit_days: u32::try_from(r.get::<_, i64>(0)?).unwrap_or(45),
                updated_by: r.get(1)?,
                updated_at: r.get(2)?,
            })
        },
    )
    .map_err(|_| AppError::internal("msme_settings_load"))
}

pub fn get_msme_settings(db: &Database) -> Result<MsmeSettingsDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    load_msme_settings_conn(&conn)
}

pub fn set_msme_settings(
    db: &Database,
    input: SetMsmeSettingsInput,
) -> Result<MsmeSettingsDto, AppError> {
    if !(1..=365).contains(&input.limit_days) {
        return Err(field_err(
            "limit_days",
            "The payment-period limit must be between 1 and 365 days.",
        ));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let device: String = conn
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton = 1",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("device_identity"))?;
    let actor = crate::services::auth::current_actor().unwrap_or_else(|| device.clone());
    let now = chrono::Utc::now().to_rfc3339();
    let before = load_msme_settings_conn(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("msme_settings_tx"))?;
    tx.execute(
        "UPDATE msme_report_settings
         SET limit_days = ?1, updated_by = ?2, updated_at = ?3
         WHERE singleton = 1",
        params![i64::from(input.limit_days), actor, now],
    )
    .map_err(|_| AppError::internal("msme_settings_update"))?;
    record_audit(
        &tx,
        "msme_report_settings",
        "1",
        "update",
        Some(&actor),
        Some(&serde_json::json!({"limit_days": before.limit_days}).to_string()),
        Some(&serde_json::json!({"limit_days": input.limit_days}).to_string()),
        &device,
    )
    .map_err(|_| AppError::internal("msme_settings_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("msme_settings_commit"))?;
    let after = load_msme_settings_conn(&conn)?;
    Ok(after)
}

fn msme_bucket(days_overdue: i64) -> &'static str {
    if days_overdue <= 0 {
        "within_limit"
    } else if days_overdue <= 15 {
        "overdue_1_15"
    } else if days_overdue <= 30 {
        "overdue_16_30"
    } else if days_overdue <= 45 {
        "overdue_31_45"
    } else {
        "overdue_46_plus"
    }
}

pub fn get_msme_payables_ageing(
    db: &Database,
    input: MsmeAgeingInput,
) -> Result<MsmePayablesAgeingDto, AppError> {
    let as_of = input.as_of_date.trim().to_owned();
    let as_of_date = chrono::NaiveDate::parse_from_str(&as_of, "%Y-%m-%d")
        .map_err(|_| field_err("as_of_date", "Use a YYYY-MM-DD date."))?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let settings = load_msme_settings_conn(&conn)?;
    let limit_days = input.limit_days.unwrap_or(settings.limit_days);
    if !(1..=365).contains(&limit_days) {
        return Err(field_err(
            "limit_days",
            "The payment-period limit must be between 1 and 365 days.",
        ));
    }
    let vendors: Vec<(String, String, String, String, Option<String>, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT id, name, COALESCE(gstin, ''), msme_type, udyam_number,
                        COALESCE(billing_state_code, '')
                 FROM parties
                 WHERE msme_type IS NOT NULL AND deleted_at IS NULL
                 ORDER BY name COLLATE NOCASE, id",
            )
            .map_err(|_| AppError::internal("msme_vendors_prepare"))?;
        stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, String>(5)?,
            ))
        })
        .map_err(|_| AppError::internal("msme_vendors_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("msme_vendors_collect"))?
    };

    type VendorTotal = (String, String, Option<String>, u32, i64, i64, i64);
    let mut rows: Vec<MsmePayableRowDto> = Vec::new();
    let mut vendor_totals: BTreeMap<String, VendorTotal> = BTreeMap::new();
    let mut buckets: BTreeMap<String, (i64, u32)> = BTreeMap::new();
    let mut total_outstanding = 0i64;
    let mut total_exceeding = 0i64;
    for (vendor_id, vendor_name, vendor_gstin, msme_type, udyam, _state) in vendors {
        let bills: Vec<(String, String, Option<String>, String, String, i64)> = {
            let mut stmt = conn
                .prepare(
                    "SELECT id, COALESCE(doc_number, vendor_invoice_no), due_date, bill_date,
                            vendor_invoice_no, vendor_payable_paise
                     FROM purchase_bills
                     WHERE doc_type = 'purchase_bill' AND status = 'posted'
                       AND vendor_id = ?1 AND bill_date <= ?2
                     ORDER BY bill_date ASC, COALESCE(doc_number, vendor_invoice_no) ASC",
                )
                .map_err(|_| AppError::internal("msme_bills_prepare"))?;
            stmt.query_map(params![vendor_id, as_of], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .map_err(|_| AppError::internal("msme_bills_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("msme_bills_collect"))?
        };
        for (bill_id, bill_number, due_date, bill_date, _vendor_inv, payable) in bills {
            let return_adj: i64 = conn
                .query_row(
                    "SELECT COALESCE(-SUM(vendor_payable_paise), 0)
                     FROM purchase_bills
                     WHERE linked_bill_id = ?1 AND doc_type = 'purchase_return'
                       AND status = 'posted' AND bill_date <= ?2",
                    params![bill_id, as_of],
                    |r| r.get(0),
                )
                .map_err(|_| AppError::internal("msme_return_adj"))?;
            let net_payable = (payable + return_adj).max(0);
            let settled: i64 = conn
                .query_row(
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
                    params![bill_id, as_of],
                    |r| r.get(0),
                )
                .map_err(|_| AppError::internal("msme_settled"))?;
            let outstanding = (net_payable - settled).max(0);
            if outstanding <= 0 {
                continue;
            }
            let bill_day = chrono::NaiveDate::parse_from_str(&bill_date, "%Y-%m-%d")
                .map_err(|_| AppError::internal("msme_bill_date"))?;
            let days_outstanding = (as_of_date - bill_day).num_days();
            let days_overdue = days_outstanding - i64::from(limit_days);
            let exceeding = if days_overdue > 0 { outstanding } else { 0 };
            let bucket = msme_bucket(days_overdue).to_owned();
            total_outstanding += outstanding;
            total_exceeding += exceeding;
            let b = buckets.entry(bucket.clone()).or_insert((0, 0));
            b.0 += outstanding;
            b.1 += 1;
            let v = vendor_totals.entry(vendor_id.clone()).or_insert_with(|| {
                (
                    vendor_name.clone(),
                    msme_type.clone(),
                    udyam.clone(),
                    0,
                    0,
                    0,
                    i64::MIN,
                )
            });
            v.3 += 1;
            v.4 += outstanding;
            v.5 += exceeding;
            if days_overdue > v.6 {
                v.6 = days_overdue;
            }
            rows.push(MsmePayableRowDto {
                vendor_id: vendor_id.clone(),
                vendor_name: vendor_name.clone(),
                vendor_gstin: if vendor_gstin.is_empty() {
                    None
                } else {
                    Some(vendor_gstin.clone())
                },
                msme_type: msme_type.clone(),
                udyam_number: udyam.clone(),
                bill_id,
                bill_number,
                bill_date,
                due_date,
                outstanding: money_string(outstanding),
                days_outstanding: i32::try_from(days_outstanding).unwrap_or(0),
                limit_days,
                days_overdue: i32::try_from(days_overdue).unwrap_or(0),
                bucket,
                amount_exceeding_limit: money_string(exceeding),
                confirm_with_ca: true,
            });
        }
    }
    rows.sort_by(|a, b| {
        b.days_overdue
            .cmp(&a.days_overdue)
            .then_with(|| {
                a.vendor_name
                    .to_lowercase()
                    .cmp(&b.vendor_name.to_lowercase())
            })
            .then_with(|| a.bill_date.cmp(&b.bill_date))
    });
    let vendors: Vec<MsmeVendorTotalDto> = vendor_totals
        .into_iter()
        .map(
            |(vendor_id, (name, msme, udyam, count, outstanding, exceeding, max_overdue))| {
                MsmeVendorTotalDto {
                    vendor_id,
                    vendor_name: name,
                    msme_type: msme,
                    udyam_number: udyam,
                    bill_count: count,
                    outstanding: money_string(outstanding),
                    amount_exceeding_limit: money_string(exceeding),
                    max_days_overdue: i32::try_from(max_overdue.max(0)).unwrap_or(0),
                    confirm_with_ca: true,
                }
            },
        )
        .collect();
    let bucket_labels = [
        ("within_limit", "Within limit"),
        ("overdue_1_15", "1–15 days overdue"),
        ("overdue_16_30", "16–30 days overdue"),
        ("overdue_31_45", "31–45 days overdue"),
        ("overdue_46_plus", "46+ days overdue"),
    ];
    let buckets: Vec<MsmeBucketDto> = bucket_labels
        .iter()
        .map(|(key, label)| {
            let (amount, count) = buckets.get(*key).copied().unwrap_or((0, 0));
            MsmeBucketDto {
                bucket: (*key).to_owned(),
                label: (*label).to_owned(),
                amount: money_string(amount),
                count,
            }
        })
        .collect();
    Ok(MsmePayablesAgeingDto {
        as_of_date: as_of,
        limit_days,
        confirm_with_ca: true,
        notice: MSME_NOTICE.to_owned(),
        rows,
        vendors,
        buckets,
        total_outstanding: money_string(total_outstanding),
        total_exceeding_limit: money_string(total_exceeding),
    })
}

// ---------------------------------------------------------------------------
// Exports (CSV and XLSX)
// ---------------------------------------------------------------------------

fn csv_export_escape(value: &str) -> String {
    let trusted_negative_decimal =
        value.starts_with('-') && value[1..].chars().all(|c| c.is_ascii_digit() || c == '.');
    let needs_guard = !trusted_negative_decimal
        && (value.starts_with(['\t', '\r', '\n'])
            || value
                .trim_start()
                .starts_with(['=', '+', '−', '＝', '＋', '＠']));
    let mut out = String::new();
    if needs_guard {
        out.push('\'');
    }
    out.push_str(value);
    if out.contains(',') || out.contains('"') || out.contains('\n') || out.contains('\r') {
        format!("\"{}\"", out.replace('"', "\"\""))
    } else {
        out
    }
}

#[allow(clippy::too_many_arguments)]
fn write_export(
    db: &Database,
    data_dir: &std::path::Path,
    prefix: &str,
    sheet_name: &str,
    headers: &[&str],
    rows: &[Vec<String>],
    excel: bool,
    meta: serde_json::Value,
) -> Result<String, AppError> {
    let dir = data_dir.join("exports");
    std::fs::create_dir_all(&dir).map_err(|_| AppError::internal("b15_export_dir"))?;
    let id = uuid::Uuid::now_v7().to_string();
    let path = if excel {
        let mut sheet = XlsxSheet::new(sheet_name);
        sheet.push_row(
            headers
                .iter()
                .map(|h| crate::services::xlsx_writer::XlsxCell::text(*h))
                .collect(),
        );
        for row in rows {
            sheet.push_row(
                row.iter()
                    .map(|v| crate::services::xlsx_writer::XlsxCell::text(v.clone()))
                    .collect(),
            );
        }
        let path = dir.join(format!("{prefix}-{id}.xlsx"));
        crate::services::xlsx_writer::write_xlsx(&path, &[sheet])?;
        path
    } else {
        use std::io::Write;
        let path = dir.join(format!("{prefix}-{id}.csv"));
        let file =
            std::fs::File::create(&path).map_err(|_| AppError::internal("b15_export_create"))?;
        let mut writer = std::io::BufWriter::new(file);
        let line = headers
            .iter()
            .map(|h| csv_export_escape(h))
            .collect::<Vec<_>>()
            .join(",");
        writer
            .write_all(line.as_bytes())
            .and_then(|_| writer.write_all(b"\r\n"))
            .map_err(|_| AppError::internal("b15_export_write"))?;
        for row in rows {
            let line = row
                .iter()
                .map(|c| csv_export_escape(c))
                .collect::<Vec<_>>()
                .join(",");
            writer
                .write_all(line.as_bytes())
                .and_then(|_| writer.write_all(b"\r\n"))
                .map_err(|_| AppError::internal("b15_export_write"))?;
        }
        writer
            .flush()
            .map_err(|_| AppError::internal("b15_export_flush"))?;
        path
    };
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let device: String = conn
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton = 1",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("device_identity"))?;
    record_audit(
        &conn,
        "report_export",
        &id,
        "create",
        Some(&device),
        None,
        Some(&meta.to_string()),
        &device,
    )
    .map_err(|_| AppError::internal("b15_export_audit"))?;
    Ok(path.to_string_lossy().into_owned())
}

pub fn export_profitability_report(
    db: &Database,
    data_dir: &std::path::Path,
    input: ProfitabilityInput,
    excel: bool,
) -> Result<String, AppError> {
    let group_by = input.group_by.clone();
    let report = get_profitability_report(db, input)?;
    let headers = [
        "Group by",
        "Key",
        "Label",
        "Detail",
        "Documents",
        "Lines",
        "Costed lines",
        "Cost coverage (bps)",
        "Quantity",
        "Revenue",
        "Cost",
        "Gross profit",
        "Margin (bps)",
    ];
    let mut rows: Vec<Vec<String>> = report
        .rows
        .iter()
        .map(|r| {
            vec![
                report.group_by.clone(),
                r.key.clone(),
                r.label.clone(),
                r.detail.clone(),
                r.document_count.to_string(),
                r.line_count.to_string(),
                r.costed_line_count.to_string(),
                r.cost_coverage_bps.to_string(),
                r.quantity.clone(),
                r.revenue.clone(),
                r.cost.clone(),
                r.gross_profit.clone(),
                r.margin_bps.to_string(),
            ]
        })
        .collect();
    rows.push(vec![
        report.group_by.clone(),
        "total".into(),
        format!("Total ({} to {})", report.from, report.to),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        report.total_revenue.clone(),
        report.total_cost.clone(),
        report.total_gross_profit.clone(),
        report.total_margin_bps.to_string(),
    ]);
    write_export(
        db,
        data_dir,
        "profitability",
        "Profitability",
        &headers,
        &rows,
        excel,
        serde_json::json!({
            "kind": "profitability",
            "group_by": group_by,
            "from": report.from,
            "to": report.to,
            "excel": excel,
        }),
    )
}

pub fn export_top_slow_sellers(
    db: &Database,
    data_dir: &std::path::Path,
    input: TopSlowInput,
    excel: bool,
) -> Result<String, AppError> {
    let report = get_top_slow_sellers(db, input)?;
    let headers = [
        "Ranking",
        "Item",
        "SKU",
        "Quantity",
        "Revenue",
        "Stock quantity",
        "Stock value",
        "Last sold date",
    ];
    let mut rows: Vec<Vec<String>> = Vec::new();
    for r in &report.top_sellers {
        rows.push(vec![
            "Top seller".into(),
            r.item_name.clone(),
            r.sku.clone().unwrap_or_default(),
            r.quantity.clone(),
            r.revenue.clone(),
            r.stock_quantity.clone(),
            r.stock_value.clone(),
            r.last_sold_date.clone().unwrap_or_default(),
        ]);
    }
    for r in &report.slow_sellers {
        rows.push(vec![
            "Slow seller".into(),
            r.item_name.clone(),
            r.sku.clone().unwrap_or_default(),
            r.quantity.clone(),
            r.revenue.clone(),
            r.stock_quantity.clone(),
            r.stock_value.clone(),
            r.last_sold_date.clone().unwrap_or_default(),
        ]);
    }
    write_export(
        db,
        data_dir,
        "top-slow-sellers",
        "Top and slow sellers",
        &headers,
        &rows,
        excel,
        serde_json::json!({
            "kind": "top_slow_sellers",
            "from": report.from,
            "to": report.to,
            "excel": excel,
        }),
    )
}

pub fn export_cash_credit_summary(
    db: &Database,
    data_dir: &std::path::Path,
    input: SalesSummaryInput,
    excel: bool,
) -> Result<String, AppError> {
    let report = get_cash_credit_sales_summary(db, input)?;
    let headers = [
        "Basis",
        "Documents",
        "Taxable value",
        "Invoice value",
        "Share (bps)",
    ];
    let rows = vec![
        vec![
            "Cash".into(),
            report.cash_count.to_string(),
            report.cash_taxable.clone(),
            report.cash_total.clone(),
            report.cash_share_bps.to_string(),
        ],
        vec![
            "Credit".into(),
            report.credit_count.to_string(),
            report.credit_taxable.clone(),
            report.credit_total.clone(),
            report.credit_share_bps.to_string(),
        ],
        vec![
            "Total".into(),
            report.total_count.to_string(),
            report.total_taxable.clone(),
            report.total_total.clone(),
            "10000".into(),
        ],
    ];
    write_export(
        db,
        data_dir,
        "cash-credit-summary",
        "Cash vs credit",
        &headers,
        &rows,
        excel,
        serde_json::json!({
            "kind": "cash_credit_summary",
            "from": report.from,
            "to": report.to,
            "excel": excel,
        }),
    )
}

pub fn export_payment_mode_summary(
    db: &Database,
    data_dir: &std::path::Path,
    input: SalesSummaryInput,
    excel: bool,
) -> Result<String, AppError> {
    let report = get_payment_mode_summary(db, input)?;
    let headers = [
        "Mode",
        "Receipts",
        "Receipt amount",
        "Payments",
        "Payment amount",
    ];
    let mut rows: Vec<Vec<String>> = report
        .rows
        .iter()
        .map(|r| {
            vec![
                r.mode.clone(),
                r.receipt_count.to_string(),
                r.receipt_amount.clone(),
                r.payment_count.to_string(),
                r.payment_amount.clone(),
            ]
        })
        .collect();
    rows.push(vec![
        "Total".into(),
        String::new(),
        report.total_receipts.clone(),
        String::new(),
        report.total_payments.clone(),
    ]);
    write_export(
        db,
        data_dir,
        "payment-mode-summary",
        "Payment modes",
        &headers,
        &rows,
        excel,
        serde_json::json!({
            "kind": "payment_mode_summary",
            "from": report.from,
            "to": report.to,
            "excel": excel,
        }),
    )
}

pub fn export_msme_payables_report(
    db: &Database,
    data_dir: &std::path::Path,
    input: MsmeAgeingInput,
    excel: bool,
) -> Result<String, AppError> {
    let as_of = input.as_of_date.trim().to_owned();
    let limit_days = input.limit_days;
    let report = get_msme_payables_ageing(
        db,
        MsmeAgeingInput {
            as_of_date: as_of.clone(),
            limit_days,
        },
    )?;
    let headers = [
        "Confirm with CA",
        "Vendor",
        "Vendor GSTIN",
        "MSME type",
        "Udyam number",
        "Bill number",
        "Bill date",
        "Due date",
        "Outstanding",
        "Days outstanding",
        "Limit days",
        "Days overdue",
        "Bucket",
        "Amount exceeding limit",
    ];
    let mut rows: Vec<Vec<String>> = report
        .rows
        .iter()
        .map(|r| {
            vec![
                "Confirm with CA".into(),
                r.vendor_name.clone(),
                r.vendor_gstin.clone().unwrap_or_default(),
                r.msme_type.clone(),
                r.udyam_number.clone().unwrap_or_default(),
                r.bill_number.clone(),
                r.bill_date.clone(),
                r.due_date.clone().unwrap_or_default(),
                r.outstanding.clone(),
                r.days_outstanding.to_string(),
                r.limit_days.to_string(),
                r.days_overdue.to_string(),
                r.bucket.clone(),
                r.amount_exceeding_limit.clone(),
            ]
        })
        .collect();
    rows.push(vec![
        "Confirm with CA".into(),
        "Total".into(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
        report.total_outstanding.clone(),
        String::new(),
        report.limit_days.to_string(),
        String::new(),
        String::new(),
        report.total_exceeding_limit.clone(),
    ]);
    write_export(
        db,
        data_dir,
        "msme-payables-ageing",
        "MSME payables ageing",
        &headers,
        &rows,
        excel,
        serde_json::json!({
            "kind": "msme_payables_ageing",
            "as_of_date": report.as_of_date,
            "limit_days": report.limit_days,
            "confirm_with_ca": true,
            "excel": excel,
        }),
    )
}
