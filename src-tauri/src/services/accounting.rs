// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Double-entry accounting service: Chart of Accounts, transactional journal
//! posting (`post_journal_tx`), governed reversals, document hooks, and
//! idempotent historical backfill.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};

fn field_err(field: &str, message: &str) -> AppError {
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: message.to_string(),
        fields: Some(BTreeMap::from([(field.to_string(), message.to_string())])),
    }
}

fn validation_error(fields: BTreeMap<String, String>, message: &str) -> AppError {
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: message.to_string(),
        fields: Some(fields),
    }
}
use billing_core::{
    accounting::{
        AccountType, JournalLineSpec, PaymentJournalInput, ProductionJournalInput,
        PurchaseJournalInput, SalesJournalInput, build_payment_journal_lines,
        build_production_journal_lines, build_purchase_journal_lines, build_sales_journal_lines,
        invert_journal_lines, system_accounts, validate_balanced_lines,
    },
    stock::stock_valuation_paise,
};
use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Serialize, Type)]
pub struct AccountDto {
    pub id: String,
    pub code: String,
    pub name: String,
    pub account_type: String,
    pub parent_id: Option<String>,
    pub is_system: bool,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CreateAccountInput {
    pub code: String,
    pub name: String,
    /// `"asset"` | `"liability"` | `"equity"` | `"income"` | `"expense"`
    pub account_type: String,
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BackfillJournalsResult {
    pub entries_created: u32,
    pub entries_skipped: u32,
}

#[derive(Debug, Clone)]
pub struct PostJournalInput<'a> {
    pub entry_date: &'a str,
    pub source_doc_type: &'a str,
    pub source_doc_id: &'a str,
    pub narration: &'a str,
    pub financial_year_id: Option<&'a str>,
    pub reverses_entry_id: Option<&'a str>,
    pub idempotency_key: Option<&'a str>,
    pub lines: Vec<JournalLineSpec>,
    pub device_id: &'a str,
    pub now: &'a str,
    /// True only when backfilling historical posted records during migration/backfill.
    pub allow_locked_fy: bool,
}

fn validate_iso_date(date: &str) -> Result<NaiveDate, AppError> {
    if date.len() != 10 {
        return Err(field_err("entry_date", "Enter date in YYYY-MM-DD format."));
    }
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|_| field_err("entry_date", "Enter a valid calendar date."))
}

fn check_fy_unlocked_for_entry(
    tx: &Connection,
    entry_date: &str,
    fy_id: Option<&str>,
) -> Result<(), AppError> {
    if let Some(id) = fy_id {
        let locked: Option<bool> = tx
            .query_row(
                "SELECT is_locked != 0 FROM financial_years WHERE id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| AppError::internal("journal_fy_check"))?;
        if locked == Some(true) {
            return Err(AppError {
                code: "FY_LOCKED".into(),
                message: "This financial year is locked and cannot accept journal postings.".into(),
                fields: None,
            });
        }
    }

    let date_locked: bool = tx
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM financial_years
                WHERE is_locked = 1 AND ?1 >= start_date AND ?1 <= end_date
             )",
            [entry_date],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("journal_fy_date_check"))?;
    if date_locked {
        return Err(AppError {
            code: "FY_LOCKED".into(),
            message: "This financial year is locked and cannot accept journal postings.".into(),
            fields: None,
        });
    }
    Ok(())
}

fn resolve_fy_for_date(tx: &Connection, date: &str) -> Result<Option<String>, AppError> {
    let matched: Option<String> = tx
        .query_row(
            "SELECT id FROM financial_years WHERE ?1 >= start_date AND ?1 <= end_date ORDER BY is_active DESC LIMIT 1",
            [date],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("resolve_fy_date"))?;
    if matched.is_some() {
        return Ok(matched);
    }
    tx.query_row(
        "SELECT id FROM financial_years ORDER BY is_active DESC, start_date DESC LIMIT 1",
        [],
        |r| r.get(0),
    )
    .optional()
    .map_err(|_| AppError::internal("resolve_fy_fallback"))
}

fn resolve_opening_date_and_fy(
    tx: &Connection,
    fallback_date: &str,
) -> Result<(String, Option<String>), AppError> {
    let row: Option<(String, String)> = tx
        .query_row(
            "SELECT id, start_date FROM financial_years ORDER BY is_active DESC, start_date ASC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("resolve_opening_fy"))?;
    match row {
        Some((fy_id, start_date)) => Ok((start_date, Some(fy_id))),
        None => Ok((fallback_date.to_string(), None)),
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

/// Core transactional double-entry journal poster.
/// Must be called inside the caller's `TransactionBehavior::Immediate` transaction so no
/// business document commits without its balanced journal entry.
pub fn post_journal_tx(tx: &Connection, input: PostJournalInput<'_>) -> Result<String, AppError> {
    validate_iso_date(input.entry_date)?;
    if input.narration.trim().is_empty() {
        return Err(field_err("narration", "Journal narration is required."));
    }

    if let Some(idem) = input.idempotency_key
        && let Some(existing_id) = tx
            .query_row(
                "SELECT id FROM journal_entries WHERE idempotency_key = ?1",
                [idem],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|_| AppError::internal("journal_idem_lookup"))?
    {
        return Ok(existing_id);
    }

    if !input.allow_locked_fy {
        check_fy_unlocked_for_entry(tx, input.entry_date, input.financial_year_id)?;
    }

    let (expected_dr, expected_cr) =
        validate_balanced_lines(&input.lines).map_err(|e| AppError {
            code: "VALIDATION_ERROR".into(),
            message: e.to_string(),
            fields: None,
        })?;

    // Verify all referenced accounts exist (and are active unless backfilling)
    let mut checked_accounts = HashSet::new();
    for line in &input.lines {
        if !checked_accounts.insert(line.account_id.as_str()) {
            continue;
        }
        let row: Option<bool> = tx
            .query_row(
                "SELECT is_active != 0 FROM accounts WHERE id = ?1",
                [&line.account_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| AppError::internal("journal_account_lookup"))?;
        match row {
            None => {
                return Err(AppError {
                    code: "NOT_FOUND".into(),
                    message: format!("Ledger account {} does not exist.", line.account_id),
                    fields: None,
                });
            }
            Some(false) if !input.allow_locked_fy => {
                return Err(AppError {
                    code: "CONFLICT".into(),
                    message: format!("Ledger account {} is inactive.", line.account_id),
                    fields: None,
                });
            }
            _ => {}
        }
    }

    let entry_id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO journal_entries (
            id, entry_date, source_doc_type, source_doc_id, narration,
            financial_year_id, status, reverses_entry_id, reversed_by_entry_id,
            reversal_reason, idempotency_key, device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'posted', ?7, NULL, NULL, ?8, ?9, ?10, ?10)",
        params![
            entry_id,
            input.entry_date,
            input.source_doc_type,
            input.source_doc_id,
            input.narration.trim(),
            input.financial_year_id,
            input.reverses_entry_id,
            input.idempotency_key,
            input.device_id,
            input.now,
        ],
    )
    .map_err(|_| AppError::internal("insert_journal_entry"))?;

    for (idx, line) in input.lines.iter().enumerate() {
        let line_id = uuid::Uuid::now_v7().to_string();
        let line_no = i64::try_from(idx + 1).map_err(|_| AppError::internal("journal_line_no"))?;
        tx.execute(
            "INSERT INTO journal_lines (
                id, journal_entry_id, line_no, account_id, debit_paise, credit_paise,
                party_id, description, device_id, created_at, cost_centre_id
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                line_id,
                entry_id,
                line_no,
                line.account_id,
                line.debit_paise,
                line.credit_paise,
                line.party_id,
                line.description,
                input.device_id,
                input.now,
                line.cost_centre_id,
            ],
        )
        .map_err(|_| AppError::internal("insert_journal_line"))?;
    }

    // Deferred database-level balance verification inside the active transaction
    let (db_dr, db_cr): (i64, i64) = tx
        .query_row(
            "SELECT COALESCE(SUM(debit_paise), 0), COALESCE(SUM(credit_paise), 0)
             FROM journal_lines WHERE journal_entry_id = ?1",
            [&entry_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::internal("verify_journal_balance"))?;
    if db_dr != db_cr || db_dr != expected_dr || db_cr != expected_cr || db_dr <= 0 {
        return Err(AppError::internal("journal_balance_invariant_failed"));
    }

    record_audit(
        tx,
        "journal_entries",
        &entry_id,
        "create",
        Some(input.device_id),
        None,
        Some(
            &serde_json::json!({
                "entry_date": input.entry_date,
                "source_doc_type": input.source_doc_type,
                "source_doc_id": input.source_doc_id,
                "total_paise": db_dr,
                "line_count": input.lines.len(),
            })
            .to_string(),
        ),
        input.device_id,
    )
    .map_err(|_| AppError::internal("audit_journal_entry"))?;

    Ok(entry_id)
}

fn load_active_entry_and_lines(
    tx: &Connection,
    source_doc_type: &str,
    source_doc_id: &str,
) -> Result<Option<(String, Vec<JournalLineSpec>)>, AppError> {
    let entry_id: Option<String> = tx
        .query_row(
            "SELECT id FROM journal_entries
             WHERE source_doc_type = ?1 AND source_doc_id = ?2 AND status = 'posted'
             ORDER BY rowid DESC LIMIT 1",
            params![source_doc_type, source_doc_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("find_active_journal"))?;

    let Some(eid) = entry_id else {
        return Ok(None);
    };

    let mut stmt = tx
        .prepare(
            "SELECT account_id, debit_paise, credit_paise, party_id, description, cost_centre_id
             FROM journal_lines WHERE journal_entry_id = ?1 ORDER BY line_no ASC",
        )
        .map_err(|_| AppError::internal("load_journal_lines"))?;
    let lines = stmt
        .query_map([&eid], |r| {
            Ok(JournalLineSpec {
                account_id: r.get(0)?,
                debit_paise: r.get(1)?,
                credit_paise: r.get(2)?,
                party_id: r.get(3)?,
                description: r.get(4)?,
                cost_centre_id: r.get(5)?,
            })
        })
        .map_err(|_| AppError::internal("load_journal_lines_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("load_journal_lines_collect"))?;

    Ok(Some((eid, lines)))
}

struct ReverseEntryParams<'a> {
    orig_doc_type: &'a str,
    orig_doc_id: &'a str,
    rev_doc_type: &'a str,
    rev_doc_id: &'a str,
    rev_date: &'a str,
    narration: &'a str,
    reason: &'a str,
    financial_year_id: Option<&'a str>,
    idempotency_key: Option<&'a str>,
    inventory_diff_paise: i64,
    inventory_diff_counter_account: &'a str,
    device_id: &'a str,
    now: &'a str,
    allow_locked_fy: bool,
}

/// Adjusts an already-inverted entry's `INVENTORY` vs `counter_account` pair by `diff`
/// (positive `diff` increases Inventory Dr / decreases Inventory Cr), coalescing opposing
/// amounts cleanly so every line satisfies `debit > 0 XOR credit > 0`.
fn apply_inventory_diff_adjustment(
    lines: Vec<JournalLineSpec>,
    diff_paise: i64,
    counter_account: &str,
    desc: &str,
) -> Vec<JournalLineSpec> {
    if diff_paise == 0 {
        return lines;
    }
    let mut out = lines;
    // Track net signed delta per (account_id, party_id) only for INVENTORY & counter_account
    let mut inv_net: i64 = 0;
    let mut ctr_net: i64 = 0;
    let mut kept = Vec::with_capacity(out.len());
    for l in out.drain(..) {
        if l.account_id == system_accounts::INVENTORY && l.party_id.is_none() {
            inv_net += l.debit_paise - l.credit_paise;
        } else if l.account_id == counter_account && l.party_id.is_none() {
            ctr_net += l.debit_paise - l.credit_paise;
        } else {
            kept.push(l);
        }
    }
    inv_net += diff_paise;
    ctr_net -= diff_paise;

    if inv_net > 0 {
        kept.push(JournalLineSpec::debit(
            system_accounts::INVENTORY,
            inv_net,
            None,
            desc,
        ));
    } else if inv_net < 0 {
        kept.push(JournalLineSpec::credit(
            system_accounts::INVENTORY,
            -inv_net,
            None,
            desc,
        ));
    }

    if ctr_net > 0 {
        kept.push(JournalLineSpec::debit(counter_account, ctr_net, None, desc));
    } else if ctr_net < 0 {
        kept.push(JournalLineSpec::credit(
            counter_account,
            -ctr_net,
            None,
            desc,
        ));
    }
    kept
}

fn reverse_active_entry_tx(
    tx: &Connection,
    params_rev: ReverseEntryParams<'_>,
) -> Result<Option<String>, AppError> {
    if let Some(idem) = params_rev.idempotency_key
        && let Some(existing) = tx
            .query_row(
                "SELECT id FROM journal_entries WHERE idempotency_key = ?1",
                [idem],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|_| AppError::internal("rev_idem_lookup"))?
    {
        return Ok(Some(existing));
    }

    let Some((orig_entry_id, orig_lines)) =
        load_active_entry_and_lines(tx, params_rev.orig_doc_type, params_rev.orig_doc_id)?
    else {
        return Ok(None);
    };

    let mut rev_lines = invert_journal_lines(&orig_lines);
    if params_rev.inventory_diff_paise != 0 {
        rev_lines = apply_inventory_diff_adjustment(
            rev_lines,
            params_rev.inventory_diff_paise,
            params_rev.inventory_diff_counter_account,
            "Inventory cancellation valuation sync",
        );
    }

    let rev_entry_id = post_journal_tx(
        tx,
        PostJournalInput {
            entry_date: params_rev.rev_date,
            source_doc_type: params_rev.rev_doc_type,
            source_doc_id: params_rev.rev_doc_id,
            narration: params_rev.narration,
            financial_year_id: params_rev.financial_year_id,
            reverses_entry_id: Some(&orig_entry_id),
            idempotency_key: params_rev.idempotency_key,
            lines: rev_lines,
            device_id: params_rev.device_id,
            now: params_rev.now,
            allow_locked_fy: params_rev.allow_locked_fy,
        },
    )?;

    tx.execute(
        "UPDATE journal_entries
         SET status = 'reversed', reversed_by_entry_id = ?1, reversal_reason = ?2, updated_at = ?3
         WHERE id = ?4",
        params![
            rev_entry_id,
            params_rev.reason.trim(),
            params_rev.now,
            orig_entry_id
        ],
    )
    .map_err(|_| AppError::internal("mark_journal_reversed"))?;

    record_audit(
        tx,
        "journal_entries",
        &orig_entry_id,
        "update",
        Some(params_rev.device_id),
        Some(&serde_json::json!({ "status": "posted" }).to_string()),
        Some(
            &serde_json::json!({
                "status": "reversed",
                "reversed_by_entry_id": rev_entry_id,
                "reversal_reason": params_rev.reason.trim(),
            })
            .to_string(),
        ),
        params_rev.device_id,
    )
    .map_err(|_| AppError::internal("audit_reverse_journal"))?;

    Ok(Some(rev_entry_id))
}

/// Computes exact signed valuation change `(V_after - V_before)` across `stock_movements`
/// belonging to `(source_doc_type, source_doc_id)`, returning `(net_signed_delta, in_delta, out_delta)`.
fn stock_deltas_for_source_tx(
    tx: &Connection,
    source_doc_type: &str,
    source_doc_id: &str,
) -> Result<(i64, i64, i64), AppError> {
    let mut stmt = tx
        .prepare(
            "SELECT rowid, item_id, warehouse_id, direction, running_stock_thousandths, running_wac_paise
             FROM stock_movements
             WHERE source_doc_type = ?1 AND source_doc_id = ?2
             ORDER BY rowid ASC",
        )
        .map_err(|_| AppError::internal("query_src_movements"))?;

    let rows: Vec<(i64, String, String, String, i64, i64)> = stmt
        .query_map(params![source_doc_type, source_doc_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .map_err(|_| AppError::internal("query_src_movements_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("query_src_movements_collect"))?;

    let mut net_signed: i64 = 0;
    let mut in_delta: i64 = 0;
    let mut out_delta: i64 = 0;

    for (rowid, item_id, wh_id, direction, curr_stock, curr_wac) in rows {
        let prev: Option<(i64, i64)> = tx
            .query_row(
                "SELECT running_stock_thousandths, running_wac_paise
                 FROM stock_movements
                 WHERE item_id = ?1 AND warehouse_id = ?2 AND rowid < ?3
                 ORDER BY rowid DESC LIMIT 1",
                params![item_id, wh_id, rowid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("prev_stock_movement"))?;
        let (prev_stock, prev_wac) = prev.unwrap_or((0, 0));
        let v_before = stock_valuation_paise(prev_stock, prev_wac);
        let v_after = stock_valuation_paise(curr_stock, curr_wac);
        let delta = v_after - v_before;
        net_signed += delta;
        if direction == "in" {
            in_delta += v_after - v_before;
        } else {
            out_delta += v_before - v_after;
        }
    }

    Ok((net_signed, in_delta, out_delta))
}

fn stock_delta_for_movement_id_tx(tx: &Connection, movement_id: &str) -> Result<i64, AppError> {
    let row: Option<(i64, String, String, i64, i64)> = tx
        .query_row(
            "SELECT rowid, item_id, warehouse_id, running_stock_thousandths, running_wac_paise
             FROM stock_movements WHERE id = ?1",
            [movement_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("mov_delta_lookup"))?;

    let Some((rowid, item_id, wh_id, curr_stock, curr_wac)) = row else {
        return Ok(0);
    };
    let prev: Option<(i64, i64)> = tx
        .query_row(
            "SELECT running_stock_thousandths, running_wac_paise
             FROM stock_movements
             WHERE item_id = ?1 AND warehouse_id = ?2 AND rowid < ?3
             ORDER BY rowid DESC LIMIT 1",
            params![item_id, wh_id, rowid],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("prev_mov_delta_lookup"))?;
    let (prev_stock, prev_wac) = prev.unwrap_or((0, 0));
    Ok(stock_valuation_paise(curr_stock, curr_wac) - stock_valuation_paise(prev_stock, prev_wac))
}

// -----------------------------------------------------------------------------
// Chart of Accounts CRUD
// -----------------------------------------------------------------------------

fn map_account_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AccountDto> {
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
}

pub fn list_accounts(db: &Database, active_only: bool) -> Result<Vec<AccountDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let sql = if active_only {
        "SELECT id, code, name, type, parent_id, is_system, is_active, created_at, updated_at
         FROM accounts WHERE is_active = 1 ORDER BY code ASC"
    } else {
        "SELECT id, code, name, type, parent_id, is_system, is_active, created_at, updated_at
         FROM accounts ORDER BY code ASC"
    };
    let mut stmt = conn
        .prepare(sql)
        .map_err(|_| AppError::internal("list_accounts_prep"))?;
    let rows = stmt
        .query_map([], map_account_row)
        .map_err(|_| AppError::internal("list_accounts_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_accounts_collect"))?;
    Ok(rows)
}

pub fn create_account(db: &Database, input: CreateAccountInput) -> Result<AccountDto, AppError> {
    let mut fields = BTreeMap::new();
    let code = input.code.trim().to_owned();
    let name = input.name.trim().to_owned();
    if code.is_empty() || code.len() > 24 {
        fields.insert(
            "code".into(),
            "Enter an account code (1–24 characters).".into(),
        );
    }
    if name.is_empty() || name.len() > 120 {
        fields.insert(
            "name".into(),
            "Enter an account name (1–120 characters).".into(),
        );
    }
    let parsed_type = AccountType::parse(&input.account_type);
    if parsed_type.is_none() {
        fields.insert(
            "account_type".into(),
            "Select asset, liability, equity, income, or expense.".into(),
        );
    }
    if !fields.is_empty() {
        return Err(validation_error(
            fields,
            "Please fix the highlighted fields.",
        ));
    }
    let acct_type = parsed_type.unwrap();

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("create_acct_tx"))?;

    let code_exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE code = ?1)",
            [&code],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("acct_code_dup"))?;
    if code_exists {
        return Err(field_err(
            "code",
            "An account with this code already exists.",
        ));
    }
    let name_exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE lower(trim(name)) = lower(trim(?1)))",
            [&name],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("acct_name_dup"))?;
    if name_exists {
        return Err(field_err(
            "name",
            "An account with this name already exists.",
        ));
    }

    let parent_id = input
        .parent_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(ref pid) = parent_id {
        let p_type: Option<(String, bool)> = tx
            .query_row(
                "SELECT type, is_active != 0 FROM accounts WHERE id = ?1",
                [pid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("acct_parent_check"))?;
        match p_type {
            None => return Err(field_err("parent_id", "Parent account does not exist.")),
            Some((_, false)) => return Err(field_err("parent_id", "Parent account is inactive.")),
            Some((t, true)) if t != acct_type.as_str() => {
                return Err(field_err(
                    "parent_id",
                    "Parent account must have the same account type.",
                ));
            }
            _ => {}
        }
    }

    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO accounts (id, code, name, type, parent_id, is_system, is_active, device_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 0, 1, ?6, ?7, ?7)",
        params![id, code, name, acct_type.as_str(), parent_id, dev_id, now],
    )
    .map_err(|_| AppError::internal("insert_account"))?;

    record_audit(
        &tx,
        "accounts",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "code": code,
                "name": name,
                "type": acct_type.as_str(),
                "parent_id": parent_id,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_create_account"))?;

    tx.commit()
        .map_err(|_| AppError::internal("commit_create_account"))?;

    conn.query_row(
        "SELECT id, code, name, type, parent_id, is_system, is_active, created_at, updated_at
         FROM accounts WHERE id = ?1",
        [&id],
        map_account_row,
    )
    .map_err(|_| AppError::internal("fetch_created_account"))
}

pub fn set_account_active(
    db: &Database,
    id: String,
    is_active: bool,
) -> Result<AccountDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("acct_active_tx"))?;

    let existing = tx
        .query_row(
            "SELECT id, code, name, type, parent_id, is_system, is_active, created_at, updated_at
             FROM accounts WHERE id = ?1",
            [&id],
            map_account_row,
        )
        .optional()
        .map_err(|_| AppError::internal("acct_lookup"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Account not found.".into(),
            fields: None,
        })?;

    if existing.is_system && !is_active {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "System accounts cannot be deactivated.".into(),
            fields: None,
        });
    }

    tx.execute(
        "UPDATE accounts SET is_active = ?1, updated_at = ?2 WHERE id = ?3",
        params![i64::from(is_active), now, id],
    )
    .map_err(|_| AppError::internal("acct_active_update"))?;

    record_audit(
        &tx,
        "accounts",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "is_active": existing.is_active }).to_string()),
        Some(&serde_json::json!({ "is_active": is_active }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_acct_active"))?;

    tx.commit()
        .map_err(|_| AppError::internal("acct_active_commit"))?;

    conn.query_row(
        "SELECT id, code, name, type, parent_id, is_system, is_active, created_at, updated_at
         FROM accounts WHERE id = ?1",
        [&id],
        map_account_row,
    )
    .map_err(|_| AppError::internal("fetch_acct_active"))
}

// -----------------------------------------------------------------------------
// Document Journal Posting Hooks (shared by live services & backfill)
// -----------------------------------------------------------------------------

pub fn sync_party_opening_journal_tx(
    tx: &Connection,
    party_id: &str,
    dev_id: &str,
    now: &str,
    allow_locked_fy: bool,
) -> Result<(), AppError> {
    let party_row: Option<(String, String, i64, String)> = tx
        .query_row(
            "SELECT name, party_type, opening_balance_paise, opening_balance_type
             FROM parties WHERE id = ?1",
            [party_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("party_opening_lookup"))?;

    let Some((name, party_type, amt_paise, ob_type)) = party_row else {
        return Ok(());
    };

    let target_lines: Vec<JournalLineSpec> = if amt_paise > 0 {
        let is_ar_side = party_type == "customer" || (party_type == "both" && ob_type == "dr");
        let (dr_acct, cr_acct) = if is_ar_side {
            if ob_type == "dr" {
                (
                    system_accounts::ACCOUNTS_RECEIVABLE,
                    system_accounts::OPENING_BALANCE_EQUITY,
                )
            } else {
                (
                    system_accounts::OPENING_BALANCE_EQUITY,
                    system_accounts::ACCOUNTS_RECEIVABLE,
                )
            }
        } else if ob_type == "cr" {
            (
                system_accounts::OPENING_BALANCE_EQUITY,
                system_accounts::ACCOUNTS_PAYABLE,
            )
        } else {
            (
                system_accounts::ACCOUNTS_PAYABLE,
                system_accounts::OPENING_BALANCE_EQUITY,
            )
        };
        vec![
            JournalLineSpec::debit(
                dr_acct,
                amt_paise,
                if dr_acct == system_accounts::ACCOUNTS_RECEIVABLE
                    || dr_acct == system_accounts::ACCOUNTS_PAYABLE
                {
                    Some(party_id.to_string())
                } else {
                    None
                },
                format!("Opening balance: {name}"),
            ),
            JournalLineSpec::credit(
                cr_acct,
                amt_paise,
                if cr_acct == system_accounts::ACCOUNTS_RECEIVABLE
                    || cr_acct == system_accounts::ACCOUNTS_PAYABLE
                {
                    Some(party_id.to_string())
                } else {
                    None
                },
                format!("Opening balance: {name}"),
            ),
        ]
    } else {
        vec![]
    };

    if let Some((_, existing_lines)) = load_active_entry_and_lines(tx, "party_opening", party_id)? {
        let same_shape = existing_lines.len() == target_lines.len()
            && existing_lines
                .iter()
                .zip(target_lines.iter())
                .all(|(a, b)| {
                    a.account_id == b.account_id
                        && a.debit_paise == b.debit_paise
                        && a.credit_paise == b.credit_paise
                        && a.party_id == b.party_id
                });
        if same_shape {
            return Ok(());
        }
        let (rev_date, fy_id) = resolve_opening_date_and_fy(tx, &now[..10])?;
        reverse_active_entry_tx(
            tx,
            ReverseEntryParams {
                orig_doc_type: "party_opening",
                orig_doc_id: party_id,
                rev_doc_type: "party_opening",
                rev_doc_id: party_id,
                rev_date: &rev_date,
                narration: &format!("Party opening balance updated: {name}"),
                reason: "Party opening balance updated",
                financial_year_id: fy_id.as_deref(),
                idempotency_key: None,
                inventory_diff_paise: 0,
                inventory_diff_counter_account: system_accounts::OPENING_BALANCE_EQUITY,
                device_id: dev_id,
                now,
                allow_locked_fy,
            },
        )?;
    }

    if !target_lines.is_empty() {
        let (entry_date, fy_id) = resolve_opening_date_and_fy(tx, &now[..10])?;
        post_journal_tx(
            tx,
            PostJournalInput {
                entry_date: &entry_date,
                source_doc_type: "party_opening",
                source_doc_id: party_id,
                narration: &format!("Opening balance for {name}"),
                financial_year_id: fy_id.as_deref(),
                reverses_entry_id: None,
                idempotency_key: None,
                lines: target_lines,
                device_id: dev_id,
                now,
                allow_locked_fy,
            },
        )?;
    }
    Ok(())
}

pub fn post_sales_journal_tx(
    tx: &Connection,
    invoice_id: &str,
    dev_id: &str,
    now: &str,
    allow_locked_fy: bool,
) -> Result<bool, AppError> {
    let row = tx
        .query_row(
            "SELECT doc_type, COALESCE(doc_number, id), doc_date, financial_year_id, party_id,
                    total_taxable_paise, total_cgst_paise, total_sgst_paise, total_igst_paise,
                    total_cess_paise, round_off_paise, grand_total_paise
             FROM sales_invoices WHERE id = ?1",
            [invoice_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, i64>(10)?,
                    r.get::<_, i64>(11)?,
                ))
            },
        )
        .map_err(|_| AppError::internal("sales_journal_lookup"))?;

    let (
        doc_type,
        doc_number,
        doc_date,
        fy_id,
        party_id,
        taxable,
        cgst,
        sgst,
        igst,
        cess,
        round_off,
        grand_total,
    ) = row;

    let (_, in_delta, out_delta) = stock_deltas_for_source_tx(tx, &doc_type, invoice_id)?;
    let stock_delta = if doc_type == "credit_note" {
        in_delta
    } else {
        out_delta
    };

    let mut lines = build_sales_journal_lines(&SalesJournalInput {
        doc_type: doc_type.clone(),
        party_id,
        doc_label: doc_number.clone(),
        total_taxable_paise: taxable,
        total_cgst_paise: cgst,
        total_sgst_paise: sgst,
        total_igst_paise: igst,
        total_cess_paise: cess,
        round_off_paise: round_off,
        grand_total_paise: grand_total,
        stock_valuation_delta_paise: stock_delta,
    });
    if lines.is_empty() {
        return Ok(false);
    }
    // B14: carry the cost centre tag from the sales document onto its journal lines.
    if let Some(cc) = tx
        .query_row(
            "SELECT cost_centre_id FROM sales_invoices WHERE id = ?1",
            [invoice_id],
            |r| r.get::<_, Option<String>>(0),
        )
        .optional()
        .map_err(|_| AppError::internal("sales_journal_cost_centre"))?
        .flatten()
    {
        for line in &mut lines {
            line.cost_centre_id = Some(cc.clone());
        }
    }

    let idem = format!("je:{doc_type}:{invoice_id}");
    post_journal_tx(
        tx,
        PostJournalInput {
            entry_date: &doc_date,
            source_doc_type: &doc_type,
            source_doc_id: invoice_id,
            narration: &format!("{} {}", doc_type.replace('_', " "), doc_number),
            financial_year_id: Some(&fy_id),
            reverses_entry_id: None,
            idempotency_key: Some(&idem),
            lines,
            device_id: dev_id,
            now,
            allow_locked_fy,
        },
    )?;
    Ok(true)
}

pub fn post_sales_cancel_journal_tx(
    tx: &Connection,
    invoice_id: &str,
    reason: &str,
    dev_id: &str,
    now: &str,
    allow_locked_fy: bool,
) -> Result<bool, AppError> {
    let row = tx
        .query_row(
            "SELECT doc_type, COALESCE(doc_number, id), doc_date, financial_year_id
             FROM sales_invoices WHERE id = ?1",
            [invoice_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            },
        )
        .map_err(|_| AppError::internal("sales_cancel_journal_lookup"))?;
    let (doc_type, doc_number, doc_date, fy_id) = row;
    let cancel_type = format!("{doc_type}_cancel");

    let Some((_, orig_lines)) = load_active_entry_and_lines(tx, &doc_type, invoice_id)? else {
        return Ok(false);
    };
    let orig_inv_signed: i64 = orig_lines
        .iter()
        .filter(|l| l.account_id == system_accounts::INVENTORY)
        .map(|l| l.debit_paise - l.credit_paise)
        .sum();
    let (actual_cancel_signed, _, _) = stock_deltas_for_source_tx(tx, &cancel_type, invoice_id)?;
    let inv_diff = actual_cancel_signed - (-orig_inv_signed);

    let idem = format!("je:{cancel_type}:{invoice_id}");
    let rev = reverse_active_entry_tx(
        tx,
        ReverseEntryParams {
            orig_doc_type: &doc_type,
            orig_doc_id: invoice_id,
            rev_doc_type: &cancel_type,
            rev_doc_id: invoice_id,
            rev_date: &doc_date,
            narration: &format!(
                "Cancel {} {}: {}",
                doc_type.replace('_', " "),
                doc_number,
                reason
            ),
            reason,
            financial_year_id: Some(&fy_id),
            idempotency_key: Some(&idem),
            inventory_diff_paise: inv_diff,
            inventory_diff_counter_account: system_accounts::COGS,
            device_id: dev_id,
            now,
            allow_locked_fy,
        },
    )?;
    Ok(rev.is_some())
}

pub fn post_purchase_journal_tx(
    tx: &Connection,
    bill_id: &str,
    dev_id: &str,
    now: &str,
    allow_locked_fy: bool,
) -> Result<bool, AppError> {
    let hdr = tx
        .query_row(
            "SELECT doc_type, COALESCE(doc_number, vendor_invoice_no), bill_date, financial_year_id,
                    vendor_id, is_reverse_charge, total_tax_paise, round_off_paise, vendor_payable_paise
             FROM purchase_bills WHERE id = ?1",
            [bill_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)? != 0,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                ))
            },
        )
        .map_err(|_| AppError::internal("purchase_journal_lookup"))?;

    let (
        doc_type,
        doc_label,
        bill_date,
        fy_id,
        vendor_id,
        is_rcm,
        total_tax_paise,
        round_off_paise,
        vendor_payable_paise,
    ) = hdr;

    let mut stmt = tx
        .prepare(
            "SELECT l.is_service_snapshot, i.track_stock, l.taxable_value_paise,
                    l.cgst_paise, l.sgst_paise, l.igst_paise, l.cess_paise, l.total_tax_paise,
                    l.itc_eligibility
             FROM purchase_bill_lines l
             JOIN items i ON i.id = l.item_id
             WHERE l.bill_id = ?1
             ORDER BY l.line_no ASC",
        )
        .map_err(|_| AppError::internal("purchase_journal_lines_prep"))?;

    let mut stock_goods_cost_paise: i64 = 0;
    let mut service_expense_cost_paise: i64 = 0;
    let mut eligible_cgst_paise: i64 = 0;
    let mut eligible_sgst_paise: i64 = 0;
    let mut eligible_igst_paise: i64 = 0;
    let mut eligible_cess_paise: i64 = 0;

    let line_rows = stmt
        .query_map([bill_id], |r| {
            Ok((
                r.get::<_, i64>(0)? != 0,
                r.get::<_, i64>(1)? != 0,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, String>(8)?,
            ))
        })
        .map_err(|_| AppError::internal("purchase_journal_lines_map"))?;

    for r in line_rows {
        let (is_service, track_stock, taxable, cgst, sgst, igst, cess, line_tax, elig) =
            r.map_err(|_| AppError::internal("purchase_journal_lines_row"))?;
        let line_cost = if elig == "eligible" {
            eligible_cgst_paise += cgst;
            eligible_sgst_paise += sgst;
            eligible_igst_paise += igst;
            eligible_cess_paise += cess;
            taxable
        } else {
            // Blocked 17(5) and ineligible ITC are added to the purchase line cost.
            taxable + line_tax
        };
        if !is_service && track_stock {
            stock_goods_cost_paise += line_cost;
        } else {
            service_expense_cost_paise += line_cost;
        }
    }

    let (_, in_delta, out_delta) = stock_deltas_for_source_tx(tx, &doc_type, bill_id)?;
    let stock_delta = if doc_type == "purchase_return" {
        out_delta
    } else {
        in_delta
    };

    let mut lines = build_purchase_journal_lines(&PurchaseJournalInput {
        doc_type: doc_type.clone(),
        vendor_id,
        doc_label: doc_label.clone(),
        is_reverse_charge: is_rcm,
        stock_goods_cost_paise,
        stock_valuation_delta_paise: stock_delta,
        service_expense_cost_paise,
        eligible_cgst_paise,
        eligible_sgst_paise,
        eligible_igst_paise,
        eligible_cess_paise,
        total_tax_paise,
        round_off_paise,
        vendor_payable_paise,
    });
    // B14: a purchase bill's free-text cost centre maps to a cost centre master row by name or code.
    let cc: Option<String> = tx
        .query_row(
            "SELECT cc.id FROM purchase_bills pb JOIN cost_centres cc
               ON lower(trim(cc.name)) = lower(trim(COALESCE(pb.cost_centre, '')))
               OR lower(trim(COALESCE(cc.code, ''))) = lower(trim(COALESCE(pb.cost_centre, '')))
             WHERE pb.id = ?1 AND length(trim(COALESCE(pb.cost_centre, ''))) > 0
             LIMIT 1",
            [bill_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("purchase_journal_cost_centre"))?;
    if let Some(cc) = cc {
        for line in &mut lines {
            line.cost_centre_id = Some(cc.clone());
        }
    }
    if lines.is_empty() {
        return Ok(false);
    }

    let idem = format!("je:{doc_type}:{bill_id}");
    post_journal_tx(
        tx,
        PostJournalInput {
            entry_date: &bill_date,
            source_doc_type: &doc_type,
            source_doc_id: bill_id,
            narration: &format!("{} {}", doc_type.replace('_', " "), doc_label),
            financial_year_id: Some(&fy_id),
            reverses_entry_id: None,
            idempotency_key: Some(&idem),
            lines,
            device_id: dev_id,
            now,
            allow_locked_fy,
        },
    )?;
    Ok(true)
}

pub fn post_purchase_cancel_journal_tx(
    tx: &Connection,
    bill_id: &str,
    reason: &str,
    dev_id: &str,
    now: &str,
    allow_locked_fy: bool,
) -> Result<bool, AppError> {
    let hdr = tx
        .query_row(
            "SELECT doc_type, COALESCE(doc_number, vendor_invoice_no), bill_date, financial_year_id
             FROM purchase_bills WHERE id = ?1",
            [bill_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            },
        )
        .map_err(|_| AppError::internal("purchase_cancel_journal_lookup"))?;
    let (doc_type, doc_label, bill_date, fy_id) = hdr;
    let cancel_type = format!("{doc_type}_cancel");

    let Some((_, orig_lines)) = load_active_entry_and_lines(tx, &doc_type, bill_id)? else {
        return Ok(false);
    };
    let orig_inv_signed: i64 = orig_lines
        .iter()
        .filter(|l| l.account_id == system_accounts::INVENTORY)
        .map(|l| l.debit_paise - l.credit_paise)
        .sum();
    let (actual_cancel_signed, _, _) = stock_deltas_for_source_tx(tx, &cancel_type, bill_id)?;
    let inv_diff = actual_cancel_signed - (-orig_inv_signed);

    let idem = format!("je:{cancel_type}:{bill_id}");
    let rev = reverse_active_entry_tx(
        tx,
        ReverseEntryParams {
            orig_doc_type: &doc_type,
            orig_doc_id: bill_id,
            rev_doc_type: &cancel_type,
            rev_doc_id: bill_id,
            rev_date: &bill_date,
            narration: &format!(
                "Cancel {} {}: {}",
                doc_type.replace('_', " "),
                doc_label,
                reason
            ),
            reason,
            financial_year_id: Some(&fy_id),
            idempotency_key: Some(&idem),
            inventory_diff_paise: inv_diff,
            inventory_diff_counter_account: system_accounts::ROUND_OFF,
            device_id: dev_id,
            now,
            allow_locked_fy,
        },
    )?;
    Ok(rev.is_some())
}

pub fn post_payment_journal_tx(
    tx: &Connection,
    payment_id: &str,
    dev_id: &str,
    now: &str,
    allow_locked_fy: bool,
) -> Result<bool, AppError> {
    let row = tx
        .query_row(
            "SELECT payment_type, mode, party_id, doc_number, payment_date, financial_year_id,
                    amount_paise, tds_paise, discount_allowed_paise, bank_account
             FROM payments WHERE id = ?1",
            [payment_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, Option<String>>(9)?,
                ))
            },
        )
        .map_err(|_| AppError::internal("payment_journal_lookup"))?;

    let (
        payment_type,
        mode,
        party_id,
        doc_number,
        payment_date,
        fy_id,
        amount,
        tds,
        disc,
        bank_account,
    ) = row;
    // B10: a payment naming a mapped bank account posts to that account's
    // ledger account; otherwise the historical cash/bank fallback applies.
    let resolved_account = crate::services::banking::resolve_payment_ledger_account(
        tx,
        &mode,
        bank_account.as_deref(),
    )?;
    let lines = build_payment_journal_lines(&PaymentJournalInput {
        payment_type: payment_type.clone(),
        mode,
        party_id,
        doc_label: doc_number.clone(),
        amount_paise: amount,
        tds_paise: tds,
        discount_allowed_paise: disc,
        cash_bank_account_id: resolved_account,
    });
    if lines.is_empty() {
        return Ok(false);
    }
    let idem = format!("je:{payment_type}:{payment_id}");
    post_journal_tx(
        tx,
        PostJournalInput {
            entry_date: &payment_date,
            source_doc_type: &payment_type,
            source_doc_id: payment_id,
            narration: &format!("{} {}", payment_type, doc_number),
            financial_year_id: Some(&fy_id),
            reverses_entry_id: None,
            idempotency_key: Some(&idem),
            lines,
            device_id: dev_id,
            now,
            allow_locked_fy,
        },
    )?;
    Ok(true)
}

pub fn post_payment_edit_journal_tx(
    tx: &Connection,
    payment_id: &str,
    old_tds_paise: i64,
    old_disc_paise: i64,
    dev_id: &str,
    now: &str,
) -> Result<(), AppError> {
    let row = tx
        .query_row(
            "SELECT payment_type, mode, party_id, doc_number, payment_date, financial_year_id,
                    amount_paise, tds_paise, discount_allowed_paise
             FROM payments WHERE id = ?1",
            [payment_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                ))
            },
        )
        .map_err(|_| AppError::internal("payment_edit_journal_lookup"))?;

    let (payment_type, mode, party_id, doc_number, payment_date, fy_id, amount, new_tds, new_disc) =
        row;
    if (new_tds, new_disc) == (old_tds_paise, old_disc_paise) {
        return Ok(());
    }

    reverse_active_entry_tx(
        tx,
        ReverseEntryParams {
            orig_doc_type: &payment_type,
            orig_doc_id: payment_id,
            rev_doc_type: "payment_edit_reversal",
            rev_doc_id: payment_id,
            rev_date: &payment_date,
            narration: &format!("Re-allocation adjustment for {}", doc_number),
            reason: "Payment allocations updated",
            financial_year_id: Some(&fy_id),
            idempotency_key: None,
            inventory_diff_paise: 0,
            inventory_diff_counter_account: system_accounts::ROUND_OFF,
            device_id: dev_id,
            now,
            allow_locked_fy: false,
        },
    )?;

    let lines = build_payment_journal_lines(&PaymentJournalInput {
        payment_type: payment_type.clone(),
        mode,
        party_id,
        doc_label: doc_number.clone(),
        amount_paise: amount,
        tds_paise: new_tds,
        discount_allowed_paise: new_disc,
        cash_bank_account_id: None,
    });
    post_journal_tx(
        tx,
        PostJournalInput {
            entry_date: &payment_date,
            source_doc_type: &payment_type,
            source_doc_id: payment_id,
            narration: &format!("{} {} (allocations updated)", payment_type, doc_number),
            financial_year_id: Some(&fy_id),
            reverses_entry_id: None,
            idempotency_key: None,
            lines,
            device_id: dev_id,
            now,
            allow_locked_fy: false,
        },
    )?;
    Ok(())
}

pub fn post_payment_reversal_journal_tx(
    tx: &Connection,
    rev_payment_id: &str,
    dev_id: &str,
    now: &str,
    allow_locked_fy: bool,
) -> Result<bool, AppError> {
    let row = tx
        .query_row(
            "SELECT r.reversed_payment_id, r.payment_date, COALESCE(r.reversal_reason, 'Reversed'),
                    o.payment_type, o.doc_number, o.financial_year_id
             FROM payments r
             JOIN payments o ON o.id = r.reversed_payment_id
             WHERE r.id = ?1",
            [rev_payment_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            },
        )
        .map_err(|_| AppError::internal("payment_rev_journal_lookup"))?;
    let (orig_payment_id, rev_date, reason, payment_type, doc_number, fy_id) = row;
    let rev_type = format!("{payment_type}_reversal");
    let idem = format!("je:{rev_type}:{rev_payment_id}");

    let rev = reverse_active_entry_tx(
        tx,
        ReverseEntryParams {
            orig_doc_type: &payment_type,
            orig_doc_id: &orig_payment_id,
            rev_doc_type: &rev_type,
            rev_doc_id: rev_payment_id,
            rev_date: &rev_date,
            narration: &format!("Reversal of {} {}: {}", payment_type, doc_number, reason),
            reason: &reason,
            financial_year_id: Some(&fy_id),
            idempotency_key: Some(&idem),
            inventory_diff_paise: 0,
            inventory_diff_counter_account: system_accounts::ROUND_OFF,
            device_id: dev_id,
            now,
            allow_locked_fy,
        },
    )?;
    Ok(rev.is_some())
}

pub fn post_stock_movement_journal_tx(
    tx: &Connection,
    movement_id: &str,
    dev_id: &str,
    now: &str,
    allow_locked_fy: bool,
) -> Result<bool, AppError> {
    let row = tx
        .query_row(
            "SELECT m.movement_date, m.source_doc_type, m.reason, i.name
             FROM stock_movements m
             JOIN items i ON i.id = m.item_id
             WHERE m.id = ?1",
            [movement_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                ))
            },
        )
        .map_err(|_| AppError::internal("stock_journal_lookup"))?;
    let (mov_date, source_type, reason, item_name) = row;
    let signed_delta = stock_delta_for_movement_id_tx(tx, movement_id)?;
    if signed_delta == 0 {
        return Ok(false);
    }

    let (counter_acct, label) = if source_type == "opening_stock" {
        (
            system_accounts::OPENING_BALANCE_EQUITY,
            format!("Opening stock: {item_name}"),
        )
    } else {
        (
            system_accounts::INVENTORY_ADJUSTMENT,
            format!(
                "Stock adjustment: {item_name}{}",
                reason.map(|r| format!(" ({r})")).unwrap_or_default()
            ),
        )
    };

    let lines = if signed_delta > 0 {
        vec![
            JournalLineSpec::debit(system_accounts::INVENTORY, signed_delta, None, &label),
            JournalLineSpec::credit(counter_acct, signed_delta, None, &label),
        ]
    } else {
        vec![
            JournalLineSpec::debit(counter_acct, -signed_delta, None, &label),
            JournalLineSpec::credit(system_accounts::INVENTORY, -signed_delta, None, &label),
        ]
    };

    let fy_id = resolve_fy_for_date(tx, &mov_date)?;
    let idem = format!("je:{source_type}:{movement_id}");
    post_journal_tx(
        tx,
        PostJournalInput {
            entry_date: &mov_date,
            source_doc_type: &source_type,
            source_doc_id: movement_id,
            narration: &label,
            financial_year_id: fy_id.as_deref(),
            reverses_entry_id: None,
            idempotency_key: Some(&idem),
            lines,
            device_id: dev_id,
            now,
            allow_locked_fy,
        },
    )?;
    Ok(true)
}

pub fn post_production_completion_journal_tx(
    tx: &Connection,
    order_id: &str,
    dev_id: &str,
    now: &str,
    allow_locked_fy: bool,
) -> Result<bool, AppError> {
    let hdr = tx
        .query_row(
            "SELECT COALESCE(doc_number, id), COALESCE(completion_date, start_date),
                    financial_year_id, labour_cost_paise, overhead_cost_paise
             FROM production_orders WHERE id = ?1",
            [order_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            },
        )
        .map_err(|_| AppError::internal("prod_journal_lookup"))?;
    let (doc_label, comp_date, fy_id, labour_paise, overhead_paise) = hdr;

    let (_, fg_in_delta, _) = stock_deltas_for_source_tx(tx, "production_output", order_id)?;
    let (_, _, comp_out_delta) = stock_deltas_for_source_tx(tx, "production_consume", order_id)?;

    let lines = build_production_journal_lines(&ProductionJournalInput {
        doc_label: doc_label.clone(),
        fg_inventory_delta_paise: fg_in_delta,
        consumed_inventory_delta_paise: comp_out_delta,
        labour_cost_paise: labour_paise,
        overhead_cost_paise: overhead_paise,
    });
    if lines.is_empty() {
        return Ok(false);
    }

    let idem = format!("je:production_output:{order_id}");
    post_journal_tx(
        tx,
        PostJournalInput {
            entry_date: &comp_date,
            source_doc_type: "production_output",
            source_doc_id: order_id,
            narration: &format!("Production completion {}", doc_label),
            financial_year_id: Some(&fy_id),
            reverses_entry_id: None,
            idempotency_key: Some(&idem),
            lines,
            device_id: dev_id,
            now,
            allow_locked_fy,
        },
    )?;
    Ok(true)
}

pub fn post_production_cancel_journal_tx(
    tx: &Connection,
    order_id: &str,
    cancel_date: &str,
    reason: &str,
    dev_id: &str,
    now: &str,
    allow_locked_fy: bool,
) -> Result<bool, AppError> {
    let (doc_label, fy_id): (String, String) = tx
        .query_row(
            "SELECT COALESCE(doc_number, id), financial_year_id FROM production_orders WHERE id = ?1",
            [order_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::internal("prod_cancel_journal_lookup"))?;

    let Some((_, orig_lines)) = load_active_entry_and_lines(tx, "production_output", order_id)?
    else {
        return Ok(false);
    };
    let orig_inv_signed: i64 = orig_lines
        .iter()
        .filter(|l| l.account_id == system_accounts::INVENTORY)
        .map(|l| l.debit_paise - l.credit_paise)
        .sum();
    let (actual_rev_signed, _, _) =
        stock_deltas_for_source_tx(tx, "production_reversal", order_id)?;
    let inv_diff = actual_rev_signed - (-orig_inv_signed);

    let idem = format!("je:production_reversal:{order_id}");
    let rev = reverse_active_entry_tx(
        tx,
        ReverseEntryParams {
            orig_doc_type: "production_output",
            orig_doc_id: order_id,
            rev_doc_type: "production_reversal",
            rev_doc_id: order_id,
            rev_date: cancel_date,
            narration: &format!("Cancel production {}: {}", doc_label, reason),
            reason,
            financial_year_id: Some(&fy_id),
            idempotency_key: Some(&idem),
            inventory_diff_paise: inv_diff,
            inventory_diff_counter_account: system_accounts::PRODUCTION_ROUNDING_VARIANCE,
            device_id: dev_id,
            now,
            allow_locked_fy,
        },
    )?;
    Ok(rev.is_some())
}

// -----------------------------------------------------------------------------
// Historical Backfill (chronological & idempotent)
// -----------------------------------------------------------------------------

fn journal_exists_for_source(
    tx: &Connection,
    source_doc_type: &str,
    source_doc_id: &str,
) -> Result<bool, AppError> {
    tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM journal_entries WHERE source_doc_type = ?1 AND source_doc_id = ?2)",
        params![source_doc_type, source_doc_id],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("journal_exists_check"))
}

pub fn backfill_journals_in_tx(
    tx: &Connection,
    dev_id: &str,
    now: &str,
) -> Result<BackfillJournalsResult, AppError> {
    let mut created: u32 = 0;
    let mut skipped: u32 = 0;

    // 1. Party opening balances
    let mut party_stmt = tx
        .prepare("SELECT id FROM parties WHERE opening_balance_paise != 0 ORDER BY created_at ASC, id ASC")
        .map_err(|_| AppError::internal("bf_parties_prep"))?;
    let party_ids: Vec<String> = party_stmt
        .query_map([], |r| r.get(0))
        .map_err(|_| AppError::internal("bf_parties_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("bf_parties_collect"))?;
    for pid in party_ids {
        if journal_exists_for_source(tx, "party_opening", &pid)? {
            skipped += 1;
        } else {
            sync_party_opening_journal_tx(tx, &pid, dev_id, now, true)?;
            if journal_exists_for_source(tx, "party_opening", &pid)? {
                created += 1;
            }
        }
    }

    // 2. Standalone opening_stock & manual stock adjustments
    let mut mov_stmt = tx
        .prepare(
            "SELECT id, source_doc_type FROM stock_movements
             WHERE source_doc_type IN ('opening_stock', 'adjustment')
             ORDER BY rowid ASC",
        )
        .map_err(|_| AppError::internal("bf_mov_prep"))?;
    let movs: Vec<(String, String)> = mov_stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| AppError::internal("bf_mov_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("bf_mov_collect"))?;
    for (mid, stype) in movs {
        if journal_exists_for_source(tx, &stype, &mid)? {
            skipped += 1;
        } else if post_stock_movement_journal_tx(tx, &mid, dev_id, now, true)? {
            created += 1;
        }
    }

    // 3. Sales invoices, credit notes, debit notes + cancellations
    let mut sales_stmt = tx
        .prepare(
            "SELECT id, doc_type, status, COALESCE(cancel_reason, 'Cancelled')
             FROM sales_invoices
             WHERE status IN ('issued', 'cancelled')
               AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
             ORDER BY COALESCE(issued_at, created_at) ASC, id ASC",
        )
        .map_err(|_| AppError::internal("bf_sales_prep"))?;
    let sales_docs: Vec<(String, String, String, String)> = sales_stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(|_| AppError::internal("bf_sales_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("bf_sales_collect"))?;
    for (inv_id, doc_type, status, cancel_reason) in sales_docs {
        if journal_exists_for_source(tx, &doc_type, &inv_id)? {
            skipped += 1;
        } else if post_sales_journal_tx(tx, &inv_id, dev_id, now, true)? {
            created += 1;
        }
        if status == "cancelled" {
            let cancel_type = format!("{doc_type}_cancel");
            if journal_exists_for_source(tx, &cancel_type, &inv_id)? {
                skipped += 1;
            } else if post_sales_cancel_journal_tx(tx, &inv_id, &cancel_reason, dev_id, now, true)?
            {
                created += 1;
            }
        }
    }

    // 4. Purchase bills & purchase returns + cancellations
    let mut pb_stmt = tx
        .prepare(
            "SELECT id, doc_type, status, COALESCE(cancel_reason, 'Cancelled')
             FROM purchase_bills
             WHERE status IN ('posted', 'cancelled')
               AND doc_type IN ('purchase_bill', 'purchase_return')
             ORDER BY COALESCE(posted_at, created_at) ASC, id ASC",
        )
        .map_err(|_| AppError::internal("bf_pb_prep"))?;
    let pb_docs: Vec<(String, String, String, String)> = pb_stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(|_| AppError::internal("bf_pb_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("bf_pb_collect"))?;
    for (bill_id, doc_type, status, cancel_reason) in pb_docs {
        if journal_exists_for_source(tx, &doc_type, &bill_id)? {
            skipped += 1;
        } else if post_purchase_journal_tx(tx, &bill_id, dev_id, now, true)? {
            created += 1;
        }
        if status == "cancelled" {
            let cancel_type = format!("{doc_type}_cancel");
            if journal_exists_for_source(tx, &cancel_type, &bill_id)? {
                skipped += 1;
            } else if post_purchase_cancel_journal_tx(
                tx,
                &bill_id,
                &cancel_reason,
                dev_id,
                now,
                true,
            )? {
                created += 1;
            }
        }
    }

    // 5. Payments / receipts & their reversals
    let mut pay_stmt = tx
        .prepare(
            "SELECT id, payment_type FROM payments
             WHERE is_reversal = 0 AND status IN ('posted', 'reversed')
             ORDER BY created_at ASC, id ASC",
        )
        .map_err(|_| AppError::internal("bf_pay_prep"))?;
    let pay_docs: Vec<(String, String)> = pay_stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| AppError::internal("bf_pay_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("bf_pay_collect"))?;
    for (pid, ptype) in pay_docs {
        if journal_exists_for_source(tx, &ptype, &pid)? {
            skipped += 1;
        } else if post_payment_journal_tx(tx, &pid, dev_id, now, true)? {
            created += 1;
        }
    }

    let mut rev_stmt = tx
        .prepare(
            "SELECT id, payment_type
             FROM payments
             WHERE is_reversal = 1 AND status = 'posted' AND reversed_payment_id IS NOT NULL
             ORDER BY created_at ASC, id ASC",
        )
        .map_err(|_| AppError::internal("bf_rev_prep"))?;
    let rev_docs: Vec<(String, String)> = rev_stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|_| AppError::internal("bf_rev_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("bf_rev_collect"))?;
    for (rev_id, ptype) in rev_docs {
        let rev_type = format!("{ptype}_reversal");
        if journal_exists_for_source(tx, &rev_type, &rev_id)? {
            skipped += 1;
        } else if post_payment_reversal_journal_tx(tx, &rev_id, dev_id, now, true)? {
            created += 1;
        }
    }

    // 6. Completed (& subsequently cancelled) production orders
    let mut prod_stmt = tx
        .prepare(
            "SELECT po.id, po.status,
                    COALESCE(
                        (SELECT sm.movement_date FROM stock_movements sm
                         WHERE sm.source_doc_type = 'production_reversal' AND sm.source_doc_id = po.id
                         LIMIT 1),
                        COALESCE(po.completion_date, po.start_date)
                    ) AS cancel_date,
                    COALESCE(po.cancel_reason, 'Cancelled')
             FROM production_orders po
             WHERE po.completed_at IS NOT NULL AND po.status IN ('completed', 'cancelled')
             ORDER BY po.completed_at ASC, po.id ASC",
        )
        .map_err(|_| AppError::internal("bf_prod_prep"))?;
    let prod_docs: Vec<(String, String, String, String)> = prod_stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .map_err(|_| AppError::internal("bf_prod_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("bf_prod_collect"))?;
    for (oid, status, comp_date, cancel_reason) in prod_docs {
        if journal_exists_for_source(tx, "production_output", &oid)? {
            skipped += 1;
        } else if post_production_completion_journal_tx(tx, &oid, dev_id, now, true)? {
            created += 1;
        }
        if status == "cancelled" {
            if journal_exists_for_source(tx, "production_reversal", &oid)? {
                skipped += 1;
            } else if post_production_cancel_journal_tx(
                tx,
                &oid,
                &comp_date,
                &cancel_reason,
                dev_id,
                now,
                true,
            )? {
                created += 1;
            }
        }
    }

    Ok(BackfillJournalsResult {
        entries_created: created,
        entries_skipped: skipped,
    })
}

/// Runs inside `db::open_with_backup` immediately after schema migrations so
/// upgraded databases receive backfilled journals automatically.
pub fn backfill_on_open_connection(
    conn: &mut Connection,
) -> Result<BackfillJournalsResult, AppError> {
    let dev_id = load_device_id(conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("bf_open_tx"))?;
    let res = backfill_journals_in_tx(&tx, &dev_id, &now)?;
    tx.commit()
        .map_err(|_| AppError::internal("bf_open_commit"))?;
    Ok(res)
}

/// Idempotent public command/service to backfill journals for any existing un-journaled documents.
pub fn backfill_journals(db: &Database) -> Result<BackfillJournalsResult, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    backfill_on_open_connection(&mut conn)
}
