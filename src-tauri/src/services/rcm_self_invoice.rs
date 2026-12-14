// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Recipient-generated self-invoices for reverse-charge vendor bills.
//!
//! A self-invoice is an immutable compliance snapshot. It has its own number
//! series and deliberately never calls the stock, journal or ITC posting paths:
//! the posted vendor bill remains the only accounting document.

use billing_core::money_string;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};

#[derive(Debug, Clone, Deserialize, Type)]
pub struct GenerateRcmSelfInvoiceInput {
    pub purchase_bill_id: String,
    /// `"RCMDOM"` (domestic reverse charge) or `"RCMIMP"` (import of service).
    pub supply_type: String,
    /// Two-letter ISO country of origin. Required for RCMIMP and must not be IN.
    pub origin_country_code: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct RcmSelfInvoiceExportInput {
    pub self_invoice_id: String,
    pub business_id: String,
    pub financial_year_id: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct RcmSelfInvoiceLineDto {
    pub id: String,
    pub line_no: u32,
    pub item_id: String,
    pub item_name_snapshot: String,
    pub item_sku_snapshot: Option<String>,
    pub hsn_sac_snapshot: String,
    pub unit_code_snapshot: String,
    pub is_service_snapshot: bool,
    pub quantity: String,
    pub unit_price: String,
    pub discount_amount: String,
    pub gross: String,
    pub taxable_value: String,
    pub gst_rate_bps: u32,
    pub cess_bps: u32,
    pub tax_inclusive: bool,
    pub treatment: String,
    pub cgst: String,
    pub sgst: String,
    pub igst: String,
    pub cess: String,
    pub total_tax: String,
    pub line_total: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct RcmSelfInvoiceDto {
    pub id: String,
    pub doc_number: String,
    pub doc_date: String,
    pub financial_year_id: String,
    pub business_id: String,
    pub source_purchase_bill_id: String,
    pub source_purchase_bill_number: Option<String>,
    pub source_vendor_invoice_no: String,
    pub source_vendor_invoice_date: String,
    pub supply_type: String,
    pub origin_country_code: String,
    pub supplier_id: String,
    pub supplier_name: String,
    pub supplier_gstin: Option<String>,
    pub supplier_registration_type: String,
    pub supplier_address1: Option<String>,
    pub supplier_address2: Option<String>,
    pub supplier_city: Option<String>,
    pub supplier_state_code: Option<String>,
    pub supplier_pincode: Option<String>,
    pub recipient_name: String,
    pub recipient_gstin: String,
    pub recipient_address1: Option<String>,
    pub recipient_address2: Option<String>,
    pub recipient_city: Option<String>,
    pub recipient_state_code: String,
    pub recipient_pincode: Option<String>,
    pub place_of_supply_state_code: String,
    pub total_gross: String,
    pub total_discount: String,
    pub total_taxable: String,
    pub total_cgst: String,
    pub total_sgst: String,
    pub total_igst: String,
    pub total_cess: String,
    pub total_tax: String,
    pub round_off: String,
    pub grand_total: String,
    pub amount_in_words: String,
    pub status: String,
    pub created_at: String,
    pub lines: Vec<RcmSelfInvoiceLineDto>,
}

struct SourceBill {
    doc_number: Option<String>,
    doc_type: String,
    status: String,
    bill_date: String,
    financial_year_id: String,
    business_id: String,
    vendor_id: String,
    supplier_registration_type: String,
    vendor_name: String,
    vendor_gstin: Option<String>,
    vendor_state_code: Option<String>,
    place_of_supply_state_code: String,
    vendor_invoice_no: String,
    vendor_invoice_date: String,
    is_reverse_charge: bool,
    total_gross_paise: i64,
    total_discount_paise: i64,
    total_taxable_paise: i64,
    total_cgst_paise: i64,
    total_sgst_paise: i64,
    total_igst_paise: i64,
    total_cess_paise: i64,
    total_tax_paise: i64,
    round_off_paise: i64,
    grand_total_paise: i64,
}

struct SourceLine {
    item_id: String,
    item_name: String,
    item_sku: Option<String>,
    hsn_sac: String,
    unit_code: String,
    is_service: bool,
    quantity: String,
    unit_price_paise: i64,
    discount_paise: i64,
    gross_paise: i64,
    taxable_value_paise: i64,
    gst_rate_bps: i64,
    cess_bps: i64,
    tax_inclusive: bool,
    treatment: String,
    cgst_paise: i64,
    sgst_paise: i64,
    igst_paise: i64,
    cess_paise: i64,
    total_tax_paise: i64,
    line_total_paise: i64,
}

struct SupplierAddress {
    address1: Option<String>,
    address2: Option<String>,
    city: Option<String>,
    state_code: Option<String>,
    pincode: Option<String>,
}

struct RecipientSnapshot {
    name: String,
    gstin: String,
    address1: Option<String>,
    address2: Option<String>,
    city: Option<String>,
    state_code: String,
    pincode: Option<String>,
}

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(field.to_owned(), message.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: "The self-invoice could not be generated.".into(),
        fields: Some(fields),
    }
}

fn load_device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

fn load_source_bill(conn: &Connection, id: &str) -> Result<SourceBill, AppError> {
    conn.query_row(
        "SELECT doc_number, doc_type, status, bill_date, financial_year_id, business_id,
                vendor_id, supplier_registration_type, vendor_name_snapshot, vendor_gstin_snapshot,
                vendor_state_code_snapshot, place_of_supply_state_code,
                vendor_invoice_no, vendor_invoice_date, is_reverse_charge,
                total_gross_paise, total_discount_paise, total_taxable_paise,
                total_cgst_paise, total_sgst_paise, total_igst_paise, total_cess_paise,
                total_tax_paise, round_off_paise, grand_total_paise
         FROM purchase_bills WHERE id = ?1",
        [id],
        |r| {
            Ok(SourceBill {
                doc_number: r.get(0)?,
                doc_type: r.get(1)?,
                status: r.get(2)?,
                bill_date: r.get(3)?,
                financial_year_id: r.get(4)?,
                business_id: r.get(5)?,
                vendor_id: r.get(6)?,
                supplier_registration_type: r.get(7)?,
                vendor_name: r.get(8)?,
                vendor_gstin: r.get(9)?,
                vendor_state_code: r.get(10)?,
                place_of_supply_state_code: r.get(11)?,
                vendor_invoice_no: r.get(12)?,
                vendor_invoice_date: r.get(13)?,
                is_reverse_charge: r.get::<_, i64>(14)? != 0,
                total_gross_paise: r.get(15)?,
                total_discount_paise: r.get(16)?,
                total_taxable_paise: r.get(17)?,
                total_cgst_paise: r.get(18)?,
                total_sgst_paise: r.get(19)?,
                total_igst_paise: r.get(20)?,
                total_cess_paise: r.get(21)?,
                total_tax_paise: r.get(22)?,
                round_off_paise: r.get(23)?,
                grand_total_paise: r.get(24)?,
            })
        },
    )
    .optional()
    .map_err(|_| AppError::internal("rcm_source_bill"))?
    .ok_or_else(|| field_err("purchase_bill_id", "Vendor bill not found."))
}

fn load_lines(conn: &Connection, bill_id: &str) -> Result<Vec<SourceLine>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT item_id, item_name_snapshot, item_sku_snapshot, hsn_sac_snapshot,
                    unit_code_snapshot, is_service_snapshot, quantity_str, unit_price_paise,
                    discount_paise, gross_paise, taxable_value_paise, gst_rate_bps, cess_bps,
                    tax_inclusive, treatment, cgst_paise, sgst_paise, igst_paise, cess_paise,
                    total_tax_paise, line_total_paise
             FROM purchase_bill_lines WHERE bill_id = ?1 ORDER BY line_no",
        )
        .map_err(|_| AppError::internal("rcm_source_lines"))?;
    let rows = stmt
        .query_map([bill_id], |r| {
            Ok(SourceLine {
                item_id: r.get(0)?,
                item_name: r.get(1)?,
                item_sku: r.get(2)?,
                hsn_sac: r.get(3)?,
                unit_code: r.get(4)?,
                is_service: r.get::<_, i64>(5)? != 0,
                quantity: r.get(6)?,
                unit_price_paise: r.get(7)?,
                discount_paise: r.get(8)?,
                gross_paise: r.get(9)?,
                taxable_value_paise: r.get(10)?,
                gst_rate_bps: r.get(11)?,
                cess_bps: r.get(12)?,
                tax_inclusive: r.get::<_, i64>(13)? != 0,
                treatment: r.get(14)?,
                cgst_paise: r.get(15)?,
                sgst_paise: r.get(16)?,
                igst_paise: r.get(17)?,
                cess_paise: r.get(18)?,
                total_tax_paise: r.get(19)?,
                line_total_paise: r.get(20)?,
            })
        })
        .map_err(|_| AppError::internal("rcm_source_lines"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("rcm_source_lines"))
}

fn load_supplier_address(conn: &Connection, vendor_id: &str) -> Result<SupplierAddress, AppError> {
    conn.query_row(
        "SELECT billing_address_line1, billing_address_line2, billing_city,
                billing_state_code, billing_pincode
         FROM parties WHERE id = ?1",
        [vendor_id],
        |r| {
            Ok(SupplierAddress {
                address1: r.get(0)?,
                address2: r.get(1)?,
                city: r.get(2)?,
                state_code: r.get(3)?,
                pincode: r.get(4)?,
            })
        },
    )
    .map_err(|_| AppError::internal("rcm_supplier_address"))
}

fn load_recipient(conn: &Connection, business_id: &str) -> Result<RecipientSnapshot, AppError> {
    let recipient = conn
        .query_row(
            "SELECT legal_name, gstin, address_line1, address_line2, city, state_code, pincode
             FROM business_profile WHERE id = ?1 AND is_active = 1",
            [business_id],
            |r| {
                Ok(RecipientSnapshot {
                    name: r.get(0)?,
                    gstin: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    address1: r.get(2)?,
                    address2: r.get(3)?,
                    city: r.get(4)?,
                    state_code: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                    pincode: r.get(6)?,
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("rcm_recipient"))?
        .ok_or_else(|| field_err("business_id", "Active business profile not found."))?;
    if recipient.gstin.len() != 15 {
        return Err(field_err(
            "business_id",
            "The business needs a valid GSTIN before it can issue an RCM self-invoice.",
        ));
    }
    if recipient.state_code.len() != 2 {
        return Err(field_err(
            "business_id",
            "The business needs a state before it can issue an RCM self-invoice.",
        ));
    }
    Ok(recipient)
}

fn normalize_origin_country(
    requested: Option<&str>,
    supply_type: &str,
) -> Result<String, AppError> {
    if supply_type == "RCMDOM" {
        return Ok("IN".to_owned());
    }
    let country = requested
        .map(|value| value.trim().to_ascii_uppercase())
        .filter(|value| value.len() == 2 && value.bytes().all(|b| b.is_ascii_alphabetic()))
        .ok_or_else(|| {
            field_err(
                "origin_country_code",
                "Import of service needs a two-letter origin country code.",
            )
        })?;
    if country == "IN" {
        return Err(field_err(
            "origin_country_code",
            "Import of service origin country must be outside India.",
        ));
    }
    Ok(country)
}

fn validate_source(
    bill: &SourceBill,
    lines: &[SourceLine],
    supply_type: &str,
    recipient: &RecipientSnapshot,
) -> Result<(), AppError> {
    if bill.doc_type != "purchase_bill" {
        return Err(field_err(
            "purchase_bill_id",
            "An RCM self-invoice can only be raised from a purchase bill.",
        ));
    }
    if bill.status != "posted" {
        return Err(field_err(
            "purchase_bill_id",
            "Post the vendor bill before generating its self-invoice.",
        ));
    }
    if !bill.is_reverse_charge {
        return Err(field_err(
            "purchase_bill_id",
            "The vendor bill is not marked as a reverse-charge purchase.",
        ));
    }
    if bill.supplier_registration_type != "unregistered" || bill.vendor_gstin.is_some() {
        return Err(field_err(
            "purchase_bill_id",
            "A self-invoice needs an unregistered (URP) supplier. The supplier already has a GSTIN.",
        ));
    }
    if lines.is_empty() {
        return Err(field_err(
            "purchase_bill_id",
            "The vendor bill has no lines to copy.",
        ));
    }
    if !matches!(supply_type, "RCMDOM" | "RCMIMP") {
        return Err(field_err(
            "supply_type",
            "Supply type must be RCMDOM or RCMIMP.",
        ));
    }

    let sum = |pick: fn(&SourceLine) -> i64| lines.iter().map(pick).sum::<i64>();
    if sum(|l| l.cgst_paise) != bill.total_cgst_paise
        || sum(|l| l.sgst_paise) != bill.total_sgst_paise
        || sum(|l| l.igst_paise) != bill.total_igst_paise
        || sum(|l| l.cess_paise) != bill.total_cess_paise
        || sum(|l| l.taxable_value_paise) != bill.total_taxable_paise
    {
        return Err(AppError {
            code: "DATA_INTEGRITY".into(),
            message: "The posted vendor bill lines do not reconcile to its totals.".into(),
            fields: None,
        });
    }

    let pos = &bill.place_of_supply_state_code;
    match supply_type {
        "RCMIMP" => {
            if lines.iter().any(|l| !l.is_service) {
                return Err(field_err(
                    "supply_type",
                    "RCMIMP is only for import of services; the vendor bill has goods.",
                ));
            }
            if bill.total_igst_paise <= 0
                || bill.total_cgst_paise != 0
                || bill.total_sgst_paise != 0
            {
                return Err(field_err(
                    "supply_type",
                    "Import of service must be recorded as an inter-state IGST purchase.",
                ));
            }
            if pos != &recipient.state_code {
                return Err(field_err(
                    "purchase_bill_id",
                    "Import of service must place the supply in the recipient's state.",
                ));
            }
        }
        "RCMDOM" => {
            let supplier_state = bill
                .vendor_state_code
                .as_deref()
                .ok_or_else(|| field_err("purchase_bill_id", "The supplier state is missing."))?;
            if supplier_state == pos {
                if bill.total_cgst_paise <= 0
                    || bill.total_cgst_paise != bill.total_sgst_paise
                    || bill.total_igst_paise != 0
                {
                    return Err(field_err(
                        "purchase_bill_id",
                        "Intra-state RCM must carry equal CGST and SGST and no IGST.",
                    ));
                }
            } else if bill.total_igst_paise <= 0
                || bill.total_cgst_paise != 0
                || bill.total_sgst_paise != 0
            {
                return Err(field_err(
                    "purchase_bill_id",
                    "Inter-state RCM must carry IGST and no CGST or SGST.",
                ));
            }
        }
        _ => unreachable!("supply type validated above"),
    }
    Ok(())
}

pub fn generate(
    db: &Database,
    input: GenerateRcmSelfInvoiceInput,
) -> Result<RcmSelfInvoiceDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("rcm_generate_tx"))?;

    let existing: Option<String> = tx
        .query_row(
            "SELECT id FROM rcm_self_invoices WHERE source_purchase_bill_id = ?1",
            [&input.purchase_bill_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("rcm_duplicate_check"))?;
    if existing.is_some() {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "An RCM self-invoice already exists for this vendor bill.".into(),
            fields: None,
        });
    }

    let bill = load_source_bill(&tx, &input.purchase_bill_id)?;
    let lines = load_lines(&tx, &input.purchase_bill_id)?;
    let supplier = load_supplier_address(&tx, &bill.vendor_id)?;
    let recipient = load_recipient(&tx, &bill.business_id)?;
    validate_source(&bill, &lines, &input.supply_type, &recipient)?;
    let origin_country_code =
        normalize_origin_country(input.origin_country_code.as_deref(), &input.supply_type)?;

    let (series_id, prefix, next_number): (String, String, i64) = tx
        .query_row(
            "SELECT id, prefix, next_number FROM document_series
             WHERE doc_type = 'rcm_self_invoice' AND financial_year_id = ?1
             ORDER BY created_at LIMIT 1",
            [&bill.financial_year_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("rcm_series"))?
        .ok_or_else(|| {
            field_err(
                "financial_year_id",
                "No RCM self-invoice number series exists for this financial year.",
            )
        })?;

    let doc_number = format!("{prefix}-{next_number:04}");
    let dev_id = load_device_id(&tx)?;
    let now = chrono::Utc::now().to_rfc3339();
    let self_invoice_id = uuid::Uuid::now_v7().to_string();

    tx.execute(
        "INSERT INTO rcm_self_invoices (
            id, series_id, doc_number, doc_date, financial_year_id, business_id,
            source_purchase_bill_id, source_vendor_invoice_no, source_vendor_invoice_date,
            supply_type, origin_country_code, supplier_id, supplier_name, supplier_gstin,
            supplier_registration_type, supplier_address1, supplier_address2,
            supplier_city, supplier_state_code, supplier_pincode,
            recipient_name, recipient_gstin, recipient_address1, recipient_address2,
            recipient_city, recipient_state_code, recipient_pincode,
            place_of_supply_state_code, total_gross_paise, total_discount_paise,
            total_taxable_paise, total_cgst_paise, total_sgst_paise, total_igst_paise,
            total_cess_paise, total_tax_paise, round_off_paise, grand_total_paise,
            status, device_id, created_at, updated_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
            ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30,
            ?31, ?32, ?33, ?34, ?35, ?36, ?37, ?38, 'building', ?39, ?40, ?40
         )",
        params![
            self_invoice_id,
            series_id,
            doc_number,
            bill.bill_date,
            bill.financial_year_id,
            bill.business_id,
            input.purchase_bill_id,
            bill.vendor_invoice_no,
            bill.vendor_invoice_date,
            input.supply_type,
            origin_country_code,
            bill.vendor_id,
            bill.vendor_name,
            bill.vendor_gstin,
            bill.supplier_registration_type,
            supplier.address1,
            supplier.address2,
            supplier.city,
            supplier.state_code,
            supplier.pincode,
            recipient.name,
            recipient.gstin,
            recipient.address1,
            recipient.address2,
            recipient.city,
            recipient.state_code,
            recipient.pincode,
            bill.place_of_supply_state_code,
            bill.total_gross_paise,
            bill.total_discount_paise,
            bill.total_taxable_paise,
            bill.total_cgst_paise,
            bill.total_sgst_paise,
            bill.total_igst_paise,
            bill.total_cess_paise,
            bill.total_tax_paise,
            bill.round_off_paise,
            bill.grand_total_paise,
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("rcm_insert_header"))?;

    for (index, line) in lines.iter().enumerate() {
        tx.execute(
            "INSERT INTO rcm_self_invoice_lines (
                id, self_invoice_id, line_no, item_id, item_name_snapshot, item_sku_snapshot,
                hsn_sac_snapshot, unit_code_snapshot, is_service_snapshot, quantity_str,
                unit_price_paise, discount_paise, gross_paise, taxable_value_paise,
                gst_rate_bps, cess_bps, tax_inclusive, treatment, cgst_paise, sgst_paise,
                igst_paise, cess_paise, total_tax_paise, line_total_paise,
                device_id, created_at, updated_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?26
             )",
            params![
                uuid::Uuid::now_v7().to_string(),
                self_invoice_id,
                i64::try_from(index + 1).unwrap_or(i64::MAX),
                line.item_id,
                line.item_name,
                line.item_sku,
                line.hsn_sac,
                line.unit_code,
                if line.is_service { 1_i64 } else { 0_i64 },
                line.quantity,
                line.unit_price_paise,
                line.discount_paise,
                line.gross_paise,
                line.taxable_value_paise,
                line.gst_rate_bps,
                line.cess_bps,
                if line.tax_inclusive { 1_i64 } else { 0_i64 },
                line.treatment,
                line.cgst_paise,
                line.sgst_paise,
                line.igst_paise,
                line.cess_paise,
                line.total_tax_paise,
                line.line_total_paise,
                dev_id,
                now,
            ],
        )
        .map_err(|_| AppError::internal("rcm_insert_line"))?;
    }

    tx.execute(
        "UPDATE document_series SET next_number = next_number + 1, updated_at = ?1 WHERE id = ?2",
        params![now, series_id],
    )
    .map_err(|_| AppError::internal("rcm_bump_series"))?;

    tx.execute(
        "UPDATE rcm_self_invoices SET status = 'issued', updated_at = ?1 WHERE id = ?2",
        params![now, self_invoice_id],
    )
    .map_err(|_| AppError::internal("rcm_issue"))?;

    let after = serde_json::json!({
        "doc_number": doc_number,
        "source_purchase_bill_id": input.purchase_bill_id,
        "source_purchase_bill_number": bill.doc_number,
        "supply_type": input.supply_type,
    })
    .to_string();
    record_audit(
        &tx,
        "rcm_self_invoices",
        &self_invoice_id,
        "create",
        Some(&dev_id),
        None,
        Some(&after),
        &dev_id,
    )
    .map_err(|_| AppError::internal("rcm_audit"))?;

    tx.commit()
        .map_err(|_| AppError::internal("commit_rcm_generate"))?;
    query_by_id(&conn, &self_invoice_id)?.ok_or_else(|| AppError::internal("rcm_reload"))
}

fn line_count(conn: &Connection, id: &str) -> Result<usize, AppError> {
    conn.query_row(
        "SELECT COUNT(*) FROM rcm_self_invoice_lines WHERE self_invoice_id = ?1",
        [id],
        |r| r.get::<_, i64>(0),
    )
    .map(|n| usize::try_from(n).unwrap_or(0))
    .map_err(|_| AppError::internal("rcm_line_count"))
}

pub fn query_by_id(conn: &Connection, id: &str) -> Result<Option<RcmSelfInvoiceDto>, AppError> {
    let header = conn
        .query_row(
            "SELECT r.id, r.doc_number, r.doc_date, r.financial_year_id, r.business_id,
                    r.source_purchase_bill_id, p.doc_number, r.source_vendor_invoice_no,
                    r.source_vendor_invoice_date, r.supply_type, r.origin_country_code,
                    r.supplier_id, r.supplier_name,
                    r.supplier_gstin, r.supplier_registration_type, r.supplier_address1,
                    r.supplier_address2, r.supplier_city, r.supplier_state_code,
                    r.supplier_pincode, r.recipient_name, r.recipient_gstin,
                    r.recipient_address1, r.recipient_address2, r.recipient_city,
                    r.recipient_state_code, r.recipient_pincode,
                    r.place_of_supply_state_code, r.total_gross_paise,
                    r.total_discount_paise, r.total_taxable_paise, r.total_cgst_paise,
                    r.total_sgst_paise, r.total_igst_paise, r.total_cess_paise,
                    r.total_tax_paise, r.round_off_paise, r.grand_total_paise,
                    r.status, r.created_at
             FROM rcm_self_invoices r
             LEFT JOIN purchase_bills p ON p.id = r.source_purchase_bill_id
             WHERE r.id = ?1",
            [id],
            |r| {
                Ok(RcmSelfInvoiceDto {
                    id: r.get(0)?,
                    doc_number: r.get(1)?,
                    doc_date: r.get(2)?,
                    financial_year_id: r.get(3)?,
                    business_id: r.get(4)?,
                    source_purchase_bill_id: r.get(5)?,
                    source_purchase_bill_number: r.get(6)?,
                    source_vendor_invoice_no: r.get(7)?,
                    source_vendor_invoice_date: r.get(8)?,
                    supply_type: r.get(9)?,
                    origin_country_code: r.get(10)?,
                    supplier_id: r.get(11)?,
                    supplier_name: r.get(12)?,
                    supplier_gstin: r.get(13)?,
                    supplier_registration_type: r.get(14)?,
                    supplier_address1: r.get(15)?,
                    supplier_address2: r.get(16)?,
                    supplier_city: r.get(17)?,
                    supplier_state_code: r.get(18)?,
                    supplier_pincode: r.get(19)?,
                    recipient_name: r.get(20)?,
                    recipient_gstin: r.get(21)?,
                    recipient_address1: r.get(22)?,
                    recipient_address2: r.get(23)?,
                    recipient_city: r.get(24)?,
                    recipient_state_code: r.get(25)?,
                    recipient_pincode: r.get(26)?,
                    place_of_supply_state_code: r.get(27)?,
                    total_gross: money_string(r.get(28)?),
                    total_discount: money_string(r.get(29)?),
                    total_taxable: money_string(r.get(30)?),
                    total_cgst: money_string(r.get(31)?),
                    total_sgst: money_string(r.get(32)?),
                    total_igst: money_string(r.get(33)?),
                    total_cess: money_string(r.get(34)?),
                    total_tax: money_string(r.get(35)?),
                    round_off: money_string(r.get(36)?),
                    grand_total: money_string(r.get(37)?),
                    amount_in_words: billing_core::amount_in_words_inr(r.get(37)?),
                    status: r.get(38)?,
                    created_at: r.get(39)?,
                    lines: Vec::new(),
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("rcm_query_header"))?;

    let Some(mut header) = header else {
        return Ok(None);
    };

    let expected = line_count(conn, id)?;
    let mut stmt = conn
        .prepare(
            "SELECT id, line_no, item_id, item_name_snapshot, item_sku_snapshot,
                    hsn_sac_snapshot, unit_code_snapshot, is_service_snapshot, quantity_str,
                    unit_price_paise, discount_paise, gross_paise, taxable_value_paise,
                    gst_rate_bps, cess_bps, tax_inclusive, treatment, cgst_paise, sgst_paise,
                    igst_paise, cess_paise, total_tax_paise, line_total_paise
             FROM rcm_self_invoice_lines WHERE self_invoice_id = ?1 ORDER BY line_no",
        )
        .map_err(|_| AppError::internal("rcm_query_lines"))?;
    let rows = stmt
        .query_map([id], |r| {
            Ok(RcmSelfInvoiceLineDto {
                id: r.get(0)?,
                line_no: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                item_id: r.get(2)?,
                item_name_snapshot: r.get(3)?,
                item_sku_snapshot: r.get(4)?,
                hsn_sac_snapshot: r.get(5)?,
                unit_code_snapshot: r.get(6)?,
                is_service_snapshot: r.get::<_, i64>(7)? != 0,
                quantity: r.get(8)?,
                unit_price: money_string(r.get(9)?),
                discount_amount: money_string(r.get(10)?),
                gross: money_string(r.get(11)?),
                taxable_value: money_string(r.get(12)?),
                gst_rate_bps: u32::try_from(r.get::<_, i64>(13)?).unwrap_or(0),
                cess_bps: u32::try_from(r.get::<_, i64>(14)?).unwrap_or(0),
                tax_inclusive: r.get::<_, i64>(15)? != 0,
                treatment: r.get(16)?,
                cgst: money_string(r.get(17)?),
                sgst: money_string(r.get(18)?),
                igst: money_string(r.get(19)?),
                cess: money_string(r.get(20)?),
                total_tax: money_string(r.get(21)?),
                line_total: money_string(r.get(22)?),
            })
        })
        .map_err(|_| AppError::internal("rcm_query_lines"))?;
    for row in rows {
        header
            .lines
            .push(row.map_err(|_| AppError::internal("rcm_query_lines"))?);
    }
    if header.lines.len() != expected {
        return Err(AppError::internal("rcm_line_count_mismatch"));
    }
    Ok(Some(header))
}

pub fn get(db: &Database, id: String) -> Result<RcmSelfInvoiceDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    query_by_id(&conn, &id)?.ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "RCM self-invoice not found.".into(),
        fields: None,
    })
}

pub fn find_for_purchase_bill(
    db: &Database,
    purchase_bill_id: String,
) -> Result<Option<RcmSelfInvoiceDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let id: Option<String> = conn
        .query_row(
            "SELECT id FROM rcm_self_invoices WHERE source_purchase_bill_id = ?1",
            [purchase_bill_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("rcm_find"))?;
    match id {
        Some(id) => query_by_id(&conn, &id),
        None => Ok(None),
    }
}
