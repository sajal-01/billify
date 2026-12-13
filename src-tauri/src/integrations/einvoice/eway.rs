// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! NIC manual bulk EWB export for one outward domestic B2B road consignment.

use std::sync::OnceLock;

use billing_core::gstin::validate_gstin;
use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};
use specta::Type;

use crate::services::{AppError, einvoice_snapshot::ExportParties, sales::SalesInvoiceDto};

use super::{invalid, number, portal_date};

const VERSION: &str = "1.1.1026";
const OFFICIAL_SCHEMA: &str = include_str!("schemas/ewb_bulk_official.schema.json");
const UNITS: &str = "BAG BAL BDL BKL BOU BOX BTL BUN CAN CBM CCM CMS CTN DOZ DRM GGK GMS GRS GYD KGS KLR KME LTR MLT MTR MTS NOS OTH PAC PCS PRS QTL ROL SET SQF SQM SQY TBS TGM THD TON TUB UGS UNT YDS";

#[derive(Debug, Clone, Deserialize, Type)]
pub struct RoadTransportInput {
    pub vehicle_number: String,
    pub distance_km: u32,
    pub confirm_standalone: bool,
    pub transporter_name: Option<String>,
    pub transporter_id: Option<String>,
    /// `"road"` | `"rail"` | `"air"` | `"ship"`
    pub transport_mode: Option<String>,
    /// `"regular"` | `"over_dimensional"`
    pub vehicle_type: Option<String>,
    pub transport_doc_no: Option<String>,
    pub transport_doc_date: Option<String>,
}

pub(crate) fn build(
    invoice: &SalesInvoiceDto,
    parties: &ExportParties,
    transport: &RoadTransportInput,
    today: NaiveDate,
) -> Result<Value, AppError> {
    if !transport.confirm_standalone {
        return Err(invalid(
            "Confirm standalone e-way bill routing; invoices requiring an IRN must use the IRP route.",
        ));
    }
    if invoice.status != "issued"
        || invoice.doc_type != "sales_invoice"
        || invoice.document_kind != "tax_invoice"
        || invoice.buyer_type != "registered"
        || invoice.supplier_registration_type != "regular"
        || invoice.is_reverse_charge
        || parties.separate_shipping
        || invoice.place_of_supply_state_code != parties.buyer.state
    {
        return Err(invalid(
            "This export requires an issued domestic B2B tax invoice with the buyer's state as place of supply, no separate shipping address and no reverse charge.",
        ));
    }
    if !(1..=250).contains(&invoice.lines.len()) {
        return Err(invalid("E-way bill export requires 1–250 invoice lines."));
    }
    if invoice
        .lines
        .iter()
        .any(|line| line.is_service_snapshot || line.treatment != "taxable")
    {
        return Err(invalid(
            "Standalone e-way bill export supports taxable goods only, with no service lines.",
        ));
    }

    let seller = &parties.seller;
    let buyer = &parties.buyer;
    let from_state = party_state(&seller.gstin, &seller.state, seller.pin)?;
    let to_state = party_state(&buyer.gstin, &buyer.state, buyer.pin)?;
    if seller.gstin == buyer.gstin
        || invoice.supplier_gstin.as_deref() != Some(seller.gstin.as_str())
        || invoice.party_gstin_snapshot.as_deref() != Some(buyer.gstin.as_str())
        || invoice.supplier_state_code != seller.state
    {
        return Err(invalid(
            "E-way bill GSTINs and states must match the invoice snapshots for two distinct parties.",
        ));
    }
    if [
        &seller.name,
        &seller.address1,
        &seller.city,
        &buyer.name,
        &buyer.address1,
        &buyer.city,
    ]
    .iter()
    .any(|value| value.trim().is_empty())
    {
        return Err(invalid(
            "E-way bill export requires both party names, addresses and cities.",
        ));
    }

    let doc_no = invoice
        .doc_number
        .as_deref()
        .filter(|n| {
            !n.is_empty()
                && n.len() <= 16
                && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"-/.".contains(&b))
        })
        .ok_or_else(|| invalid("E-way bill document number must be 1–16 letters, digits, hyphens, slashes or dots."))?;
    let doc_date = document_date(portal_date(&invoice.doc_date)?, today)?;
    let vehicle = vehicle_number(&transport.vehicle_number)?;
    let trans_mode = match transport.transport_mode.as_deref().unwrap_or("road") {
        "rail" => 2,
        "air" => 3,
        "ship" => 4,
        _ => 1,
    };
    let vehicle_type = if transport.vehicle_type.as_deref() == Some("over_dimensional") {
        "O"
    } else {
        "R"
    };
    let trans_doc_date = transport
        .transport_doc_date
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map(portal_date)
        .transpose()?
        .map(|date| date.format("%d/%m/%Y").to_string());
    let transporter_name = transport
        .transporter_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let transporter_id = transport
        .transporter_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let transport_doc_no = transport
        .transport_doc_no
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    if !(1..=4000).contains(&transport.distance_km) {
        return Err(invalid(
            "Enter a road distance from 1 to 4000 km for the completed e-way bill.",
        ));
    }

    if seller.pin == buyer.pin && transport.distance_km > 100 {
        return Err(invalid(
            "For this supply type, the NIC distance limit within one PIN is 100 km.",
        ));
    }

    let interstate = from_state != to_state;
    let mut items = Vec::with_capacity(invoice.lines.len());
    let mut totals = [0i128; 5];
    for (index, line) in invoice.lines.iter().enumerate() {
        if !matches!(line.hsn_sac_snapshot.len(), 4 | 8)
            || !line.hsn_sac_snapshot.bytes().all(|b| b.is_ascii_digit())
            || !UNITS
                .split_ascii_whitespace()
                .any(|unit| unit == line.unit_code_snapshot)
            || line.item_name_snapshot.trim().is_empty()
        {
            return Err(invalid(
                "Each e-way bill line needs a goods name, a 4- or 8-digit HSN and a NIC unit code.",
            ));
        }
        if fixed(&line.quantity, 3, None, false)? == 0 {
            return Err(invalid("E-way bill quantity must be positive."));
        }
        let amounts = amounts([
            &line.taxable_value,
            &line.cgst,
            &line.sgst,
            &line.igst,
            &line.cess,
        ])?;
        if (interstate && (amounts[1] != 0 || amounts[2] != 0))
            || (!interstate && amounts[3] != 0)
            || (line.cess_bps == 0 && amounts[4] != 0)
        {
            return Err(invalid(
                "The invoice contains tax amounts that do not match the supported e-way bill tax treatment.",
            ));
        }
        for (total, amount) in totals.iter_mut().zip(amounts) {
            *total += amount;
        }
        let (local_rate, igst_rate) = gst_rates(line.gst_rate_bps, interstate)?;
        items.push(json!({
            "itemNo": index + 1,
            "productName": line.item_name_snapshot,
            "hsnCode": line.hsn_sac_snapshot,
            "quantity": number(&line.quantity)?,
            "qtyUnit": line.unit_code_snapshot,
            "taxableAmount": number(&line.taxable_value)?,
            "sgstRate": local_rate,
            "cgstRate": local_rate,
            "igstRate": igst_rate,
            "cessRate": rate(u64::from(line.cess_bps) * 10)?,
            "cessNonAdvol": 0,
        }));
    }

    let header = amounts([
        &invoice.total_taxable,
        &invoice.total_cgst,
        &invoice.total_sgst,
        &invoice.total_igst,
        &invoice.total_cess,
    ])?;
    let round_off = fixed(&invoice.round_off, 2, Some(15), true)?;
    let grand_total = fixed(&invoice.grand_total, 2, Some(15), false)?;
    if totals != header || header.into_iter().sum::<i128>() + round_off != grand_total {
        return Err(invalid(
            "E-way bill values do not reconcile to the invoice totals.",
        ));
    }
    // NIC `totalValue` is the sum of line assessable values (as emitted by the tool),
    // and `OthValue` permits signed adjustments. Preserve the issued invoice's rounding.
    let mut output = json!({
        "version": VERSION,        "billLists": [{
            "userGstin": seller.gstin,
            "supplyType": "O",
            "subSupplyType": 1,
            "subSupplyDesc": "",
            "docType": "INV",
            "docNo": doc_no,
            "docDate": doc_date,
            "transType": 1,
            "fromGstin": seller.gstin,
            "fromTrdName": seller.name,
            "fromAddr1": seller.address1,
            "fromAddr2": seller.address2.as_deref().unwrap_or(""),
            "fromPlace": seller.city,
            "fromPincode": seller.pin,
            "fromStateCode": from_state,
            "actualFromStateCode": from_state,
            "toGstin": buyer.gstin,
            "toTrdName": buyer.name,
            "toAddr1": buyer.address1,
            "toAddr2": buyer.address2.as_deref().unwrap_or(""),
            "toPlace": buyer.city,
            "toPincode": buyer.pin,
            "toStateCode": to_state,
            "actualToStateCode": to_state,
            "totalValue": number(&invoice.total_taxable)?,
            "cgstValue": number(&invoice.total_cgst)?,
            "sgstValue": number(&invoice.total_sgst)?,
            "igstValue": number(&invoice.total_igst)?,
            "cessValue": number(&invoice.total_cess)?,
            "TotNonAdvolVal": 0,
            "OthValue": number(&invoice.round_off)?,
            "totInvValue": number(&invoice.grand_total)?,
            "transMode": trans_mode,
            "transDistance": transport.distance_km,
            "vehicleNo": vehicle,
            "vehicleType": vehicle_type,
            "itemList": items,
        }],
    });
    if let Some(value) = transporter_name {
        output["billLists"][0]["transporterName"] = json!(value);
    }
    if let Some(value) = transporter_id {
        output["billLists"][0]["transporterId"] = json!(value);
    }
    if let Some(value) = transport_doc_no {
        output["billLists"][0]["transDocNo"] = json!(value);
    }
    if let Some(value) = trans_doc_date {
        output["billLists"][0]["transDocDate"] = json!(value);
    }
    if !validator()?.is_valid(&output) {
        return Err(invalid(
            "The e-way bill payload does not meet the NIC bulk schema. Check invoice and party field lengths and formats.",
        ));
    }
    Ok(output)
}

fn party_state(gstin: &str, state: &str, pin: u32) -> Result<u8, AppError> {
    let gstin = validate_gstin(gstin)
        .map_err(|_| invalid("E-way bill requires valid seller and buyer GSTINs."))?;
    let code = state
        .parse::<u8>()
        .ok()
        .filter(|code| (1..=38).contains(code));
    match code {
        Some(code) if gstin.state_code() == state && (100_000..=999_999).contains(&pin) => Ok(code),
        _ => Err(invalid(
            "E-way bill requires a domestic GSTIN state and six-digit PIN for each party.",
        )),
    }
}

fn document_date(date: NaiveDate, today: NaiveDate) -> Result<String, AppError> {
    if !(0..=180).contains(&today.signed_duration_since(date).num_days()) {
        return Err(invalid(
            "E-way bill invoice date must be today or within the previous 180 days.",
        ));
    }
    Ok(date.format("%d/%m/%Y").to_string())
}

fn vehicle_number(input: &str) -> Result<String, AppError> {
    if input.len() > 32 {
        return Err(invalid(
            "Enter a portal-formatted regular Indian vehicle number.",
        ));
    }
    let vehicle = input.trim().to_ascii_uppercase();
    // The six ordinary layouts appear in the production EWB FAQ and the XLSM.
    // Special, foreign and temporary registrations and auto-padding are out of scope.
    const LAYOUTS: [&[u8]; 6] = [
        b"AAADDDD",
        b"AADDDDDD",
        b"AADDDADDDD",
        b"AADDADDDD",
        b"AADDAADDDD",
        b"AADDAAADDDD",
    ];
    if ["DF", "TM", "BP", "NP"]
        .iter()
        .any(|prefix| vehicle.starts_with(*prefix))
        || !LAYOUTS.iter().any(|layout| {
            layout.len() == vehicle.len()
                && layout.iter().zip(vehicle.bytes()).all(|(&kind, b)| {
                    if kind == b'A' {
                        b.is_ascii_uppercase()
                    } else {
                        b.is_ascii_digit()
                    }
                })
        })
    {
        return Err(invalid(
            "Enter a portal-formatted regular Indian vehicle number (for example, KA12KA1234).",
        ));
    }
    Ok(vehicle)
}

// The XLSM limits monetary inputs to 15 whole digits and 2 fractional digits;
// quantity uses the app's three-place scale (also noted in the XLSM). Do not round.
fn fixed(
    value: &str,
    scale: u32,
    max_whole: Option<usize>,
    signed: bool,
) -> Result<i128, AppError> {
    let (negative, value) = value
        .strip_prefix('-')
        .map_or((false, value), |n| (true, n));
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    let bad = || {
        invalid(
            "E-way bill amount or quantity is out of range or has unsupported decimal precision.",
        )
    };
    if (negative && !signed)
        || whole.is_empty()
        || (whole.starts_with('0') && whole.len() > 1)
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || max_whole.is_some_and(|max| whole.len() > max)
        || (value.contains('.') && fraction.is_empty())
        || fraction.len() > scale as usize
        || !fraction.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(bad());
    }
    let whole = whole.parse::<i128>().map_err(|_| bad())?;
    let fraction_value = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<i128>().map_err(|_| bad())?
    };
    let scaled = whole
        .checked_mul(10i128.pow(scale))
        .and_then(|n| n.checked_add(fraction_value * 10i128.pow(scale - fraction.len() as u32)))
        .ok_or_else(bad)?;
    Ok(if negative { -scaled } else { scaled })
}

fn amounts(inputs: [&str; 5]) -> Result<[i128; 5], AppError> {
    let mut amounts = [0; 5];
    for (out, input) in amounts.iter_mut().zip(inputs) {
        *out = fixed(input, 2, Some(15), false)?;
    }
    Ok(amounts)
}

fn gst_rates(bps: u32, interstate: bool) -> Result<(Value, Value), AppError> {
    let bps = u64::from(bps);
    // One basis point is 0.01%; halving for CGST/SGST can require 0.001% precision.
    if interstate {
        Ok((json!(0), rate(bps * 10)?))
    } else {
        Ok((rate(bps * 5)?, json!(0)))
    }
}

fn rate(thousandths: u64) -> Result<Value, AppError> {
    number(&format!("{}.{:03}", thousandths / 1000, thousandths % 1000))
}

fn validator() -> Result<&'static jsonschema::Validator, AppError> {
    static VALIDATOR: OnceLock<Option<jsonschema::Validator>> = OnceLock::new();
    VALIDATOR
        .get_or_init(|| {
            let mut schema: Value = serde_json::from_str(OFFICIAL_SCHEMA).ok()?;
            schema["required"] = json!(["version", "billLists"]);
            schema["properties"]["version"]["enum"] = json!([VERSION]);
            let bill = &mut schema["properties"]["billLists"]["items"];
            let props = &mut bill["properties"];
            // Use the XLSM's numeric codes. The worksheet erroneously lists string codes.
            props["transType"]["enum"] = json!([1, 2, 3, 4]);
            // The worksheet date regex stops at 2029. The XLSM accepts a four-digit year;
            // the builder separately checks the calendar date and rolling 180-day window.
            props["docDate"]["pattern"] =
                json!(r"^(0[1-9]|[12][0-9]|3[01])/(0[1-9]|1[0-2])/[0-9]{4}$");
            // A single-entry tuple in Draft-04 checks only the first product, not all of them.
            let items = &mut props["itemList"]["items"];
            *items = items.get(0)?.clone();
            jsonschema::draft4::options().build(&schema).ok()
        })
        .as_ref()
        .ok_or_else(|| invalid("The bundled NIC e-way bill schema could not be loaded."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_portal_formatted_ordinary_vehicle_numbers() {
        for valid in [
            "DEF0234",
            "UP010345",
            "UP156P3459",
            "AP05P0029",
            "TN10DE0045",
            "KE03PEW1265",
        ] {
            assert_eq!(vehicle_number(valid).unwrap(), valid);
        }
        assert_eq!(vehicle_number(" ka12ka1234 ").unwrap(), "KA12KA1234");
        for invalid in [
            "",
            "DL1A123",
            "KA 12 KA 1234",
            "KA12KA1234X",
            "TMKA01000002",
            "DF02K123",
            "22BH1234AA",
        ] {
            assert!(vehicle_number(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn enforces_precision_without_rounding() {
        assert_eq!(
            fixed("999999999999999.99", 2, Some(15), false).unwrap(),
            99_999_999_999_999_999
        );
        assert_eq!(fixed("1.001", 3, None, false).unwrap(), 1001);
        assert_eq!(fixed("-0.50", 2, Some(15), true).unwrap(), -50);
        for value in ["1000000000000000", "5.001", "1e2", "01", "1.", "-0.01"] {
            assert!(fixed(value, 2, Some(15), false).is_err(), "{value}");
        }
        let (local, igst) = gst_rates(25, false).unwrap();
        assert_eq!(local.to_string(), "0.125");
        assert_eq!(igst, 0);
    }

    #[test]
    fn document_age_is_inclusive_and_has_no_future_dates() {
        let today = NaiveDate::from_ymd_opt(2031, 1, 1).unwrap();
        let days_ago = |days| today - chrono::Duration::days(days);
        assert!(document_date(days_ago(180), today).is_ok());
        assert!(document_date(days_ago(181), today).is_err());
        assert!(document_date(days_ago(-1), today).is_err());
        assert_eq!(document_date(today, today).unwrap(), "01/01/2031");
    }

    #[test]
    fn checks_numeric_transaction_code_and_every_product() {
        let v = validator().unwrap();
        let path = "/billLists/0/itemList";
        let mut request = json!({"version": VERSION, "billLists": [{
            "supplyType": "O", "subSupplyType": 1, "docType": "INV", "docNo": "1", "docDate": "01/01/2031", "transType": 1,
            "fromGstin": "29AAACG0569P1Z3", "fromPincode": 560090, "fromStateCode": 29, "actualFromStateCode": 29,
            "toGstin": "37BZNPM9430M1KL", "toPincode": 522101, "toStateCode": 37, "actualToStateCode": 37,
            "transDistance": 567, "totInvValue": 590.00,
            "itemList": [{"hsnCode":"1001", "taxableAmount":100.07}, {"hsnCode":"1001", "taxableAmount":399.93}]
        }]});
        let bill = &mut request["billLists"][0];
        bill["totInvValue"] = number("999999999999999.99").unwrap();
        assert_eq!(bill["totInvValue"].to_string(), "999999999999999.99");
        assert!(v.is_valid(&request));
        request["billLists"][0]["transType"] = json!("1");
        assert!(!v.is_valid(&request));
        request["billLists"][0]["transType"] = json!(1);
        request.pointer_mut(path).unwrap()[1] = json!({"hsnCode":"1001"});
        assert!(!v.is_valid(&request));
    }
}
