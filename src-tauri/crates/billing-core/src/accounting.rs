// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Pure double-entry accounting primitives, line validation, and posting rules.
//!
//! All monetary amounts are signed or non-negative integer paise (`i64` / `i128`
//! overflow checks); no binary floats are used anywhere.

/// Standard Chart-of-Accounts classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountType {
    Asset,
    Liability,
    Equity,
    Income,
    Expense,
}

impl AccountType {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "asset" => Some(Self::Asset),
            "liability" => Some(Self::Liability),
            "equity" => Some(Self::Equity),
            "income" => Some(Self::Income),
            "expense" => Some(Self::Expense),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Asset => "asset",
            Self::Liability => "liability",
            Self::Equity => "equity",
            Self::Income => "income",
            Self::Expense => "expense",
        }
    }

    /// True when increases are recorded as debits (Assets and Expenses).
    pub fn is_debit_normal(&self) -> bool {
        matches!(self, Self::Asset | Self::Expense)
    }

    /// Net balance in the account's normal orientation (`debit - credit` for debit-normal,
    /// `credit - debit` for credit-normal).
    pub fn normal_balance_paise(&self, total_debit_paise: i64, total_credit_paise: i64) -> i64 {
        if self.is_debit_normal() {
            total_debit_paise.saturating_sub(total_credit_paise)
        } else {
            total_credit_paise.saturating_sub(total_debit_paise)
        }
    }
}

/// Canonical system account IDs seeded in migration `0009.sql`.
pub mod system_accounts {
    pub const CASH: &str = "acct-1000";
    pub const BANK: &str = "acct-1010";
    pub const ACCOUNTS_RECEIVABLE: &str = "acct-1110";
    pub const INVENTORY: &str = "acct-1130";
    pub const INPUT_CGST: &str = "acct-1210";
    pub const INPUT_SGST: &str = "acct-1220";
    pub const INPUT_IGST: &str = "acct-1230";
    pub const INPUT_CESS: &str = "acct-1240";
    pub const TDS_RECEIVABLE: &str = "acct-1250";

    pub const ACCOUNTS_PAYABLE: &str = "acct-2110";
    pub const OUTPUT_CGST: &str = "acct-2210";
    pub const OUTPUT_SGST: &str = "acct-2220";
    pub const OUTPUT_IGST: &str = "acct-2230";
    pub const OUTPUT_CESS: &str = "acct-2240";
    pub const OUTPUT_RCM_PAYABLE: &str = "acct-2250";
    pub const TDS_PAYABLE: &str = "acct-2260";

    pub const OWNER_CAPITAL: &str = "acct-3000";
    pub const OPENING_BALANCE_EQUITY: &str = "acct-3100";

    pub const SALES_REVENUE: &str = "acct-4000";
    pub const SALES_RETURNS: &str = "acct-4100";
    pub const DISCOUNT_RECEIVED: &str = "acct-4200";

    pub const COGS: &str = "acct-5000";
    pub const PURCHASES_SERVICE_EXPENSE: &str = "acct-5100";
    pub const INVENTORY_ADJUSTMENT: &str = "acct-5110";
    pub const OPERATING_EXPENSE: &str = "acct-5200";
    pub const DISCOUNT_ALLOWED: &str = "acct-5300";
    pub const ROUND_OFF: &str = "acct-5400";
    pub const PRODUCTION_LABOUR_ABSORBED: &str = "acct-5500";
    pub const PRODUCTION_OVERHEAD_ABSORBED: &str = "acct-5510";
    pub const PRODUCTION_ROUNDING_VARIANCE: &str = "acct-5520";
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum AccountingError {
    #[error("Journal entry requires at least two non-zero lines")]
    EmptyLines,
    #[error("Line {index} must have strictly one positive side (debit XOR credit)")]
    InvalidLineAmounts { index: usize },
    #[error("Journal entry is unbalanced: debits ({debit_paise}) != credits ({credit_paise})")]
    Unbalanced { debit_paise: i64, credit_paise: i64 },
    #[error("Monetary sum overflows i64 paise")]
    Overflow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalLineSpec {
    pub account_id: String,
    pub debit_paise: i64,
    pub credit_paise: i64,
    pub party_id: Option<String>,
    pub description: Option<String>,
    /// Optional cost-centre / project tag (B14). Reporting only; never
    /// changes amounts.
    pub cost_centre_id: Option<String>,
}

impl JournalLineSpec {
    pub fn debit(
        account_id: impl Into<String>,
        amount_paise: i64,
        party_id: Option<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            account_id: account_id.into(),
            debit_paise: amount_paise,
            credit_paise: 0,
            party_id,
            description: Some(description.into()),
            cost_centre_id: None,
        }
    }

    pub fn credit(
        account_id: impl Into<String>,
        amount_paise: i64,
        party_id: Option<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            account_id: account_id.into(),
            debit_paise: 0,
            credit_paise: amount_paise,
            party_id,
            description: Some(description.into()),
            cost_centre_id: None,
        }
    }
}

/// Validates that lines are non-empty, every line has strictly `debit > 0 XOR credit > 0`,
/// and `sum(debits) == sum(credits)`. Returns `(total_debit_paise, total_credit_paise)`.
pub fn validate_balanced_lines(lines: &[JournalLineSpec]) -> Result<(i64, i64), AccountingError> {
    let has_nonzero = lines
        .iter()
        .any(|l| l.debit_paise > 0 || l.credit_paise > 0);
    if lines.len() < 2 || !has_nonzero {
        return Err(AccountingError::EmptyLines);
    }
    let mut sum_dr: i128 = 0;
    let mut sum_cr: i128 = 0;
    for (idx, line) in lines.iter().enumerate() {
        let valid_dr = line.debit_paise > 0 && line.credit_paise == 0;
        let valid_cr = line.credit_paise > 0 && line.debit_paise == 0;
        if !(valid_dr ^ valid_cr) {
            return Err(AccountingError::InvalidLineAmounts { index: idx });
        }
        sum_dr = sum_dr
            .checked_add(i128::from(line.debit_paise))
            .ok_or(AccountingError::Overflow)?;
        sum_cr = sum_cr
            .checked_add(i128::from(line.credit_paise))
            .ok_or(AccountingError::Overflow)?;
    }
    if sum_dr != sum_cr {
        return Err(AccountingError::Unbalanced {
            debit_paise: i64::try_from(sum_dr).unwrap_or(i64::MAX),
            credit_paise: i64::try_from(sum_cr).unwrap_or(i64::MAX),
        });
    }
    let dr = i64::try_from(sum_dr).map_err(|_| AccountingError::Overflow)?;
    let cr = i64::try_from(sum_cr).map_err(|_| AccountingError::Overflow)?;
    Ok((dr, cr))
}

/// Swaps debit and credit amounts on every line to form a balanced reversing entry.
pub fn invert_journal_lines(lines: &[JournalLineSpec]) -> Vec<JournalLineSpec> {
    lines
        .iter()
        .map(|l| JournalLineSpec {
            account_id: l.account_id.clone(),
            debit_paise: l.credit_paise,
            credit_paise: l.debit_paise,
            party_id: l.party_id.clone(),
            description: l.description.clone(),
            cost_centre_id: l.cost_centre_id.clone(),
        })
        .collect()
}

fn push_if_nonzero(lines: &mut Vec<JournalLineSpec>, line: JournalLineSpec) {
    if line.debit_paise > 0 || line.credit_paise > 0 {
        lines.push(line);
    }
}

/// Inputs for sales invoice / credit note / debit note journal lines.
#[derive(Debug, Clone)]
pub struct SalesJournalInput {
    /// `"sales_invoice"` | `"credit_note"` | `"debit_note"`
    pub doc_type: String,
    pub party_id: String,
    pub doc_label: String,
    pub total_taxable_paise: i64,
    pub total_cgst_paise: i64,
    pub total_sgst_paise: i64,
    pub total_igst_paise: i64,
    pub total_cess_paise: i64,
    pub round_off_paise: i64,
    pub grand_total_paise: i64,
    /// Non-negative stock valuation change caused by the document's `stock_movements`.
    /// For `sales_invoice`/`debit_note` this is inventory decreased (`V_before - V_after`);
    /// for `credit_note` this is inventory restocked (`V_after - V_before`).
    pub stock_valuation_delta_paise: i64,
}

/// Builds balanced journal lines for an issued sales invoice, debit note, or credit note.
/// Returns an empty `Vec` only if every monetary leg is zero.
pub fn build_sales_journal_lines(input: &SalesJournalInput) -> Vec<JournalLineSpec> {
    let mut lines = Vec::new();
    let is_credit_note = input.doc_type == "credit_note";
    let pid = Some(input.party_id.clone());

    if is_credit_note {
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::debit(
                system_accounts::SALES_RETURNS,
                input.total_taxable_paise,
                None,
                format!("Sales return ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::debit(
                system_accounts::OUTPUT_CGST,
                input.total_cgst_paise,
                None,
                format!("Output CGST reversed ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::debit(
                system_accounts::OUTPUT_SGST,
                input.total_sgst_paise,
                None,
                format!("Output SGST reversed ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::debit(
                system_accounts::OUTPUT_IGST,
                input.total_igst_paise,
                None,
                format!("Output IGST reversed ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::debit(
                system_accounts::OUTPUT_CESS,
                input.total_cess_paise,
                None,
                format!("Output Cess reversed ({})", input.doc_label),
            ),
        );
        if input.round_off_paise > 0 {
            lines.push(JournalLineSpec::debit(
                system_accounts::ROUND_OFF,
                input.round_off_paise,
                None,
                format!("Round-off reversed ({})", input.doc_label),
            ));
        } else if input.round_off_paise < 0 {
            lines.push(JournalLineSpec::credit(
                system_accounts::ROUND_OFF,
                -input.round_off_paise,
                None,
                format!("Round-off reversed ({})", input.doc_label),
            ));
        }
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::credit(
                system_accounts::ACCOUNTS_RECEIVABLE,
                input.grand_total_paise,
                pid,
                format!("Customer credit ({})", input.doc_label),
            ),
        );
        if input.stock_valuation_delta_paise > 0 {
            lines.push(JournalLineSpec::debit(
                system_accounts::INVENTORY,
                input.stock_valuation_delta_paise,
                None,
                format!("Inventory restocked ({})", input.doc_label),
            ));
            lines.push(JournalLineSpec::credit(
                system_accounts::COGS,
                input.stock_valuation_delta_paise,
                None,
                format!("COGS reversed ({})", input.doc_label),
            ));
        }
    } else {
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::debit(
                system_accounts::ACCOUNTS_RECEIVABLE,
                input.grand_total_paise,
                pid,
                format!("Customer receivable ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::credit(
                system_accounts::SALES_REVENUE,
                input.total_taxable_paise,
                None,
                format!("Sales revenue ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::credit(
                system_accounts::OUTPUT_CGST,
                input.total_cgst_paise,
                None,
                format!("Output CGST ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::credit(
                system_accounts::OUTPUT_SGST,
                input.total_sgst_paise,
                None,
                format!("Output SGST ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::credit(
                system_accounts::OUTPUT_IGST,
                input.total_igst_paise,
                None,
                format!("Output IGST ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::credit(
                system_accounts::OUTPUT_CESS,
                input.total_cess_paise,
                None,
                format!("Output Cess ({})", input.doc_label),
            ),
        );
        if input.round_off_paise > 0 {
            lines.push(JournalLineSpec::credit(
                system_accounts::ROUND_OFF,
                input.round_off_paise,
                None,
                format!("Round-off ({})", input.doc_label),
            ));
        } else if input.round_off_paise < 0 {
            lines.push(JournalLineSpec::debit(
                system_accounts::ROUND_OFF,
                -input.round_off_paise,
                None,
                format!("Round-off ({})", input.doc_label),
            ));
        }
        if input.stock_valuation_delta_paise > 0 {
            lines.push(JournalLineSpec::debit(
                system_accounts::COGS,
                input.stock_valuation_delta_paise,
                None,
                format!("Cost of goods sold ({})", input.doc_label),
            ));
            lines.push(JournalLineSpec::credit(
                system_accounts::INVENTORY,
                input.stock_valuation_delta_paise,
                None,
                format!("Inventory dispatched ({})", input.doc_label),
            ));
        }
    }

    lines
}

/// Inputs for purchase bill / purchase return journal lines.
///
/// Blocked 17(5) and ineligible ITC taxes are pre-added into `stock_goods_cost_paise`
/// or `service_expense_cost_paise`; only recoverable (`eligible`) tax appears in `eligible_*_paise`.
#[derive(Debug, Clone)]
pub struct PurchaseJournalInput {
    /// `"purchase_bill"` | `"purchase_return"`
    pub doc_type: String,
    pub vendor_id: String,
    pub doc_label: String,
    pub is_reverse_charge: bool,
    /// Cost of stock-tracked goods lines (`taxable` when eligible, `taxable + tax` when blocked/ineligible).
    pub stock_goods_cost_paise: i64,
    /// Exact non-negative valuation delta recorded in `stock_movements` (`|V_after - V_before|`).
    pub stock_valuation_delta_paise: i64,
    /// Cost of services & untracked lines (`taxable` when eligible, `taxable + tax` when blocked/ineligible).
    pub service_expense_cost_paise: i64,
    pub eligible_cgst_paise: i64,
    pub eligible_sgst_paise: i64,
    pub eligible_igst_paise: i64,
    pub eligible_cess_paise: i64,
    pub total_tax_paise: i64,
    pub round_off_paise: i64,
    pub vendor_payable_paise: i64,
}

/// Builds balanced journal lines for a posted purchase bill or purchase return.
pub fn build_purchase_journal_lines(input: &PurchaseJournalInput) -> Vec<JournalLineSpec> {
    let mut bill_lines = Vec::new();
    let vid = Some(input.vendor_id.clone());

    // Inventory leg matches exact stock_movements valuation change; any <=1 paisa WAC/qty truncation
    // sits in Round Off so Inventory GL == stock valuation invariant holds identically.
    push_if_nonzero(
        &mut bill_lines,
        JournalLineSpec::debit(
            system_accounts::INVENTORY,
            input.stock_valuation_delta_paise,
            None,
            format!("Inventory purchased ({})", input.doc_label),
        ),
    );
    let goods_rounding_diff = input.stock_goods_cost_paise - input.stock_valuation_delta_paise;
    if goods_rounding_diff > 0 {
        bill_lines.push(JournalLineSpec::debit(
            system_accounts::ROUND_OFF,
            goods_rounding_diff,
            None,
            format!("Inventory WAC rounding diff ({})", input.doc_label),
        ));
    } else if goods_rounding_diff < 0 {
        bill_lines.push(JournalLineSpec::credit(
            system_accounts::ROUND_OFF,
            -goods_rounding_diff,
            None,
            format!("Inventory WAC rounding diff ({})", input.doc_label),
        ));
    }

    push_if_nonzero(
        &mut bill_lines,
        JournalLineSpec::debit(
            system_accounts::PURCHASES_SERVICE_EXPENSE,
            input.service_expense_cost_paise,
            None,
            format!("Purchases / services ({})", input.doc_label),
        ),
    );
    push_if_nonzero(
        &mut bill_lines,
        JournalLineSpec::debit(
            system_accounts::INPUT_CGST,
            input.eligible_cgst_paise,
            None,
            format!("Input CGST ({})", input.doc_label),
        ),
    );
    push_if_nonzero(
        &mut bill_lines,
        JournalLineSpec::debit(
            system_accounts::INPUT_SGST,
            input.eligible_sgst_paise,
            None,
            format!("Input SGST ({})", input.doc_label),
        ),
    );
    push_if_nonzero(
        &mut bill_lines,
        JournalLineSpec::debit(
            system_accounts::INPUT_IGST,
            input.eligible_igst_paise,
            None,
            format!("Input IGST ({})", input.doc_label),
        ),
    );
    push_if_nonzero(
        &mut bill_lines,
        JournalLineSpec::debit(
            system_accounts::INPUT_CESS,
            input.eligible_cess_paise,
            None,
            format!("Input Cess ({})", input.doc_label),
        ),
    );

    if input.is_reverse_charge {
        push_if_nonzero(
            &mut bill_lines,
            JournalLineSpec::credit(
                system_accounts::OUTPUT_RCM_PAYABLE,
                input.total_tax_paise,
                None,
                format!("RCM GST liability ({})", input.doc_label),
            ),
        );
    } else if input.round_off_paise > 0 {
        bill_lines.push(JournalLineSpec::debit(
            system_accounts::ROUND_OFF,
            input.round_off_paise,
            None,
            format!("Bill round-off ({})", input.doc_label),
        ));
    } else if input.round_off_paise < 0 {
        bill_lines.push(JournalLineSpec::credit(
            system_accounts::ROUND_OFF,
            -input.round_off_paise,
            None,
            format!("Bill round-off ({})", input.doc_label),
        ));
    }

    push_if_nonzero(
        &mut bill_lines,
        JournalLineSpec::credit(
            system_accounts::ACCOUNTS_PAYABLE,
            input.vendor_payable_paise,
            vid,
            format!("Vendor payable ({})", input.doc_label),
        ),
    );

    if input.doc_type == "purchase_return" {
        invert_journal_lines(&bill_lines)
    } else {
        bill_lines
    }
}

/// Inputs for receipt (`payment_type = "receipt"`) or vendor payment (`"payment"`).
#[derive(Debug, Clone)]
pub struct PaymentJournalInput {
    pub payment_type: String,
    pub mode: String,
    pub party_id: String,
    pub doc_label: String,
    pub amount_paise: i64,
    pub tds_paise: i64,
    pub discount_allowed_paise: i64,
    /// Optional resolved cash/bank ledger account (B10: bank accounts mapped to
    /// ledger accounts). When `None`, falls back to `account_for_payment_mode`.
    pub cash_bank_account_id: Option<String>,
}

pub fn account_for_payment_mode(mode: &str) -> &'static str {
    if mode.trim() == "cash" {
        system_accounts::CASH
    } else {
        system_accounts::BANK
    }
}

/// Builds balanced journal lines for a receipt or vendor payment.
pub fn build_payment_journal_lines(input: &PaymentJournalInput) -> Vec<JournalLineSpec> {
    let mut lines = Vec::new();
    let pid = Some(input.party_id.clone());
    let cash_bank_acct = input
        .cash_bank_account_id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| account_for_payment_mode(&input.mode));
    let total_settled = input.amount_paise + input.tds_paise + input.discount_allowed_paise;

    if input.payment_type == "payment" {
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::debit(
                system_accounts::ACCOUNTS_PAYABLE,
                total_settled,
                pid,
                format!("Vendor payment ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::credit(
                cash_bank_acct,
                input.amount_paise,
                None,
                format!("Paid via {} ({})", input.mode, input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::credit(
                system_accounts::TDS_PAYABLE,
                input.tds_paise,
                None,
                format!("TDS deducted ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::credit(
                system_accounts::DISCOUNT_RECEIVED,
                input.discount_allowed_paise,
                None,
                format!("Discount received ({})", input.doc_label),
            ),
        );
    } else {
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::debit(
                cash_bank_acct,
                input.amount_paise,
                None,
                format!("Received via {} ({})", input.mode, input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::debit(
                system_accounts::TDS_RECEIVABLE,
                input.tds_paise,
                None,
                format!("TDS deducted by customer ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::debit(
                system_accounts::DISCOUNT_ALLOWED,
                input.discount_allowed_paise,
                None,
                format!("Discount allowed ({})", input.doc_label),
            ),
        );
        push_if_nonzero(
            &mut lines,
            JournalLineSpec::credit(
                system_accounts::ACCOUNTS_RECEIVABLE,
                total_settled,
                pid,
                format!("Customer receipt ({})", input.doc_label),
            ),
        );
    }

    lines
}

/// Inputs for manufacturing production order completion.
#[derive(Debug, Clone)]
pub struct ProductionJournalInput {
    pub doc_label: String,
    /// Valuation increase on finished goods (`V_after - V_before`).
    pub fg_inventory_delta_paise: i64,
    /// Total valuation decrease across consumed components (`SUM(V_before - V_after)`).
    pub consumed_inventory_delta_paise: i64,
    pub labour_cost_paise: i64,
    pub overhead_cost_paise: i64,
}

/// Builds balanced journal lines for production order completion:
/// - `Dr Inventory` (`fg_inventory_delta_paise`)
/// - `Cr Inventory` (`consumed_inventory_delta_paise`)
/// - `Cr Production Labour Absorbed` (`labour_cost_paise`)
/// - `Cr Production Overhead Absorbed` (`overhead_cost_paise`)
/// - Remainder to `Production Rounding Variance` so debits == credits and Inventory GL == stock valuation.
pub fn build_production_journal_lines(input: &ProductionJournalInput) -> Vec<JournalLineSpec> {
    let mut lines = Vec::new();
    push_if_nonzero(
        &mut lines,
        JournalLineSpec::debit(
            system_accounts::INVENTORY,
            input.fg_inventory_delta_paise,
            None,
            format!("Finished goods output ({})", input.doc_label),
        ),
    );
    push_if_nonzero(
        &mut lines,
        JournalLineSpec::credit(
            system_accounts::INVENTORY,
            input.consumed_inventory_delta_paise,
            None,
            format!("Components consumed ({})", input.doc_label),
        ),
    );
    push_if_nonzero(
        &mut lines,
        JournalLineSpec::credit(
            system_accounts::PRODUCTION_LABOUR_ABSORBED,
            input.labour_cost_paise,
            None,
            format!("Direct labour absorbed ({})", input.doc_label),
        ),
    );
    push_if_nonzero(
        &mut lines,
        JournalLineSpec::credit(
            system_accounts::PRODUCTION_OVERHEAD_ABSORBED,
            input.overhead_cost_paise,
            None,
            format!("Factory overhead absorbed ({})", input.doc_label),
        ),
    );

    let total_credits =
        input.consumed_inventory_delta_paise + input.labour_cost_paise + input.overhead_cost_paise;
    let remainder = total_credits - input.fg_inventory_delta_paise;
    if remainder > 0 {
        lines.push(JournalLineSpec::debit(
            system_accounts::PRODUCTION_ROUNDING_VARIANCE,
            remainder,
            None,
            format!("Production rounding variance ({})", input.doc_label),
        ));
    } else if remainder < 0 {
        lines.push(JournalLineSpec::credit(
            system_accounts::PRODUCTION_ROUNDING_VARIANCE,
            -remainder,
            None,
            format!("Production rounding variance ({})", input.doc_label),
        ));
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn sales_purchase_payment_production_rules_balance() {
        let sales = build_sales_journal_lines(&SalesJournalInput {
            doc_type: "sales_invoice".into(),
            party_id: "p1".into(),
            doc_label: "INV-0001".into(),
            total_taxable_paise: 100_000,
            total_cgst_paise: 9_000,
            total_sgst_paise: 9_000,
            total_igst_paise: 0,
            total_cess_paise: 0,
            round_off_paise: 40,
            grand_total_paise: 118_040,
            stock_valuation_delta_paise: 70_000,
        });
        assert_eq!(validate_balanced_lines(&sales), Ok((188_040, 188_040)));

        let rcm_bill = build_purchase_journal_lines(&PurchaseJournalInput {
            doc_type: "purchase_bill".into(),
            vendor_id: "v1".into(),
            doc_label: "PINV-0001".into(),
            is_reverse_charge: true,
            stock_goods_cost_paise: 50_000,
            stock_valuation_delta_paise: 49_999,
            service_expense_cost_paise: 11_800,
            eligible_cgst_paise: 4_500,
            eligible_sgst_paise: 4_500,
            eligible_igst_paise: 0,
            eligible_cess_paise: 0,
            total_tax_paise: 10_800,
            round_off_paise: 0,
            vendor_payable_paise: 60_000,
        });
        assert_eq!(validate_balanced_lines(&rcm_bill), Ok((70_800, 70_800)));

        let rcpt = build_payment_journal_lines(&PaymentJournalInput {
            payment_type: "receipt".into(),
            mode: "upi".into(),
            party_id: "p1".into(),
            doc_label: "RCPT-0001".into(),
            amount_paise: 95_000,
            tds_paise: 3_000,
            discount_allowed_paise: 2_000,
            cash_bank_account_id: None,
        });
        assert_eq!(validate_balanced_lines(&rcpt), Ok((100_000, 100_000)));

        let prod = build_production_journal_lines(&ProductionJournalInput {
            doc_label: "PROD-0001".into(),
            fg_inventory_delta_paise: 99,
            consumed_inventory_delta_paise: 80,
            labour_cost_paise: 15,
            overhead_cost_paise: 5,
        });
        assert_eq!(validate_balanced_lines(&prod), Ok((100, 100)));
    }

    #[test]
    fn rejects_unbalanced_or_invalid_lines() {
        let err = validate_balanced_lines(&[
            JournalLineSpec::debit(system_accounts::CASH, 100, None, "dr"),
            JournalLineSpec::credit(system_accounts::SALES_REVENUE, 99, None, "cr"),
        ])
        .unwrap_err();
        assert_eq!(
            err,
            AccountingError::Unbalanced {
                debit_paise: 100,
                credit_paise: 99
            }
        );

        let both = validate_balanced_lines(&[
            JournalLineSpec {
                account_id: system_accounts::CASH.into(),
                debit_paise: 50,
                credit_paise: 50,
                party_id: None,
                description: None,
                cost_centre_id: None,
            },
            JournalLineSpec::credit(system_accounts::SALES_REVENUE, 50, None, "cr"),
        ]);
        assert!(matches!(
            both,
            Err(AccountingError::InvalidLineAmounts { index: 0 })
        ));
    }

    proptest! {
        #[test]
        fn any_valid_documents_produce_balanced_and_reversible_journals(
            taxable in 1_000i64..10_000_000i64,
            cgst in 0i64..900_000i64,
            sgst in 0i64..900_000i64,
            round_off in -50i64..=50i64,
            cogs in 0i64..5_000_000i64,
            is_credit_note in any::<bool>(),
        ) {
            let grand = taxable + cgst + sgst + round_off;
            let lines = build_sales_journal_lines(&SalesJournalInput {
                doc_type: if is_credit_note { "credit_note".into() } else { "sales_invoice".into() },
                party_id: "p-prop".into(),
                doc_label: "DOC-1".into(),
                total_taxable_paise: taxable,
                total_cgst_paise: cgst,
                total_sgst_paise: sgst,
                total_igst_paise: 0,
                total_cess_paise: 0,
                round_off_paise: round_off,
                grand_total_paise: grand,
                stock_valuation_delta_paise: cogs,
            });
            let (dr, cr) = validate_balanced_lines(&lines).unwrap();
            prop_assert_eq!(dr, cr);
            let inv = invert_journal_lines(&lines);
            let (idr, icr) = validate_balanced_lines(&inv).unwrap();
            prop_assert_eq!(idr, dr);
            prop_assert_eq!(icr, cr);
        }
    }
}
