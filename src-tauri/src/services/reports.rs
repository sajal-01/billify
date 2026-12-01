// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use super::{
    AppError, accounting_reports::profit_and_loss_for_period, audit::record_audit, reports_ageing,
    reports_inventory, reports_trade,
};
use crate::db::Database;
use billing_core::{accounting::system_accounts as accounts, money_string, parse_money};
use chrono::{Datelike, Local, Months, NaiveDate};
use rusqlite::{Connection, OptionalExtension, Row, params, types::ValueRef};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    fs::{self, OpenOptions},
    io::{self, BufWriter, Write},
    path::Path,
};

const PAGE_SIZE: u32 = 50;
const MAX_EXPORT_ROWS: i64 = 1_048_575;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    Sales,
    Purchases,
    Gst,
    Hsn,
    B2b,
    B2cl,
    B2cs,
    Cdnr,
    Cdnur,
    Gstr3b,
    PartySales,
    ItemSales,
    Receivables,
    Payables,
    Stock,
    Profit,
    Production,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ReportInput {
    pub kind: ReportKind,
    pub financial_year_id: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub page: u32,
}

#[derive(Serialize, Type)]
pub struct ReportColumn {
    pub label: String,
    pub money: bool,
}

#[derive(Serialize, Type)]
pub struct ReportPage {
    pub columns: Vec<ReportColumn>,
    pub rows: Vec<Vec<String>>,
    pub has_more: bool,
}

pub(super) struct Definition {
    pub columns: &'static [(&'static str, bool)],
    pub sql: &'static str,
}

fn definition(kind: &ReportKind) -> Definition {
    reports_trade::definition(kind)
        .or_else(|| reports_ageing::definition(kind))
        .or_else(|| reports_inventory::definition(kind))
        .expect("each report kind has a definition")
}

fn validation(field: &str, message: &str) -> AppError {
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: message.into(),
        fields: Some([(field.into(), message.into())].into()),
    }
}

fn date(input: Option<&str>, field: &str) -> Result<Option<NaiveDate>, AppError> {
    input
        .map(|value| {
            value
                .parse::<NaiveDate>()
                .ok()
                .filter(|d| {
                    d.year() > 0 && d.format("%Y-%m-%d").to_string() == value && value.len() == 10
                })
                .ok_or_else(|| validation(field, "Enter a valid date in YYYY-MM-DD format."))
        })
        .transpose()
}

fn financial_year(conn: &Connection, id: &str) -> Result<(String, String), AppError> {
    if id.is_empty() || id.len() > 64 {
        return Err(validation(
            "financial_year_id",
            "Choose an existing financial year.",
        ));
    }
    conn.query_row(
        "SELECT start_date, end_date FROM financial_years WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(|_| AppError::internal("reports_fy"))?
    .ok_or_else(|| validation("financial_year_id", "Choose an existing financial year."))
}

struct Period<'a> {
    fy: Option<&'a str>,
    from: String,
    to: String,
}

impl<'a> Period<'a> {
    fn resolve(conn: &Connection, input: &'a ReportInput) -> Result<Self, AppError> {
        let today = Local::now().date_naive();
        let from = date(input.date_from.as_deref(), "date_from")?;
        let to = date(input.date_to.as_deref(), "date_to")?;
        if matches!((from, to), (Some(a), Some(b)) if a > b) {
            return Err(validation(
                "date_to",
                "The end date must be on or after the start date.",
            ));
        }
        let fy = input.financial_year_id.as_deref();
        let (fy_from, fy_to) = match fy {
            Some(id) => financial_year(conn, id)?,
            None => ("0001-01-01".into(), "9999-12-31".into()),
        };
        let as_of = matches!(
            input.kind,
            ReportKind::Receivables | ReportKind::Payables | ReportKind::Stock
        );
        let to = if let Some(to) = to {
            to.to_string().min(fy_to)
        } else if as_of {
            today.to_string().min(fy_to)
        } else {
            fy_to
        };
        Ok(Self {
            fy,
            from: from.map_or_else(|| fy_from.clone(), |d| d.to_string().max(fy_from.clone())),
            to,
        })
    }
}

fn read_row(row: &Row<'_>, def: &Definition) -> rusqlite::Result<Vec<String>> {
    def.columns
        .iter()
        .enumerate()
        .map(|(index, &(_, money))| {
            if money {
                Ok(money_string(row.get(index)?))
            } else {
                match row.get_ref(index)? {
                    ValueRef::Integer(value) => Ok(value.to_string()),
                    _ => row.get(index),
                }
            }
        })
        .collect()
}

const SALES_AND_COST: &str = "SELECT
  COALESCE(SUM(CASE WHEN l.account_id IN (?4, ?5) THEN l.credit_paise - l.debit_paise ELSE 0 END), 0),
  COALESCE(SUM(CASE WHEN l.account_id = ?6 THEN l.debit_paise - l.credit_paise ELSE 0 END), 0)
  FROM journal_entries e JOIN journal_lines l ON l.journal_entry_id = e.id
  WHERE (?1 IS NULL OR e.financial_year_id = ?1) AND e.entry_date BETWEEN ?2 AND ?3
    AND l.account_id IN (?4, ?5, ?6)";

fn sales_and_cost(conn: &Connection, period: &Period<'_>) -> Result<(i64, i64), AppError> {
    conn.query_row(
        SALES_AND_COST,
        params![
            period.fy,
            period.from,
            period.to,
            accounts::SALES_REVENUE,
            accounts::SALES_RETURNS,
            accounts::COGS
        ],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .map_err(|_| AppError::internal("report_sales_cost"))
}

const PROFIT_COLUMNS: &[(&str, bool)] = &[
    ("Net sales before GST", true),
    ("Posted WAC cost of goods sold", true),
    ("Gross profit estimate", true),
    ("Ledger P&L net profit", true),
    ("Estimate less ledger profit", true),
    ("Comparison", false),
];

fn profit_row(conn: &Connection, period: &Period<'_>) -> Result<Vec<String>, AppError> {
    let (_, cost) = sales_and_cost(conn, period)?;
    let sales = conn.query_row(
        "SELECT COALESCE(SUM(CASE WHEN doc_type = 'credit_note' THEN -total_taxable_paise ELSE total_taxable_paise END), 0)
         FROM sales_invoices WHERE status = 'issued'
         AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
         AND (?1 IS NULL OR financial_year_id = ?1)
         AND doc_date BETWEEN ?2 AND ?3",
        params![period.fy, period.from, period.to], |row| row.get::<_, i64>(0),
    ).map_err(|_| AppError::internal("report_profit_sales"))?;
    let pnl = profit_and_loss_for_period(conn, period.fy, Some(&period.from), Some(&period.to))?;
    let ledger =
        parse_money(&pnl.net_profit).map_err(|_| AppError::internal("report_profit_value"))?;
    let estimate = sales
        .checked_sub(cost)
        .ok_or_else(|| AppError::internal("report_profit_value"))?;
    let difference = estimate
        .checked_sub(ledger)
        .ok_or_else(|| AppError::internal("report_profit_value"))?;
    Ok(vec![
        money_string(sales),
        money_string(cost),
        money_string(estimate),
        pnl.net_profit,
        money_string(difference),
        if difference == 0 {
            "Matched"
        } else {
            "Different"
        }
        .into(),
    ])
}

pub fn get_operational_report(db: &Database, input: ReportInput) -> Result<ReportPage, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let period = Period::resolve(&conn, &input)?;
    let (columns, mut rows) = if matches!(input.kind, ReportKind::Profit) {
        let rows = if input.page == 0 {
            vec![profit_row(&conn, &period)?]
        } else {
            vec![]
        };
        (PROFIT_COLUMNS, rows)
    } else {
        let def = definition(&input.kind);
        let sql = format!("{} LIMIT ?4 OFFSET ?5", def.sql);
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|_| AppError::internal("report_prepare"))?;
        let rows = stmt
            .query_map(
                params![
                    period.fy,
                    period.from,
                    period.to,
                    PAGE_SIZE + 1,
                    i64::from(input.page) * i64::from(PAGE_SIZE)
                ],
                |r| read_row(r, &def),
            )
            .and_then(Iterator::collect)
            .map_err(|_| AppError::internal("report_read"))?;
        (def.columns, rows)
    };
    let has_more = rows.len() > PAGE_SIZE as usize;
    rows.truncate(PAGE_SIZE as usize);
    Ok(ReportPage {
        columns: columns
            .iter()
            .map(|&(label, money)| ReportColumn {
                label: label.into(),
                money,
            })
            .collect(),
        rows,
        has_more,
    })
}

fn csv_row(
    mut writer: impl Write,
    row: impl IntoIterator<Item = (impl AsRef<str>, bool)>,
) -> io::Result<()> {
    for (index, (value, money)) in row.into_iter().enumerate() {
        if index > 0 {
            writer.write_all(b",")?;
        }
        writer.write_all(b"\"")?;
        let value = value.as_ref();
        // Neutralize spreadsheet formulas; generated money is already a trusted decimal.
        if !money
            && (value.starts_with(['\t', '\r', '\n'])
                || value
                    .trim_start()
                    .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠']))
        {
            writer.write_all(b"'")?;
        }
        writer.write_all(value.replace('"', "\"\"").as_bytes())?;
        writer.write_all(b"\"")?;
    }
    writer.write_all(b"\r\n")
}

pub fn export_operational_report(
    db: &Database,
    data_dir: &Path,
    input: ReportInput,
    excel: bool,
) -> Result<String, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let period = Period::resolve(&conn, &input)?;
    let dir = data_dir.join("exports");
    fs::create_dir_all(&dir).map_err(|_| AppError::internal("reports_export_dir"))?;
    let id = uuid::Uuid::now_v7().to_string();
    let path = dir.join(format!("report-{id}.csv"));
    let file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .map_err(|_| AppError::internal("reports_export_create"))?;
    let result = (|| {
        let write_error = |_| AppError::internal("reports_export_write");
        let mut writer = BufWriter::new(file);
        if excel {
            writer.write_all(b"\xef\xbb\xbf").map_err(write_error)?;
        }
        if matches!(input.kind, ReportKind::Profit) {
            csv_row(
                &mut writer,
                PROFIT_COLUMNS.iter().map(|(label, _)| (*label, false)),
            )
            .map_err(write_error)?;
            csv_row(
                &mut writer,
                profit_row(&conn, &period)?
                    .into_iter()
                    .zip(PROFIT_COLUMNS.iter().map(|c| c.1)),
            )
            .map_err(write_error)?;
        } else {
            let def = definition(&input.kind);
            csv_row(
                &mut writer,
                def.columns.iter().map(|(label, _)| (*label, false)),
            )
            .map_err(write_error)?;
            let sql = format!("{} LIMIT ?4", def.sql);
            let mut stmt = conn
                .prepare(&sql)
                .map_err(|_| AppError::internal("reports_export_prepare"))?;
            let mut rows = stmt
                .query(params![
                    period.fy,
                    period.from,
                    period.to,
                    MAX_EXPORT_ROWS + 1
                ])
                .map_err(|_| AppError::internal("reports_export_query"))?;
            let mut count = 0;
            while let Some(row) = rows
                .next()
                .map_err(|_| AppError::internal("reports_export_read"))?
            {
                count += 1;
                if count > MAX_EXPORT_ROWS {
                    return Err(validation(
                        "date_from",
                        "The export exceeds one spreadsheet. Choose a shorter date range.",
                    ));
                }
                let cells =
                    read_row(row, &def).map_err(|_| AppError::internal("reports_export_read"))?;
                csv_row(
                    &mut writer,
                    cells.into_iter().zip(def.columns.iter().map(|c| c.1)),
                )
                .map_err(write_error)?;
            }
        }
        writer.flush().map_err(write_error)?;
        let device: String = conn
            .query_row(
                "SELECT device_id FROM device_info WHERE singleton = 1",
                [],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("device_identity"))?;
        let meta = serde_json::json!({"kind":input.kind,"financial_year_id":period.fy,"date_from":period.from,"date_to":period.to,"excel":excel}).to_string();
        record_audit(
            &conn,
            "report_export",
            &id,
            "create",
            Some(&device),
            None,
            Some(&meta),
            &device,
        )
        .map_err(|_| AppError::internal("reports_export_audit"))?;
        Ok(path.to_string_lossy().into_owned())
    })();
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

#[derive(Serialize, Type)]
pub struct TrendPoint {
    pub month: String,
    pub sales: String,
    pub height: String,
}

#[derive(Serialize, Type)]
pub struct RecentInvoice {
    pub id: String,
    pub number: String,
    pub date: String,
    pub party: String,
    pub total: String,
}

#[derive(Serialize, Type)]
pub struct Dashboard {
    pub as_of: String,
    pub sales_month: String,
    pub sales_fy: String,
    pub receivables: String,
    pub payables: String,
    pub low_stock: String,
    pub eligible_itc: String,
    pub production_in_progress: String,
    pub ledger_profit: String,
    pub trend: Vec<TrendPoint>,
    pub recent_invoices: Vec<RecentInvoice>,
}

pub fn get_dashboard(db: &Database, fy: &str) -> Result<Dashboard, AppError> {
    get_dashboard_as_of(db, fy, Local::now().date_naive())
}

pub fn get_dashboard_as_of(
    db: &Database,
    fy: &str,
    as_of: NaiveDate,
) -> Result<Dashboard, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (from, end) = financial_year(&conn, fy)?;
    let to = as_of.to_string().min(end);
    let as_of: NaiveDate = to
        .parse()
        .map_err(|_| AppError::internal("dashboard_date"))?;
    let month = as_of
        .with_day(1)
        .ok_or_else(|| AppError::internal("dashboard_date"))?;
    let period = Period {
        fy: Some(fy),
        from,
        to,
    };
    let (sales_fy, _) = sales_and_cost(&conn, &period)?;
    let ledger_profit =
        profit_and_loss_for_period(&conn, Some(fy), Some(&period.from), Some(&period.to))?
            .net_profit;
    let input_tax: i64 = conn.query_row(
        "SELECT COALESCE(SUM(l.debit_paise - l.credit_paise), 0)
         FROM journal_entries e JOIN journal_lines l ON e.id=l.journal_entry_id
         WHERE e.financial_year_id=?1 AND e.entry_date BETWEEN ?2 AND ?3 AND l.account_id IN (?4,?5,?6,?7)",
        params![fy, period.from, period.to, accounts::INPUT_CGST, accounts::INPUT_SGST, accounts::INPUT_IGST, accounts::INPUT_CESS], |r| r.get(0))
        .map_err(|_| AppError::internal("dashboard_itc"))?;
    let control = |account, sign| -> Result<String, AppError> {
        conn.query_row(
            "SELECT COALESCE(SUM(?3 * (l.debit_paise - l.credit_paise)), 0)
             FROM journal_entries e JOIN journal_lines l ON e.id=l.journal_entry_id
             WHERE e.entry_date<=?1 AND l.account_id=?2",
            params![period.to, account, sign],
            |r| r.get(0),
        )
        .map(money_string)
        .map_err(|_| AppError::internal("dashboard_control"))
    };
    let low_stock: i64 = conn.query_row(
        "SELECT COUNT(*) FROM items i WHERE i.is_active=1 AND i.track_stock=1 AND i.is_service=0
           AND i.reorder_level>0 AND COALESCE((SELECT SUM(CASE WHEN m.direction='in'
           THEN m.quantity_thousandths ELSE -m.quantity_thousandths END) FROM stock_movements m
           WHERE i.id=m.item_id AND m.movement_date<=?1 AND m.warehouse_id='wh-main'),0)<=i.reorder_level*1000",
        [&period.to], |r| r.get(0)).map_err(|_| AppError::internal("dashboard_stock"))?;
    let production: i64 = conn.query_row("SELECT COUNT(*) FROM production_orders WHERE financial_year_id=?1 AND status='in_progress' AND start_date<=?2", params![fy, period.to], |r| r.get(0)).map_err(|_| AppError::internal("dashboard_production"))?;
    let mut recent = conn.prepare("SELECT id, COALESCE(doc_number, ''), doc_date, party_name_snapshot, grand_total_paise
        FROM sales_invoices WHERE financial_year_id=?1 AND status='issued' AND doc_type='sales_invoice' AND doc_date BETWEEN ?2 AND ?3
        ORDER BY doc_date DESC, issued_at DESC, id DESC LIMIT 5").map_err(|_| AppError::internal("dashboard_recent"))?;
    let recent_invoices = recent
        .query_map(params![fy, period.from, period.to], |r| {
            Ok(RecentInvoice {
                id: r.get(0)?,
                number: r.get(1)?,
                date: r.get(2)?,
                party: r.get(3)?,
                total: money_string(r.get(4)?),
            })
        })
        .and_then(Iterator::collect)
        .map_err(|_| AppError::internal("dashboard_recent"))?;
    let mut series = Vec::new();
    for back in (0..6).rev() {
        let start = month
            .checked_sub_months(Months::new(back))
            .ok_or_else(|| AppError::internal("dashboard_date"))?;
        let end = start
            .checked_add_months(Months::new(1))
            .and_then(|d| d.pred_opt())
            .ok_or_else(|| AppError::internal("dashboard_date"))?;
        let start_bound = start.to_string().max(period.from.clone());
        let end_bound = end.to_string().min(period.to.clone());
        if start_bound <= end_bound || back == 0 {
            let (sales, _) = sales_and_cost(
                &conn,
                &Period {
                    fy: Some(fy),
                    from: start_bound,
                    to: end_bound,
                },
            )?;
            series.push((start.format("%Y-%m").to_string(), sales));
        }
    }
    let sales_month = series.last().map_or(0, |(_, sales)| *sales);
    let scale = series
        .iter()
        .map(|(_, v)| i128::from(*v).abs())
        .max()
        .unwrap_or(1)
        .max(1);
    let trend = series
        .into_iter()
        .map(|(month, sales)| TrendPoint {
            month,
            sales: money_string(sales),
            height: format!("{}", (i128::from(sales).abs() * 100 + scale / 2) / scale),
        })
        .collect();
    Ok(Dashboard {
        as_of: period.to.clone(),
        sales_month: money_string(sales_month),
        sales_fy: money_string(sales_fy),
        receivables: control(accounts::ACCOUNTS_RECEIVABLE, 1)?,
        payables: control(accounts::ACCOUNTS_PAYABLE, -1)?,
        low_stock: low_stock.to_string(),
        eligible_itc: money_string(input_tax),
        production_in_progress: production.to_string(),
        ledger_profit,
        trend,
        recent_invoices,
    })
}
