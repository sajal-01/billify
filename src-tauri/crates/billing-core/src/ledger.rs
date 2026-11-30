// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Pure payment allocation, ageing bucket, and party ledger running-balance logic.
//!
//! All monetary values are integer paise (`i64`) and calendar dates are validated
//! `YYYY-MM-DD` strings. No floating-point arithmetic occurs anywhere.

use std::collections::HashSet;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum LedgerError {
    #[error("Payment amount must be strictly positive")]
    NonPositivePaymentAmount,
    #[error("Allocation amounts must be non-negative and total settlement must be positive")]
    InvalidAllocationAmount,
    #[error("Duplicate invoice in allocation list")]
    DuplicateInvoiceAllocation,
    #[error("Allocation exceeds available invoice due")]
    ExceedsInvoiceDue,
    #[error("Total allocated amount exceeds payment amount")]
    ExceedsPaymentAmount,
    #[error("Expected calendar date in YYYY-MM-DD format")]
    InvalidDate,
    #[error("Period start date cannot exceed end date")]
    InvalidDateRange,
    #[error("Integer paise overflow")]
    Overflow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationCandidate {
    pub invoice_id: String,
    pub invoice_due_paise: i64,
    pub cash_paise: i64,
    pub tds_paise: i64,
    pub discount_allowed_paise: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationSummary {
    pub total_allocated_cash_paise: i64,
    pub total_tds_paise: i64,
    pub total_discount_allowed_paise: i64,
    pub unallocated_advance_paise: i64,
}

/// Validates multi-invoice payment allocations, including TDS and discount-allowed
/// adjustments. Enforces:
/// 1. `cash >= 0`, `tds >= 0`, `discount >= 0`, and `cash + tds + discount > 0` per row.
/// 2. `cash + tds + discount <= invoice_due_paise` per invoice (no negative invoice due).
/// 3. `sum(cash) <= payment_amount_paise` (no over-allocation of cash/bank payment).
pub fn validate_payment_allocations(
    payment_amount_paise: i64,
    rows: &[AllocationCandidate],
) -> Result<AllocationSummary, LedgerError> {
    if payment_amount_paise <= 0 {
        return Err(LedgerError::NonPositivePaymentAmount);
    }

    let mut seen_invoices = HashSet::with_capacity(rows.len());
    let mut total_cash: i64 = 0;
    let mut total_tds: i64 = 0;
    let mut total_discount: i64 = 0;

    for row in rows {
        if !seen_invoices.insert(row.invoice_id.as_str()) {
            return Err(LedgerError::DuplicateInvoiceAllocation);
        }
        if row.cash_paise < 0
            || row.tds_paise < 0
            || row.discount_allowed_paise < 0
            || row.invoice_due_paise < 0
        {
            return Err(LedgerError::InvalidAllocationAmount);
        }

        let settled = row
            .cash_paise
            .checked_add(row.tds_paise)
            .and_then(|v| v.checked_add(row.discount_allowed_paise))
            .ok_or(LedgerError::Overflow)?;
        if settled <= 0 {
            return Err(LedgerError::InvalidAllocationAmount);
        }
        if settled > row.invoice_due_paise {
            return Err(LedgerError::ExceedsInvoiceDue);
        }

        total_cash = total_cash
            .checked_add(row.cash_paise)
            .ok_or(LedgerError::Overflow)?;
        total_tds = total_tds
            .checked_add(row.tds_paise)
            .ok_or(LedgerError::Overflow)?;
        total_discount = total_discount
            .checked_add(row.discount_allowed_paise)
            .ok_or(LedgerError::Overflow)?;
    }

    if total_cash > payment_amount_paise {
        return Err(LedgerError::ExceedsPaymentAmount);
    }

    Ok(AllocationSummary {
        total_allocated_cash_paise: total_cash,
        total_tds_paise: total_tds,
        total_discount_allowed_paise: total_discount,
        unallocated_advance_paise: payment_amount_paise - total_cash,
    })
}

fn parse_iso_civil_days(date: &str) -> Result<i64, LedgerError> {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(LedgerError::InvalidDate);
    }
    let y: i64 = date[0..4].parse().map_err(|_| LedgerError::InvalidDate)?;
    let m: i64 = date[5..7].parse().map_err(|_| LedgerError::InvalidDate)?;
    let d: i64 = date[8..10].parse().map_err(|_| LedgerError::InvalidDate)?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return Err(LedgerError::InvalidDate);
    }
    let is_leap = (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0);
    let max_day = match m {
        2 => {
            if is_leap {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if d > max_day {
        return Err(LedgerError::InvalidDate);
    }

    // Howard Hinnant's civil-to-days algorithm (integer arithmetic only).
    let y_adj = y - if m <= 2 { 1 } else { 0 };
    let era = if y_adj >= 0 {
        y_adj / 400
    } else {
        (y_adj - 399) / 400
    };
    let yoe = y_adj - era * 400;
    let m_adj = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * m_adj + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Ok(era * 146_097 + doe - 719_468)
}

/// Validates a `YYYY-MM-DD` calendar date.
pub fn validate_iso_date(date: &str) -> Result<(), LedgerError> {
    parse_iso_civil_days(date).map(|_| ())
}

/// Signed calendar days elapsed from `earlier` to `later` (`later - earlier`).
pub fn days_between_iso_dates(earlier: &str, later: &str) -> Result<i64, LedgerError> {
    let a = parse_iso_civil_days(earlier)?;
    let b = parse_iso_civil_days(later)?;
    Ok(b - a)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgeingBucket {
    NotDue,
    Days0To30,
    Days31To60,
    Days61To90,
    Days90Plus,
}

impl AgeingBucket {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotDue => "not_due",
            Self::Days0To30 => "0_30",
            Self::Days31To60 => "31_60",
            Self::Days61To90 => "61_90",
            Self::Days90Plus => "90_plus",
        }
    }
}

/// Returns `(days_past_due, bucket)` given `as_of_date` and invoice `due_or_doc_date`.
/// Past-due values `0..=30` fall into `Days0To30`; negative means not yet due (`NotDue`).
pub fn classify_ageing_bucket(
    as_of_date: &str,
    due_or_doc_date: &str,
) -> Result<(i64, AgeingBucket), LedgerError> {
    let days = days_between_iso_dates(due_or_doc_date, as_of_date)?;
    let bucket = if days < 0 {
        AgeingBucket::NotDue
    } else if days <= 30 {
        AgeingBucket::Days0To30
    } else if days <= 60 {
        AgeingBucket::Days31To60
    } else if days <= 90 {
        AgeingBucket::Days61To90
    } else {
        AgeingBucket::Days90Plus
    };
    Ok((days, bucket))
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgeingTotals {
    pub not_due_paise: i64,
    pub days_0_30_paise: i64,
    pub days_31_60_paise: i64,
    pub days_61_90_paise: i64,
    pub days_90_plus_paise: i64,
    pub total_outstanding_paise: i64,
}

/// Aggregates `(due_or_doc_date, outstanding_paise)` pairs into due/overdue ageing buckets.
pub fn compute_ageing_totals<'a, I>(as_of_date: &str, items: I) -> Result<AgeingTotals, LedgerError>
where
    I: IntoIterator<Item = (&'a str, i64)>,
{
    validate_iso_date(as_of_date)?;
    let mut totals = AgeingTotals::default();
    for (due_date, amt) in items {
        if amt <= 0 {
            continue;
        }
        let (_, bucket) = classify_ageing_bucket(as_of_date, due_date)?;
        let slot = match bucket {
            AgeingBucket::NotDue => &mut totals.not_due_paise,
            AgeingBucket::Days0To30 => &mut totals.days_0_30_paise,
            AgeingBucket::Days31To60 => &mut totals.days_31_60_paise,
            AgeingBucket::Days61To90 => &mut totals.days_61_90_paise,
            AgeingBucket::Days90Plus => &mut totals.days_90_plus_paise,
        };
        *slot = slot.checked_add(amt).ok_or(LedgerError::Overflow)?;
        totals.total_outstanding_paise = totals
            .total_outstanding_paise
            .checked_add(amt)
            .ok_or(LedgerError::Overflow)?;
    }
    Ok(totals)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerSourceEntry {
    pub id: String,
    pub date: String,
    pub sort_order: u32,
    pub entry_kind: String,
    pub doc_number: String,
    pub description: String,
    pub reference_id: String,
    /// Positive = Debit (increases receivable / reduces payable).
    /// Negative = Credit (reduces receivable / increases payable).
    pub signed_delta_paise: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerStatementLine {
    pub id: String,
    pub date: String,
    pub entry_kind: String,
    pub doc_number: String,
    pub description: String,
    pub reference_id: String,
    pub debit_paise: i64,
    pub credit_paise: i64,
    pub running_balance_paise: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerStatementResult {
    pub period_opening_balance_paise: i64,
    pub total_debits_paise: i64,
    pub total_credits_paise: i64,
    pub closing_balance_paise: i64,
    pub lines: Vec<LedgerStatementLine>,
}

/// Computes a chronological party ledger statement with historical period opening balance
/// and exact integer running balances (`debit - credit`).
pub fn compute_party_ledger(
    opening_balance_signed_paise: i64,
    from_date: Option<&str>,
    to_date: Option<&str>,
    entries: &[LedgerSourceEntry],
) -> Result<LedgerStatementResult, LedgerError> {
    if let Some(f) = from_date {
        validate_iso_date(f)?;
    }
    if let Some(t) = to_date {
        validate_iso_date(t)?;
    }
    if let (Some(f), Some(t)) = (from_date, to_date)
        && f > t
    {
        return Err(LedgerError::InvalidDateRange);
    }

    let mut ordered: Vec<&LedgerSourceEntry> = entries.iter().collect();
    for e in &ordered {
        validate_iso_date(&e.date)?;
    }
    ordered.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then_with(|| a.sort_order.cmp(&b.sort_order))
            .then_with(|| a.id.cmp(&b.id))
    });

    let mut running = opening_balance_signed_paise;
    let mut period_opening_balance_paise = opening_balance_signed_paise;
    let mut period_opening_captured = from_date.is_none();
    let mut total_debits_paise: i64 = 0;
    let mut total_credits_paise: i64 = 0;
    let mut lines = Vec::new();

    for entry in ordered {
        if let Some(t) = to_date
            && entry.date.as_str() > t
        {
            continue;
        }
        if let Some(f) = from_date
            && entry.date.as_str() < f
        {
            running = running
                .checked_add(entry.signed_delta_paise)
                .ok_or(LedgerError::Overflow)?;
            period_opening_balance_paise = running;
            continue;
        }
        if !period_opening_captured {
            period_opening_balance_paise = running;
            period_opening_captured = true;
        }

        let (debit_paise, credit_paise) = if entry.signed_delta_paise >= 0 {
            (entry.signed_delta_paise, 0)
        } else {
            (
                0,
                entry
                    .signed_delta_paise
                    .checked_neg()
                    .ok_or(LedgerError::Overflow)?,
            )
        };

        total_debits_paise = total_debits_paise
            .checked_add(debit_paise)
            .ok_or(LedgerError::Overflow)?;
        total_credits_paise = total_credits_paise
            .checked_add(credit_paise)
            .ok_or(LedgerError::Overflow)?;
        running = running
            .checked_add(entry.signed_delta_paise)
            .ok_or(LedgerError::Overflow)?;

        lines.push(LedgerStatementLine {
            id: entry.id.clone(),
            date: entry.date.clone(),
            entry_kind: entry.entry_kind.clone(),
            doc_number: entry.doc_number.clone(),
            description: entry.description.clone(),
            reference_id: entry.reference_id.clone(),
            debit_paise,
            credit_paise,
            running_balance_paise: running,
        });
    }

    Ok(LedgerStatementResult {
        period_opening_balance_paise,
        total_debits_paise,
        total_credits_paise,
        closing_balance_paise: running,
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn allocation_rules_enforce_bounds_and_adjustments() {
        let rows = vec![
            AllocationCandidate {
                invoice_id: "inv-1".into(),
                invoice_due_paise: 100_000,
                cash_paise: 85_000,
                tds_paise: 10_000,
                discount_allowed_paise: 5_000,
            },
            AllocationCandidate {
                invoice_id: "inv-2".into(),
                invoice_due_paise: 50_000,
                cash_paise: 15_000,
                tds_paise: 0,
                discount_allowed_paise: 0,
            },
        ];
        let summary = validate_payment_allocations(120_000, &rows).unwrap();
        assert_eq!(summary.total_allocated_cash_paise, 100_000);
        assert_eq!(summary.total_tds_paise, 10_000);
        assert_eq!(summary.total_discount_allowed_paise, 5_000);
        assert_eq!(summary.unallocated_advance_paise, 20_000);

        let over_inv = vec![AllocationCandidate {
            invoice_id: "inv-1".into(),
            invoice_due_paise: 10_000,
            cash_paise: 9_000,
            tds_paise: 2_000,
            discount_allowed_paise: 0,
        }];
        assert_eq!(
            validate_payment_allocations(20_000, &over_inv),
            Err(LedgerError::ExceedsInvoiceDue)
        );
        assert_eq!(
            validate_payment_allocations(5_000, &rows),
            Err(LedgerError::ExceedsPaymentAmount)
        );
    }

    #[test]
    fn ageing_buckets_classify_boundary_dates() {
        let totals = compute_ageing_totals(
            "2026-07-01",
            vec![
                ("2026-07-10", 1_000), // not due (-9 days)
                ("2026-07-01", 2_000), // 0 days
                ("2026-06-01", 3_000), // 30 days
                ("2026-05-31", 4_000), // 31 days
                ("2026-05-02", 5_000), // 60 days
                ("2026-05-01", 6_000), // 61 days
                ("2026-04-02", 7_000), // 90 days
                ("2026-04-01", 8_000), // 91 days
            ],
        )
        .unwrap();
        assert_eq!(totals.not_due_paise, 1_000);
        assert_eq!(totals.days_0_30_paise, 5_000);
        assert_eq!(totals.days_31_60_paise, 9_000);
        assert_eq!(totals.days_61_90_paise, 13_000);
        assert_eq!(totals.days_90_plus_paise, 8_000);
        assert_eq!(totals.total_outstanding_paise, 36_000);
    }

    proptest! {
        #[test]
        fn allocations_never_exceed_payment_or_invoice_due(
            payment_amt in 1i64..10_000_000,
            dues in prop::collection::vec(0i64..1_000_000, 1..6),
            cashes in prop::collection::vec(-1000i64..1_000_000, 1..6),
            tds_vals in prop::collection::vec(0i64..100_000, 1..6),
            disc_vals in prop::collection::vec(0i64..100_000, 1..6),
        ) {
            let count = dues.len().min(cashes.len()).min(tds_vals.len()).min(disc_vals.len());
            let rows: Vec<AllocationCandidate> = (0..count)
                .map(|i| AllocationCandidate {
                    invoice_id: format!("inv-{i}"),
                    invoice_due_paise: dues[i],
                    cash_paise: cashes[i],
                    tds_paise: tds_vals[i],
                    discount_allowed_paise: disc_vals[i],
                })
                .collect();

            match validate_payment_allocations(payment_amt, &rows) {
                Ok(summary) => {
                    prop_assert!(summary.total_allocated_cash_paise <= payment_amt);
                    prop_assert!(summary.unallocated_advance_paise >= 0);
                    prop_assert_eq!(
                        summary.total_allocated_cash_paise + summary.unallocated_advance_paise,
                        payment_amt
                    );
                    for r in &rows {
                        prop_assert!(r.cash_paise + r.tds_paise + r.discount_allowed_paise <= r.invoice_due_paise);
                    }
                }
                Err(_) => {
                    let any_invalid = rows.iter().any(|r| {
                        r.cash_paise < 0
                            || r.tds_paise < 0
                            || r.discount_allowed_paise < 0
                            || r.cash_paise + r.tds_paise + r.discount_allowed_paise <= 0
                            || r.cash_paise + r.tds_paise + r.discount_allowed_paise > r.invoice_due_paise
                    });
                    let total_cash: i128 = rows.iter().map(|r| i128::from(r.cash_paise)).sum();
                    prop_assert!(any_invalid || total_cash > i128::from(payment_amt));
                }
            }
        }

        #[test]
        fn ledger_running_balance_matches_bruteforce_oracle(
            opening in -1_000_000i64..1_000_000,
            deltas in prop::collection::vec((-500_000i64..500_000, 1u32..28, 0u8..3), 0..25),
            reverse_idx in proptest::option::of(0usize..25),
        ) {
            let mut entries: Vec<LedgerSourceEntry> = deltas
                .iter()
                .enumerate()
                .map(|(i, (delta, day, kind_idx))| LedgerSourceEntry {
                    id: format!("e-{i:02}"),
                    date: format!("2026-06-{day:02}"),
                    sort_order: *kind_idx as u32,
                    entry_kind: "tx".into(),
                    doc_number: format!("DOC-{i:02}"),
                    description: "entry".into(),
                    reference_id: format!("ref-{i}"),
                    signed_delta_paise: *delta,
                })
                .collect();

            if let Some(idx) = reverse_idx
                && !entries.is_empty()
            {
                let target = entries[idx % entries.len()].clone();
                entries.push(LedgerSourceEntry {
                    id: format!("{}-rev", target.id),
                    date: "2026-06-29".into(),
                    sort_order: 9,
                    entry_kind: "reversal".into(),
                    doc_number: format!("REV-{}", target.doc_number),
                    description: "reversal".into(),
                    reference_id: target.reference_id.clone(),
                    signed_delta_paise: -target.signed_delta_paise,
                });
            }

            let full = compute_party_ledger(opening, None, None, &entries).unwrap();
            let oracle_closing = opening
                + entries
                    .iter()
                    .map(|e| e.signed_delta_paise)
                    .sum::<i64>();
            prop_assert_eq!(full.closing_balance_paise, oracle_closing);
            prop_assert_eq!(
                full.period_opening_balance_paise + full.total_debits_paise - full.total_credits_paise,
                full.closing_balance_paise
            );

            // Period slice oracle check
            let sliced = compute_party_ledger(opening, Some("2026-06-10"), Some("2026-06-25"), &entries).unwrap();
            let oracle_slice_open = opening
                + entries
                    .iter()
                    .filter(|e| e.date.as_str() < "2026-06-10")
                    .map(|e| e.signed_delta_paise)
                    .sum::<i64>();
            let oracle_slice_close = opening
                + entries
                    .iter()
                    .filter(|e| e.date.as_str() <= "2026-06-25")
                    .map(|e| e.signed_delta_paise)
                    .sum::<i64>();
            prop_assert_eq!(sliced.period_opening_balance_paise, oracle_slice_open);
            prop_assert_eq!(sliced.closing_balance_paise, oracle_slice_close);
            if let Some(last) = sliced.lines.last() {
                prop_assert_eq!(last.running_balance_paise, sliced.closing_balance_paise);
            }
        }
    }
}
