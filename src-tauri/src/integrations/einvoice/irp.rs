// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use std::sync::OnceLock;

use billing_core::gstin::validate_gstin;
use chrono::NaiveDate;
use serde_json::{Value, json};

use crate::services::{
    AppError,
    einvoice_snapshot::{ExportParties, ExportParty},
    sales::{SalesInvoiceDto, SalesInvoiceLineDto},
};

use super::{invalid, number, portal_date};

const SCHEMA: &str = include_str!("schemas/nic-irp1-bulk-v1.1.schema.json");

pub(crate) fn build(
    invoice: &SalesInvoiceDto,
    parties: &ExportParties,
    today: NaiveDate,
) -> Result<Value, AppError> {
    if today >= NaiveDate::from_ymd_opt(2027, 1, 1).expect("valid scheme transition date") {
        return Err(invalid(
            "IRP v1.1 export is unavailable after 31 December 2026. Use the current portal utility.",
        ));
    }
    let date = portal_date(&invoice.doc_date)?;
    if date > today {
        return Err(invalid(
            "Future-dated invoices cannot be exported to the IRP.",
        ));
    }
    let seller = &parties.seller;
    let buyer = &parties.buyer;
    if invoice.status != "issued"
        || invoice.doc_type != "sales_invoice"
        || invoice.document_kind != "tax_invoice"
        || invoice.buyer_type != "registered"
        || invoice.supplier_registration_type != "regular"
        || parties.separate_shipping
        || invoice.place_of_supply_state_code != buyer.state
        || invoice.supplier_state_code != seller.state
        || invoice.supplier_gstin.as_deref() != Some(seller.gstin.as_str())
        || invoice.party_gstin_snapshot.as_deref() != Some(buyer.gstin.as_str())
        || seller.gstin == buyer.gstin
    {
        return Err(invalid(
            "IRP export requires an issued regular domestic B2B tax invoice with matching place of supply and no separate shipping address.",
        ));
    }
    let doc_no = invoice
        .doc_number
        .as_deref()
        .ok_or_else(|| invalid("The issued invoice has no document number."))?;
    if !(1..=1000).contains(&invoice.lines.len()) {
        return Err(invalid("IRP bulk export requires 1–1000 invoice lines."));
    }
    let seller_details = party(seller)?;
    let mut buyer_details = party(buyer)?;
    buyer_details["Pos"] = json!(invoice.place_of_supply_state_code);

    let mut items = Vec::with_capacity(invoice.lines.len());
    let mut line_totals = [0i128; 5];
    for line in &invoice.lines {
        let (item, amounts) = item(line, seller.state != buyer.state)?;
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
            "Negative round-off is not verified for NIC IRP bulk upload. Use the portal utility for this invoice.",
        ));
    }
    if totals != line_totals
        || totals.into_iter().sum::<i128>() + round_off != paise(&invoice.grand_total)?
    {
        return Err(invalid(
            "IRP line values do not reconcile to the issued invoice totals.",
        ));
    }

    let payload = json!([{
        "Version": "1.1",
        "TranDtls": { "TaxSch": "GST", "SupTyp": "B2B", "RegRev": if invoice.is_reverse_charge { "Y" } else { "N" } },
        "DocDtls": { "Typ": "INV", "No": doc_no, "Dt": date.format("%d/%m/%Y").to_string() },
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
        return Err(invalid(
            "Invoice fields do not meet the NIC IRP bulk schema. Check the number, party details, and line values.",
        ));
    }
    Ok(payload)
}

fn party(party: &ExportParty) -> Result<Value, AppError> {
    let id =
        validate_gstin(&party.gstin).map_err(|_| invalid("Both parties need valid GSTINs."))?;
    if id.state_code() != party.state {
        return Err(invalid("Party state does not match its GSTIN."));
    }
    let mut details = json!({
        "Gstin": party.gstin, "LglNm": party.name, "Addr1": party.address1,
        "Loc": party.city, "Pin": party.pin, "Stcd": party.state,
    });
    if let Some(address2) = &party.address2 {
        details["Addr2"] = json!(address2);
    }
    Ok(details)
}

fn item(line: &SalesInvoiceLineDto, interstate: bool) -> Result<(Value, [i128; 5]), AppError> {
    if line.treatment != "taxable" || line.tax_inclusive {
        return Err(invalid(
            "IRP export currently supports only tax-exclusive taxable lines.",
        ));
    }
    if !matches!(line.hsn_sac_snapshot.len(), 6 | 8)
        || !line.hsn_sac_snapshot.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(invalid(
            "IRP export requires a 6- or 8-digit HSN/SAC on each line.",
        ));
    }
    let amounts = amounts([
        &line.taxable_value,
        &line.cgst,
        &line.sgst,
        &line.igst,
        &line.cess,
    ])?;
    let gross = paise(&line.gross)?;
    let discount = paise(&line.discount_amount)?;
    if gross - discount != amounts[0]
        || amounts.into_iter().sum::<i128>() != paise(&line.line_total)?
        || if interstate {
            amounts[1] != 0 || amounts[2] != 0
        } else {
            amounts[3] != 0 || amounts[1] != amounts[2]
        }
    {
        return Err(invalid(
            "IRP line values do not reconcile to the issued tax treatment.",
        ));
    }
    let mut item = json!({
        "SlNo": line.line_no.to_string(), "PrdDesc": line.item_name_snapshot,
        "IsServc": if line.is_service_snapshot { "Y" } else { "N" }, "HsnCd": line.hsn_sac_snapshot,
        "UnitPrice": number(&line.unit_price)?, "TotAmt": number(&line.gross)?,
        "Discount": number(&line.discount_amount)?, "AssAmt": number(&line.taxable_value)?,
        "GstRt": rate(line.gst_rate_bps)?, "CgstAmt": number(&line.cgst)?, "SgstAmt": number(&line.sgst)?,
        "IgstAmt": number(&line.igst)?, "CesRt": rate(line.cess_bps)?, "CesAmt": number(&line.cess)?,
        "TotItemVal": number(&line.line_total)?,
    });
    // Keep quantity with unit price for services too, so the gross can be reconciled.
    item["Qty"] = number(&line.quantity)?;
    item["Unit"] = json!(line.unit_code_snapshot);
    Ok((item, amounts))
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
        .ok_or_else(|| AppError::internal("irp_bulk_schema"))
}
