// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Invoice preview service bridging decimal-string IPC DTOs and `billing_core::tax`.

use crate::services::AppError;
use billing_core::{
    Decimal, amount_in_words_inr, money_string, parse_money,
    tax::{
        BuyerType, CompoundDiscount, Discount, DiscountStep, DocumentKind, HsnSummaryRow,
        InvoiceInput, LineInput, RegistrationType, StateTaxKind, TaxRegime, TaxTreatment,
        calculate_invoice,
    },
};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{collections::BTreeMap, str::FromStr};

#[derive(Debug, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PreviewRegistrationType {
    Regular,
    Composition,
    Unregistered,
}

impl From<PreviewRegistrationType> for RegistrationType {
    fn from(v: PreviewRegistrationType) -> Self {
        match v {
            PreviewRegistrationType::Regular => Self::Regular,
            PreviewRegistrationType::Composition => Self::Composition,
            PreviewRegistrationType::Unregistered => Self::Unregistered,
        }
    }
}

#[derive(Debug, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PreviewBuyerType {
    Registered,
    Unregistered,
    ExportWithPayment,
    ExportWithoutPayment,
    SezWithPayment,
    SezWithoutPayment,
}

impl From<PreviewBuyerType> for BuyerType {
    fn from(v: PreviewBuyerType) -> Self {
        match v {
            PreviewBuyerType::Registered => Self::Registered,
            PreviewBuyerType::Unregistered => Self::Unregistered,
            PreviewBuyerType::ExportWithPayment => Self::ExportWithPayment,
            PreviewBuyerType::ExportWithoutPayment => Self::ExportWithoutPayment,
            PreviewBuyerType::SezWithPayment => Self::SezWithPayment,
            PreviewBuyerType::SezWithoutPayment => Self::SezWithoutPayment,
        }
    }
}

#[derive(Debug, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum PreviewTaxTreatment {
    Taxable,
    Exempt,
    NilRated,
    ZeroRated,
    NonGst,
}

impl From<PreviewTaxTreatment> for TaxTreatment {
    fn from(v: PreviewTaxTreatment) -> Self {
        match v {
            PreviewTaxTreatment::Taxable => Self::Taxable,
            PreviewTaxTreatment::Exempt => Self::Exempt,
            PreviewTaxTreatment::NilRated => Self::NilRated,
            PreviewTaxTreatment::ZeroRated => Self::ZeroRated,
            PreviewTaxTreatment::NonGst => Self::NonGst,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum PreviewDiscount {
    None,
    /// Percentage in basis points (`0..=10000`).
    PercentBps(u32),
    /// Fixed discount amount as decimal rupee string.
    Amount(String),
    /// Ordered steps, each applied to what is left after the previous one.
    Compound(Vec<PreviewDiscountStep>),
}

/// One step of a compound preview discount.
#[derive(Debug, Clone, Deserialize, Type)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum PreviewDiscountStep {
    PercentBps(u32),
    Amount(String),
}

#[derive(Debug, Deserialize, Type)]
pub struct PreviewLineInput {
    pub hsn_sac: String,
    /// Decimal string with up to 3 decimal places.
    pub quantity: String,
    /// Unit price as decimal rupee string.
    pub unit_price: String,
    pub discount: PreviewDiscount,
    /// GST rate in basis points (`0..=10000`).
    pub gst_rate_bps: u32,
    /// Cess rate in basis points (`>= 0`).
    pub cess_bps: u32,
    pub tax_inclusive: bool,
    pub treatment: PreviewTaxTreatment,
    /// Quotation optional line: previewed but excluded from totals.
    #[serde(default)]
    pub is_optional: Option<bool>,
}

#[derive(Debug, Deserialize, Type)]
pub struct InvoicePreviewInput {
    pub registration_type: PreviewRegistrationType,
    pub supplier_state_code: String,
    pub place_of_supply_state_code: String,
    pub buyer_type: PreviewBuyerType,
    pub is_reverse_charge: bool,
    pub round_off_enabled: bool,
    /// Optional amount received at issue; decimal rupee string.
    pub received_now: Option<String>,
    pub lines: Vec<PreviewLineInput>,
}

#[derive(Debug, Serialize, Type)]
pub struct PreviewLineResult {
    pub hsn_sac: String,
    pub quantity: String,
    pub unit_price: String,
    pub gross: String,
    pub discount: String,
    pub taxable_value: String,
    pub gst_rate_bps: u32,
    pub cess_bps: u32,
    pub cgst: String,
    pub sgst: String,
    pub igst: String,
    pub cess: String,
    pub total_tax: String,
    pub line_total: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PreviewHsnSummaryRow {
    pub hsn_sac: String,
    pub gst_rate_bps: u32,
    pub cess_bps: u32,
    pub total_quantity: String,
    pub taxable_value: String,
    pub cgst: String,
    pub sgst: String,
    pub igst: String,
    pub cess: String,
    pub total_tax: String,
}

#[derive(Debug, Serialize, Type)]
pub struct InvoicePreviewResult {
    pub document_kind: String,
    pub tax_regime: String,
    pub state_tax_kind: String,
    pub is_reverse_charge: bool,
    pub lines: Vec<PreviewLineResult>,
    pub hsn_summary: Vec<PreviewHsnSummaryRow>,
    pub total_gross: String,
    pub total_discount: String,
    pub total_taxable: String,
    pub total_cgst: String,
    pub total_sgst: String,
    pub total_igst: String,
    pub total_cess: String,
    pub total_tax: String,
    pub subtotal_before_round_off: String,
    pub round_off: String,
    pub grand_total: String,
    pub balance_due: String,
    pub reverse_charge_tax: String,
    pub amount_in_words: String,
}

fn validation_error(field: &str, msg: impl Into<String>) -> AppError {
    let mut fields = BTreeMap::new();
    let message = msg.into();
    fields.insert(field.to_owned(), message.clone());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message,
        fields: Some(fields),
    }
}

pub fn map_hsn_summary_rows(rows: Vec<HsnSummaryRow>) -> Vec<PreviewHsnSummaryRow> {
    rows.into_iter()
        .map(|h| PreviewHsnSummaryRow {
            hsn_sac: h.hsn_sac,
            gst_rate_bps: u32::try_from(h.gst_rate_bps).unwrap_or(0),
            cess_bps: u32::try_from(h.cess_bps).unwrap_or(0),
            total_quantity: h.total_quantity.normalize().to_string(),
            taxable_value: money_string(h.taxable_value_paise),
            cgst: money_string(h.cgst_paise),
            sgst: money_string(h.sgst_paise),
            igst: money_string(h.igst_paise),
            cess: money_string(h.cess_paise),
            total_tax: money_string(h.total_tax_paise),
        })
        .collect()
}

pub fn calc_invoice_preview(input: InvoicePreviewInput) -> Result<InvoicePreviewResult, AppError> {
    let mut parsed_lines = Vec::with_capacity(input.lines.len());
    for (idx, line) in input.lines.into_iter().enumerate() {
        let quantity = Decimal::from_str(&line.quantity)
            .map_err(|_| validation_error(&format!("lines.{idx}.quantity"), "Invalid quantity"))?;
        let unit_price_paise = parse_money(&line.unit_price).map_err(|_| {
            validation_error(&format!("lines.{idx}.unit_price"), "Invalid unit price")
        })?;
        let discount = match line.discount {
            PreviewDiscount::None => Discount::None,
            PreviewDiscount::PercentBps(bps) => Discount::PercentBps(i64::from(bps)),
            PreviewDiscount::Amount(amt) => {
                let paise = parse_money(&amt).map_err(|_| {
                    validation_error(&format!("lines.{idx}.discount"), "Invalid discount amount")
                })?;
                Discount::AmountPaise(paise)
            }
            PreviewDiscount::Compound(steps) => {
                let mut parsed = Vec::with_capacity(steps.len());
                for step in steps {
                    parsed.push(match step {
                        PreviewDiscountStep::PercentBps(bps) => {
                            DiscountStep::PercentBps(i64::from(bps))
                        }
                        PreviewDiscountStep::Amount(amt) => {
                            let paise = parse_money(&amt).map_err(|_| {
                                validation_error(
                                    &format!("lines.{idx}.discount"),
                                    "Invalid discount amount",
                                )
                            })?;
                            DiscountStep::AmountPaise(paise)
                        }
                    });
                }
                let compound = CompoundDiscount::new(&parsed).ok_or_else(|| {
                    validation_error(
                        &format!("lines.{idx}.discount"),
                        "A compound discount takes between one and four steps.",
                    )
                })?;
                Discount::Compound(compound)
            }
        };
        parsed_lines.push(LineInput {
            is_optional: line.is_optional.unwrap_or(false),
            hsn_sac: line.hsn_sac,
            quantity,
            unit_price_paise,
            discount,
            gst_rate_bps: i64::from(line.gst_rate_bps),
            cess_bps: i64::from(line.cess_bps),
            tax_inclusive: line.tax_inclusive,
            treatment: line.treatment.into(),
        });
    }

    let core_input = InvoiceInput {
        registration_type: input.registration_type.into(),
        supplier_state_code: input.supplier_state_code,
        place_of_supply_state_code: input.place_of_supply_state_code,
        buyer_type: input.buyer_type.into(),
        is_reverse_charge: input.is_reverse_charge,
        round_off_enabled: input.round_off_enabled,
        lines: parsed_lines,
    };

    let res = calculate_invoice(&core_input).map_err(|e| AppError {
        code: "VALIDATION_ERROR".into(),
        message: e.to_string(),
        fields: None,
    })?;

    let received_now_paise = match input
        .received_now
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) => parse_money(raw)
            .map_err(|_| validation_error("received_now", "Invalid received amount"))?,
        None => 0,
    };
    if received_now_paise < 0 {
        return Err(validation_error(
            "received_now",
            "Received amount cannot be negative",
        ));
    }
    if received_now_paise > res.grand_total_paise {
        return Err(validation_error(
            "received_now",
            "Received amount cannot exceed the invoice grand total",
        ));
    }

    Ok(InvoicePreviewResult {
        document_kind: match res.document_kind {
            DocumentKind::TaxInvoice => "tax_invoice".into(),
            DocumentKind::BillOfSupply => "bill_of_supply".into(),
            DocumentKind::NonGstInvoice => "non_gst_invoice".into(),
        },
        tax_regime: match res.tax_regime {
            TaxRegime::IntraStateSgst => "intra_state_sgst".into(),
            TaxRegime::IntraStateUtgst => "intra_state_utgst".into(),
            TaxRegime::InterStateIgst => "inter_state_igst".into(),
            TaxRegime::NoTax => "no_tax".into(),
        },
        state_tax_kind: match res.state_tax_kind {
            StateTaxKind::Sgst => "sgst".into(),
            StateTaxKind::Utgst => "utgst".into(),
            StateTaxKind::None => "none".into(),
        },
        is_reverse_charge: res.is_reverse_charge,
        lines: res
            .lines
            .into_iter()
            .map(|l| PreviewLineResult {
                hsn_sac: l.hsn_sac,
                quantity: l.quantity.normalize().to_string(),
                unit_price: money_string(l.unit_price_paise),
                gross: money_string(l.gross_paise),
                discount: money_string(l.discount_paise),
                taxable_value: money_string(l.taxable_value_paise),
                gst_rate_bps: u32::try_from(l.gst_rate_bps).unwrap_or(0),
                cess_bps: u32::try_from(l.cess_bps).unwrap_or(0),
                cgst: money_string(l.cgst_paise),
                sgst: money_string(l.sgst_paise),
                igst: money_string(l.igst_paise),
                cess: money_string(l.cess_paise),
                total_tax: money_string(l.total_tax_paise),
                line_total: money_string(l.line_total_paise),
            })
            .collect(),
        hsn_summary: map_hsn_summary_rows(res.hsn_summary),
        total_gross: money_string(res.total_gross_paise),
        total_discount: money_string(res.total_discount_paise),
        total_taxable: money_string(res.total_taxable_paise),
        total_cgst: money_string(res.total_cgst_paise),
        total_sgst: money_string(res.total_sgst_paise),
        total_igst: money_string(res.total_igst_paise),
        total_cess: money_string(res.total_cess_paise),
        total_tax: money_string(res.total_tax_paise),
        subtotal_before_round_off: money_string(res.subtotal_before_round_off_paise),
        round_off: money_string(res.round_off_paise),
        grand_total: money_string(res.grand_total_paise),
        balance_due: money_string(res.grand_total_paise - received_now_paise),
        reverse_charge_tax: money_string(res.reverse_charge_tax_paise),
        amount_in_words: amount_in_words_inr(res.grand_total_paise),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_roundtrips_decimal_strings() {
        let out = calc_invoice_preview(InvoicePreviewInput {
            registration_type: PreviewRegistrationType::Regular,
            supplier_state_code: "27".into(),
            place_of_supply_state_code: "27".into(),
            buyer_type: PreviewBuyerType::Registered,
            is_reverse_charge: false,
            round_off_enabled: true,
            received_now: None,
            lines: vec![PreviewLineInput {
                is_optional: None,
                hsn_sac: "8471".into(),
                quantity: "2".into(),
                unit_price: "100.00".into(),
                discount: PreviewDiscount::None,
                gst_rate_bps: 1800,
                cess_bps: 0,
                tax_inclusive: false,
                treatment: PreviewTaxTreatment::Taxable,
            }],
        })
        .unwrap();
        assert_eq!(out.total_taxable, "200.00");
        assert_eq!(out.total_cgst, "18.00");
        assert_eq!(out.total_sgst, "18.00");
        assert_eq!(out.grand_total, "236.00");
        assert_eq!(out.amount_in_words, "Rupees Two Hundred Thirty Six Only");
    }

    #[test]
    fn preview_rejects_invalid_decimal() {
        let err = calc_invoice_preview(InvoicePreviewInput {
            registration_type: PreviewRegistrationType::Regular,
            supplier_state_code: "27".into(),
            place_of_supply_state_code: "27".into(),
            buyer_type: PreviewBuyerType::Registered,
            is_reverse_charge: false,
            round_off_enabled: true,
            received_now: None,
            lines: vec![PreviewLineInput {
                is_optional: None,
                hsn_sac: "8471".into(),
                quantity: "1".into(),
                unit_price: "1,000".into(),
                discount: PreviewDiscount::None,
                gst_rate_bps: 1800,
                cess_bps: 0,
                tax_inclusive: false,
                treatment: PreviewTaxTreatment::Taxable,
            }],
        })
        .unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR");
    }
}
