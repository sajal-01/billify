// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Pure stock/inventory domain logic.
//!
//! All quantities are stored as integer thousandths (3 decimal places:
//! `1.000` unit = `1_000` thousandths) to avoid binary floating point.
//! Unit costs and valuations are stored as integer paise (`1.00` INR = `100` paise).
//!
//! **Weighted Average Cost (WAC) policy & rounding**:
//! - Inward receipt when `current_stock > 0`:
//!   `new_wac_paise = (current_stock_thou * current_wac_paise + inward_qty_thou * inward_unit_cost_paise) / (current_stock_thou + inward_qty_thou)`
//!   using `i128` intermediate arithmetic with integer truncation toward zero
//!   (max rounding variance: 1 paisa per inward event).
//! - Inward receipt when `current_stock <= 0` and resulting stock `> 0`:
//!   WAC resets to `inward_unit_cost_paise` because prior negative stock carried no physical cost layer.
//! - Outward issue (sales invoice, outward adjustment):
//!   Issues at `current_wac_paise` and does **not** alter `wac_paise`.
//! - Reversal of an earlier receipt (purchase bill cancellation / purchase return):
//!   Subtracts `reversed_qty_thou * reversed_unit_cost_paise` from total value and divides by remaining positive stock.
//! - Total valuation in paise:
//!   `max(0, stock_thou) * wac_paise / 1000` (truncated toward zero).

/// Negative-stock policy stored per business profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NegativeStockPolicy {
    /// Reject the outward transaction if stock would drop below zero.
    Block,
    /// Allow the outward transaction and emit a low/negative stock warning.
    Warn,
    /// Silently allow negative stock.
    Allow,
}

impl NegativeStockPolicy {
    pub fn from_str_policy(s: &str) -> Option<Self> {
        match s.trim() {
            "block" => Some(Self::Block),
            "warn" => Some(Self::Warn),
            "allow" => Some(Self::Allow),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Warn => "warn",
            Self::Allow => "allow",
        }
    }
}

/// Direction of a stock ledger movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockDirection {
    In,
    Out,
}

impl StockDirection {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
        }
    }
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum QuantityError {
    #[error("Expected an ungrouped non-negative decimal quantity string")]
    InvalidDecimal,
    #[error("Quantity cannot be negative")]
    Negative,
    #[error("Quantity allows at most 3 decimal places")]
    TooManyDecimals,
    #[error("Quantity exceeds the supported range")]
    Overflow,
}

/// Strictly parse an ungrouped non-negative decimal quantity string (up to 3 decimal places)
/// into integer thousandths. `"12.5"` -> `12_500`, `"3"` -> `3_000`, `"0.001"` -> `1`.
pub fn parse_quantity_thousandths(input: &str) -> Result<i64, QuantityError> {
    let trimmed = input.trim();
    if trimmed.starts_with('-') {
        return Err(QuantityError::Negative);
    }
    let mut parts = trimmed.split('.');
    let whole = parts.next().ok_or(QuantityError::InvalidDecimal)?;
    let fraction = parts.next();
    if parts.next().is_some()
        || whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || (whole.len() > 1 && whole.starts_with('0'))
    {
        return Err(QuantityError::InvalidDecimal);
    }
    if let Some(frac) = fraction {
        if frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
            return Err(QuantityError::InvalidDecimal);
        }
        if frac.len() > 3 {
            return Err(QuantityError::TooManyDecimals);
        }
    }
    let whole_val: i128 = whole.parse().map_err(|_| QuantityError::Overflow)?;
    let digits = fraction.unwrap_or("").as_bytes();
    let digit = |i| i128::from(digits.get(i).map_or(0, |b| b - b'0'));
    let thousandths = whole_val
        .checked_mul(1000)
        .and_then(|n| n.checked_add(digit(0) * 100 + digit(1) * 10 + digit(2)))
        .ok_or(QuantityError::Overflow)?;
    i64::try_from(thousandths).map_err(|_| QuantityError::Overflow)
}

/// Format integer thousandths back into a trimmed decimal string (e.g. `12_500` -> `"12.5"`).
pub fn quantity_string(thousandths: i64) -> String {
    let abs = thousandths.unsigned_abs();
    let sign = if thousandths < 0 { "-" } else { "" };
    let whole = abs / 1000;
    let frac = abs % 1000;
    if frac == 0 {
        format!("{sign}{whole}")
    } else if frac.is_multiple_of(100) {
        format!("{sign}{whole}.{}", frac / 100)
    } else if frac.is_multiple_of(10) {
        format!("{sign}{whole}.{:02}", frac / 10)
    } else {
        format!("{sign}{whole}.{frac:03}")
    }
}

/// Compute the new weighted average cost (in paise per unit) after an inward movement.
///
/// Returns `None` when resulting stock is `<= 0` (WAC undefined).
/// When `current_stock_thou <= 0` and `new_stock > 0`, WAC resets to `inward_unit_cost_paise`.
pub fn weighted_average_cost(
    current_stock_thou: i64,
    current_wac_paise: i64,
    inward_qty_thou: i64,
    inward_unit_cost_paise: i64,
) -> Option<i64> {
    if inward_qty_thou <= 0 {
        return if current_stock_thou > 0 {
            Some(current_wac_paise)
        } else {
            None
        };
    }
    let new_stock = current_stock_thou.checked_add(inward_qty_thou)?;
    if new_stock <= 0 {
        return None;
    }
    if current_stock_thou <= 0 {
        return Some(inward_unit_cost_paise.max(0));
    }
    let old_value = i128::from(current_stock_thou) * i128::from(current_wac_paise.max(0));
    let new_value = i128::from(inward_qty_thou) * i128::from(inward_unit_cost_paise.max(0));
    let new_wac = (old_value + new_value) / i128::from(new_stock);
    i64::try_from(new_wac).ok()
}

/// Compute the new weighted average cost after reversing an earlier inward receipt
/// (e.g., purchase bill cancellation or purchase return).
///
/// Returns `None` when resulting stock is `<= 0`.
pub fn reverse_weighted_average_cost(
    current_stock_thou: i64,
    current_wac_paise: i64,
    reversed_qty_thou: i64,
    reversed_unit_cost_paise: i64,
) -> Option<i64> {
    if reversed_qty_thou <= 0 {
        return if current_stock_thou > 0 {
            Some(current_wac_paise)
        } else {
            None
        };
    }
    let new_stock = current_stock_thou.checked_sub(reversed_qty_thou)?;
    if new_stock <= 0 {
        return None;
    }
    let current_value = i128::from(current_stock_thou) * i128::from(current_wac_paise.max(0));
    let reversed_value =
        i128::from(reversed_qty_thou) * i128::from(reversed_unit_cost_paise.max(0));
    let remaining_value = current_value - reversed_value;
    if remaining_value < 0 {
        return Some(current_wac_paise.max(0));
    }
    i64::try_from(remaining_value / i128::from(new_stock)).ok()
}

/// Total stock valuation in paise (`max(0, stock_thou) * wac_paise / 1000`).
pub fn stock_valuation_paise(stock_thou: i64, wac_paise: i64) -> i64 {
    if stock_thou <= 0 || wac_paise <= 0 {
        return 0;
    }
    let val = (i128::from(stock_thou) * i128::from(wac_paise)) / 1000;
    i64::try_from(val).unwrap_or(i64::MAX)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegativeStockCheck {
    pub resulting_stock_thou: i64,
    pub warning: bool,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error(
    "Insufficient stock: have {current_stock_thou} thousandths, \
     need {requested_thou}, short by {shortfall_thou}"
)]
pub struct NegativeStockViolation {
    pub current_stock_thou: i64,
    pub requested_thou: i64,
    pub shortfall_thou: i64,
}

/// Evaluate whether an outward movement can proceed under the active `NegativeStockPolicy`.
pub fn check_negative_stock(
    current_stock_thou: i64,
    outward_qty_thou: i64,
    policy: NegativeStockPolicy,
) -> Result<NegativeStockCheck, NegativeStockViolation> {
    let resulting = current_stock_thou - outward_qty_thou;
    if resulting < 0 {
        match policy {
            NegativeStockPolicy::Block => {
                return Err(NegativeStockViolation {
                    current_stock_thou,
                    requested_thou: outward_qty_thou,
                    shortfall_thou: -resulting,
                });
            }
            NegativeStockPolicy::Warn => {
                return Ok(NegativeStockCheck {
                    resulting_stock_thou: resulting,
                    warning: true,
                });
            }
            NegativeStockPolicy::Allow => {}
        }
    }
    Ok(NegativeStockCheck {
        resulting_stock_thou: resulting,
        warning: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_quantity_valid() {
        assert_eq!(parse_quantity_thousandths("12.5"), Ok(12_500));
        assert_eq!(parse_quantity_thousandths("3"), Ok(3_000));
        assert_eq!(parse_quantity_thousandths("0.001"), Ok(1));
        assert_eq!(parse_quantity_thousandths("100.123"), Ok(100_123));
        assert_eq!(parse_quantity_thousandths("0"), Ok(0));
    }

    #[test]
    fn parse_quantity_rejects_bad_input() {
        for bad in ["", "+1", "01", "1.", ".5", "1e2", "1,000", "1_000", "abc"] {
            assert_eq!(
                parse_quantity_thousandths(bad),
                Err(QuantityError::InvalidDecimal),
                "expected InvalidDecimal for {bad:?}"
            );
        }
        assert_eq!(
            parse_quantity_thousandths("-1"),
            Err(QuantityError::Negative)
        );
        assert_eq!(
            parse_quantity_thousandths("1.0001"),
            Err(QuantityError::TooManyDecimals)
        );
    }

    #[test]
    fn quantity_string_formatting() {
        assert_eq!(quantity_string(12_500), "12.5");
        assert_eq!(quantity_string(3_000), "3");
        assert_eq!(quantity_string(1), "0.001");
        assert_eq!(quantity_string(100_123), "100.123");
        assert_eq!(quantity_string(0), "0");
        assert_eq!(quantity_string(-5_000), "-5");
    }

    #[test]
    fn wac_and_reversal_cases() {
        // 10 @ 100p + 5 @ 200p => 15 @ 133p
        let wac = weighted_average_cost(10_000, 100, 5_000, 200).unwrap();
        assert_eq!(wac, 133);

        // Reversing 10 @ 200p after (10 @ 100p + 10 @ 200p => 20 @ 150p) restores 100p
        let wac2 = weighted_average_cost(10_000, 100, 10_000, 200).unwrap();
        assert_eq!(wac2, 150);
        let rev = reverse_weighted_average_cost(20_000, wac2, 10_000, 200).unwrap();
        assert_eq!(rev, 100);

        // First receipt from zero or negative resets WAC to incoming cost
        assert_eq!(weighted_average_cost(0, 0, 100_000, 500), Some(500));
        assert_eq!(weighted_average_cost(-2_000, 100, 5_000, 200), Some(200));

        // Still negative after receipt -> None
        assert_eq!(weighted_average_cost(-10_000, 0, 5_000, 200), None);

        // Zero stock reversal -> None
        assert_eq!(reverse_weighted_average_cost(5_000, 100, 5_000, 100), None);
    }

    #[test]
    fn valuation_matches_integer_formula() {
        assert_eq!(stock_valuation_paise(10_500, 20_000), 210_000);
        assert_eq!(stock_valuation_paise(0, 20_000), 0);
        assert_eq!(stock_valuation_paise(-5_000, 20_000), 0);
    }

    #[test]
    fn negative_stock_policies() {
        let err = check_negative_stock(5_000, 10_000, NegativeStockPolicy::Block).unwrap_err();
        assert_eq!(err.shortfall_thou, 5_000);

        let warn = check_negative_stock(5_000, 10_000, NegativeStockPolicy::Warn).unwrap();
        assert!(warn.warning);
        assert_eq!(warn.resulting_stock_thou, -5_000);

        let allow = check_negative_stock(5_000, 10_000, NegativeStockPolicy::Allow).unwrap();
        assert!(!allow.warning);
        assert_eq!(allow.resulting_stock_thou, -5_000);

        let ok = check_negative_stock(10_000, 5_000, NegativeStockPolicy::Block).unwrap();
        assert!(!ok.warning);
        assert_eq!(ok.resulting_stock_thou, 5_000);
    }
}

#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::prelude::*;

    #[derive(Debug, Clone)]
    enum Op {
        In { qty: i64, cost: i64 },
        Out { qty: i64 },
    }

    fn op_strategy() -> impl Strategy<Value = Op> {
        prop_oneof![
            (1i64..50_000, 100i64..50_000).prop_map(|(qty, cost)| Op::In { qty, cost }),
            (1i64..50_000).prop_map(|qty| Op::Out { qty }),
        ]
    }

    proptest! {
        #[test]
        fn wac_never_panics(
            stock in -1_000_000i64..1_000_000,
            wac in 0i64..100_000,
            qty in -1_000_000i64..1_000_000,
            cost in 0i64..100_000,
        ) {
            let _ = weighted_average_cost(stock, wac, qty, cost);
            let _ = reverse_weighted_average_cost(stock, wac, qty, cost);
        }

        #[test]
        fn quantity_roundtrip(thou in 0i64..1_000_000_000) {
            let s = quantity_string(thou);
            let parsed = parse_quantity_thousandths(&s).unwrap();
            prop_assert_eq!(parsed, thou);
        }

        /// Naive oracle: net sum of signed movements matches final running stock across mixed ins & outs.
        #[test]
        fn ledger_sum_matches_naive_oracle(
            opening in 0i64..100_000,
            ops in proptest::collection::vec(op_strategy(), 1..40),
        ) {
            let mut running_stock = opening;
            let mut running_wac = if opening > 0 { 1000 } else { 0 };
            let mut movement_deltas = Vec::new();
            if opening > 0 {
                movement_deltas.push(opening);
            }

            for op in ops {
                match op {
                    Op::In { qty, cost } => {
                        running_wac = weighted_average_cost(running_stock, running_wac, qty, cost).unwrap_or(0);
                        running_stock += qty;
                        movement_deltas.push(qty);
                    }
                    Op::Out { qty } => {
                        if let Ok(chk) = check_negative_stock(running_stock, qty, NegativeStockPolicy::Allow) {
                            running_stock = chk.resulting_stock_thou;
                            if running_stock <= 0 {
                                running_wac = 0;
                            }
                            movement_deltas.push(-qty);
                        }
                    }
                }
                let _ = stock_valuation_paise(running_stock, running_wac);
            }

            let oracle_stock: i64 = movement_deltas.iter().sum();
            prop_assert_eq!(running_stock, oracle_stock);
            prop_assert!(running_wac >= 0);
        }
    }
}
