// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Recipient-generated RCM self-invoice JSON.
//!
//! Verified on 2026-12-14 against:
//! - NIC IRP-1 release notes, 16/10/2026 and 18/11/2026
//!   (https://einv-apisandbox.nic.in/release-notes.html)
//! - NIC RCM_Invoice_Error_Codes.pdf (codes 2326-2337)
//! - NIC samples /downloads/RCMDOM.txt and /downloads/RCMIMP.txt
//! - Generate IRN API 1.03 schema (https://einv-apisandbox.nic.in/version1.03/generate-irn.html)
//!
//! The schema version string remains "1.1": NIC's current schema requires 1.1
//! and the 2027 change is an additive supply-type enum, not a new file version.
//! RCM reporting is voluntary from 15 December 2026 and mandatory from
//! 1 January 2027. NIC has not published a bulk-upload template containing
//! RCMDOM/RCMIMP, so this file follows the verified IRP field rules inside the
//! existing bulk envelope.

use std::sync::OnceLock;

use billing_core::gstin::validate_gstin;
use chrono::NaiveDate;
use serde_json::{Value, json};

use crate::services::{AppError, rcm_self_invoice::RcmSelfInvoiceDto};

use super::{number, portal_date};

const SCHEMA: &str = include_str!("schemas/nic-irp1-bulk-rcm-v1.1.schema.json");
const VERIFIED_ON: &str = "2026-12-14";
const RCM_REPORTING_START: (i32, u32, u32) = (2026, 12, 15);

fn invalid(message: impl Into<String>) -> AppError {
    AppError {
        code: "GST_EXPORT_VALIDATION".into(),
        message: message.into(),
        fields: None,
    }
}

fn field(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(field.to_owned(), message.into());
    AppError {
        code: "GST_EXPORT_VALIDATION".into(),
        message: "The RCM self-invoice is not ready for portal export.".into(),
        fields: Some(fields),
    }
}

fn required(value: &Option<String>, field_name: &str, message: &str) -> Result<String, AppError> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| field(field_name, message))
}

fn pin(value: &Option<String>, field_name: &str) -> Result<u32, AppError> {
    let raw = required(value, field_name, "A six-digit PIN code is required.")?;
    if raw.len() != 6 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(field(field_name, "The PIN code must be six digits."));
    }
    raw.parse::<u32>()
        .map_err(|_| field(field_name, "The PIN code must be six digits."))
}

fn state(value: &Option<String>, field_name: &str) -> Result<String, AppError> {
    let raw = required(value, field_name, "A state code is required.")?;
    if raw.len() != 2 || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(field(field_name, "The state code must be two digits."));
    }
    Ok(raw)
}

pub(crate) fn build(invoice: &RcmSelfInvoiceDto, today: NaiveDate) -> Result<Value, AppError> {
    let date = portal_date(&invoice.doc_date)?;
    let start = NaiveDate::from_ymd_opt(
        RCM_REPORTING_START.0,
        RCM_REPORTING_START.1,
        RCM_REPORTING_START.2,
    )
    .expect("valid RCM reporting start date");
    if date < start {
        return Err(invalid(format!(
            "RCM self-invoice reporting starts on 15 December 2026. This document is dated {}.",
            invoice.doc_date
        )));
    }
    if date > today {
        return Err(invalid(
            "Future-dated self-invoices cannot be exported to the IRP.",
        ));
    }
    if invoice.status != "issued" {
        return Err(invalid("Only issued RCM self-invoices can be exported."));
    }
    if !matches!(invoice.supply_type.as_str(), "RCMDOM" | "RCMIMP") {
        return Err(invalid("Unknown RCM supply type."));
    }
    if invoice.supplier_gstin.is_some() {
        return Err(invalid(
            "RCM self-invoice export requires a URP (unregistered) supplier.",
        ));
    }
    if invoice.lines.is_empty() || invoice.lines.len() > 1000 {
        return Err(invalid("RCM export requires 1-1000 invoice lines."));
    }

    let recipient = validate_gstin(&invoice.recipient_gstin)
        .map_err(|_| field("recipient_gstin", "The recipient GSTIN is not valid."))?;
    if recipient.state_code() != invoice.recipient_state_code.as_str() {
        return Err(field(
            "recipient_state_code",
            "The recipient state does not match its GSTIN.",
        ));
    }
    let pos = &invoice.place_of_supply_state_code;
    if pos != &invoice.recipient_state_code {
        return Err(field(
            "place_of_supply_state_code",
            "RCM self-invoice place of supply must be the recipient's state.",
        ));
    }

    let (seller_details, item_origin, seller_state) = seller(invoice)?;
    let buyer_details = {
        let mut details = json!({
            "Gstin": invoice.recipient_gstin,
            "LglNm": invoice.recipient_name,
            "Addr1": required(&invoice.recipient_address1, "recipient_address1", "The recipient address is required.")?,
            "Loc": required(&invoice.recipient_city, "recipient_city", "The recipient city is required.")?,
            "Pin": pin(&invoice.recipient_pincode, "recipient_pincode")?,
            "Stcd": invoice.recipient_state_code,
            "Pos": pos,
        });
        if let Some(address2) = invoice
            .recipient_address2
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            details["Addr2"] = json!(address2);
        }
        details
    };

    let interstate = seller_state != *pos;
    let mut items = Vec::with_capacity(invoice.lines.len());
    let mut line_totals = [0i128; 5];
    for line in &invoice.lines {
        let (item, amounts) = item(line, interstate, &invoice.supply_type, &item_origin)?;
        for (total, amount) in line_totals.iter_mut().zip(amounts) {
            *total += amount;
        }
        items.push(item);
    }

    let totals = amounts([
        &invoice.total_taxable,
        &invoice.total_cgst,
        &invoice.total_sgst,
        &invoice.total_igst,
        &invoice.total_cess,
    ])?;
    let round_off = paise(&invoice.round_off)?;
    if round_off < 0 {
        return Err(invalid(
            "Negative round-off is not verified for NIC IRP bulk upload. Use the portal utility for this self-invoice.",
        ));
    }
    if totals != line_totals
        || totals.into_iter().sum::<i128>() + round_off != paise(&invoice.grand_total)?
    {
        return Err(invalid(
            "RCM self-invoice lines do not reconcile to its issued totals.",
        ));
    }

    let payload = json!([{
        "Version": "1.1",
        "TranDtls": { "TaxSch": "GST", "SupTyp": invoice.supply_type, "RegRev": "Y" },
        "DocDtls": { "Typ": "INV", "No": invoice.doc_number, "Dt": date.format("%d/%m/%Y").to_string() },
        "SellerDtls": seller_details,
        "BuyerDtls": buyer_details,
        "ItemList": items,
        "ValDtls": {
            "AssVal": number(&invoice.total_taxable)?, "CgstVal": number(&invoice.total_cgst)?,
            "SgstVal": number(&invoice.total_sgst)?, "IgstVal": number(&invoice.total_igst)?,
            "CesVal": number(&invoice.total_cess)?, "RndOffAmt": number(&invoice.round_off)?,
            "TotInvVal": number(&invoice.grand_total)?,
        }
    }]);
    if !validator()?.is_valid(&payload) {
        return Err(invalid(format!(
            "Self-invoice fields do not meet the verified NIC RCM schema (rules checked {VERIFIED_ON})."
        )));
    }
    Ok(payload)
}

fn seller(invoice: &RcmSelfInvoiceDto) -> Result<(Value, String, String), AppError> {
    let name = invoice.supplier_name.trim();
    if name.len() < 3 {
        return Err(field(
            "supplier_name",
            "The supplier legal name must be at least three characters.",
        ));
    }
    if invoice.supply_type == "RCMIMP" {
        let address1 = invoice
            .supplier_address1
            .as_deref()
            .map(str::trim)
            .filter(|value| value.len() >= 3)
            .unwrap_or("Import of service");
        let city = "Outside India";
        let mut details = json!({
            "Gstin": "URP",
            "LglNm": name,
            "Addr1": address1,
            "Loc": city,
            "Pin": 999_999,
            "Stcd": "96",
        });
        if let Some(address2) = invoice
            .supplier_address2
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            details["Addr2"] = json!(address2);
        }
        return Ok((
            details,
            invoice.origin_country_code.clone(),
            "96".to_owned(),
        ));
    }

    let seller_state = state(&invoice.supplier_state_code, "supplier_state_code")?;
    let mut details = json!({
        "Gstin": "URP",
        "LglNm": name,
        "Addr1": required(&invoice.supplier_address1, "supplier_address1", "The supplier address is required for RCMDOM export.")?,
        "Loc": required(&invoice.supplier_city, "supplier_city", "The supplier city is required for RCMDOM export.")?,
        "Pin": pin(&invoice.supplier_pincode, "supplier_pincode")?,
        "Stcd": seller_state,
    });
    if let Some(address2) = invoice
        .supplier_address2
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        details["Addr2"] = json!(address2);
    }
    Ok((details, "IN".to_owned(), seller_state))
}

fn item(
    line: &crate::services::rcm_self_invoice::RcmSelfInvoiceLineDto,
    interstate: bool,
    supply_type: &str,
    origin: &str,
) -> Result<(Value, [i128; 5]), AppError> {
    if line.treatment != "taxable" || line.tax_inclusive {
        return Err(invalid(
            "RCM export currently supports only tax-exclusive taxable lines.",
        ));
    }
    if !matches!(line.hsn_sac_snapshot.len(), 4 | 6 | 8)
        || !line.hsn_sac_snapshot.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(field(
            "hsn_sac_snapshot",
            "Each line needs a 4-, 6- or 8-digit HSN/SAC.",
        ));
    }
    if supply_type == "RCMIMP" && !line.is_service_snapshot {
        return Err(field(
            "item_id",
            "RCMIMP is only for services; a goods line was found.",
        ));
    }
    let line_amounts = amounts([
        &line.taxable_value,
        &line.cgst,
        &line.sgst,
        &line.igst,
        &line.cess,
    ])?;
    let gross = paise(&line.gross)?;
    let discount = paise(&line.discount_amount)?;
    if gross - discount != line_amounts[0]
        || line_amounts.into_iter().sum::<i128>() != paise(&line.line_total)?
        || if interstate {
            line_amounts[1] != 0 || line_amounts[2] != 0
        } else {
            line_amounts[3] != 0 || line_amounts[1] != line_amounts[2]
        }
    {
        return Err(invalid(
            "RCM self-invoice line values do not reconcile to the issued tax treatment.",
        ));
    }
    let mut item = json!({
        "SlNo": line.line_no.to_string(),
        "PrdDesc": line.item_name_snapshot,
        "IsServc": if line.is_service_snapshot { "Y" } else { "N" },
        "HsnCd": line.hsn_sac_snapshot,
        "UnitPrice": number(&line.unit_price)?,
        "TotAmt": number(&line.gross)?,
        "Discount": number(&line.discount_amount)?,
        "AssAmt": number(&line.taxable_value)?,
        "GstRt": rate(line.gst_rate_bps)?,
        "CgstAmt": number(&line.cgst)?,
        "SgstAmt": number(&line.sgst)?,
        "IgstAmt": number(&line.igst)?,
        "CesRt": rate(line.cess_bps)?,
        "CesAmt": number(&line.cess)?,
        "TotItemVal": number(&line.line_total)?,
        "OrgCntry": origin,
    });
    item["Qty"] = number(&line.quantity)?;
    item["Unit"] = json!(line.unit_code_snapshot);
    Ok((item, line_amounts))
}

fn rate(bps: u32) -> Result<Value, AppError> {
    number(&format!("{}.{:02}", bps / 100, bps % 100))
}

fn paise(value: &str) -> Result<i128, AppError> {
    let paise = billing_core::parse_money(value)
        .map_err(|_| invalid("An issued value is not representable in paise."))?;
    if billing_core::money_string(paise) != value {
        return Err(invalid("An issued value is not an exact paise amount."));
    }
    Ok(i128::from(paise))
}

fn amounts(values: [&str; 5]) -> Result<[i128; 5], AppError> {
    let [a, b, c, d, e] = values;
    Ok([paise(a)?, paise(b)?, paise(c)?, paise(d)?, paise(e)?])
}

fn validator() -> Result<&'static jsonschema::Validator, AppError> {
    static VALIDATOR: OnceLock<Option<jsonschema::Validator>> = OnceLock::new();
    VALIDATOR
        .get_or_init(|| {
            let schema = serde_json::from_str(SCHEMA).ok()?;
            jsonschema::draft7::new(&schema).ok()
        })
        .as_ref()
        .ok_or_else(|| AppError::internal("rcm_irp_bulk_schema"))
}
