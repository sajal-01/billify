// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Pure light-manufacturing domain calculations: BOM scrap math,
//! component cost selection (WAC -> purchase_price fallback -> block if both zero),
//! finished-goods unit cost roll-up, and rounding-remainder reconciliation.

use crate::stock::stock_valuation_paise;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ManufacturingMathError {
    #[error("BOM quantity must be greater than zero")]
    NonPositiveBomQty,
    #[error("Produced quantity must be greater than zero")]
    NonPositiveProducedQty,
    #[error("Scrap basis points must be between 0 and 10000")]
    InvalidScrapBp,
    #[error("Costs cannot be negative")]
    NegativeCost,
    #[error("Component {index} has neither weighted average cost nor purchase price")]
    ZeroComponentCost { index: usize },
    #[error("Arithmetic overflow in manufacturing cost roll-up")]
    Overflow,
}

/// Half-up integer division for non-negative `u128` numerator and positive denominator.
pub fn div_round_half_up(numerator: u128, denominator: u128) -> u128 {
    let quot = numerator / denominator;
    let rem = numerator % denominator;
    if rem.saturating_mul(2) >= denominator {
        quot + 1
    } else {
        quot
    }
}

/// Consumed component quantity in integer thousandths (3 decimal places):
/// `consumed = bom_qty * produced_qty * (1 + scrap_bp / 10000)`, rounded half-up.
pub fn compute_consumed_qty_thousandths(
    bom_qty_thou: i64,
    produced_qty_thou: i64,
    scrap_bp: u32,
) -> Result<i64, ManufacturingMathError> {
    if bom_qty_thou <= 0 {
        return Err(ManufacturingMathError::NonPositiveBomQty);
    }
    if produced_qty_thou <= 0 {
        return Err(ManufacturingMathError::NonPositiveProducedQty);
    }
    if scrap_bp > 10_000 {
        return Err(ManufacturingMathError::InvalidScrapBp);
    }

    let factor_bp = u128::from(10_000u32 + scrap_bp);
    let num = u128::try_from(bom_qty_thou)
        .ok()
        .and_then(|b| u128::try_from(produced_qty_thou).ok().map(|p| (b, p)))
        .and_then(|(b, p)| b.checked_mul(p))
        .and_then(|bp| bp.checked_mul(factor_bp))
        .ok_or(ManufacturingMathError::Overflow)?;

    let consumed = div_round_half_up(num, 10_000_000);
    i64::try_from(consumed).map_err(|_| ManufacturingMathError::Overflow)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BomCostComponentInput {
    pub bom_qty_thou: i64,
    pub scrap_bp: u32,
    pub wac_paise: i64,
    pub purchase_price_paise: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BomCostComponentResult {
    pub consumed_qty_thou: i64,
    pub unit_cost_paise: i64,
    pub line_cost_paise: i64,
    pub is_estimated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionCostRollup {
    pub lines: Vec<BomCostComponentResult>,
    pub components_cost_paise: i64,
    pub labour_cost_paise: i64,
    pub overhead_cost_paise: i64,
    pub total_cost_paise: i64,
    pub unit_cost_paise: i64,
    /// `total_cost_paise - stock_valuation_paise(produced_qty_thou, unit_cost_paise)`
    /// so `valued_output + rounding_remainder_paise == total_cost_paise`.
    pub rounding_remainder_paise: i64,
    pub cost_estimated: bool,
}

/// Compute component consumption, line costs, finished-goods total cost, unit cost (half-up),
/// and exact rounding remainder for value reconciliation.
pub fn calculate_production_cost_rollup(
    produced_qty_thou: i64,
    labour_cost_paise: i64,
    overhead_cost_paise: i64,
    components: &[BomCostComponentInput],
) -> Result<ProductionCostRollup, ManufacturingMathError> {
    if produced_qty_thou <= 0 {
        return Err(ManufacturingMathError::NonPositiveProducedQty);
    }
    if labour_cost_paise < 0 || overhead_cost_paise < 0 {
        return Err(ManufacturingMathError::NegativeCost);
    }

    let mut lines = Vec::with_capacity(components.len());
    let mut components_cost_paise: i64 = 0;
    let mut cost_estimated = false;

    for (index, comp) in components.iter().enumerate() {
        let consumed_qty_thou =
            compute_consumed_qty_thousandths(comp.bom_qty_thou, produced_qty_thou, comp.scrap_bp)?;
        let (unit_cost_paise, is_estimated) = if comp.wac_paise > 0 {
            (comp.wac_paise, false)
        } else if comp.purchase_price_paise > 0 {
            (comp.purchase_price_paise, true)
        } else {
            return Err(ManufacturingMathError::ZeroComponentCost { index });
        };

        if is_estimated {
            cost_estimated = true;
        }

        let line_num = u128::try_from(consumed_qty_thou)
            .ok()
            .and_then(|q| u128::try_from(unit_cost_paise).ok().map(|c| (q, c)))
            .and_then(|(q, c)| q.checked_mul(c))
            .ok_or(ManufacturingMathError::Overflow)?;
        let line_cost_paise = i64::try_from(div_round_half_up(line_num, 1000))
            .map_err(|_| ManufacturingMathError::Overflow)?;

        components_cost_paise = components_cost_paise
            .checked_add(line_cost_paise)
            .ok_or(ManufacturingMathError::Overflow)?;

        lines.push(BomCostComponentResult {
            consumed_qty_thou,
            unit_cost_paise,
            line_cost_paise,
            is_estimated,
        });
    }

    let total_cost_paise = components_cost_paise
        .checked_add(labour_cost_paise)
        .and_then(|v| v.checked_add(overhead_cost_paise))
        .ok_or(ManufacturingMathError::Overflow)?;

    let unit_num = u128::try_from(total_cost_paise)
        .ok()
        .and_then(|t| t.checked_mul(1000))
        .ok_or(ManufacturingMathError::Overflow)?;
    let produced_den =
        u128::try_from(produced_qty_thou).map_err(|_| ManufacturingMathError::Overflow)?;
    let unit_cost_paise = i64::try_from(div_round_half_up(unit_num, produced_den))
        .map_err(|_| ManufacturingMathError::Overflow)?;

    let valued_output = stock_valuation_paise(produced_qty_thou, unit_cost_paise);
    let rounding_remainder_paise = total_cost_paise - valued_output;

    Ok(ProductionCostRollup {
        lines,
        components_cost_paise,
        labour_cost_paise,
        overhead_cost_paise,
        total_cost_paise,
        unit_cost_paise,
        rounding_remainder_paise,
        cost_estimated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrap_math_half_up_cases() {
        // Exact: 2 * 10 * 1.05 = 21.000
        assert_eq!(
            compute_consumed_qty_thousandths(2_000, 10_000, 500),
            Ok(21_000)
        );
        // Exact zero scrap: 1.5 * 3 = 4.500
        assert_eq!(compute_consumed_qty_thousandths(1_500, 3_000, 0), Ok(4_500));
        // Half-up tie: 0.005 * 1 * 1.50 = 0.0075 -> 0.008
        assert_eq!(compute_consumed_qty_thousandths(5, 1_000, 5_000), Ok(8));
        // Below half: 0.005 * 1 * 1.49 = 0.00745 -> 0.007
        assert_eq!(compute_consumed_qty_thousandths(5, 1_000, 4_900), Ok(7));
        // Reject invalid bounds
        assert_eq!(
            compute_consumed_qty_thousandths(0, 1_000, 0),
            Err(ManufacturingMathError::NonPositiveBomQty)
        );
        assert_eq!(
            compute_consumed_qty_thousandths(1_000, 0, 0),
            Err(ManufacturingMathError::NonPositiveProducedQty)
        );
        assert_eq!(
            compute_consumed_qty_thousandths(1_000, 1_000, 10_001),
            Err(ManufacturingMathError::InvalidScrapBp)
        );
    }

    #[test]
    fn rollup_wac_fallback_zero_block_labour_and_remainder() {
        // 1) All WAC present + labour + overhead + exact remainder reconciliation
        // Produced: 3 units (3000 thou).
        // Comp A: bom 2 * 3 * (1 + 5%) = 6.300 @ 100.00 INR (10_000p) -> 630.00 INR (63_000p)
        // Comp B (WAC 0 -> purchase_price fallback 50.00 INR = 5_000p): bom 1 * 3 = 3.000 -> 150.00 INR (15_000p)
        // Labour 200.00 INR (20_000p) + Overhead 20.00 INR (2_000p) -> Total = 1000.00 INR (100_000p)
        // Unit cost = 100_000 / 3 = 33_333.33.. -> half-up = 33_333p
        // Valued output = 3 * 33_333 = 99_999p -> remainder = +1p
        let rollup = calculate_production_cost_rollup(
            3_000,
            20_000,
            2_000,
            &[
                BomCostComponentInput {
                    bom_qty_thou: 2_000,
                    scrap_bp: 500,
                    wac_paise: 10_000,
                    purchase_price_paise: 9_000,
                },
                BomCostComponentInput {
                    bom_qty_thou: 1_000,
                    scrap_bp: 0,
                    wac_paise: 0,
                    purchase_price_paise: 5_000,
                },
            ],
        )
        .unwrap();

        assert_eq!(rollup.lines[0].consumed_qty_thou, 6_300);
        assert_eq!(rollup.lines[0].line_cost_paise, 63_000);
        assert!(!rollup.lines[0].is_estimated);
        assert_eq!(rollup.lines[1].consumed_qty_thou, 3_000);
        assert_eq!(rollup.lines[1].line_cost_paise, 15_000);
        assert!(rollup.lines[1].is_estimated);
        assert!(rollup.cost_estimated);
        assert_eq!(rollup.total_cost_paise, 100_000);
        assert_eq!(rollup.unit_cost_paise, 33_333);
        assert_eq!(rollup.rounding_remainder_paise, 1);
        assert_eq!(
            stock_valuation_paise(3_000, rollup.unit_cost_paise) + rollup.rounding_remainder_paise,
            rollup.total_cost_paise
        );

        // 2) Half-up tie on unit cost: 10_001p / 2 = 5_000.5 -> 5_001p
        // Valued output = 2 * 5_001 = 10_002p -> remainder = -1p
        let tie = calculate_production_cost_rollup(
            2_000,
            1,
            0,
            &[BomCostComponentInput {
                bom_qty_thou: 1_000,
                scrap_bp: 0,
                wac_paise: 5_000,
                purchase_price_paise: 5_000,
            }],
        )
        .unwrap();
        assert_eq!(tie.total_cost_paise, 10_001);
        assert_eq!(tie.unit_cost_paise, 5_001);
        assert_eq!(tie.rounding_remainder_paise, -1);
        assert_eq!(
            stock_valuation_paise(2_000, tie.unit_cost_paise) + tie.rounding_remainder_paise,
            tie.total_cost_paise
        );

        // 3) Both WAC=0 and purchase_price=0 blocks with offending component index
        let err = calculate_production_cost_rollup(
            1_000,
            0,
            0,
            &[
                BomCostComponentInput {
                    bom_qty_thou: 1_000,
                    scrap_bp: 0,
                    wac_paise: 100,
                    purchase_price_paise: 100,
                },
                BomCostComponentInput {
                    bom_qty_thou: 1_000,
                    scrap_bp: 0,
                    wac_paise: 0,
                    purchase_price_paise: 0,
                },
            ],
        )
        .unwrap_err();
        assert_eq!(err, ManufacturingMathError::ZeroComponentCost { index: 1 });
    }
}

#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn rollup_value_always_reconciles_with_remainder(
            bom_qty in 1i64..50_000,
            produced_qty in 1i64..50_000,
            scrap_bp in 0u32..=10_000,
            wac_paise in 1i64..100_000,
            labour in 0i64..50_000,
            overhead in 0i64..50_000,
        ) {
            let res = calculate_production_cost_rollup(
                produced_qty,
                labour,
                overhead,
                &[BomCostComponentInput {
                    bom_qty_thou: bom_qty,
                    scrap_bp,
                    wac_paise,
                    purchase_price_paise: wac_paise,
                }],
            ).unwrap();
            let valued = stock_valuation_paise(produced_qty, res.unit_cost_paise);
            prop_assert_eq!(valued + res.rounding_remainder_paise, res.total_cost_paise);
            prop_assert!(res.lines[0].consumed_qty_thou >= 0);
        }
    }
}
