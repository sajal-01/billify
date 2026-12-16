// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B10 task 3: propose matches (amount, date window, reference, one-to-many),
//! let the user confirm, and create drafts from unmatched statement lines.
//! A draft has **no ledger effect** until the user posts it.

use crate::{
    db::Database,
    services::{AppError, accounting, audit::record_audit, banking::load_device_id},
};
use billing_core::money_string;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::HashSet;

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(field.to_owned(), message.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: "Some fields need attention.".into(),
        fields: Some(fields),
    }
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BookCandidateDto {
    pub payment_id: String,
    pub doc_number: String,
    pub payment_type: String,
    pub payment_date: String,
    pub party_name: String,
    pub reference: Option<String>,
    pub amount: String,
    /// "credit" when money came in (statement credit), "debit" when paid out.
    pub direction: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct MatchProposalDto {
    pub payment_ids: Vec<String>,
    pub doc_numbers: Vec<String>,
    pub total: String,
    pub date_diff_days: i32,
    pub reference_match: bool,
    pub score: i32,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StatementLineDto {
    pub id: String,
    pub import_id: String,
    pub bank_account_id: String,
    pub txn_date: String,
    pub description: String,
    pub reference: Option<String>,
    pub debit: String,
    pub credit: String,
    pub balance: Option<String>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct LineProposalsDto {
    pub line: StatementLineDto,
    pub proposals: Vec<MatchProposalDto>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct MatchProposalsInput {
    pub bank_account_id: String,
    pub date_window_days: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ConfirmMatchInput {
    pub line_id: String,
    pub payment_ids: Vec<String>,
}

fn days_between(a: &str, b: &str) -> i32 {
    match (
        chrono::NaiveDate::parse_from_str(a, "%Y-%m-%d"),
        chrono::NaiveDate::parse_from_str(b, "%Y-%m-%d"),
    ) {
        (Ok(da), Ok(db)) => (da - db).num_days() as i32,
        _ => 0,
    }
}

fn bank_ledger_account(conn: &Connection, bank_account_id: &str) -> Result<String, AppError> {
    conn.query_row(
        "SELECT ledger_account_id FROM bank_accounts WHERE id = ?1 AND is_active = 1",
        [bank_account_id],
        |r| r.get(0),
    )
    .optional()
    .map_err(|_| AppError::internal("bank_ledger_lookup"))?
    .ok_or_else(|| field_err("bank_account_id", "Select an active bank account."))
}

/// Loads the statement lines for a bank account, joining nothing else.
fn load_lines(conn: &Connection, bank_account_id: &str) -> Result<Vec<StatementLineDto>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, import_id, bank_account_id, txn_date, description, reference,
                    debit_paise, credit_paise, balance_paise, status
             FROM bank_statement_lines WHERE bank_account_id = ?1
             ORDER BY txn_date ASC, id ASC",
        )
        .map_err(|_| AppError::internal("match_lines_prepare"))?;
    let rows = stmt
        .query_map([bank_account_id], |r| {
            Ok(StatementLineDto {
                id: r.get(0)?,
                import_id: r.get(1)?,
                bank_account_id: r.get(2)?,
                txn_date: r.get(3)?,
                description: r.get(4)?,
                reference: r.get(5)?,
                debit: money_string(r.get::<_, i64>(6)?),
                credit: money_string(r.get::<_, i64>(7)?),
                balance: r.get::<_, Option<i64>>(8)?.map(money_string),
                status: r.get(9)?,
            })
        })
        .map_err(|_| AppError::internal("match_lines_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("match_lines_collect"))?;
    Ok(rows)
}

/// Book-side candidates: active posted receipts/payments whose journal entry
/// touches the bank account's ledger account and that are not already matched.
fn load_candidates(
    conn: &Connection,
    ledger_account_id: &str,
) -> Result<Vec<BookCandidateDto>, AppError> {
    let matched: HashSet<String> = {
        let mut stmt = conn
            .prepare("SELECT matched_id FROM bank_statement_matches WHERE matched_kind = 'payment'")
            .map_err(|_| AppError::internal("matched_lookup_prepare"))?;
        stmt.query_map([], |r| r.get::<_, String>(0))
            .map_err(|_| AppError::internal("matched_lookup_map"))?
            .collect::<Result<HashSet<_>, _>>()
            .map_err(|_| AppError::internal("matched_lookup_collect"))?
    };
    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.doc_number, p.payment_type, p.payment_date, pt.name,
                    p.reference, p.amount_paise
             FROM payments p
             JOIN parties pt ON pt.id = p.party_id
             WHERE p.status = 'posted' AND p.is_reversal = 0 AND p.mode != 'cash'
               AND EXISTS (
                 SELECT 1 FROM journal_entries je
                 JOIN journal_lines jl ON jl.journal_entry_id = je.id
                 WHERE je.source_doc_type = p.payment_type
                   AND je.source_doc_id = p.id
                   AND je.status = 'posted'
                   AND jl.account_id = ?1
               )
             ORDER BY p.payment_date ASC, p.id ASC",
        )
        .map_err(|_| AppError::internal("candidate_prepare"))?;
    let rows = stmt
        .query_map([ledger_account_id], |r| {
            let payment_type: String = r.get(2)?;
            Ok(BookCandidateDto {
                payment_id: r.get(0)?,
                doc_number: r.get(1)?,
                direction: if payment_type == "receipt" {
                    "credit".into()
                } else {
                    "debit".into()
                },
                payment_type,
                payment_date: r.get(3)?,
                party_name: r.get(4)?,
                reference: r.get(5)?,
                amount: money_string(r.get::<_, i64>(6)?),
            })
        })
        .map_err(|_| AppError::internal("candidate_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("candidate_collect"))?;
    Ok(rows
        .into_iter()
        .filter(|c| !matched.contains(&c.payment_id))
        .collect())
}

fn parse_paise(raw: &str) -> i64 {
    billing_core::parse_money(raw).unwrap_or(0)
}

fn reference_matches(line: &StatementLineDto, candidate: &BookCandidateDto) -> bool {
    let hay = format!(
        "{} {}",
        line.description.to_ascii_lowercase(),
        line.reference.as_deref().unwrap_or("").to_ascii_lowercase()
    );
    if let Some(reference) = candidate.reference.as_deref().map(str::trim)
        && reference.len() >= 3
        && hay.contains(&reference.to_ascii_lowercase())
    {
        return true;
    }
    candidate.doc_number.len() >= 3 && hay.contains(&candidate.doc_number.to_ascii_lowercase())
}

/// Proposes matches for every unmatched statement line of the bank account.
pub fn list_match_proposals(
    db: &Database,
    input: MatchProposalsInput,
) -> Result<Vec<LineProposalsDto>, AppError> {
    let window_days = i64::from(input.date_window_days.unwrap_or(7).clamp(0, 60));
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let bank_account_id = input.bank_account_id.trim();
    let ledger = bank_ledger_account(&conn, bank_account_id)?;
    let lines = load_lines(&conn, bank_account_id)?;
    let candidates = load_candidates(&conn, &ledger)?;

    let mut out = Vec::new();
    for line in lines {
        if line.status != "unmatched" {
            continue;
        }
        let line_paise = parse_paise(&line.credit).max(parse_paise(&line.debit));
        let line_direction = if parse_paise(&line.credit) > 0 {
            "credit"
        } else {
            "debit"
        };
        let mut proposals: Vec<MatchProposalDto> = Vec::new();
        // Single-candidate matches first.
        let mut eligible: Vec<(&BookCandidateDto, i64)> = Vec::new();
        for candidate in &candidates {
            if candidate.direction != line_direction {
                continue;
            }
            let amount = parse_paise(&candidate.amount);
            if amount != line_paise {
                continue;
            }
            let diff = days_between(&line.txn_date, &candidate.payment_date).abs() as i64;
            if diff > window_days {
                continue;
            }
            eligible.push((candidate, diff));
        }
        for (candidate, diff) in &eligible {
            let ref_match = reference_matches(&line, candidate);
            let mut score = 100 - (*diff as i32) * 5;
            if ref_match {
                score += 30;
            }
            if *diff == 0 {
                score += 10;
            }
            let reason = if ref_match {
                "Same amount, date in window and reference matches".to_string()
            } else if *diff == 0 {
                "Same amount on the same date".to_string()
            } else {
                format!("Same amount, {} day(s) apart", diff)
            };
            proposals.push(MatchProposalDto {
                payment_ids: vec![candidate.payment_id.clone()],
                doc_numbers: vec![candidate.doc_number.clone()],
                total: money_string(line_paise),
                date_diff_days: *diff as i32,
                reference_match: ref_match,
                score,
                reason,
            });
        }
        // One-to-many: pairs/triples of unmatched candidates summing to the line.
        if proposals.is_empty() {
            let pool: Vec<(&BookCandidateDto, i64)> = candidates
                .iter()
                .filter(|c| c.direction == line_direction)
                .filter_map(|c| {
                    let diff = days_between(&line.txn_date, &c.payment_date).abs() as i64;
                    (diff <= window_days).then_some((c, diff))
                })
                .collect();
            'pairs: for i in 0..pool.len() {
                for j in (i + 1)..pool.len() {
                    let sum = parse_paise(&pool[i].0.amount) + parse_paise(&pool[j].0.amount);
                    if sum == line_paise {
                        let max_diff = pool[i].1.max(pool[j].1);
                        let ref_match = reference_matches(&line, pool[i].0)
                            || reference_matches(&line, pool[j].0);
                        proposals.push(MatchProposalDto {
                            payment_ids: vec![
                                pool[i].0.payment_id.clone(),
                                pool[j].0.payment_id.clone(),
                            ],
                            doc_numbers: vec![
                                pool[i].0.doc_number.clone(),
                                pool[j].0.doc_number.clone(),
                            ],
                            total: money_string(line_paise),
                            date_diff_days: max_diff as i32,
                            reference_match: ref_match,
                            score: 70 - (max_diff as i32) * 3 + if ref_match { 20 } else { 0 },
                            reason: "Two payments sum to the statement line".to_string(),
                        });
                        break 'pairs;
                    }
                }
            }
            if proposals.is_empty() {
                'triples: for i in 0..pool.len() {
                    for j in (i + 1)..pool.len() {
                        for k in (j + 1)..pool.len() {
                            let sum = parse_paise(&pool[i].0.amount)
                                + parse_paise(&pool[j].0.amount)
                                + parse_paise(&pool[k].0.amount);
                            if sum == line_paise {
                                let max_diff = pool[i].1.max(pool[j].1).max(pool[k].1);
                                proposals.push(MatchProposalDto {
                                    payment_ids: vec![
                                        pool[i].0.payment_id.clone(),
                                        pool[j].0.payment_id.clone(),
                                        pool[k].0.payment_id.clone(),
                                    ],
                                    doc_numbers: vec![
                                        pool[i].0.doc_number.clone(),
                                        pool[j].0.doc_number.clone(),
                                        pool[k].0.doc_number.clone(),
                                    ],
                                    total: money_string(line_paise),
                                    date_diff_days: max_diff as i32,
                                    reference_match: false,
                                    score: 50 - (max_diff as i32) * 3,
                                    reason: "Three payments sum to the statement line".to_string(),
                                });
                                break 'triples;
                            }
                        }
                    }
                }
            }
        }
        proposals.sort_by_key(|p| std::cmp::Reverse(p.score));
        proposals.truncate(5);
        out.push(LineProposalsDto { line, proposals });
    }
    Ok(out)
}

/// Confirms a user-chosen match. The payments must still be unmatched and
/// their amounts must equal the line amount. Matching never touches the
/// books — it only records the link and marks the line matched.
pub fn confirm_match(
    db: &Database,
    input: ConfirmMatchInput,
) -> Result<StatementLineDto, AppError> {
    if input.payment_ids.is_empty() {
        return Err(field_err("payment_ids", "Select at least one payment."));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("confirm_match_tx"))?;
    let line_id = input.line_id.trim().to_owned();
    let (status, credit, debit, bank_account_id, line_date): (String, i64, i64, String, String) =
        tx.query_row(
            "SELECT status, credit_paise, debit_paise, bank_account_id, txn_date
             FROM bank_statement_lines WHERE id = ?1",
            [&line_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("confirm_line_lookup"))?
        .ok_or_else(|| field_err("line_id", "Statement line not found."))?;
    if status != "unmatched" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "This statement line is already matched or ignored.".into(),
            fields: None,
        });
    }
    let line_paise = credit.max(debit);
    let ledger = bank_ledger_account(&tx, &bank_account_id)?;
    let mut total: i64 = 0;
    let mut seen: HashSet<String> = HashSet::new();
    for payment_id in &input.payment_ids {
        let pid = payment_id.trim();
        if !seen.insert(pid.to_owned()) {
            return Err(field_err("payment_ids", "Duplicate payment in the match."));
        }
        let row: Option<(i64, String, String, String)> = tx
            .query_row(
                "SELECT p.amount_paise, p.payment_type, p.payment_date, p.status
                 FROM payments p
                 WHERE p.id = ?1 AND p.is_reversal = 0",
                [pid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("confirm_payment_lookup"))?;
        let Some((amount, _ptype, pdate, pstatus)) = row else {
            return Err(field_err("payment_ids", "Payment not found."));
        };
        if pstatus != "posted" {
            return Err(AppError {
                code: "CONFLICT".into(),
                message: "Only active posted payments can be matched.".into(),
                fields: None,
            });
        }
        let already: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM bank_statement_matches
                               WHERE matched_kind = 'payment' AND matched_id = ?1)",
                [pid],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("confirm_already"))?;
        if already {
            return Err(AppError {
                code: "CONFLICT".into(),
                message: "One of the payments is already matched to a statement line.".into(),
                fields: None,
            });
        }
        // The payment must actually post to this bank account's ledger.
        let touches: bool = tx
            .query_row(
                "SELECT EXISTS(
                   SELECT 1 FROM payments p
                   JOIN journal_entries je ON je.source_doc_type = p.payment_type
                     AND je.source_doc_id = p.id AND je.status = 'posted'
                   JOIN journal_lines jl ON jl.journal_entry_id = je.id
                   WHERE p.id = ?1 AND jl.account_id = ?2)",
                params![pid, &ledger],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("confirm_touches"))?;
        if !touches {
            return Err(field_err(
                "payment_ids",
                "A selected payment does not post to this bank account.",
            ));
        }
        let _ = pdate;
        total = total
            .checked_add(amount)
            .ok_or_else(|| AppError::internal("match_sum"))?;
    }
    if total != line_paise {
        return Err(field_err(
            "payment_ids",
            "The selected payments do not add up to the statement line amount.",
        ));
    }
    let _ = line_date;
    for pid in &input.payment_ids {
        tx.execute(
            "INSERT INTO bank_statement_matches
                (id, line_id, matched_kind, matched_id, amount_paise, created_at)
             VALUES (?1, ?2, 'payment', ?3, ?4, ?5)",
            params![
                uuid::Uuid::now_v7().to_string(),
                line_id,
                pid.trim(),
                line_paise,
                now
            ],
        )
        .map_err(|_| AppError::internal("match_insert"))?;
    }
    tx.execute(
        "UPDATE bank_statement_lines SET status = 'matched', updated_at = ?1 WHERE id = ?2",
        params![now, line_id],
    )
    .map_err(|_| AppError::internal("line_mark_matched"))?;
    record_audit(
        &tx,
        "bank_statement_lines",
        &line_id,
        "update",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "status": "matched",
                "payment_ids": input.payment_ids,
                "amount_paise": line_paise,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_match"))?;
    tx.commit()
        .map_err(|_| AppError::internal("confirm_match_commit"))?;
    load_line(&conn, &line_id)
}

fn load_line(conn: &Connection, line_id: &str) -> Result<StatementLineDto, AppError> {
    conn.query_row(
        "SELECT id, import_id, bank_account_id, txn_date, description, reference,
                debit_paise, credit_paise, balance_paise, status
         FROM bank_statement_lines WHERE id = ?1",
        [line_id],
        |r| {
            Ok(StatementLineDto {
                id: r.get(0)?,
                import_id: r.get(1)?,
                bank_account_id: r.get(2)?,
                txn_date: r.get(3)?,
                description: r.get(4)?,
                reference: r.get(5)?,
                debit: money_string(r.get::<_, i64>(6)?),
                credit: money_string(r.get::<_, i64>(7)?),
                balance: r.get::<_, Option<i64>>(8)?.map(money_string),
                status: r.get(9)?,
            })
        },
    )
    .optional()
    .map_err(|_| AppError::internal("load_line"))?
    .ok_or_else(|| field_err("line_id", "Statement line not found."))
}

/// Removes the match for a line and restores it to `unmatched`. Books are
/// untouched by matching, so this fully restores the previous state.
pub fn unmatch_line(db: &Database, line_id: String) -> Result<StatementLineDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("unmatch_tx"))?;
    let line_id = line_id.trim().to_owned();
    let status: String = tx
        .query_row(
            "SELECT status FROM bank_statement_lines WHERE id = ?1",
            [&line_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("unmatch_lookup"))?
        .ok_or_else(|| field_err("line_id", "Statement line not found."))?;
    if status != "matched" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Only matched statement lines can be unmatched.".into(),
            fields: None,
        });
    }
    // A line matched via a posted draft must not silently orphan the book entry.
    let posted_draft: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM bank_reconciliation_drafts
                           WHERE line_id = ?1 AND status = 'posted')",
            [&line_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("unmatch_draft_check"))?;
    if posted_draft {
        return Err(AppError {
            code: "CONFLICT".into(),
            message:
                "This line was matched by a posted draft. Reverse the payment or journal first."
                    .into(),
            fields: None,
        });
    }
    tx.execute(
        "DELETE FROM bank_statement_matches WHERE line_id = ?1",
        [&line_id],
    )
    .map_err(|_| AppError::internal("unmatch_delete"))?;
    tx.execute(
        "UPDATE bank_statement_lines SET status = 'unmatched', updated_at = ?1 WHERE id = ?2",
        params![now, line_id],
    )
    .map_err(|_| AppError::internal("unmatch_update"))?;
    record_audit(
        &tx,
        "bank_statement_lines",
        &line_id,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "status": "unmatched" }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_unmatch"))?;
    tx.commit()
        .map_err(|_| AppError::internal("unmatch_commit"))?;
    load_line(&conn, &line_id)
}

// ---------------------------------------------------------------------------
// Drafts
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct BankDraftDto {
    pub id: String,
    pub line_id: String,
    pub kind: String,
    pub party_id: Option<String>,
    pub party_name: Option<String>,
    pub expense_account_id: Option<String>,
    pub amount: String,
    pub txn_date: String,
    pub description: String,
    pub reference: Option<String>,
    pub status: String,
    pub payment_id: Option<String>,
    pub journal_entry_id: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CreateBankDraftInput {
    pub line_id: String,
    /// `receipt` | `payment` | `charge`
    pub kind: String,
    pub party_id: Option<String>,
    pub expense_account_id: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListBankDraftsInput {
    pub line_id: Option<String>,
    pub bank_account_id: Option<String>,
}

const DRAFT_SELECT: &str = "SELECT d.id, d.line_id, d.kind, d.party_id, pt.name,
        d.expense_account_id, d.amount_paise, d.txn_date, d.description, d.reference,
        d.status, d.payment_id, d.journal_entry_id, d.created_at
     FROM bank_reconciliation_drafts d
     LEFT JOIN parties pt ON pt.id = d.party_id";

fn map_draft(r: &rusqlite::Row<'_>) -> rusqlite::Result<BankDraftDto> {
    Ok(BankDraftDto {
        id: r.get(0)?,
        line_id: r.get(1)?,
        kind: r.get(2)?,
        party_id: r.get(3)?,
        party_name: r.get(4)?,
        expense_account_id: r.get(5)?,
        amount: money_string(r.get::<_, i64>(6)?),
        txn_date: r.get(7)?,
        description: r.get(8)?,
        reference: r.get(9)?,
        status: r.get(10)?,
        payment_id: r.get(11)?,
        journal_entry_id: r.get(12)?,
        created_at: r.get(13)?,
    })
}

fn query_draft(conn: &Connection, id: &str) -> Result<BankDraftDto, AppError> {
    conn.query_row(&format!("{DRAFT_SELECT} WHERE d.id = ?1"), [id], map_draft)
        .optional()
        .map_err(|_| AppError::internal("query_draft"))?
        .ok_or_else(|| field_err("id", "Draft not found."))
}

/// Records a draft from an unmatched statement line. **No ledger/payment row
/// is written** until `post_bank_draft` is explicitly called by the user.
pub fn create_bank_draft(
    db: &Database,
    input: CreateBankDraftInput,
) -> Result<BankDraftDto, AppError> {
    let kind = input.kind.trim().to_owned();
    if !matches!(kind.as_str(), "receipt" | "payment" | "charge") {
        return Err(field_err("kind", "Use receipt, payment or charge."));
    }
    let line_id = input.line_id.trim().to_owned();
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("draft_tx"))?;

    let line: Option<(String, String, String, i64, i64, Option<String>)> = tx
        .query_row(
            "SELECT status, bank_account_id, txn_date, debit_paise, credit_paise, reference
             FROM bank_statement_lines WHERE id = ?1",
            [&line_id],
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
        .map_err(|_| AppError::internal("draft_line_lookup"))?;
    let Some((status, bank_account_id, txn_date, debit, credit, reference)) = line else {
        return Err(field_err("line_id", "Statement line not found."));
    };
    if status != "unmatched" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Only unmatched statement lines can create a draft.".into(),
            fields: None,
        });
    }
    // Direction check: a credit line is money in; a debit is money out.
    let is_money_in = credit > 0;
    match kind.as_str() {
        "receipt" if !is_money_in => {
            return Err(field_err(
                "kind",
                "Use payment or charge for a money-out line.",
            ));
        }
        "payment" | "charge" if is_money_in => {
            return Err(field_err("kind", "Use receipt for a money-in line."));
        }
        _ => {}
    }
    let party_id = input
        .party_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if matches!(kind.as_str(), "receipt" | "payment") {
        let Some(ref pid) = party_id else {
            return Err(field_err("party_id", "Select a party for this draft."));
        };
        let ok: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM parties WHERE id = ?1 AND is_active = 1)",
                [pid],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("draft_party_check"))?;
        if !ok {
            return Err(field_err("party_id", "Select an active party."));
        }
    }
    let expense_account_id = if kind == "charge" {
        match input
            .expense_account_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(id) => {
                let ok: bool = tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM accounts WHERE id = ?1 AND is_active = 1)",
                        [id],
                        |r| r.get(0),
                    )
                    .map_err(|_| AppError::internal("draft_expense_check"))?;
                if !ok {
                    return Err(field_err(
                        "expense_account_id",
                        "Choose an active ledger account.",
                    ));
                }
                Some(id.to_owned())
            }
            None => Some(crate::services::banking::resolve_charge_account(&tx)?),
        }
    } else {
        None
    };
    let amount_paise = debit.max(credit);
    let description = input
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("")
        .to_owned();
    let _ = bank_account_id;

    // One active draft per line at a time.
    let existing: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM bank_reconciliation_drafts
                           WHERE line_id = ?1 AND status = 'draft')",
            [&line_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("draft_existing"))?;
    if existing {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "This line already has a draft. Post or discard it first.".into(),
            fields: None,
        });
    }

    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO bank_reconciliation_drafts (
            id, line_id, kind, party_id, expense_account_id, amount_paise, txn_date,
            description, reference, status, payment_id, journal_entry_id,
            device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'draft', NULL, NULL, ?10, ?11, ?11)",
        params![
            id,
            line_id,
            kind,
            party_id,
            expense_account_id,
            amount_paise,
            txn_date,
            description,
            reference,
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("draft_insert"))?;
    record_audit(
        &tx,
        "bank_reconciliation_drafts",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "line_id": line_id,
                "kind": kind,
                "amount_paise": amount_paise,
                "status": "draft",
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("draft_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("draft_commit"))?;
    query_draft(&conn, &id)
}

pub fn list_bank_drafts(
    db: &Database,
    input: ListBankDraftsInput,
) -> Result<Vec<BankDraftDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut conds: Vec<String> = Vec::new();
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(line_id) = input
        .line_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        conds.push("d.line_id = ?".into());
        values.push(rusqlite::types::Value::Text(line_id.to_owned()));
    }
    if let Some(acct) = input
        .bank_account_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        conds.push("l.bank_account_id = ?".into());
        values.push(rusqlite::types::Value::Text(acct.to_owned()));
    }
    let where_sql = if conds.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conds.join(" AND "))
    };
    let sql = format!(
        "{DRAFT_SELECT} JOIN bank_statement_lines l ON l.id = d.line_id
         {where_sql} ORDER BY d.created_at DESC"
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("list_drafts_prepare"))?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), map_draft)
        .map_err(|_| AppError::internal("list_drafts_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_drafts_collect"))?;
    Ok(rows)
}

/// Posts a draft to the books and marks its statement line matched.
/// Receipt/payment drafts use the ordinary `record_payment` service; charge
/// drafts post a balanced journal (debit charge account, credit bank ledger).
pub fn post_bank_draft(db: &Database, draft_id: String) -> Result<BankDraftDto, AppError> {
    let draft = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        query_draft(&conn, draft_id.trim())?
    };
    if draft.status != "draft" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Only draft entries can be posted.".into(),
            fields: None,
        });
    }
    let (bank_account_id, bank_name, bank_ledger, line_status): (String, String, String, String) = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        conn.query_row(
            "SELECT b.id, b.name, b.ledger_account_id, l.status
             FROM bank_statement_lines l
             JOIN bank_accounts b ON b.id = l.bank_account_id
             WHERE l.id = ?1",
            [&draft.line_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("draft_bank_lookup"))?
        .ok_or_else(|| field_err("line_id", "Statement line not found."))?
    };
    if line_status != "unmatched" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "The statement line is no longer unmatched.".into(),
            fields: None,
        });
    }
    let financial_year_id: String = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        conn.query_row(
            "SELECT id FROM financial_years WHERE ?1 BETWEEN start_date AND end_date LIMIT 1",
            [&draft.txn_date],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("draft_fy_lookup"))?
        .ok_or_else(|| field_err("txn_date", "No financial year covers this statement date."))?
    };

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();

    let (payment_id, journal_entry_id): (Option<String>, Option<String>) =
        match draft.kind.as_str() {
            "receipt" | "payment" => {
                drop(conn);
                let payment = crate::services::payments::record_payment(
                    db,
                    crate::services::payments::RecordPaymentInput {
                        payment_type: draft.kind.clone(),
                        party_id: draft.party_id.clone().ok_or_else(|| {
                            field_err("party_id", "Select a party for this draft.")
                        })?,
                        financial_year_id,
                        series_id: None,
                        payment_date: draft.txn_date.clone(),
                        mode: "bank".into(),
                        reference: draft.reference.clone(),
                        bank_account: Some(bank_name),
                        cheque_number: None,
                        cheque_date: None,
                        amount: draft.amount.clone(),
                        notes: Some(format!(
                            "Bank reconciliation draft{}",
                            if draft.description.is_empty() {
                                String::new()
                            } else {
                                format!(": {}", draft.description)
                            }
                        )),
                        idempotency_key: Some(format!("bank-draft:{}", draft.id)),
                        allocations: vec![],
                    },
                )?;
                conn =
                    db.0.lock()
                        .map_err(|_| AppError::internal("database_lock"))?;
                (Some(payment.id), None)
            }
            "charge" => {
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|_| AppError::internal("charge_post_tx"))?;
                let expense_account = draft
                    .expense_account_id
                    .clone()
                    .unwrap_or(crate::services::banking::resolve_charge_account(&tx)?);
                let amount_paise = billing_core::parse_money(&draft.amount)
                    .map_err(|_| AppError::internal("charge_amount"))?;
                let narration = if draft.description.is_empty() {
                    "Bank charge (reconciliation)".to_owned()
                } else {
                    format!("Bank charge: {}", draft.description)
                };
                let entry_id = accounting::post_journal_tx(
                    &tx,
                    accounting::PostJournalInput {
                        entry_date: &draft.txn_date,
                        source_doc_type: "adjustment",
                        source_doc_id: &draft.id,
                        narration: &narration,
                        financial_year_id: Some(&financial_year_id),
                        reverses_entry_id: None,
                        idempotency_key: Some(&format!("bank-charge:{}", draft.id)),
                        lines: vec![
                            billing_core::accounting::JournalLineSpec::debit(
                                expense_account,
                                amount_paise,
                                None,
                                &narration,
                            ),
                            billing_core::accounting::JournalLineSpec::credit(
                                bank_ledger,
                                amount_paise,
                                None,
                                format!("Bank charge ({})", draft.txn_date),
                            ),
                        ],
                        device_id: &dev_id,
                        now: &now,
                        allow_locked_fy: false,
                    },
                )?;
                tx.commit()
                    .map_err(|_| AppError::internal("charge_post_commit"))?;
                (None, Some(entry_id))
            }
            _ => {
                return Err(field_err("kind", "Invalid draft kind."));
            }
        };

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("draft_finalize_tx"))?;
    tx.execute(
        "UPDATE bank_reconciliation_drafts
         SET status = 'posted', payment_id = ?1, journal_entry_id = ?2, updated_at = ?3
         WHERE id = ?4 AND status = 'draft'",
        params![payment_id, journal_entry_id, now, draft.id],
    )
    .map_err(|_| AppError::internal("draft_finalize_update"))?;
    let matched_id = payment_id
        .clone()
        .or(journal_entry_id.clone())
        .unwrap_or_default();
    let matched_kind = if payment_id.is_some() {
        "payment"
    } else {
        "journal"
    };
    let amount_paise =
        billing_core::parse_money(&draft.amount).map_err(|_| AppError::internal("draft_amount"))?;
    tx.execute(
        "INSERT INTO bank_statement_matches
            (id, line_id, matched_kind, matched_id, amount_paise, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            uuid::Uuid::now_v7().to_string(),
            draft.line_id,
            matched_kind,
            matched_id,
            amount_paise,
            now
        ],
    )
    .map_err(|_| AppError::internal("draft_match_insert"))?;
    tx.execute(
        "UPDATE bank_statement_lines SET status = 'matched', updated_at = ?1 WHERE id = ?2",
        params![now, draft.line_id],
    )
    .map_err(|_| AppError::internal("draft_line_matched"))?;
    record_audit(
        &tx,
        "bank_reconciliation_drafts",
        &draft.id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": "draft" }).to_string()),
        Some(
            &serde_json::json!({
                "status": "posted",
                "payment_id": payment_id,
                "journal_entry_id": journal_entry_id,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("draft_finalize_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("draft_finalize_commit"))?;
    let _ = bank_account_id;
    query_draft(&conn, &draft.id)
}

pub fn discard_bank_draft(db: &Database, draft_id: String) -> Result<BankDraftDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("discard_tx"))?;
    let draft = query_draft(&tx, draft_id.trim())?;
    if draft.status != "draft" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Only draft entries can be discarded.".into(),
            fields: None,
        });
    }
    tx.execute(
        "UPDATE bank_reconciliation_drafts SET status = 'discarded', updated_at = ?1 WHERE id = ?2",
        params![now, draft.id],
    )
    .map_err(|_| AppError::internal("discard_update"))?;
    record_audit(
        &tx,
        "bank_reconciliation_drafts",
        &draft.id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": "draft" }).to_string()),
        Some(&serde_json::json!({ "status": "discarded" }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("discard_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("discard_commit"))?;
    query_draft(&conn, &draft.id)
}

// ---------------------------------------------------------------------------
// Task 4: reconciliation statement (book balance to bank balance as of a date)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ReconciliationStatementInput {
    pub bank_account_id: String,
    pub as_of_date: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ReconciliationStatementDto {
    pub bank_account_id: String,
    pub bank_account_name: String,
    pub ledger_account_id: String,
    pub as_of_date: String,
    /// Ledger balance of the bank account as of the date (debit side = money in).
    pub book_balance: String,
    pub book_side: String,
    /// Closing balance from imported statement lines, from the last running
    /// balance if the bank provides one, else computed.
    pub statement_balance: String,
    pub statement_balance_source: String,
    /// Book entries touching the bank ledger not yet matched to a statement line.
    pub book_only_debits: String,
    pub book_only_credits: String,
    /// Statement lines not yet matched to the books.
    pub unmatched_statement_credits: String,
    pub unmatched_statement_debits: String,
    /// statement_balance + book_only_debits - book_only_credits
    pub adjusted_statement_balance: String,
    /// adjusted_statement_balance - book_balance. Zero when fully reconciled.
    pub difference: String,
    pub difference_side: String,
}

fn signed_side(value: i64) -> (String, &'static str) {
    if value >= 0 {
        (money_string(value), "Dr")
    } else {
        (money_string(-value), "Cr")
    }
}

pub fn get_reconciliation_statement(
    db: &Database,
    input: ReconciliationStatementInput,
) -> Result<ReconciliationStatementDto, AppError> {
    let as_of = input.as_of_date.trim().to_owned();
    if chrono::NaiveDate::parse_from_str(&as_of, "%Y-%m-%d").is_err() {
        return Err(field_err("as_of_date", "Enter date in YYYY-MM-DD format."));
    }
    let bank_account_id = input.bank_account_id.trim().to_owned();
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (bank_name, ledger_id, opening_balance): (String, String, i64) = conn
        .query_row(
            "SELECT name, ledger_account_id, opening_balance_paise
             FROM bank_accounts WHERE id = ?1",
            [&bank_account_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("recon_bank_lookup"))?
        .ok_or_else(|| field_err("bank_account_id", "Bank account not found."))?;

    // Book balance: posted journal activity up to the date.
    let book_balance: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(jl.debit_paise - jl.credit_paise), 0)
             FROM journal_lines jl
             JOIN journal_entries je ON je.id = jl.journal_entry_id
             WHERE jl.account_id = ?1 AND je.status = 'posted' AND je.entry_date <= ?2",
            params![ledger_id, as_of],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("recon_book_balance"))?;

    // Statement balance: last running balance up to the date when present.
    let last_balance: Option<(String, i64)> = conn
        .query_row(
            "SELECT txn_date, balance_paise FROM bank_statement_lines
             WHERE bank_account_id = ?1 AND txn_date <= ?2 AND balance_paise IS NOT NULL
             ORDER BY txn_date DESC, created_at DESC, id DESC LIMIT 1",
            params![bank_account_id, as_of],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("recon_last_balance"))?;

    let (statement_balance, statement_source): (i64, &'static str) = match last_balance {
        Some((_, balance)) => (balance, "running_balance"),
        None => {
            let (credits, debits): (i64, i64) = conn
                .query_row(
                    "SELECT COALESCE(SUM(credit_paise), 0), COALESCE(SUM(debit_paise), 0)
                     FROM bank_statement_lines
                     WHERE bank_account_id = ?1 AND txn_date <= ?2",
                    params![bank_account_id, as_of],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(|_| AppError::internal("recon_stmt_sum"))?;
            (opening_balance + credits - debits, "computed")
        }
    };

    // Statement-only (unmatched) lines up to the date.
    let (unmatched_credits, unmatched_debits): (i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(credit_paise), 0), COALESCE(SUM(debit_paise), 0)
             FROM bank_statement_lines
             WHERE bank_account_id = ?1 AND txn_date <= ?2 AND status = 'unmatched'",
            params![bank_account_id, as_of],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::internal("recon_unmatched_sum"))?;

    // Book-only lines: journal lines to the bank ledger up to the date whose
    // source payment/entry is not matched to any statement line.
    let (book_only_debits, book_only_credits): (i64, i64) = conn
        .query_row(
            "SELECT
               COALESCE(SUM(CASE WHEN NOT (
                 (je.source_doc_type IN ('receipt','payment') AND EXISTS(
                    SELECT 1 FROM bank_statement_matches m
                    WHERE m.matched_kind = 'payment' AND m.matched_id = je.source_doc_id))
                 OR EXISTS(
                    SELECT 1 FROM bank_statement_matches m
                    WHERE m.matched_kind = 'journal' AND m.matched_id = je.id)
               ) THEN jl.debit_paise ELSE 0 END), 0),
               COALESCE(SUM(CASE WHEN NOT (
                 (je.source_doc_type IN ('receipt','payment') AND EXISTS(
                    SELECT 1 FROM bank_statement_matches m
                    WHERE m.matched_kind = 'payment' AND m.matched_id = je.source_doc_id))
                 OR EXISTS(
                    SELECT 1 FROM bank_statement_matches m
                    WHERE m.matched_kind = 'journal' AND m.matched_id = je.id)
               ) THEN jl.credit_paise ELSE 0 END), 0)
             FROM journal_lines jl
             JOIN journal_entries je ON je.id = jl.journal_entry_id
             WHERE jl.account_id = ?1 AND je.status = 'posted' AND je.entry_date <= ?2",
            params![ledger_id, as_of],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::internal("recon_book_only"))?;

    let adjusted_statement = statement_balance + book_only_debits - book_only_credits;
    let difference = adjusted_statement - book_balance;
    let (book_bal, book_side) = signed_side(book_balance);
    let (diff_bal, diff_side) = signed_side(difference);
    Ok(ReconciliationStatementDto {
        bank_account_id,
        bank_account_name: bank_name,
        ledger_account_id: ledger_id,
        as_of_date: as_of,
        book_balance: book_bal,
        book_side: book_side.to_owned(),
        statement_balance: money_string(statement_balance),
        statement_balance_source: statement_source.to_owned(),
        book_only_debits: money_string(book_only_debits),
        book_only_credits: money_string(book_only_credits),
        unmatched_statement_credits: money_string(unmatched_credits),
        unmatched_statement_debits: money_string(unmatched_debits),
        adjusted_statement_balance: money_string(adjusted_statement),
        difference: diff_bal,
        difference_side: diff_side.to_owned(),
    })
}

// ---------------------------------------------------------------------------
// Task 5: PDC (post-dated cheque) register and due reminders.
// Uses existing payments.cheque_date / cheque_status. Bounce uses the existing
// reverse_payment service; nothing edits a posted payment here.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PdcRegisterInput {
    pub as_of_date: String,
    /// `all` | `pending` | `cleared` | `bounced`
    pub status: Option<String>,
    pub bank_account_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PdcRowDto {
    pub payment_id: String,
    pub doc_number: String,
    pub payment_type: String,
    pub party_name: String,
    pub cheque_number: Option<String>,
    pub cheque_date: Option<String>,
    pub bank_account: Option<String>,
    pub reference: Option<String>,
    pub amount: String,
    pub cheque_status: Option<String>,
    pub payment_status: String,
    /// Days from as_of_date until the cheque date (negative = overdue).
    pub days_until_due: i32,
    pub due: bool,
    pub overdue: bool,
}

fn pdc_rows(
    conn: &Connection,
    as_of_date: &str,
    status: &str,
    bank_account_id: Option<&str>,
) -> Result<Vec<PdcRowDto>, AppError> {
    let mut conds: Vec<String> = vec![
        "p.mode = 'cheque'".into(),
        "p.is_reversal = 0".into(),
        "p.cheque_date IS NOT NULL".into(),
    ];
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    match status {
        "pending" | "cleared" | "bounced" => {
            conds.push("p.cheque_status = ?".into());
            values.push(rusqlite::types::Value::Text(status.to_owned()));
        }
        "all" | "" => {}
        _ => return Err(field_err("status", "Invalid cheque status filter.")),
    }
    if let Some(bank) = bank_account_id.map(str::trim).filter(|s| !s.is_empty()) {
        conds.push("lower(trim(COALESCE(p.bank_account, ''))) = lower(trim(?))".into());
        values.push(rusqlite::types::Value::Text(bank.to_owned()));
    }
    let sql = format!(
        "SELECT p.id, p.doc_number, p.payment_type, pt.name, p.cheque_number,
                p.cheque_date, p.bank_account, p.reference, p.amount_paise,
                p.cheque_status, p.status
         FROM payments p JOIN parties pt ON pt.id = p.party_id
         WHERE {} ORDER BY p.cheque_date ASC, p.doc_number ASC",
        conds.join(" AND ")
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("pdc_prepare"))?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            let cheque_date: String = r.get(5)?;
            Ok((
                PdcRowDto {
                    payment_id: r.get(0)?,
                    doc_number: r.get(1)?,
                    payment_type: r.get(2)?,
                    party_name: r.get(3)?,
                    cheque_number: r.get(4)?,
                    cheque_date: Some(cheque_date.clone()),
                    bank_account: r.get(6)?,
                    reference: r.get(7)?,
                    amount: money_string(r.get::<_, i64>(8)?),
                    cheque_status: r.get(9)?,
                    payment_status: r.get(10)?,
                    days_until_due: 0,
                    due: false,
                    overdue: false,
                },
                cheque_date,
            ))
        })
        .map_err(|_| AppError::internal("pdc_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("pdc_collect"))?;
    let mut out = Vec::with_capacity(rows.len());
    for (mut row, cheque_date) in rows {
        // Days from as_of until the cheque date: negative = cheque date already
        // passed. `days_between(a, b)` is a − b, so swap the arguments.
        let diff = days_between(&cheque_date, as_of_date);
        row.days_until_due = diff;
        row.overdue = diff < 0 && row.cheque_status.as_deref() == Some("pending");
        row.due = diff <= 0 && row.cheque_status.as_deref() == Some("pending");
        out.push(row);
    }
    Ok(out)
}

pub fn list_pdc_register(
    db: &Database,
    input: PdcRegisterInput,
) -> Result<Vec<PdcRowDto>, AppError> {
    let as_of = input.as_of_date.trim().to_owned();
    if chrono::NaiveDate::parse_from_str(&as_of, "%Y-%m-%d").is_err() {
        return Err(field_err("as_of_date", "Enter date in YYYY-MM-DD format."));
    }
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let status = input.status.as_deref().unwrap_or("all");
    pdc_rows(&conn, &as_of, status, input.bank_account_id.as_deref())
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PdcRemindersInput {
    pub as_of_date: String,
    /// How many days ahead to remind; default 3.
    pub within_days: Option<u32>,
}

/// Pending cheques whose cheque date is today or overdue (within the lookahead
/// window), for the app-open notification. Read-only; nothing is sent.
pub fn get_pdc_reminders(
    db: &Database,
    input: PdcRemindersInput,
) -> Result<Vec<PdcRowDto>, AppError> {
    let as_of = input.as_of_date.trim().to_owned();
    if chrono::NaiveDate::parse_from_str(&as_of, "%Y-%m-%d").is_err() {
        return Err(field_err("as_of_date", "Enter date in YYYY-MM-DD format."));
    }
    let window = i64::from(input.within_days.unwrap_or(3).clamp(0, 30));
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let rows = pdc_rows(&conn, &as_of, "pending", None)?;
    Ok(rows
        .into_iter()
        .filter(|r| i64::from(r.days_until_due) <= window)
        .collect())
}
