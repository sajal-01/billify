// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Pure Rust GST calculation engine.
//!
//! No database or Tauri dependencies. All monetary values are integer paise (`i64`),
//! tax/discount rates are basis points (`i64`, where `100` bps = `1%`), and quantities
//! are `rust_decimal::Decimal` with scale `<= 3` (up to 3 decimal places).
//!
//! ## Rounding Policy (`implementation.md` Section 4: "Database and historical integrity")
//! - **Order of operations:**
//!   1. `gross_paise = round_half_up(qty * unit_price_paise)`
//!   2. `discount_paise = percent(gross_paise * bps / 10_000)` or `amount_paise`
//!   3. `net_paise = gross_paise - discount_paise`
//!   4. `taxable_value_paise` & tax components (`cgst`, `sgst`, `igst`, `cess`)
//!   5. `line_total_paise = taxable_value_paise + cgst + sgst + igst + cess`
//!   6. Invoice aggregation + HSN/rate summary
//!   7. `round_off_paise` to nearest rupee (100 paise, half-up) as a separate line
//!   8. `grand_total_paise = subtotal_paise + round_off_paise`
//! - **Per-line vs per-invoice rounding:** Tax components are rounded **per line**
//!   (half-up, ties away from zero). This guarantees that each printed invoice line,
//!   the HSN+rate summary table (for GSTR-1), and the invoice tax totals reconcile
//!   to the exact paisa without 1-paisa drift.
//! - **Tax-inclusive extraction:** For intra-state inclusive lines, `cgst` and `sgst`
//!   are computed identically (`cgst == sgst`) from the extracted base, and
//!   `taxable_value` absorbs any 1-paisa rounding residual so that
//!   `taxable_value + cgst + sgst + cess == net_paise` holds identically.

use crate::gstin::{is_utgst_territory, is_valid_gst_state_code};
use rust_decimal::{Decimal, RoundingStrategy};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, PartialEq, Eq, Error)]
pub enum GstError {
    #[error("Invalid GST state code: {0}")]
    InvalidStateCode(String),
    #[error("Quantity must be non-negative and have at most 3 decimal places")]
    InvalidQuantity,
    #[error("Price/amount cannot be negative")]
    NegativeAmount,
    #[error("Tax or discount rate in basis points is out of range")]
    InvalidRate,
    #[error("Discount exceeds gross line amount")]
    DiscountExceedsGross,
    #[error("Composition or unregistered suppliers cannot charge reverse-charge GST")]
    UnsupportedReverseCharge,
    #[error("Non-taxable line cannot have non-zero tax rates")]
    UnexpectedTaxRateOnNonTaxable,
    #[error("Arithmetic overflow during GST calculation")]
    Overflow,
}

/// Supplier GST registration category (`implementation.md` Section 4: "GST policy engine").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationType {
    /// Regular GST taxpayer: issues Tax Invoice, charges CGST+SGST/UTGST or IGST.
    Regular,
    /// Composition dealer: issues Bill of Supply, cannot collect GST.
    Composition,
    /// Unregistered supplier: cannot charge GST.
    Unregistered,
}

/// Recipient / transaction category (`implementation.md` Section 4: "GST policy engine").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuyerType {
    /// Domestic B2B registered buyer.
    Registered,
    /// Domestic B2C unregistered buyer.
    Unregistered,
    /// Zero-rated export with payment of IGST.
    ExportWithPayment,
    /// Zero-rated export under LUT/Bond (0% tax).
    ExportWithoutPayment,
    /// Supply to SEZ unit/developer with payment of IGST.
    SezWithPayment,
    /// Supply to SEZ unit/developer under LUT/Bond (0% tax).
    SezWithoutPayment,
}

/// Per-line GST classification (`implementation.md` Section 4: "Keep taxable, exempt, nil-rated, zero-rated, and non-GST supplies distinct").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaxTreatment {
    Taxable,
    Exempt,
    NilRated,
    ZeroRated,
    NonGst,
}

/// Document kind derived from supplier registration and supply rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    TaxInvoice,
    BillOfSupply,
    NonGstInvoice,
}

/// State-level tax component kind for intra-state/intra-UT supplies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateTaxKind {
    Sgst,
    Utgst,
    None,
}

/// Resolved place-of-supply tax regime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaxRegime {
    IntraStateSgst,
    IntraStateUtgst,
    InterStateIgst,
    NoTax,
}

/// One step of a discount. A compound discount is applied step by step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscountStep {
    /// Percentage in basis points (`0..=10_000`, where `1000` = `10.00%`).
    PercentBps(i64),
    /// Fixed discount amount in paise (`>= 0`).
    AmountPaise(i64),
}

/// Line-level discount specification.
///
/// `PercentBps` and `AmountPaise` are single-step discounts and calculate
/// exactly as they always have. `Compound` applies each step in order to the
/// running net, so "10% then 5%" is 10% of gross and 5% of what is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Discount {
    None,
    /// Percentage in basis points (`0..=10_000`, where `1000` = `10.00%`).
    PercentBps(i64),
    /// Fixed discount amount in paise (`>= 0`, `<= gross_paise`).
    AmountPaise(i64),
    /// Two or more steps applied sequentially to the remaining amount.
    Compound(CompoundDiscount),
}

/// Up to four sequential discount steps. Stored inline so `Discount` stays `Copy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompoundDiscount {
    steps: [Option<DiscountStep>; 4],
    len: u8,
}

/// At most four discount steps can be chained on one line.
pub const MAX_COMPOUND_STEPS: usize = 4;

impl CompoundDiscount {
    /// Builds a compound discount. Returns `None` for zero steps or too many.
    pub fn new(steps: &[DiscountStep]) -> Option<Self> {
        if steps.is_empty() || steps.len() > MAX_COMPOUND_STEPS {
            return None;
        }
        let mut slots = [None; MAX_COMPOUND_STEPS];
        for (slot, step) in slots.iter_mut().zip(steps.iter()) {
            *slot = Some(*step);
        }
        Some(Self {
            steps: slots,
            len: u8::try_from(steps.len()).ok()?,
        })
    }

    pub fn steps(&self) -> impl Iterator<Item = DiscountStep> + '_ {
        self.steps
            .iter()
            .take(usize::from(self.len))
            .filter_map(|step| *step)
    }

    pub fn len(&self) -> usize {
        usize::from(self.len)
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// Input parameters for a single invoice line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineInput {
    pub hsn_sac: String,
    /// Quantity with up to 3 decimal places (`>= 0`).
    pub quantity: Decimal,
    /// Unit price in integer paise (`>= 0`).
    pub unit_price_paise: i64,
    pub discount: Discount,
    /// GST rate in basis points (e.g. `1800` = `18%`).
    pub gst_rate_bps: i64,
    /// Cess rate in basis points (e.g. `1200` = `12%`).
    pub cess_bps: i64,
    pub tax_inclusive: bool,
    pub treatment: TaxTreatment,
    /// Quotation optional/alternative line. It is calculated and returned in
    /// `InvoiceResult::lines` for printing, but excluded from every document
    /// total and from the HSN summary.
    pub is_optional: bool,
}

/// Input parameters for calculating an entire invoice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceInput {
    pub registration_type: RegistrationType,
    pub supplier_state_code: String,
    pub place_of_supply_state_code: String,
    pub buyer_type: BuyerType,
    pub is_reverse_charge: bool,
    pub round_off_enabled: bool,
    pub lines: Vec<LineInput>,
}

/// Calculated breakdown for a single invoice line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineResult {
    pub hsn_sac: String,
    pub quantity: Decimal,
    pub unit_price_paise: i64,
    pub gross_paise: i64,
    pub discount_paise: i64,
    pub taxable_value_paise: i64,
    pub gst_rate_bps: i64,
    pub cess_bps: i64,
    pub cgst_paise: i64,
    /// Represents SGST (or UTGST when `state_tax_kind == StateTaxKind::Utgst`).
    /// Always equals `cgst_paise` (`0` for inter-state).
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub cess_paise: i64,
    pub total_tax_paise: i64,
    pub line_total_paise: i64,
}

/// Tax summary row grouped by `(hsn_sac, gst_rate_bps, cess_bps)` for GSTR-1 HSN table & invoice print.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HsnSummaryRow {
    pub hsn_sac: String,
    pub gst_rate_bps: i64,
    pub cess_bps: i64,
    pub total_quantity: Decimal,
    pub taxable_value_paise: i64,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub cess_paise: i64,
    pub total_tax_paise: i64,
}

/// Full calculated invoice summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvoiceResult {
    pub document_kind: DocumentKind,
    pub tax_regime: TaxRegime,
    pub state_tax_kind: StateTaxKind,
    pub is_reverse_charge: bool,
    pub lines: Vec<LineResult>,
    pub hsn_summary: Vec<HsnSummaryRow>,
    pub total_gross_paise: i64,
    pub total_discount_paise: i64,
    pub total_taxable_paise: i64,
    pub total_cgst_paise: i64,
    pub total_sgst_paise: i64,
    pub total_igst_paise: i64,
    pub total_cess_paise: i64,
    pub total_tax_paise: i64,
    pub subtotal_before_round_off_paise: i64,
    pub round_off_paise: i64,
    pub grand_total_paise: i64,
    /// Non-zero only when `is_reverse_charge == true`; equals `total_tax_paise`.
    pub reverse_charge_tax_paise: i64,
}

/// Exact integer division with half-up rounding (ties away from zero).
/// `den` must be strictly positive.
fn round_half_up_div(num: i128, den: i128) -> Result<i64, GstError> {
    if den <= 0 {
        return Err(GstError::Overflow);
    }
    let abs_q = num
        .unsigned_abs()
        .checked_mul(2)
        .and_then(|v| v.checked_add(den.unsigned_abs()))
        .map(|v| v / (2 * den.unsigned_abs()))
        .ok_or(GstError::Overflow)?;
    let signed = if num < 0 {
        -(abs_q as i128)
    } else {
        abs_q as i128
    };
    i64::try_from(signed).map_err(|_| GstError::Overflow)
}

/// Rounds `subtotal_paise` to the nearest rupee (100 paise), half-up (50 paise rounds up).
/// Returns the signed adjustment `round_off_paise` in `-49..=50` (for non-negative subtotals).
fn compute_round_off_paise(subtotal_paise: i64) -> Result<i64, GstError> {
    let rem = subtotal_paise.rem_euclid(100);
    let adj = if rem == 0 {
        0
    } else if rem >= 50 {
        100 - rem
    } else {
        -rem
    };
    subtotal_paise.checked_add(adj).ok_or(GstError::Overflow)?;
    Ok(adj)
}

/// Determines the document kind and tax regime from explicit supplier, place-of-supply,
/// and buyer flags (`implementation.md` Section 4: "GST policy engine").
pub fn resolve_tax_regime(
    registration_type: RegistrationType,
    supplier_state_code: &str,
    place_of_supply_state_code: &str,
    buyer_type: BuyerType,
    is_reverse_charge: bool,
) -> Result<(DocumentKind, TaxRegime, StateTaxKind), GstError> {
    if !is_valid_gst_state_code(supplier_state_code) {
        return Err(GstError::InvalidStateCode(supplier_state_code.to_owned()));
    }
    if !is_valid_gst_state_code(place_of_supply_state_code) {
        return Err(GstError::InvalidStateCode(
            place_of_supply_state_code.to_owned(),
        ));
    }

    match registration_type {
        // Composition dealers issue a Bill of Supply and cannot collect GST
        // or issue reverse-charge tax invoices (`implementation.md` Section 4).
        RegistrationType::Composition => {
            if is_reverse_charge {
                return Err(GstError::UnsupportedReverseCharge);
            }
            Ok((
                DocumentKind::BillOfSupply,
                TaxRegime::NoTax,
                StateTaxKind::None,
            ))
        }
        // Unregistered suppliers cannot charge GST.
        RegistrationType::Unregistered => {
            if is_reverse_charge {
                return Err(GstError::UnsupportedReverseCharge);
            }
            Ok((
                DocumentKind::NonGstInvoice,
                TaxRegime::NoTax,
                StateTaxKind::None,
            ))
        }
        RegistrationType::Regular => match buyer_type {
            // Exports & SEZ without payment (under LUT/Bond): zero-rated, no tax collected.
            BuyerType::ExportWithoutPayment | BuyerType::SezWithoutPayment => Ok((
                DocumentKind::TaxInvoice,
                TaxRegime::NoTax,
                StateTaxKind::None,
            )),
            // Exports & SEZ with payment of tax: always inter-state IGST per IGST Act.
            BuyerType::ExportWithPayment | BuyerType::SezWithPayment => Ok((
                DocumentKind::TaxInvoice,
                TaxRegime::InterStateIgst,
                StateTaxKind::None,
            )),
            // Domestic B2B / B2C: intra-state vs inter-state determined by supplier state vs PoS.
            BuyerType::Registered | BuyerType::Unregistered => {
                if supplier_state_code == place_of_supply_state_code {
                    if is_utgst_territory(place_of_supply_state_code) {
                        Ok((
                            DocumentKind::TaxInvoice,
                            TaxRegime::IntraStateUtgst,
                            StateTaxKind::Utgst,
                        ))
                    } else {
                        Ok((
                            DocumentKind::TaxInvoice,
                            TaxRegime::IntraStateSgst,
                            StateTaxKind::Sgst,
                        ))
                    }
                } else {
                    Ok((
                        DocumentKind::TaxInvoice,
                        TaxRegime::InterStateIgst,
                        StateTaxKind::None,
                    ))
                }
            }
        },
    }
}

/// One percentage step, rounded half-up. Shared by single and compound paths
/// so a lone `PercentBps` step is bit-identical either way.
fn percent_of(base_paise: i64, bps: i64) -> Result<i64, GstError> {
    if !(0..=10_000).contains(&bps) {
        return Err(GstError::InvalidRate);
    }
    round_half_up_div(i128::from(base_paise) * i128::from(bps), 10_000)
}

/// Calculates a single line item under the resolved `TaxRegime`.
pub fn calculate_line(input: &LineInput, regime: TaxRegime) -> Result<LineResult, GstError> {
    if input.quantity.is_sign_negative() || input.quantity.scale() > 3 {
        return Err(GstError::InvalidQuantity);
    }
    if input.unit_price_paise < 0 {
        return Err(GstError::NegativeAmount);
    }
    if input.gst_rate_bps < 0 || input.gst_rate_bps > 10_000 || input.cess_bps < 0 {
        return Err(GstError::InvalidRate);
    }
    if input.treatment != TaxTreatment::Taxable
        && (input.gst_rate_bps > 0 || input.cess_bps > 0)
        && input.treatment != TaxTreatment::ZeroRated
    {
        return Err(GstError::UnexpectedTaxRateOnNonTaxable);
    }

    let gross_dec = input
        .quantity
        .checked_mul(Decimal::from(input.unit_price_paise))
        .ok_or(GstError::Overflow)?
        .round_dp_with_strategy(0, RoundingStrategy::MidpointAwayFromZero);
    let gross_paise = i64::try_from(gross_dec.mantissa())
        .ok()
        .filter(|_| gross_dec.scale() == 0)
        .ok_or(GstError::Overflow)?;

    let discount_paise = match input.discount {
        Discount::None => 0,
        Discount::PercentBps(bps) => percent_of(gross_paise, bps)?,
        Discount::AmountPaise(amt) => {
            if amt < 0 {
                return Err(GstError::NegativeAmount);
            }
            if amt > gross_paise {
                return Err(GstError::DiscountExceedsGross);
            }
            amt
        }
        // Compound: each step applies to what is left after the previous one.
        // A fixed amount may not exceed the remaining amount.
        Discount::Compound(compound) => {
            let mut remaining = gross_paise;
            let mut total = 0i64;
            for step in compound.steps() {
                let step_amount = match step {
                    DiscountStep::PercentBps(bps) => percent_of(remaining, bps)?,
                    DiscountStep::AmountPaise(amt) => {
                        if amt < 0 {
                            return Err(GstError::NegativeAmount);
                        }
                        if amt > remaining {
                            return Err(GstError::DiscountExceedsGross);
                        }
                        amt
                    }
                };
                total = total.checked_add(step_amount).ok_or(GstError::Overflow)?;
                remaining = remaining
                    .checked_sub(step_amount)
                    .ok_or(GstError::Overflow)?;
            }
            total
        }
    };

    let net_paise = gross_paise
        .checked_sub(discount_paise)
        .ok_or(GstError::Overflow)?;

    let apply_tax = regime != TaxRegime::NoTax && input.treatment == TaxTreatment::Taxable;

    let (taxable_value_paise, cgst_paise, sgst_paise, igst_paise, cess_paise) = if !apply_tax {
        (net_paise, 0, 0, 0, 0)
    } else {
        let rate = i128::from(input.gst_rate_bps);
        let cess = i128::from(input.cess_bps);
        let net = i128::from(net_paise);

        match regime {
            TaxRegime::IntraStateSgst | TaxRegime::IntraStateUtgst => {
                if !input.tax_inclusive {
                    let cgst = round_half_up_div(net * rate, 20_000)?;
                    let sgst = cgst;
                    let cess_amt = round_half_up_div(net * cess, 10_000)?;
                    (net_paise, cgst, sgst, 0, cess_amt)
                } else {
                    let denom = 10_000 + rate + cess;
                    let taxable_approx = i128::from(round_half_up_div(net * 10_000, denom)?);
                    let cgst = round_half_up_div(taxable_approx * rate, 20_000)?;
                    let sgst = cgst;
                    let cess_amt = round_half_up_div(taxable_approx * cess, 10_000)?;
                    let taxable = net_paise - cgst - sgst - cess_amt;
                    (taxable, cgst, sgst, 0, cess_amt)
                }
            }
            TaxRegime::InterStateIgst => {
                if !input.tax_inclusive {
                    let igst = round_half_up_div(net * rate, 10_000)?;
                    let cess_amt = round_half_up_div(net * cess, 10_000)?;
                    (net_paise, 0, 0, igst, cess_amt)
                } else {
                    let denom = 10_000 + rate + cess;
                    let taxable_approx = i128::from(round_half_up_div(net * 10_000, denom)?);
                    let igst = round_half_up_div(taxable_approx * rate, 10_000)?;
                    let cess_amt = if cess == 0 {
                        0
                    } else {
                        round_half_up_div(taxable_approx * cess, 10_000)?
                    };
                    let taxable = net_paise - igst - cess_amt;
                    (taxable, 0, 0, igst, cess_amt)
                }
            }
            TaxRegime::NoTax => (net_paise, 0, 0, 0, 0),
        }
    };

    let total_tax_paise = cgst_paise
        .checked_add(sgst_paise)
        .and_then(|v| v.checked_add(igst_paise))
        .and_then(|v| v.checked_add(cess_paise))
        .ok_or(GstError::Overflow)?;
    let line_total_paise = taxable_value_paise
        .checked_add(total_tax_paise)
        .ok_or(GstError::Overflow)?;

    let effective_gst_bps = if apply_tax { input.gst_rate_bps } else { 0 };
    let effective_cess_bps = if apply_tax { input.cess_bps } else { 0 };

    Ok(LineResult {
        hsn_sac: input.hsn_sac.clone(),
        quantity: input.quantity,
        unit_price_paise: input.unit_price_paise,
        gross_paise,
        discount_paise,
        taxable_value_paise,
        gst_rate_bps: effective_gst_bps,
        cess_bps: effective_cess_bps,
        cgst_paise,
        sgst_paise,
        igst_paise,
        cess_paise,
        total_tax_paise,
        line_total_paise,
    })
}

/// Aggregate calculated line results into sorted `(hsn_sac, gst_rate_bps, cess_bps)` summary rows.
pub fn summarize_hsn_rows<'a, I>(lines: I) -> Result<Vec<HsnSummaryRow>, GstError>
where
    I: IntoIterator<Item = &'a LineResult>,
{
    let mut hsn_map: BTreeMap<(String, i64, i64), HsnSummaryRow> = BTreeMap::new();
    for line in lines {
        let key = (line.hsn_sac.clone(), line.gst_rate_bps, line.cess_bps);
        let entry = hsn_map.entry(key).or_insert_with(|| HsnSummaryRow {
            hsn_sac: line.hsn_sac.clone(),
            gst_rate_bps: line.gst_rate_bps,
            cess_bps: line.cess_bps,
            total_quantity: Decimal::ZERO,
            taxable_value_paise: 0,
            cgst_paise: 0,
            sgst_paise: 0,
            igst_paise: 0,
            cess_paise: 0,
            total_tax_paise: 0,
        });
        entry.total_quantity = entry
            .total_quantity
            .checked_add(line.quantity)
            .ok_or(GstError::Overflow)?;
        entry.taxable_value_paise = entry
            .taxable_value_paise
            .checked_add(line.taxable_value_paise)
            .ok_or(GstError::Overflow)?;
        entry.cgst_paise = entry
            .cgst_paise
            .checked_add(line.cgst_paise)
            .ok_or(GstError::Overflow)?;
        entry.sgst_paise = entry
            .sgst_paise
            .checked_add(line.sgst_paise)
            .ok_or(GstError::Overflow)?;
        entry.igst_paise = entry
            .igst_paise
            .checked_add(line.igst_paise)
            .ok_or(GstError::Overflow)?;
        entry.cess_paise = entry
            .cess_paise
            .checked_add(line.cess_paise)
            .ok_or(GstError::Overflow)?;
        entry.total_tax_paise = entry
            .total_tax_paise
            .checked_add(line.total_tax_paise)
            .ok_or(GstError::Overflow)?;
    }
    Ok(hsn_map.into_values().collect())
}

/// Calculates a complete invoice, including per-line breakdowns, HSN+rate summary,
/// and optional rupee round-off (`implementation.md` Section 4).
pub fn calculate_invoice(input: &InvoiceInput) -> Result<InvoiceResult, GstError> {
    let (document_kind, tax_regime, state_tax_kind) = resolve_tax_regime(
        input.registration_type,
        &input.supplier_state_code,
        &input.place_of_supply_state_code,
        input.buyer_type,
        input.is_reverse_charge,
    )?;

    let mut lines = Vec::with_capacity(input.lines.len());

    let mut total_gross_paise: i64 = 0;
    let mut total_discount_paise: i64 = 0;
    let mut total_taxable_paise: i64 = 0;
    let mut total_cgst_paise: i64 = 0;
    let mut total_sgst_paise: i64 = 0;
    let mut total_igst_paise: i64 = 0;
    let mut total_cess_paise: i64 = 0;

    for line_in in &input.lines {
        let line = calculate_line(line_in, tax_regime)?;
        // Optional quotation lines are printed but never contribute to the
        // document totals or the HSN summary. Their per-line result is still
        // returned so the print layout can show the alternative price.
        if !line_in.is_optional {
            total_gross_paise = total_gross_paise
                .checked_add(line.gross_paise)
                .ok_or(GstError::Overflow)?;
            total_discount_paise = total_discount_paise
                .checked_add(line.discount_paise)
                .ok_or(GstError::Overflow)?;
            total_taxable_paise = total_taxable_paise
                .checked_add(line.taxable_value_paise)
                .ok_or(GstError::Overflow)?;
            total_cgst_paise = total_cgst_paise
                .checked_add(line.cgst_paise)
                .ok_or(GstError::Overflow)?;
            total_sgst_paise = total_sgst_paise
                .checked_add(line.sgst_paise)
                .ok_or(GstError::Overflow)?;
            total_igst_paise = total_igst_paise
                .checked_add(line.igst_paise)
                .ok_or(GstError::Overflow)?;
            total_cess_paise = total_cess_paise
                .checked_add(line.cess_paise)
                .ok_or(GstError::Overflow)?;
        }

        lines.push(line);
    }

    let accounted_lines: Vec<LineResult> = lines
        .iter()
        .zip(input.lines.iter())
        .filter(|(_, line_in)| !line_in.is_optional)
        .map(|(line, _)| line.clone())
        .collect();
    let hsn_summary = summarize_hsn_rows(&accounted_lines)?;

    let total_tax_paise = total_cgst_paise
        .checked_add(total_sgst_paise)
        .and_then(|v| v.checked_add(total_igst_paise))
        .and_then(|v| v.checked_add(total_cess_paise))
        .ok_or(GstError::Overflow)?;

    let subtotal_before_round_off_paise = total_taxable_paise
        .checked_add(total_tax_paise)
        .ok_or(GstError::Overflow)?;

    let round_off_paise = if input.round_off_enabled {
        compute_round_off_paise(subtotal_before_round_off_paise)?
    } else {
        0
    };

    let grand_total_paise = subtotal_before_round_off_paise
        .checked_add(round_off_paise)
        .ok_or(GstError::Overflow)?;

    let reverse_charge_tax_paise = if input.is_reverse_charge {
        total_tax_paise
    } else {
        0
    };

    Ok(InvoiceResult {
        document_kind,
        tax_regime,
        state_tax_kind,
        is_reverse_charge: input.is_reverse_charge,
        lines,
        hsn_summary,
        total_gross_paise,
        total_discount_paise,
        total_taxable_paise,
        total_cgst_paise,
        total_sgst_paise,
        total_igst_paise,
        total_cess_paise,
        total_tax_paise,
        subtotal_before_round_off_paise,
        round_off_paise,
        grand_total_paise,
        reverse_charge_tax_paise,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::str::FromStr;

    fn dec(s: &str) -> Decimal {
        Decimal::from_str(s).unwrap()
    }

    fn base_invoice(
        reg: RegistrationType,
        sup: &str,
        pos: &str,
        buyer: BuyerType,
        lines: Vec<LineInput>,
    ) -> InvoiceInput {
        InvoiceInput {
            registration_type: reg,
            supplier_state_code: sup.into(),
            place_of_supply_state_code: pos.into(),
            buyer_type: buyer,
            is_reverse_charge: false,
            round_off_enabled: true,
            lines,
        }
    }

    #[test]
    fn table_driven_exclusive_and_inclusive_lines() {
        // 1) Intra-state exclusive: 2 x Rs 100.00 @ 18% GST
        let inv = base_invoice(
            RegistrationType::Regular,
            "27",
            "27",
            BuyerType::Registered,
            vec![LineInput {
                is_optional: false,
                hsn_sac: "8471".into(),
                quantity: dec("2"),
                unit_price_paise: 10_000,
                discount: Discount::None,
                gst_rate_bps: 1800,
                cess_bps: 0,
                tax_inclusive: false,
                treatment: TaxTreatment::Taxable,
            }],
        );
        let res = calculate_invoice(&inv).unwrap();
        assert_eq!(res.tax_regime, TaxRegime::IntraStateSgst);
        assert_eq!(res.state_tax_kind, StateTaxKind::Sgst);
        assert_eq!(res.total_taxable_paise, 20_000);
        assert_eq!(res.total_cgst_paise, 1_800);
        assert_eq!(res.total_sgst_paise, 1_800);
        assert_eq!(res.total_igst_paise, 0);
        assert_eq!(res.grand_total_paise, 23_600);

        // 2) Intra-state inclusive: 1 x Rs 118.00 @ 18% GST -> 100.00 + 9.00 + 9.00
        let inv_inc = base_invoice(
            RegistrationType::Regular,
            "27",
            "27",
            BuyerType::Unregistered,
            vec![LineInput {
                is_optional: false,
                hsn_sac: "8471".into(),
                quantity: dec("1"),
                unit_price_paise: 11_800,
                discount: Discount::None,
                gst_rate_bps: 1800,
                cess_bps: 0,
                tax_inclusive: true,
                treatment: TaxTreatment::Taxable,
            }],
        );
        let res_inc = calculate_invoice(&inv_inc).unwrap();
        assert_eq!(res_inc.total_taxable_paise, 10_000);
        assert_eq!(res_inc.total_cgst_paise, 900);
        assert_eq!(res_inc.total_sgst_paise, 900);
        assert_eq!(res_inc.grand_total_paise, 11_800);

        // 3) Inter-state exclusive with percent discount and cess:
        // qty 1.500 * Rs 100.00 = Rs 150.00, 10% discount = Rs 15.00, taxable = Rs 135.00
        // 40% IGST = Rs 54.00, 12% cess = Rs 16.20 -> total = Rs 205.20 -> round-off -0.20 -> Rs 205.00
        let inv_inter = base_invoice(
            RegistrationType::Regular,
            "27",
            "29",
            BuyerType::Registered,
            vec![LineInput {
                is_optional: false,
                hsn_sac: "8703".into(),
                quantity: dec("1.500"),
                unit_price_paise: 10_000,
                discount: Discount::PercentBps(1000),
                gst_rate_bps: 4000,
                cess_bps: 1200,
                tax_inclusive: false,
                treatment: TaxTreatment::Taxable,
            }],
        );
        let res_inter = calculate_invoice(&inv_inter).unwrap();
        assert_eq!(res_inter.tax_regime, TaxRegime::InterStateIgst);
        assert_eq!(res_inter.total_gross_paise, 15_000);
        assert_eq!(res_inter.total_discount_paise, 1_500);
        assert_eq!(res_inter.total_taxable_paise, 13_500);
        assert_eq!(res_inter.total_igst_paise, 5_400);
        assert_eq!(res_inter.total_cess_paise, 1_620);
        assert_eq!(res_inter.subtotal_before_round_off_paise, 20_520);
        assert_eq!(res_inter.round_off_paise, -20);
        assert_eq!(res_inter.grand_total_paise, 20_500);
    }

    #[test]
    fn mixed_rates_and_hsn_summary_grouping() {
        let inv = base_invoice(
            RegistrationType::Regular,
            "04",
            "04", // Chandigarh -> UTGST
            BuyerType::Registered,
            vec![
                LineInput {
                    is_optional: false,
                    hsn_sac: "8471".into(),
                    quantity: dec("1"),
                    unit_price_paise: 10_000,
                    discount: Discount::None,
                    gst_rate_bps: 1800,
                    cess_bps: 0,
                    tax_inclusive: false,
                    treatment: TaxTreatment::Taxable,
                },
                LineInput {
                    is_optional: false,
                    hsn_sac: "8471".into(),
                    quantity: dec("2"),
                    unit_price_paise: 5_000,
                    discount: Discount::AmountPaise(1_000),
                    gst_rate_bps: 1800,
                    cess_bps: 0,
                    tax_inclusive: false,
                    treatment: TaxTreatment::Taxable,
                },
                LineInput {
                    is_optional: false,
                    hsn_sac: "3004".into(),
                    quantity: dec("1"),
                    unit_price_paise: 10_000,
                    discount: Discount::None,
                    gst_rate_bps: 500,
                    cess_bps: 0,
                    tax_inclusive: false,
                    treatment: TaxTreatment::Taxable,
                },
            ],
        );
        let res = calculate_invoice(&inv).unwrap();
        assert_eq!(res.tax_regime, TaxRegime::IntraStateUtgst);
        assert_eq!(res.state_tax_kind, StateTaxKind::Utgst);
        // 2 distinct HSN+rate groups: (3004, 500, 0) and (8471, 1800, 0)
        assert_eq!(res.hsn_summary.len(), 2);
        let hsn_3004 = &res.hsn_summary[0];
        assert_eq!(hsn_3004.hsn_sac, "3004");
        assert_eq!(hsn_3004.taxable_value_paise, 10_000);
        assert_eq!(hsn_3004.cgst_paise, 250);
        assert_eq!(hsn_3004.sgst_paise, 250);

        let hsn_8471 = &res.hsn_summary[1];
        assert_eq!(hsn_8471.hsn_sac, "8471");
        assert_eq!(hsn_8471.total_quantity, dec("3"));
        assert_eq!(hsn_8471.taxable_value_paise, 19_000);
        assert_eq!(hsn_8471.cgst_paise, 1_710);
        assert_eq!(hsn_8471.sgst_paise, 1_710);
    }

    #[test]
    fn composition_exports_sez_and_reverse_charge() {
        // Composition dealer -> Bill of Supply, no tax
        let comp = base_invoice(
            RegistrationType::Composition,
            "27",
            "27",
            BuyerType::Registered,
            vec![LineInput {
                is_optional: false,
                hsn_sac: "8471".into(),
                quantity: dec("1"),
                unit_price_paise: 10_000,
                discount: Discount::None,
                gst_rate_bps: 1800,
                cess_bps: 0,
                tax_inclusive: true,
                treatment: TaxTreatment::Taxable,
            }],
        );
        let res_comp = calculate_invoice(&comp).unwrap();
        assert_eq!(res_comp.document_kind, DocumentKind::BillOfSupply);
        assert_eq!(res_comp.tax_regime, TaxRegime::NoTax);
        assert_eq!(res_comp.total_tax_paise, 0);
        assert_eq!(res_comp.grand_total_paise, 10_000);

        // Export under LUT (even if state codes match, LUT => NoTax)
        let exp_lut = base_invoice(
            RegistrationType::Regular,
            "27",
            "27",
            BuyerType::ExportWithoutPayment,
            vec![LineInput {
                is_optional: false,
                hsn_sac: "9983".into(),
                quantity: dec("1"),
                unit_price_paise: 50_000,
                discount: Discount::None,
                gst_rate_bps: 1800,
                cess_bps: 0,
                tax_inclusive: false,
                treatment: TaxTreatment::ZeroRated,
            }],
        );
        let res_lut = calculate_invoice(&exp_lut).unwrap();
        assert_eq!(res_lut.tax_regime, TaxRegime::NoTax);
        assert_eq!(res_lut.total_tax_paise, 0);

        // SEZ with payment -> IGST even if same state
        let sez_pay = base_invoice(
            RegistrationType::Regular,
            "27",
            "27",
            BuyerType::SezWithPayment,
            vec![LineInput {
                is_optional: false,
                hsn_sac: "9983".into(),
                quantity: dec("1"),
                unit_price_paise: 10_000,
                discount: Discount::None,
                gst_rate_bps: 1800,
                cess_bps: 0,
                tax_inclusive: false,
                treatment: TaxTreatment::Taxable,
            }],
        );
        let res_sez = calculate_invoice(&sez_pay).unwrap();
        assert_eq!(res_sez.tax_regime, TaxRegime::InterStateIgst);
        assert_eq!(res_sez.total_igst_paise, 1_800);

        // Reverse charge on Regular
        let mut rcm = sez_pay;
        rcm.is_reverse_charge = true;
        let res_rcm = calculate_invoice(&rcm).unwrap();
        assert!(res_rcm.is_reverse_charge);
        assert_eq!(res_rcm.reverse_charge_tax_paise, 1_800);

        // Reverse charge on Composition -> error
        let mut bad_rcm = comp;
        bad_rcm.is_reverse_charge = true;
        assert_eq!(
            calculate_invoice(&bad_rcm),
            Err(GstError::UnsupportedReverseCharge)
        );
    }

    #[test]
    fn rounding_edge_cases() {
        // Half-up tie on rupee round-off: 50 paise rounds up (+50)
        assert_eq!(compute_round_off_paise(10_050).unwrap(), 50);
        assert_eq!(compute_round_off_paise(10_049).unwrap(), -49);
        assert_eq!(compute_round_off_paise(10_000).unwrap(), 0);

        // Half-up tie on tax: 100.00 * 0.25% = 0.25 Rs = 25 paise -> CGST/SGST 12.5 paise -> 13 paise each
        let inv = base_invoice(
            RegistrationType::Regular,
            "27",
            "27",
            BuyerType::Registered,
            vec![LineInput {
                is_optional: false,
                hsn_sac: "7102".into(),
                quantity: dec("1"),
                unit_price_paise: 10_000,
                discount: Discount::None,
                gst_rate_bps: 25, // 0.25%
                cess_bps: 0,
                tax_inclusive: false,
                treatment: TaxTreatment::Taxable,
            }],
        );
        let res = calculate_invoice(&inv).unwrap();
        assert_eq!(res.total_cgst_paise, 13);
        assert_eq!(res.total_sgst_paise, 13);
        assert_eq!(res.total_tax_paise, 26);
    }

    #[test]
    fn optional_lines_are_returned_but_excluded_from_totals_and_hsn() {
        let inv = base_invoice(
            RegistrationType::Regular,
            "27",
            "27",
            BuyerType::Registered,
            vec![
                LineInput {
                    hsn_sac: "8471".into(),
                    quantity: dec("1"),
                    unit_price_paise: 10_000,
                    discount: Discount::None,
                    gst_rate_bps: 1800,
                    cess_bps: 0,
                    tax_inclusive: false,
                    treatment: TaxTreatment::Taxable,
                    is_optional: false,
                },
                LineInput {
                    hsn_sac: "8471".into(),
                    quantity: dec("2"),
                    unit_price_paise: 5_000,
                    discount: Discount::None,
                    gst_rate_bps: 1800,
                    cess_bps: 0,
                    tax_inclusive: false,
                    treatment: TaxTreatment::Taxable,
                    is_optional: true,
                },
            ],
        );
        let res = calculate_invoice(&inv).unwrap();
        assert_eq!(res.lines.len(), 2);
        // The optional line still has its own printable result.
        assert_eq!(res.lines[1].taxable_value_paise, 10_000);
        assert_eq!(res.lines[1].line_total_paise, 11_800);
        // Document totals count only the non-optional line.
        assert_eq!(res.total_gross_paise, 10_000);
        assert_eq!(res.total_taxable_paise, 10_000);
        assert_eq!(res.total_tax_paise, 1_800);
        assert_eq!(res.grand_total_paise, 11_800);
        assert_eq!(res.hsn_summary.len(), 1);
        assert_eq!(res.hsn_summary[0].taxable_value_paise, 10_000);
        assert_eq!(res.hsn_summary[0].total_quantity, dec("1"));
    }

    proptest! {
        #[test]
        fn invoice_invariants_hold(
            qty_millis in 1u64..100_000,
            price in 0i64..10_000_000,
            disc_bps in 0i64..=10_000,
            gst_bps in prop_oneof![Just(0i64), Just(25), Just(300), Just(500), Just(1800), Just(4000)],
            cess_bps in prop_oneof![Just(0i64), Just(1200)],
            inclusive in any::<bool>(),
            intra in any::<bool>(),
            round_off in any::<bool>(),
        ) {
            let qty = Decimal::new(qty_millis as i64, 3);
            let pos = if intra { "27" } else { "29" };
            let inv = InvoiceInput {
                registration_type: RegistrationType::Regular,
                supplier_state_code: "27".into(),
                place_of_supply_state_code: pos.into(),
                buyer_type: BuyerType::Registered,
                is_reverse_charge: false,
                round_off_enabled: round_off,
                lines: vec![LineInput {
                    is_optional: false,
                    hsn_sac: "8471".into(),
                    quantity: qty,
                    unit_price_paise: price,
                    discount: Discount::PercentBps(disc_bps),
                    gst_rate_bps: gst_bps,
                    cess_bps,
                    tax_inclusive: inclusive,
                    treatment: TaxTreatment::Taxable,
                }],
            };
            let res = calculate_invoice(&inv).unwrap();

            // 1. CGST == SGST always
            prop_assert_eq!(res.total_cgst_paise, res.total_sgst_paise);
            for line in &res.lines {
                prop_assert_eq!(line.cgst_paise, line.sgst_paise);
            }

            // 2. Sum of tax splits equals total_tax_paise
            prop_assert_eq!(
                res.total_cgst_paise + res.total_sgst_paise + res.total_igst_paise + res.total_cess_paise,
                res.total_tax_paise
            );

            // 3. grand_total = taxable + taxes + round_off
            prop_assert_eq!(
                res.total_taxable_paise + res.total_tax_paise + res.round_off_paise,
                res.grand_total_paise
            );

            // 4. HSN summary totals reconcile with invoice totals
            let hsn_taxable: i64 = res.hsn_summary.iter().map(|r| r.taxable_value_paise).sum();
            let hsn_tax: i64 = res.hsn_summary.iter().map(|r| r.total_tax_paise).sum();
            prop_assert_eq!(hsn_taxable, res.total_taxable_paise);
            prop_assert_eq!(hsn_tax, res.total_tax_paise);
        }
    }
}

#[cfg(test)]
mod compound_discount_tests {
    use super::*;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn line(discount: Discount) -> LineInput {
        LineInput {
            hsn_sac: "8471".into(),
            quantity: Decimal::from_str("1").unwrap(),
            unit_price_paise: 10_000,
            discount,
            gst_rate_bps: 1800,
            cess_bps: 0,
            tax_inclusive: false,
            treatment: TaxTreatment::Taxable,
            is_optional: false,
        }
    }

    #[test]
    fn compound_applies_each_step_to_the_remaining_amount() {
        // 10% of 10,000 = 1,000; then 5% of the remaining 9,000 = 450.
        let compound = CompoundDiscount::new(&[
            DiscountStep::PercentBps(1000),
            DiscountStep::PercentBps(500),
        ])
        .unwrap();
        let result = calculate_line(
            &line(Discount::Compound(compound)),
            TaxRegime::IntraStateSgst,
        )
        .unwrap();
        assert_eq!(result.gross_paise, 10_000);
        assert_eq!(result.discount_paise, 1_450);
        assert_eq!(result.taxable_value_paise, 8_550);
    }

    #[test]
    fn a_single_step_compound_matches_the_plain_percentage() {
        let plain =
            calculate_line(&line(Discount::PercentBps(1000)), TaxRegime::IntraStateSgst).unwrap();
        let compound = calculate_line(
            &line(Discount::Compound(
                CompoundDiscount::new(&[DiscountStep::PercentBps(1000)]).unwrap(),
            )),
            TaxRegime::IntraStateSgst,
        )
        .unwrap();
        assert_eq!(plain.discount_paise, compound.discount_paise);
        assert_eq!(plain.taxable_value_paise, compound.taxable_value_paise);
        assert_eq!(plain.line_total_paise, compound.line_total_paise);
    }

    #[test]
    fn an_amount_step_cannot_exceed_what_is_left() {
        let compound = CompoundDiscount::new(&[
            DiscountStep::PercentBps(5000),
            DiscountStep::AmountPaise(5_001),
        ])
        .unwrap();
        let err = calculate_line(
            &line(Discount::Compound(compound)),
            TaxRegime::IntraStateSgst,
        )
        .unwrap_err();
        assert_eq!(err, GstError::DiscountExceedsGross);
    }

    #[test]
    fn compound_rejects_an_out_of_range_percentage() {
        let compound = CompoundDiscount::new(&[DiscountStep::PercentBps(10_001)]).unwrap();
        let err = calculate_line(
            &line(Discount::Compound(compound)),
            TaxRegime::IntraStateSgst,
        )
        .unwrap_err();
        assert_eq!(err, GstError::InvalidRate);
    }

    #[test]
    fn compound_is_limited_to_four_steps() {
        assert!(CompoundDiscount::new(&[]).is_none());
        assert!(CompoundDiscount::new(&[DiscountStep::PercentBps(100)]).is_some());
        assert!(
            CompoundDiscount::new(&[
                DiscountStep::PercentBps(100),
                DiscountStep::PercentBps(200),
                DiscountStep::PercentBps(300),
                DiscountStep::PercentBps(400),
            ])
            .is_some()
        );
        assert!(
            CompoundDiscount::new(&[
                DiscountStep::PercentBps(100),
                DiscountStep::PercentBps(200),
                DiscountStep::PercentBps(300),
                DiscountStep::PercentBps(400),
                DiscountStep::PercentBps(500),
            ])
            .is_none()
        );
    }
}
