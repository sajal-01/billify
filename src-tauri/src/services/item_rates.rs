// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Item pricing and tax resolution for document lines (B03).
//!
//! Two concerns live here so sales, purchases and previews agree:
//!
//! 1. **Unit resolution.** An item stores a base unit. Alternate units are
//!    rows in `item_units` with an exact integer ratio, expressed in thousandths
//!    of the base unit (1 CTN = 24 PCS → 24_000). Conversion uses integer maths
//!    only, so repeated carton-to-piece movements cannot drift.
//! 2. **Effective-dated GST rates.** `hsn_rate_history` records the tax rate for
//!    an HSN/SAC from a given date. The latest row on or before the document
//!    date wins, falling back to the item's own `tax_rate_id`. Issued lines
//!    snapshot the resolved rate, so a later rate change never rewrites an old
//!    document.

use billing_core::Decimal;
use rusqlite::{Connection, OptionalExtension, params};

use crate::services::AppError;

/// The base unit always converts at 1:1 (ratio 1000 thousandths).
pub(crate) const BASE_UNIT_RATIO_THOUSANDTHS: i64 = 1000;

#[derive(Debug, Clone)]
pub(crate) struct ResolvedUnit {
    pub unit_code: String,
    pub ratio_thousandths: i64,
}

/// Resolves the selected unit for an item. `None` selects the base unit.
/// Rejects unknown or inactive alternate units.
pub(crate) fn resolve_unit(
    conn: &Connection,
    item_id: &str,
    base_unit_code: &str,
    requested_unit: Option<&str>,
) -> Result<ResolvedUnit, AppError> {
    let requested = requested_unit
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_uppercase);

    let Some(code) = requested else {
        return Ok(ResolvedUnit {
            unit_code: base_unit_code.to_owned(),
            ratio_thousandths: BASE_UNIT_RATIO_THOUSANDTHS,
        });
    };

    if code.eq_ignore_ascii_case(base_unit_code) {
        return Ok(ResolvedUnit {
            unit_code: base_unit_code.to_owned(),
            ratio_thousandths: BASE_UNIT_RATIO_THOUSANDTHS,
        });
    }

    let ratio: Option<i64> = conn
        .query_row(
            "SELECT iu.conversion_ratio_thousandths
             FROM item_units iu
             INNER JOIN units u ON u.code = iu.unit_code AND u.is_active = 1
             WHERE iu.item_id = ?1 AND iu.unit_code = ?2",
            params![item_id, code],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("resolve_unit"))?;

    match ratio {
        Some(ratio) if ratio > 0 => Ok(ResolvedUnit {
            unit_code: code,
            ratio_thousandths: ratio,
        }),
        _ => Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: format!("Unit {code} is not configured for this item."),
            fields: None,
        }),
    }
}

/// Exact base-quantity in thousandths. Rejects a conversion that would require
/// rounding, so "1 CTN @ 2.333" cannot silently become a different piece count.
pub(crate) fn to_base_quantity_thousandths(
    quantity: Decimal,
    ratio_thousandths: i64,
) -> Result<i64, &'static str> {
    if quantity <= Decimal::ZERO {
        return Err("Quantity must be greater than zero.");
    }
    if quantity.scale() > 3 {
        return Err("Quantity must have at most 3 decimal places.");
    }
    let qty_thousandths = (quantity * Decimal::from(1000))
        .trunc()
        .to_string()
        .parse::<i64>()
        .map_err(|_| "Quantity is out of range.")?;
    let product = i128::from(qty_thousandths)
        .checked_mul(i128::from(ratio_thousandths))
        .ok_or("Quantity is out of range.")?;
    if product % 1000 != 0 {
        return Err("Quantity does not convert to a whole base unit; adjust the quantity.");
    }
    let base = product / 1000;
    i64::try_from(base).map_err(|_| "Quantity is out of range.")
}

/// Scales a base-unit money amount (paise) by a unit ratio, rounding half-up.
/// 1 CTN at ₹10.00/PCS with ratio 24000 → ₹240.00.
pub(crate) fn scale_price_paise(base_price_paise: i64, ratio_thousandths: i64) -> i64 {
    if base_price_paise <= 0 || ratio_thousandths <= 0 {
        return base_price_paise.max(0);
    }
    let product = i128::from(base_price_paise) * i128::from(ratio_thousandths);
    // Round half-up on a positive numerator.
    let rounded = (product + 500) / 1000;
    i64::try_from(rounded).unwrap_or(i64::MAX)
}

/// Resolves the GST rate for an item on a document date. The latest
/// `hsn_rate_history` row for the HSN on or before `on_date` wins; otherwise the
/// item's own `tax_rate_id` is used. Returns `(tax_rate_id, rate_bps, cess_bps)`.
pub(crate) fn resolve_item_tax(
    conn: &Connection,
    hsn_sac_id: Option<&str>,
    item_tax_rate_id: Option<&str>,
    on_date: &str,
) -> Result<(Option<String>, i64, i64), AppError> {
    if let Some(hsn_id) = hsn_sac_id {
        let historical: Option<(String, i64, i64)> = conn
            .query_row(
                "SELECT r.tax_rate_id, t.rate_bps, t.cess_bps
                 FROM hsn_rate_history r
                 INNER JOIN tax_rates t ON t.id = r.tax_rate_id
                 WHERE r.hsn_sac_id = ?1 AND r.effective_from <= ?2
                 ORDER BY r.effective_from DESC
                 LIMIT 1",
                params![hsn_id, on_date],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("resolve_item_tax"))?;
        if let Some(found) = historical {
            return Ok((Some(found.0), found.1, found.2));
        }
    }

    if let Some(rate_id) = item_tax_rate_id {
        let rate: Option<(i64, i64)> = conn
            .query_row(
                "SELECT rate_bps, cess_bps FROM tax_rates WHERE id = ?1",
                [rate_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("resolve_item_tax"))?;
        if let Some((rate_bps, cess_bps)) = rate {
            return Ok((Some(rate_id.to_owned()), rate_bps, cess_bps));
        }
    }

    Ok((None, 0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn carton_to_piece_conversion_has_no_drift() {
        // 1 CTN = 24 PCS, 1.000 CTN => 24.000 base units.
        let one_carton = to_base_quantity_thousandths(Decimal::from(1), 24_000).unwrap();
        assert_eq!(one_carton, 24_000);

        // Accrue 1,000 carton movements and one summed movement; totals match.
        let mut running = 0_i64;
        for _ in 0..1000 {
            running += to_base_quantity_thousandths(Decimal::from(1), 24_000).unwrap();
        }
        assert_eq!(running, 24_000_000);
        assert_eq!(
            to_base_quantity_thousandths(Decimal::from(1000), 24_000).unwrap(),
            running
        );
    }

    #[test]
    fn fractional_quantity_uses_exact_integer_maths() {
        // 0.125 CTN = 3 PCS exactly.
        assert_eq!(
            to_base_quantity_thousandths(Decimal::from_str("0.125").unwrap(), 24_000).unwrap(),
            3_000
        );
    }

    #[test]
    fn non_exact_base_conversion_is_rejected() {
        // 0.001 of a unit whose ratio is 2.5 base units is 0.0025 base units,
        // which cannot be represented in thousandths.
        let err =
            to_base_quantity_thousandths(Decimal::from_str("0.001").unwrap(), 2_500).unwrap_err();
        assert!(err.contains("whole base unit"));
    }

    #[test]
    fn alternate_unit_price_scales_half_up() {
        assert_eq!(scale_price_paise(10_000, 24_000), 240_000); // ₹10.00 -> ₹240.00
        assert_eq!(scale_price_paise(1_000, 12_000), 12_000);
        assert_eq!(scale_price_paise(3_333, 1_000), 3_333);
    }
}
