// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Read-only accounting reports and three-way subledger reconciliations computed
//! exclusively from persisted `accounts`, `journal_entries`, `journal_lines`,
//! and operational subledger tables in Rust. Money crosses IPC as decimal strings.

use crate::{
    db::Database,
    services::{AppError, accounting::AccountDto},
};
use billing_core::{
    accounting::{AccountType, system_accounts},
    money_string,
    stock::stock_valuation_paise,
};
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, types::Value};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

fn opt_trimmed(v: Option<String>) -> Option<String> {
    v.and_then(|s| {
        let t = s.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_string())
        }
    })
}

fn validate_opt_date(date: Option<&str>, field: &str) -> Result<(), AppError> {
    if let Some(d) = date
        && (d.len() != 10 || NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err())
    {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: format!("Enter {field} in YYYY-MM-DD format."),
            fields: Some(BTreeMap::from([(
                field.to_string(),
                "Enter date in YYYY-MM-DD format.".to_string(),
            )])),
        });
    }
    Ok(())
}

// -----------------------------------------------------------------------------
// DTOs
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Type)]
pub struct AccountingPeriodInput {
    pub financial_year_id: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct TrialBalanceRowDto {
    pub account_id: String,
    pub code: String,
    pub name: String,
    pub account_type: String,
    pub is_system: bool,
    pub is_active: bool,
    pub total_debit: String,
    pub total_credit: String,
    pub net_debit: String,
    pub net_credit: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct TrialBalanceDto {
    pub rows: Vec<TrialBalanceRowDto>,
    pub total_debits: String,
    pub total_credits: String,
    pub total_net_debits: String,
    pub total_net_credits: String,
    pub is_balanced: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct AccountLedgerInput {
    pub account_id: String,
    pub financial_year_id: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AccountLedgerLineDto {
    pub line_id: String,
    pub entry_id: String,
    pub entry_date: String,
    pub source_doc_type: String,
    pub source_doc_id: String,
    pub narration: String,
    pub status: String,
    pub party_id: Option<String>,
    pub party_name: Option<String>,
    pub description: Option<String>,
    pub debit: String,
    pub credit: String,
    pub running_balance: String,
    pub running_side: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AccountLedgerDto {
    pub account: AccountDto,
    pub opening_balance: String,
    pub opening_side: String,
    pub period_debit: String,
    pub period_credit: String,
    pub closing_balance: String,
    pub closing_side: String,
    pub total_rows: u32,
    pub lines: Vec<AccountLedgerLineDto>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct DayBookInput {
    pub financial_year_id: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub source_doc_type: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct DayBookLineDto {
    pub line_id: String,
    pub line_no: u32,
    pub account_id: String,
    pub account_code: String,
    pub account_name: String,
    pub party_id: Option<String>,
    pub party_name: Option<String>,
    pub description: Option<String>,
    pub debit: String,
    pub credit: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct DayBookEntryDto {
    pub id: String,
    pub entry_date: String,
    pub source_doc_type: String,
    pub source_doc_id: String,
    pub narration: String,
    pub financial_year_id: Option<String>,
    pub status: String,
    pub reverses_entry_id: Option<String>,
    pub reversed_by_entry_id: Option<String>,
    pub reversal_reason: Option<String>,
    pub total_amount: String,
    pub created_at: String,
    pub lines: Vec<DayBookLineDto>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct DayBookDto {
    pub total: u32,
    pub total_debits: String,
    pub total_credits: String,
    pub entries: Vec<DayBookEntryDto>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StatementAccountRowDto {
    pub account_id: String,
    pub code: String,
    pub name: String,
    pub amount: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ProfitAndLossDto {
    pub income_rows: Vec<StatementAccountRowDto>,
    pub expense_rows: Vec<StatementAccountRowDto>,
    pub total_income: String,
    pub total_expenses: String,
    pub net_profit: String,
    pub is_profit: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct BalanceSheetInput {
    pub financial_year_id: Option<String>,
    pub as_of_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BalanceSheetDto {
    pub as_of_date: Option<String>,
    pub asset_rows: Vec<StatementAccountRowDto>,
    pub liability_rows: Vec<StatementAccountRowDto>,
    pub equity_rows: Vec<StatementAccountRowDto>,
    pub current_period_net_profit: String,
    pub total_assets: String,
    pub total_liabilities: String,
    pub total_equity: String,
    pub total_liabilities_and_equity: String,
    pub is_balanced: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ReceivablesReconciliationDto {
    pub gl_receivables: String,
    pub subledger_receivables: String,
    pub customer_opening_balances: String,
    pub open_invoices_outstanding: String,
    pub unallocated_customer_advances: String,
    pub difference: String,
    pub matched: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct InventoryReconciliationDto {
    pub gl_inventory: String,
    pub stock_valuation: String,
    pub production_rounding_remainder: String,
    pub gl_production_variance: String,
    pub difference: String,
    pub matched: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct GstReconciliationDto {
    pub gl_output_cgst: String,
    pub gl_output_sgst: String,
    pub gl_output_igst: String,
    pub gl_output_cess: String,
    pub summary_output_cgst: String,
    pub summary_output_sgst: String,
    pub summary_output_igst: String,
    pub summary_output_cess: String,
    pub output_difference: String,
    pub gl_rcm_payable: String,
    pub summary_rcm_payable: String,
    pub rcm_difference: String,
    pub gl_input_cgst: String,
    pub gl_input_sgst: String,
    pub gl_input_igst: String,
    pub gl_input_cess: String,
    pub summary_eligible_input_cgst: String,
    pub summary_eligible_input_sgst: String,
    pub summary_eligible_input_igst: String,
    pub summary_eligible_input_cess: String,
    pub input_difference: String,
    pub matched: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct AccountingReconciliationDto {
    pub trial_balance_balanced: bool,
    pub balance_sheet_balanced: bool,
    pub receivables: ReceivablesReconciliationDto,
    pub inventory: InventoryReconciliationDto,
    pub gst: GstReconciliationDto,
    pub all_reconciled: bool,
}

fn build_je_where(
    fy_id: Option<&str>,
    date_from: Option<&str>,
    date_to: Option<&str>,
) -> (String, Vec<Value>) {
    let mut conds = Vec::new();
    let mut params: Vec<Value> = Vec::new();
    if let Some(fy) = fy_id {
        conds.push("je.financial_year_id = ?".to_string());
        params.push(Value::Text(fy.to_string()));
    }
    if let Some(df) = date_from {
        conds.push("je.entry_date >= ?".to_string());
        params.push(Value::Text(df.to_string()));
    }
    if let Some(dt) = date_to {
        conds.push("je.entry_date <= ?".to_string());
        params.push(Value::Text(dt.to_string()));
    }
    if conds.is_empty() {
        ("1 = 1".to_string(), params)
    } else {
        (conds.join(" AND "), params)
    }
}

struct AccountTotalRow {
    id: String,
    code: String,
    name: String,
    account_type: String,
    is_system: bool,
    is_active: bool,
    debit_paise: i64,
    credit_paise: i64,
}

fn query_account_totals(
    conn: &Connection,
    fy_id: Option<&str>,
    date_from: Option<&str>,
    date_to: Option<&str>,
) -> Result<Vec<AccountTotalRow>, AppError> {
    let (je_where, params) = build_je_where(fy_id, date_from, date_to);
    let exact_sql = format!(
        "WITH filtered_lines AS (
            SELECT jl.account_id, jl.debit_paise, jl.credit_paise
            FROM journal_lines jl
            JOIN journal_entries je ON je.id = jl.journal_entry_id
            WHERE {je_where}
         )
         SELECT a.id, a.code, a.name, a.type, a.is_system, a.is_active,
                COALESCE(SUM(fl.debit_paise), 0) AS dr,
                COALESCE(SUM(fl.credit_paise), 0) AS cr
         FROM accounts a
         LEFT JOIN filtered_lines fl ON fl.account_id = a.id
         GROUP BY a.id
         ORDER BY a.code ASC"
    );
    let mut stmt = conn
        .prepare(&exact_sql)
        .map_err(|_| AppError::internal("acct_totals_prep"))?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            Ok(AccountTotalRow {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                account_type: r.get(3)?,
                is_system: r.get::<_, i64>(4)? != 0,
                is_active: r.get::<_, i64>(5)? != 0,
                debit_paise: r.get(6)?,
                credit_paise: r.get(7)?,
            })
        })
        .map_err(|_| AppError::internal("acct_totals_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("acct_totals_collect"))?;
    Ok(rows)
}

// -----------------------------------------------------------------------------
// Reports
// -----------------------------------------------------------------------------

pub fn get_trial_balance(
    db: &Database,
    input: AccountingPeriodInput,
) -> Result<TrialBalanceDto, AppError> {
    let fy = opt_trimmed(input.financial_year_id);
    let df = opt_trimmed(input.date_from);
    let dt = opt_trimmed(input.date_to);
    validate_opt_date(df.as_deref(), "date_from")?;
    validate_opt_date(dt.as_deref(), "date_to")?;

    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let raw = query_account_totals(&conn, fy.as_deref(), df.as_deref(), dt.as_deref())?;

    let mut rows = Vec::new();
    let mut tot_dr: i64 = 0;
    let mut tot_cr: i64 = 0;
    let mut tot_net_dr: i64 = 0;
    let mut tot_net_cr: i64 = 0;

    for row in raw {
        if !row.is_active && row.debit_paise == 0 && row.credit_paise == 0 {
            continue;
        }
        let diff = row.debit_paise - row.credit_paise;
        let (net_dr, net_cr) = if diff >= 0 { (diff, 0) } else { (0, -diff) };
        tot_dr += row.debit_paise;
        tot_cr += row.credit_paise;
        tot_net_dr += net_dr;
        tot_net_cr += net_cr;
        rows.push(TrialBalanceRowDto {
            account_id: row.id,
            code: row.code,
            name: row.name,
            account_type: row.account_type,
            is_system: row.is_system,
            is_active: row.is_active,
            total_debit: money_string(row.debit_paise),
            total_credit: money_string(row.credit_paise),
            net_debit: money_string(net_dr),
            net_credit: money_string(net_cr),
        });
    }

    Ok(TrialBalanceDto {
        rows,
        total_debits: money_string(tot_dr),
        total_credits: money_string(tot_cr),
        total_net_debits: money_string(tot_net_dr),
        total_net_credits: money_string(tot_net_cr),
        is_balanced: tot_dr == tot_cr && tot_net_dr == tot_net_cr,
    })
}

fn format_signed_side(signed_dr_minus_cr: i64) -> (String, &'static str) {
    if signed_dr_minus_cr >= 0 {
        (money_string(signed_dr_minus_cr), "Dr")
    } else {
        (money_string(-signed_dr_minus_cr), "Cr")
    }
}

pub fn get_account_ledger(
    db: &Database,
    input: AccountLedgerInput,
) -> Result<AccountLedgerDto, AppError> {
    let fy = opt_trimmed(input.financial_year_id);
    let df = opt_trimmed(input.date_from);
    let dt = opt_trimmed(input.date_to);
    validate_opt_date(df.as_deref(), "date_from")?;
    validate_opt_date(dt.as_deref(), "date_to")?;

    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let account: AccountDto = conn
        .query_row(
            "SELECT id, code, name, type, parent_id, is_system, is_active, created_at, updated_at
             FROM accounts WHERE id = ?1",
            [input.account_id.trim()],
            |r| {
                Ok(AccountDto {
                    id: r.get(0)?,
                    code: r.get(1)?,
                    name: r.get(2)?,
                    account_type: r.get(3)?,
                    parent_id: r.get(4)?,
                    is_system: r.get::<_, i64>(5)? != 0,
                    is_active: r.get::<_, i64>(6)? != 0,
                    created_at: r.get(7)?,
                    updated_at: r.get(8)?,
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("ledger_acct_lookup"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Account not found.".into(),
            fields: None,
        })?;

    // Opening balance before date_from (within optional FY)
    let mut open_signed: i64 = 0;
    if let Some(ref dfrom) = df {
        let mut conds = vec![
            "jl.account_id = ?".to_string(),
            "je.entry_date < ?".to_string(),
        ];
        let mut params: Vec<Value> =
            vec![Value::Text(account.id.clone()), Value::Text(dfrom.clone())];
        if let Some(ref f) = fy {
            conds.push("je.financial_year_id = ?".to_string());
            params.push(Value::Text(f.clone()));
        }
        let open_sql = format!(
            "SELECT COALESCE(SUM(jl.debit_paise - jl.credit_paise), 0)
             FROM journal_lines jl
             JOIN journal_entries je ON je.id = jl.journal_entry_id
             WHERE {}",
            conds.join(" AND ")
        );
        open_signed = conn
            .query_row(&open_sql, rusqlite::params_from_iter(params.iter()), |r| {
                r.get(0)
            })
            .map_err(|_| AppError::internal("acct_ledger_opening"))?;
    }

    let mut conds = vec!["jl.account_id = ?".to_string()];
    let mut params: Vec<Value> = vec![Value::Text(account.id.clone())];
    if let Some(ref f) = fy {
        conds.push("je.financial_year_id = ?".to_string());
        params.push(Value::Text(f.clone()));
    }
    if let Some(ref dfrom) = df {
        conds.push("je.entry_date >= ?".to_string());
        params.push(Value::Text(dfrom.clone()));
    }
    if let Some(ref dto) = dt {
        conds.push("je.entry_date <= ?".to_string());
        params.push(Value::Text(dto.clone()));
    }

    let sql = format!(
        "SELECT jl.id, je.id, je.entry_date, je.source_doc_type, je.source_doc_id,
                je.narration, je.status, jl.party_id, pt.name, jl.description,
                jl.debit_paise, jl.credit_paise
         FROM journal_lines jl
         JOIN journal_entries je ON je.id = jl.journal_entry_id
         LEFT JOIN parties pt ON pt.id = jl.party_id
         WHERE {}
         ORDER BY je.entry_date ASC, je.rowid ASC, jl.line_no ASC",
        conds.join(" AND ")
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("acct_ledger_prep"))?;
    let raw = stmt
        .query_map(rusqlite::params_from_iter(params.iter()), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, Option<String>>(8)?,
                r.get::<_, Option<String>>(9)?,
                r.get::<_, i64>(10)?,
                r.get::<_, i64>(11)?,
            ))
        })
        .map_err(|_| AppError::internal("acct_ledger_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("acct_ledger_collect"))?;

    let mut running = open_signed;
    let mut period_dr: i64 = 0;
    let mut period_cr: i64 = 0;
    let mut all_lines = Vec::with_capacity(raw.len());

    for (lid, eid, edate, stype, sid, narr, status, pid, pname, desc, dr, cr) in raw {
        period_dr += dr;
        period_cr += cr;
        running += dr - cr;
        let (bal_str, side) = format_signed_side(running);
        all_lines.push(AccountLedgerLineDto {
            line_id: lid,
            entry_id: eid,
            entry_date: edate,
            source_doc_type: stype,
            source_doc_id: sid,
            narration: narr,
            status,
            party_id: pid,
            party_name: pname,
            description: desc,
            debit: money_string(dr),
            credit: money_string(cr),
            running_balance: bal_str,
            running_side: side.to_string(),
        });
    }

    let total_rows = u32::try_from(all_lines.len()).unwrap_or(u32::MAX);
    let offset = usize::try_from(input.offset.unwrap_or(0)).unwrap_or(0);
    let limit = usize::try_from(input.limit.unwrap_or(200).clamp(1, 500)).unwrap_or(200);
    let paged = all_lines.into_iter().skip(offset).take(limit).collect();

    let (open_str, open_side) = format_signed_side(open_signed);
    let (close_str, close_side) = format_signed_side(running);

    Ok(AccountLedgerDto {
        account,
        opening_balance: open_str,
        opening_side: open_side.to_string(),
        period_debit: money_string(period_dr),
        period_credit: money_string(period_cr),
        closing_balance: close_str,
        closing_side: close_side.to_string(),
        total_rows,
        lines: paged,
    })
}

pub fn get_day_book(db: &Database, input: DayBookInput) -> Result<DayBookDto, AppError> {
    let fy = opt_trimmed(input.financial_year_id);
    let df = opt_trimmed(input.date_from);
    let dt = opt_trimmed(input.date_to);
    let src = opt_trimmed(input.source_doc_type);
    validate_opt_date(df.as_deref(), "date_from")?;
    validate_opt_date(dt.as_deref(), "date_to")?;

    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;

    let (mut where_sql, mut params) = build_je_where(fy.as_deref(), df.as_deref(), dt.as_deref());
    if let Some(ref s) = src {
        where_sql.push_str(" AND je.source_doc_type = ?");
        params.push(Value::Text(s.clone()));
    }

    let (total_i64, tot_dr, tot_cr): (i64, i64, i64) = conn
        .query_row(
            &format!(
                "SELECT COUNT(DISTINCT je.id),
                        COALESCE(SUM(jl.debit_paise), 0),
                        COALESCE(SUM(jl.credit_paise), 0)
                 FROM journal_entries je
                 JOIN journal_lines jl ON jl.journal_entry_id = je.id
                 WHERE {where_sql}"
            ),
            rusqlite::params_from_iter(params.iter()),
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| AppError::internal("day_book_totals"))?;

    let limit = i64::from(input.limit.unwrap_or(50).clamp(1, 200));
    let offset = i64::from(input.offset.unwrap_or(0));
    let mut paged_params = params;
    paged_params.push(Value::Integer(limit));
    paged_params.push(Value::Integer(offset));

    let entry_sql = format!(
        "SELECT je.id, je.entry_date, je.source_doc_type, je.source_doc_id, je.narration,
                je.financial_year_id, je.status, je.reverses_entry_id, je.reversed_by_entry_id,
                je.reversal_reason, je.created_at,
                COALESCE((SELECT SUM(jl.debit_paise) FROM journal_lines jl WHERE jl.journal_entry_id = je.id), 0)
         FROM journal_entries je
         WHERE {where_sql}
         ORDER BY je.entry_date DESC, je.rowid DESC
         LIMIT ? OFFSET ?"
    );
    let mut estmt = conn
        .prepare(&entry_sql)
        .map_err(|_| AppError::internal("day_book_entries_prep"))?;
    let mut entries = estmt
        .query_map(rusqlite::params_from_iter(paged_params.iter()), |r| {
            Ok(DayBookEntryDto {
                id: r.get(0)?,
                entry_date: r.get(1)?,
                source_doc_type: r.get(2)?,
                source_doc_id: r.get(3)?,
                narration: r.get(4)?,
                financial_year_id: r.get(5)?,
                status: r.get(6)?,
                reverses_entry_id: r.get(7)?,
                reversed_by_entry_id: r.get(8)?,
                reversal_reason: r.get(9)?,
                created_at: r.get(10)?,
                total_amount: money_string(r.get::<_, i64>(11)?),
                lines: vec![],
            })
        })
        .map_err(|_| AppError::internal("day_book_entries_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("day_book_entries_collect"))?;

    let mut lstmt = conn
        .prepare(
            "SELECT jl.id, jl.line_no, jl.account_id, a.code, a.name,
                    jl.party_id, pt.name, jl.description, jl.debit_paise, jl.credit_paise
             FROM journal_lines jl
             JOIN accounts a ON a.id = jl.account_id
             LEFT JOIN parties pt ON pt.id = jl.party_id
             WHERE jl.journal_entry_id = ?1
             ORDER BY jl.line_no ASC",
        )
        .map_err(|_| AppError::internal("day_book_lines_prep"))?;

    for entry in &mut entries {
        let lines = lstmt
            .query_map([&entry.id], |r| {
                Ok(DayBookLineDto {
                    line_id: r.get(0)?,
                    line_no: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(1),
                    account_id: r.get(2)?,
                    account_code: r.get(3)?,
                    account_name: r.get(4)?,
                    party_id: r.get(5)?,
                    party_name: r.get(6)?,
                    description: r.get(7)?,
                    debit: money_string(r.get::<_, i64>(8)?),
                    credit: money_string(r.get::<_, i64>(9)?),
                })
            })
            .map_err(|_| AppError::internal("day_book_lines_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("day_book_lines_collect"))?;
        entry.lines = lines;
    }

    Ok(DayBookDto {
        total: u32::try_from(total_i64).unwrap_or(u32::MAX),
        total_debits: money_string(tot_dr),
        total_credits: money_string(tot_cr),
        entries,
    })
}

pub fn get_profit_and_loss(
    db: &Database,
    input: AccountingPeriodInput,
) -> Result<ProfitAndLossDto, AppError> {
    let fy = opt_trimmed(input.financial_year_id);
    let df = opt_trimmed(input.date_from);
    let dt = opt_trimmed(input.date_to);
    validate_opt_date(df.as_deref(), "date_from")?;
    validate_opt_date(dt.as_deref(), "date_to")?;

    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    profit_and_loss_for_period(&conn, fy.as_deref(), df.as_deref(), dt.as_deref())
}

pub(super) fn profit_and_loss_for_period(
    conn: &Connection,
    fy: Option<&str>,
    from: Option<&str>,
    to: Option<&str>,
) -> Result<ProfitAndLossDto, AppError> {
    let raw = query_account_totals(conn, fy, from, to)?;

    let mut income_rows = Vec::new();
    let mut expense_rows = Vec::new();
    let mut total_income_paise: i64 = 0;
    let mut total_expenses_paise: i64 = 0;

    for row in raw {
        let Some(atype) = AccountType::parse(&row.account_type) else {
            continue;
        };
        let bal = atype.normal_balance_paise(row.debit_paise, row.credit_paise);
        if bal == 0 {
            continue;
        }
        match atype {
            AccountType::Income => {
                total_income_paise += bal;
                income_rows.push(StatementAccountRowDto {
                    account_id: row.id,
                    code: row.code,
                    name: row.name,
                    amount: money_string(bal),
                });
            }
            AccountType::Expense => {
                total_expenses_paise += bal;
                expense_rows.push(StatementAccountRowDto {
                    account_id: row.id,
                    code: row.code,
                    name: row.name,
                    amount: money_string(bal),
                });
            }
            _ => {}
        }
    }

    let net_profit_paise = total_income_paise - total_expenses_paise;
    Ok(ProfitAndLossDto {
        income_rows,
        expense_rows,
        total_income: money_string(total_income_paise),
        total_expenses: money_string(total_expenses_paise),
        net_profit: money_string(net_profit_paise),
        is_profit: net_profit_paise >= 0,
    })
}

pub fn get_balance_sheet(
    db: &Database,
    input: BalanceSheetInput,
) -> Result<BalanceSheetDto, AppError> {
    let fy = opt_trimmed(input.financial_year_id);
    let as_of = opt_trimmed(input.as_of_date);
    validate_opt_date(as_of.as_deref(), "as_of_date")?;

    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let raw = query_account_totals(&conn, fy.as_deref(), None, as_of.as_deref())?;

    let mut asset_rows = Vec::new();
    let mut liability_rows = Vec::new();
    let mut equity_rows = Vec::new();
    let mut tot_assets: i64 = 0;
    let mut tot_liabilities: i64 = 0;
    let mut tot_equity: i64 = 0;
    let mut tot_income: i64 = 0;
    let mut tot_expense: i64 = 0;

    for row in raw {
        let Some(atype) = AccountType::parse(&row.account_type) else {
            continue;
        };
        let bal = atype.normal_balance_paise(row.debit_paise, row.credit_paise);
        match atype {
            AccountType::Asset if bal != 0 => {
                tot_assets += bal;
                asset_rows.push(StatementAccountRowDto {
                    account_id: row.id,
                    code: row.code,
                    name: row.name,
                    amount: money_string(bal),
                });
            }
            AccountType::Liability if bal != 0 => {
                tot_liabilities += bal;
                liability_rows.push(StatementAccountRowDto {
                    account_id: row.id,
                    code: row.code,
                    name: row.name,
                    amount: money_string(bal),
                });
            }
            AccountType::Equity if bal != 0 => {
                tot_equity += bal;
                equity_rows.push(StatementAccountRowDto {
                    account_id: row.id,
                    code: row.code,
                    name: row.name,
                    amount: money_string(bal),
                });
            }
            AccountType::Income => tot_income += bal,
            AccountType::Expense => tot_expense += bal,
            _ => {}
        }
    }

    let net_profit_paise = tot_income - tot_expense;
    let equity_with_profit = tot_equity + net_profit_paise;
    let liab_and_eq = tot_liabilities + equity_with_profit;

    Ok(BalanceSheetDto {
        as_of_date: as_of,
        asset_rows,
        liability_rows,
        equity_rows,
        current_period_net_profit: money_string(net_profit_paise),
        total_assets: money_string(tot_assets),
        total_liabilities: money_string(tot_liabilities),
        total_equity: money_string(equity_with_profit),
        total_liabilities_and_equity: money_string(liab_and_eq),
        is_balanced: tot_assets == liab_and_eq,
    })
}

// -----------------------------------------------------------------------------
// Three-Way Reconciliation Check
// -----------------------------------------------------------------------------

fn gl_net_dr_minus_cr(conn: &Connection, account_id: &str) -> Result<i64, AppError> {
    conn.query_row(
        "SELECT COALESCE(SUM(debit_paise - credit_paise), 0)
         FROM journal_lines WHERE account_id = ?1",
        [account_id],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("recon_gl_balance"))
}

pub fn get_accounting_reconciliation(
    db: &Database,
) -> Result<AccountingReconciliationDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;

    // 0. Overall Trial Balance & Balance Sheet sanity
    let (tb_dr, tb_cr): (i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(debit_paise), 0), COALESCE(SUM(credit_paise), 0) FROM journal_lines",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::internal("recon_tb"))?;
    let trial_balance_balanced = tb_dr == tb_cr;

    // Assets == Liabilities + Equity + Net Profit across all accounts
    let bs_raw = query_account_totals(&conn, None, None, None)?;
    let (mut a_tot, mut l_tot, mut e_tot, mut inc_tot, mut exp_tot) =
        (0i64, 0i64, 0i64, 0i64, 0i64);
    for row in bs_raw {
        if let Some(atype) = AccountType::parse(&row.account_type) {
            let bal = atype.normal_balance_paise(row.debit_paise, row.credit_paise);
            match atype {
                AccountType::Asset => a_tot += bal,
                AccountType::Liability => l_tot += bal,
                AccountType::Equity => e_tot += bal,
                AccountType::Income => inc_tot += bal,
                AccountType::Expense => exp_tot += bal,
            }
        }
    }
    let balance_sheet_balanced = a_tot == (l_tot + e_tot + inc_tot - exp_tot);

    // 1. Receivables Reconciliation (GL 1110 vs Party Subledger)
    let gl_receivables = gl_net_dr_minus_cr(&conn, system_accounts::ACCOUNTS_RECEIVABLE)?;
    let customer_openings: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(
                CASE WHEN opening_balance_type = 'dr' THEN opening_balance_paise ELSE -opening_balance_paise END
             ), 0)
             FROM parties
             WHERE party_type = 'customer' OR (party_type = 'both' AND opening_balance_type = 'dr')",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("recon_cust_open"))?;
    let net_sales_ar: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(
                CASE WHEN doc_type = 'credit_note' THEN -grand_total_paise ELSE grand_total_paise END
             ), 0)
             FROM sales_invoices
             WHERE status = 'issued'
               AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note')",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("recon_sales_ar"))?;
    let net_receipts_settled: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_paise + tds_paise + discount_allowed_paise), 0)
             FROM payments
             WHERE payment_type = 'receipt' AND is_reversal = 0 AND status = 'posted'",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("recon_receipts_ar"))?;
    let unalloc_advances: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(
                p.amount_paise - COALESCE((SELECT SUM(pa.amount_paise) FROM payment_allocations pa WHERE pa.payment_id = p.id AND pa.is_active = 1), 0)
             ), 0)
             FROM payments p
             WHERE p.payment_type = 'receipt' AND p.is_reversal = 0 AND p.status = 'posted'",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("recon_adv_ar"))?;

    let subledger_receivables = customer_openings + net_sales_ar - net_receipts_settled;
    let open_invoices_outstanding = net_sales_ar - net_receipts_settled + unalloc_advances;
    let rec_diff = gl_receivables - subledger_receivables;

    // 2. Inventory Reconciliation (GL 1130 vs Stock Summary valuation + Production Rounding Remainder)
    let gl_inventory = gl_net_dr_minus_cr(&conn, system_accounts::INVENTORY)?;
    let mut stock_stmt = conn
        .prepare(
            "SELECT
                COALESCE((
                    SELECT SUM(CASE WHEN m.direction = 'in' THEN m.quantity_thousandths ELSE -m.quantity_thousandths END)
                    FROM stock_movements m
                    WHERE m.item_id = i.id AND m.warehouse_id = 'wh-main'
                ), 0) AS qty_thou,
                COALESCE((
                    SELECT m.running_wac_paise
                    FROM stock_movements m
                    WHERE m.item_id = i.id AND m.warehouse_id = 'wh-main'
                    ORDER BY m.rowid DESC LIMIT 1
                ), 0) AS wac_paise
             FROM items i
             WHERE i.is_active = 1 AND i.is_service = 0 AND i.track_stock = 1",
        )
        .map_err(|_| AppError::internal("recon_stock_prep"))?;
    let stock_rows = stock_stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
        .map_err(|_| AppError::internal("recon_stock_map"))?;
    let mut stock_valuation: i64 = 0;
    for r in stock_rows {
        let (qty_thou, wac) = r.map_err(|_| AppError::internal("recon_stock_row"))?;
        stock_valuation = stock_valuation.saturating_add(stock_valuation_paise(qty_thou, wac));
    }

    let prod_rounding_remainder: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(rounding_remainder_paise), 0)
             FROM production_orders WHERE status = 'completed'",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("recon_prod_rem"))?;
    let gl_prod_variance =
        gl_net_dr_minus_cr(&conn, system_accounts::PRODUCTION_ROUNDING_VARIANCE)?;
    let inv_diff = gl_inventory - stock_valuation;

    // 3. GST Reconciliation (Output CGST/SGST/IGST/Cess, RCM Payable, Eligible Input CGST/SGST/IGST/Cess)
    let gl_out_cgst = -gl_net_dr_minus_cr(&conn, system_accounts::OUTPUT_CGST)?;
    let gl_out_sgst = -gl_net_dr_minus_cr(&conn, system_accounts::OUTPUT_SGST)?;
    let gl_out_igst = -gl_net_dr_minus_cr(&conn, system_accounts::OUTPUT_IGST)?;
    let gl_out_cess = -gl_net_dr_minus_cr(&conn, system_accounts::OUTPUT_CESS)?;
    let (sum_out_cgst, sum_out_sgst, sum_out_igst, sum_out_cess): (i64, i64, i64, i64) = conn
        .query_row(
            "SELECT
                COALESCE(SUM(CASE WHEN doc_type = 'credit_note' THEN -total_cgst_paise ELSE total_cgst_paise END), 0),
                COALESCE(SUM(CASE WHEN doc_type = 'credit_note' THEN -total_sgst_paise ELSE total_sgst_paise END), 0),
                COALESCE(SUM(CASE WHEN doc_type = 'credit_note' THEN -total_igst_paise ELSE total_igst_paise END), 0),
                COALESCE(SUM(CASE WHEN doc_type = 'credit_note' THEN -total_cess_paise ELSE total_cess_paise END), 0)
             FROM sales_invoices
             WHERE status = 'issued'
               AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note')",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| AppError::internal("recon_gst_out"))?;
    let out_diff = (gl_out_cgst - sum_out_cgst).abs()
        + (gl_out_sgst - sum_out_sgst).abs()
        + (gl_out_igst - sum_out_igst).abs()
        + (gl_out_cess - sum_out_cess).abs();

    let gl_rcm = -gl_net_dr_minus_cr(&conn, system_accounts::OUTPUT_RCM_PAYABLE)?;
    let sum_rcm: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(CASE WHEN doc_type = 'purchase_return' THEN -total_tax_paise ELSE total_tax_paise END), 0)
             FROM purchase_bills
             WHERE status = 'posted' AND is_reverse_charge = 1
               AND doc_type IN ('purchase_bill', 'purchase_return')",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("recon_gst_rcm"))?;
    let rcm_diff = gl_rcm - sum_rcm;

    let gl_in_cgst = gl_net_dr_minus_cr(&conn, system_accounts::INPUT_CGST)?;
    let gl_in_sgst = gl_net_dr_minus_cr(&conn, system_accounts::INPUT_SGST)?;
    let gl_in_igst = gl_net_dr_minus_cr(&conn, system_accounts::INPUT_IGST)?;
    let gl_in_cess = gl_net_dr_minus_cr(&conn, system_accounts::INPUT_CESS)?;
    let (sum_in_cgst, sum_in_sgst, sum_in_igst, sum_in_cess): (i64, i64, i64, i64) = conn
        .query_row(
            "SELECT
                COALESCE(SUM(CASE WHEN pb.doc_type = 'purchase_return' THEN -l.cgst_paise ELSE l.cgst_paise END), 0),
                COALESCE(SUM(CASE WHEN pb.doc_type = 'purchase_return' THEN -l.sgst_paise ELSE l.sgst_paise END), 0),
                COALESCE(SUM(CASE WHEN pb.doc_type = 'purchase_return' THEN -l.igst_paise ELSE l.igst_paise END), 0),
                COALESCE(SUM(CASE WHEN pb.doc_type = 'purchase_return' THEN -l.cess_paise ELSE l.cess_paise END), 0)
             FROM purchase_bill_lines l
             JOIN purchase_bills pb ON pb.id = l.bill_id
             WHERE pb.status = 'posted' AND pb.doc_type IN ('purchase_bill', 'purchase_return')
               AND l.itc_eligibility = 'eligible'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .map_err(|_| AppError::internal("recon_gst_in"))?;
    let in_diff = (gl_in_cgst - sum_in_cgst).abs()
        + (gl_in_sgst - sum_in_sgst).abs()
        + (gl_in_igst - sum_in_igst).abs()
        + (gl_in_cess - sum_in_cess).abs();

    let rec_matched = rec_diff == 0;
    let inv_matched = inv_diff == 0;
    let gst_matched = out_diff == 0 && rcm_diff == 0 && in_diff == 0;

    Ok(AccountingReconciliationDto {
        trial_balance_balanced,
        balance_sheet_balanced,
        receivables: ReceivablesReconciliationDto {
            gl_receivables: money_string(gl_receivables),
            subledger_receivables: money_string(subledger_receivables),
            customer_opening_balances: money_string(customer_openings),
            open_invoices_outstanding: money_string(open_invoices_outstanding),
            unallocated_customer_advances: money_string(unalloc_advances),
            difference: money_string(rec_diff),
            matched: rec_matched,
        },
        inventory: InventoryReconciliationDto {
            gl_inventory: money_string(gl_inventory),
            stock_valuation: money_string(stock_valuation),
            production_rounding_remainder: money_string(prod_rounding_remainder),
            gl_production_variance: money_string(gl_prod_variance),
            difference: money_string(inv_diff),
            matched: inv_matched,
        },
        gst: GstReconciliationDto {
            gl_output_cgst: money_string(gl_out_cgst),
            gl_output_sgst: money_string(gl_out_sgst),
            gl_output_igst: money_string(gl_out_igst),
            gl_output_cess: money_string(gl_out_cess),
            summary_output_cgst: money_string(sum_out_cgst),
            summary_output_sgst: money_string(sum_out_sgst),
            summary_output_igst: money_string(sum_out_igst),
            summary_output_cess: money_string(sum_out_cess),
            output_difference: money_string(out_diff),
            gl_rcm_payable: money_string(gl_rcm),
            summary_rcm_payable: money_string(sum_rcm),
            rcm_difference: money_string(rcm_diff),
            gl_input_cgst: money_string(gl_in_cgst),
            gl_input_sgst: money_string(gl_in_sgst),
            gl_input_igst: money_string(gl_in_igst),
            gl_input_cess: money_string(gl_in_cess),
            summary_eligible_input_cgst: money_string(sum_in_cgst),
            summary_eligible_input_sgst: money_string(sum_in_sgst),
            summary_eligible_input_igst: money_string(sum_in_igst),
            summary_eligible_input_cess: money_string(sum_in_cess),
            input_difference: money_string(in_diff),
            matched: gst_matched,
        },
        all_reconciled: trial_balance_balanced
            && balance_sheet_balanced
            && rec_matched
            && inv_matched
            && gst_matched,
    })
}
