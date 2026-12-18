// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Purchase bills, purchase returns (vendor debit notes), ITC eligibility/17(5) tracking,
//! reverse-charge (RCM) purchases, vendor invoice uniqueness, and immutability.

use crate::{
    db::Database,
    services::{
        AppError,
        audit::record_audit,
        gst_preview::{PreviewDiscount, PreviewHsnSummaryRow, map_hsn_summary_rows},
        inventory::{PurchaseStockEvent, apply_purchase_stock_hook},
    },
};
use billing_core::{
    Decimal, amount_in_words_inr,
    gstin::is_valid_gst_state_code,
    itc::{ItcEligibility, ItcLineInput, aggregate_purchase_itc},
    ledger::validate_iso_date,
    money_string, parse_money,
    tax::{
        BuyerType, Discount, InvoiceInput, LineInput, LineResult, RegistrationType, TaxRegime,
        TaxTreatment, calculate_invoice, summarize_hsn_rows,
    },
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params, types::Value};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{collections::BTreeMap, str::FromStr};

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PurchaseBillLineInput {
    pub item_id: String,
    /// Decimal string up to 3 decimal places (`> 0`).
    pub quantity: String,
    /// Optional alternate unit code; base unit when `None`.
    #[serde(default)]
    pub unit_code: Option<String>,
    /// Decimal rupee unit price override; uses catalog `purchase_price` when `None`.
    pub unit_price: Option<String>,
    pub discount: PreviewDiscount,
    pub tax_inclusive: Option<bool>,
    /// `"taxable"` | `"exempt"` | `"nil_rated"` | `"zero_rated"` | `"non_gst"`
    pub treatment: Option<String>,
    /// `"eligible"` | `"ineligible"` | `"blocked_17_5"`
    pub itc_eligibility: String,
    pub itc_reason: Option<String>,
    #[serde(default)]
    pub vendor_part_code: Option<String>,
    #[serde(default)]
    pub required_by_date: Option<String>,
    /// Batch / expiry received on this line; used when the item tracks them.
    #[serde(default)]
    pub batch_no: Option<String>,
    #[serde(default)]
    pub serial_no: Option<String>,
    #[serde(default)]
    pub expiry_date: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PurchaseBillInput {
    /// `"purchase_bill"` | `"purchase_return"`
    pub doc_type: String,
    pub linked_bill_id: Option<String>,
    pub return_reason: Option<String>,
    pub series_id: Option<String>,
    /// Supplier's manual invoice/debit note number (unique per vendor + FY).
    pub vendor_invoice_no: String,
    /// Calendar date printed on the supplier's bill (`YYYY-MM-DD`).
    pub vendor_invoice_date: String,
    /// Posting / accounting calendar date (`YYYY-MM-DD`) within the target FY.
    pub bill_date: String,
    pub due_date: Option<String>,
    pub financial_year_id: String,
    /// Godown that receives this bill's stock. NULL selects the default godown.
    pub warehouse_id: Option<String>,
    pub vendor_id: String,
    /// `"regular"` | `"composition"` | `"unregistered"`
    pub supplier_registration_type: Option<String>,
    pub place_of_supply_state_code: Option<String>,
    pub is_reverse_charge: bool,
    pub round_off_enabled: bool,
    pub notes: Option<String>,
    pub idempotency_key: Option<String>,
    pub client_expected_grand_total: Option<String>,
    pub lines: Vec<PurchaseBillLineInput>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PurchaseBillLineDto {
    pub id: String,
    pub line_no: u32,
    pub item_id: String,
    pub item_name_snapshot: String,
    pub item_sku_snapshot: Option<String>,
    pub hsn_sac_snapshot: String,
    pub unit_code_snapshot: String,
    /// Unit conversion ratio in thousandths (1 CTN = 24 PCS → 24000).
    pub unit_conversion_ratio_thousandths: u32,
    /// Quantity expressed in the item's base unit, in thousandths.
    pub base_quantity_thousandths: u32,
    pub is_service_snapshot: bool,
    pub quantity: String,
    pub unit_price: String,
    pub discount_kind: String,
    pub discount_value: u32,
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
    pub itc_eligibility: String,
    pub itc_reason: Option<String>,
    pub vendor_part_code: Option<String>,
    pub required_by_date: Option<String>,
    pub batch_no: Option<String>,
    pub serial_no: Option<String>,
    pub expiry_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PurchaseBillDto {
    pub id: String,
    pub doc_type: String,
    pub linked_bill_id: Option<String>,
    pub linked_bill_number: Option<String>,
    pub return_reason: Option<String>,
    pub series_id: String,
    pub doc_number: Option<String>,
    pub vendor_invoice_no: String,
    pub vendor_invoice_date: String,
    pub bill_date: String,
    pub due_date: Option<String>,
    pub financial_year_id: String,
    pub business_id: String,
    /// Resolved godown that receives this bill's stock.
    pub warehouse_id: Option<String>,
    pub warehouse_name: Option<String>,
    pub vendor_id: String,
    pub supplier_registration_type: String,
    pub vendor_name_snapshot: String,
    pub vendor_gstin_snapshot: Option<String>,
    pub vendor_pan_snapshot: Option<String>,
    pub vendor_address_snapshot: Option<String>,
    pub vendor_state_code_snapshot: Option<String>,
    pub place_of_supply_state_code: String,
    pub buyer_gstin_snapshot: Option<String>,
    pub buyer_state_code: String,
    pub tax_regime: String,
    pub is_reverse_charge: bool,
    pub round_off_enabled: bool,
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
    pub vendor_payable: String,
    pub eligible_itc: String,
    pub ineligible_itc: String,
    pub blocked_itc_17_5: String,
    pub amount_in_words: String,
    pub hsn_summary: Vec<PreviewHsnSummaryRow>,
    pub notes: Option<String>,
    pub status: String,
    pub posted_at: Option<String>,
    pub cancelled_at: Option<String>,
    pub cancel_reason: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub lines: Vec<PurchaseBillLineDto>,
    /// Commercial state for purchase orders (approved, sent, closed, …).
    pub workflow_status: String,
    /// Purchase-order tracking; present only for purchase orders.
    pub po_tracking: Option<crate::services::documents::CommercialDetailsDto>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PurchaseBillSummaryDto {
    pub id: String,
    pub doc_type: String,
    pub doc_number: Option<String>,
    pub vendor_invoice_no: String,
    pub vendor_invoice_date: String,
    pub bill_date: String,
    pub due_date: Option<String>,
    pub vendor_id: String,
    pub vendor_name_snapshot: String,
    pub vendor_gstin_snapshot: Option<String>,
    pub total_taxable: String,
    pub total_tax: String,
    pub grand_total: String,
    pub vendor_payable: String,
    pub eligible_itc: String,
    pub blocked_itc_17_5: String,
    pub is_reverse_charge: bool,
    pub status: String,
    /// Commercial lifecycle (purchase-order approval/receipt states).
    pub workflow_status: String,
    pub expected_delivery_date: Option<String>,
    /// Purchase-order overdue flag (expected date in the past with pending qty).
    pub overdue: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListPurchaseBillsInput {
    pub financial_year_id: Option<String>,
    /// `"all"` | `"purchase_bill"` | `"purchase_return"`
    pub doc_type: Option<String>,
    /// `"all"` | `"draft"` | `"posted"` | `"cancelled"`
    pub status: Option<String>,
    pub vendor_id: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub search: Option<String>,
    pub sort_by: Option<String>,
    pub sort_dir: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ListPurchaseBillsResult {
    pub items: Vec<PurchaseBillSummaryDto>,
    pub total: u32,
}

fn field_err(field: &str, msg: &str) -> AppError {
    let mut fields = BTreeMap::new();
    fields.insert(field.into(), msg.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: msg.into(),
        fields: Some(fields),
    }
}

fn opt_trimmed(v: Option<String>) -> Option<String> {
    v.and_then(|s| {
        let t = s.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_owned())
        }
    })
}

fn load_device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

struct BusinessBuyerSnapshot {
    id: String,
    gstin: Option<String>,
    state_code: String,
    registration_type: String,
}

fn load_business_buyer(conn: &Connection) -> Result<BusinessBuyerSnapshot, AppError> {
    conn.query_row(
        "SELECT id, gstin, state_code, registration_type FROM business_profile WHERE is_active = 1 LIMIT 1",
        [],
        |r| {
            Ok(BusinessBuyerSnapshot {
                id: r.get(0)?,
                gstin: r.get(1)?,
                state_code: r.get(2)?,
                registration_type: r.get(3)?,
            })
        },
    )
    .optional()
    .map_err(|_| AppError::internal("business_lookup"))?
    .ok_or_else(|| AppError {
        code: "PRECONDITION_FAILED".into(),
        message: "Complete business setup before recording purchases.".into(),
        fields: None,
    })
}

struct VendorSnapshot {
    id: String,
    name: String,
    gstin: Option<String>,
    pan: Option<String>,
    address: Option<String>,
    state_code: Option<String>,
}

fn load_vendor(conn: &Connection, vendor_id: &str) -> Result<VendorSnapshot, AppError> {
    conn.query_row(
        "SELECT id, name, gstin, pan,
                billing_address_line1, billing_address_line2, billing_city, billing_state_code, billing_pincode,
                party_type
         FROM parties WHERE id = ?1 AND is_active = 1",
        [vendor_id],
        |r| {
            let l1: Option<String> = r.get(4)?;
            let l2: Option<String> = r.get(5)?;
            let city: Option<String> = r.get(6)?;
            let st: Option<String> = r.get(7)?;
            let pin: Option<String> = r.get(8)?;
            let ptype: String = r.get(9)?;
            let parts: Vec<String> = [l1, l2, city, st.clone(), pin]
                .into_iter()
                .flatten()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
            Ok((
                VendorSnapshot {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    gstin: r.get(2)?,
                    pan: r.get(3)?,
                    address: if parts.is_empty() {
                        None
                    } else {
                        Some(parts.join(", "))
                    },
                    state_code: st,
                },
                ptype,
            ))
        },
    )
    .optional()
    .map_err(|_| AppError::internal("load_vendor"))?
    .ok_or_else(|| field_err("vendor_id", "Active vendor not found."))
    .and_then(|(snap, ptype)| {
        if !matches!(ptype.as_str(), "vendor" | "both") {
            Err(field_err(
                "vendor_id",
                "Selected party must be configured as a Vendor or Both.",
            ))
        } else {
            Ok(snap)
        }
    })
}

struct ItemPurchaseSnapshot {
    id: String,
    name: String,
    sku: Option<String>,
    hsn_sac_id: Option<String>,
    hsn_sac_code: String,
    unit_code: String,
    is_service: bool,
    purchase_price_paise: i64,
    tax_rate_id: Option<String>,
    gst_rate_bps: i64,
    cess_bps: i64,
    tax_inclusive: bool,
}

fn load_item_for_purchase(
    conn: &Connection,
    item_id: &str,
    idx: usize,
    on_date: &str,
) -> Result<ItemPurchaseSnapshot, AppError> {
    let mut snapshot = conn
        .query_row(
            "SELECT i.id, i.name, i.sku, COALESCE(h.code, ''), i.unit_code, i.is_service,
                    i.purchase_price_paise, COALESCE(tr.rate_bps, 0), COALESCE(tr.cess_bps, 0),
                    i.tax_inclusive, i.hsn_sac_id, i.tax_rate_id
             FROM items i
             LEFT JOIN hsn_sac_master h ON h.id = i.hsn_sac_id
             LEFT JOIN tax_rates tr ON tr.id = i.tax_rate_id
             WHERE i.id = ?1 AND i.is_active = 1",
            [item_id],
            |r| {
                Ok(ItemPurchaseSnapshot {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    sku: r.get(2)?,
                    hsn_sac_code: r.get(3)?,
                    unit_code: r.get(4)?,
                    is_service: r.get::<_, i64>(5)? != 0,
                    purchase_price_paise: r.get(6)?,
                    tax_rate_id: r.get(11)?,
                    gst_rate_bps: r.get(7)?,
                    cess_bps: r.get(8)?,
                    tax_inclusive: r.get::<_, i64>(9)? != 0,
                    hsn_sac_id: r.get(10)?,
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("load_purchase_item"))?
        .ok_or_else(|| field_err(&format!("lines.{idx}.item_id"), "Active item not found."))?;

    let (_, rate_bps, cess_bps) = crate::services::item_rates::resolve_item_tax(
        conn,
        snapshot.hsn_sac_id.as_deref(),
        snapshot.tax_rate_id.as_deref(),
        on_date,
    )?;
    snapshot.gst_rate_bps = rate_bps;
    snapshot.cess_bps = cess_bps;
    Ok(snapshot)
}

fn check_fy_open_and_dates(
    conn: &Connection,
    fy_id: &str,
    bill_date: &str,
    vendor_invoice_date: &str,
    due_date: Option<&str>,
) -> Result<(), AppError> {
    validate_iso_date(vendor_invoice_date).map_err(|_| {
        field_err(
            "vendor_invoice_date",
            "Enter vendor invoice date in YYYY-MM-DD format.",
        )
    })?;
    validate_iso_date(bill_date)
        .map_err(|_| field_err("bill_date", "Enter bill date in YYYY-MM-DD format."))?;
    if let Some(d) = due_date {
        validate_iso_date(d)
            .map_err(|_| field_err("due_date", "Enter due date in YYYY-MM-DD format."))?;
        if d < bill_date {
            return Err(field_err(
                "due_date",
                "Due date cannot be earlier than bill date.",
            ));
        }
    }

    let row: Option<(String, String, i64)> = conn
        .query_row(
            "SELECT start_date, end_date, is_locked FROM financial_years WHERE id = ?1",
            [fy_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("fy_lookup"))?;
    let (start_date, end_date, is_locked) =
        row.ok_or_else(|| field_err("financial_year_id", "Financial year not found."))?;
    if is_locked != 0 {
        return Err(AppError {
            code: "FY_LOCKED".into(),
            message: "This financial year is locked and cannot be modified.".into(),
            fields: None,
        });
    }
    if bill_date < start_date.as_str() || bill_date > end_date.as_str() {
        return Err(field_err(
            "bill_date",
            &format!("Bill date must fall within financial year ({start_date} to {end_date})."),
        ));
    }
    Ok(())
}

pub(crate) fn is_posting_purchase_doc_type(doc_type: &str) -> bool {
    matches!(doc_type, "purchase_bill" | "purchase_return")
}

fn resolve_purchase_series_id(
    conn: &Connection,
    series_id: Option<&str>,
    doc_type: &str,
    fy_id: &str,
) -> Result<String, AppError> {
    let series_doc_type = if doc_type == "purchase_return" {
        "debit_note"
    } else if doc_type == "purchase_order" {
        "purchase_order"
    } else {
        "purchase_invoice"
    };
    if let Some(sid) = series_id {
        let ok: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM document_series WHERE id = ?1 AND financial_year_id = ?2 AND doc_type = ?3)",
                params![sid, fy_id, series_doc_type],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("check_purchase_series"))?;
        if ok {
            return Ok(sid.to_owned());
        }
        return Err(field_err(
            "series_id",
            "Document series does not match FY/type.",
        ));
    }
    conn.query_row(
        "SELECT id FROM document_series WHERE financial_year_id = ?1 AND doc_type = ?2 LIMIT 1",
        params![fy_id, series_doc_type],
        |r| r.get(0),
    )
    .optional()
    .map_err(|_| AppError::internal("find_purchase_series"))?
    .ok_or_else(|| {
        field_err(
            "series_id",
            "No document series configured for purchases in this financial year.",
        )
    })
}

fn check_vendor_invoice_unique(
    conn: &Connection,
    fy_id: &str,
    vendor_id: &str,
    doc_type: &str,
    vendor_invoice_no: &str,
    exclude_id: Option<&str>,
) -> Result<(), AppError> {
    if doc_type == "purchase_order" {
        return Ok(());
    }
    let exists: bool = if let Some(eid) = exclude_id {
        conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM purchase_bills
                WHERE financial_year_id = ?1
                  AND vendor_id = ?2
                  AND doc_type = ?3
                  AND lower(trim(vendor_invoice_no)) = lower(trim(?4))
                  AND status != 'cancelled'
                  AND id != ?5
             )",
            params![fy_id, vendor_id, doc_type, vendor_invoice_no, eid],
            |r| r.get(0),
        )
    } else {
        conn.query_row(
            "SELECT EXISTS(
                SELECT 1 FROM purchase_bills
                WHERE financial_year_id = ?1
                  AND vendor_id = ?2
                  AND doc_type = ?3
                  AND lower(trim(vendor_invoice_no)) = lower(trim(?4))
                  AND status != 'cancelled'
             )",
            params![fy_id, vendor_id, doc_type, vendor_invoice_no],
            |r| r.get(0),
        )
    }
    .map_err(|_| AppError::internal("check_vendor_inv_dup"))?;

    if exists {
        return Err(field_err(
            "vendor_invoice_no",
            "This vendor invoice number has already been recorded for this vendor and financial year.",
        ));
    }
    Ok(())
}

struct PreparedPurchaseLine {
    item: ItemPurchaseSnapshot,
    quantity_str: String,
    unit_code: String,
    unit_ratio_thousandths: i64,
    base_quantity_thousandths: i64,
    discount_kind: String,
    discount_value: i64,
    tax_inclusive: bool,
    treatment_str: String,
    itc_eligibility: ItcEligibility,
    itc_reason: Option<String>,
    vendor_part_code: Option<String>,
    required_by_date: Option<String>,
    batch_no: Option<String>,
    serial_no: Option<String>,
    expiry_date: Option<String>,
}

struct ComputedPurchaseBill {
    business: BusinessBuyerSnapshot,
    vendor: VendorSnapshot,
    series_id: String,
    doc_type: String,
    linked_bill_id: Option<String>,
    return_reason: Option<String>,
    vendor_invoice_no: String,
    vendor_invoice_date: String,
    vendor_reg_str: String,
    pos_state_code: String,
    tax_regime_str: String,
    prepared_lines: Vec<PreparedPurchaseLine>,
    calc: billing_core::tax::InvoiceResult,
    itc: billing_core::itc::ItcSummary,
    vendor_payable_paise: i64,
}

fn compute_authoritative_purchase(
    conn: &Connection,
    input: &PurchaseBillInput,
    exclude_bill_id: Option<&str>,
) -> Result<ComputedPurchaseBill, AppError> {
    let doc_type = input.doc_type.trim().to_owned();
    if !matches!(
        doc_type.as_str(),
        "purchase_bill" | "purchase_return" | "purchase_order"
    ) {
        return Err(field_err(
            "doc_type",
            "Select Purchase Bill, Purchase Order, or Purchase Return.",
        ));
    }
    let vendor_invoice_no = {
        let raw = input.vendor_invoice_no.trim();
        if raw.is_empty() {
            if doc_type == "purchase_order" {
                "PO-REF".to_owned()
            } else {
                return Err(field_err(
                    "vendor_invoice_no",
                    "Vendor invoice number is required.",
                ));
            }
        } else {
            raw.to_owned()
        }
    };

    let vendor_invoice_date = {
        let raw = input.vendor_invoice_date.trim();
        if raw.is_empty() && doc_type == "purchase_order" {
            input.bill_date.trim().to_owned()
        } else {
            raw.to_owned()
        }
    };

    let due_opt = opt_trimmed(input.due_date.clone());
    check_fy_open_and_dates(
        conn,
        &input.financial_year_id,
        input.bill_date.trim(),
        &vendor_invoice_date,
        due_opt.as_deref(),
    )?;

    let business = load_business_buyer(conn)?;
    let vendor = load_vendor(conn, &input.vendor_id)?;
    check_vendor_invoice_unique(
        conn,
        &input.financial_year_id,
        &vendor.id,
        &doc_type,
        &vendor_invoice_no,
        exclude_bill_id,
    )?;

    let linked_id = opt_trimmed(input.linked_bill_id.clone());
    if doc_type == "purchase_return" {
        let orig_id = linked_id.as_deref().ok_or_else(|| {
            field_err(
                "linked_bill_id",
                "Select the original posted purchase bill.",
            )
        })?;
        let orig: Option<(String, String, String, String, String)> = conn
            .query_row(
                "SELECT doc_type, status, vendor_id, bill_date, business_id
                 FROM purchase_bills WHERE id = ?1",
                [orig_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("load_linked_bill"))?;
        let (o_type, o_status, o_vendor, o_date, o_biz) =
            orig.ok_or_else(|| field_err("linked_bill_id", "Linked purchase bill not found."))?;
        if o_type != "purchase_bill" || o_status != "posted" {
            return Err(field_err(
                "linked_bill_id",
                "Purchase return must reference a posted purchase bill.",
            ));
        }
        if o_vendor != vendor.id || o_biz != business.id {
            return Err(field_err(
                "linked_bill_id",
                "Purchase return vendor must match original purchase bill.",
            ));
        }
        if input.bill_date.trim() < o_date.as_str() {
            return Err(field_err(
                "bill_date",
                "Return date cannot precede the original purchase bill date.",
            ));
        }
    }

    let vendor_state_code = vendor
        .state_code
        .clone()
        .unwrap_or_else(|| business.state_code.clone());
    let pos_state_code = opt_trimmed(input.place_of_supply_state_code.clone())
        .unwrap_or_else(|| business.state_code.clone());
    if !is_valid_gst_state_code(&pos_state_code) {
        return Err(field_err(
            "place_of_supply_state_code",
            "Invalid place of supply state code.",
        ));
    }

    let vendor_reg_str =
        opt_trimmed(input.supplier_registration_type.clone()).unwrap_or_else(|| {
            if vendor.gstin.is_some() {
                "regular".to_string()
            } else {
                "unregistered".to_string()
            }
        });

    let vendor_reg = match vendor_reg_str.as_str() {
        "regular" => RegistrationType::Regular,
        "composition" => RegistrationType::Composition,
        "unregistered" => RegistrationType::Unregistered,
        _ => {
            return Err(field_err(
                "supplier_registration_type",
                "Invalid vendor registration type.",
            ));
        }
    };

    if input.lines.is_empty() {
        return Err(field_err("lines", "Add at least one line item."));
    }

    let series_id = resolve_purchase_series_id(
        conn,
        input.series_id.as_deref(),
        &doc_type,
        &input.financial_year_id,
    )?;

    let mut core_lines = Vec::with_capacity(input.lines.len());
    let mut prepared_lines = Vec::with_capacity(input.lines.len());

    for (idx, line_in) in input.lines.iter().enumerate() {
        let item = load_item_for_purchase(conn, &line_in.item_id, idx, &input.bill_date)?;
        let qty = Decimal::from_str(line_in.quantity.trim())
            .map_err(|_| field_err(&format!("lines.{idx}.quantity"), "Enter a valid quantity."))?;
        if qty <= Decimal::ZERO || qty.scale() > 3 {
            return Err(field_err(
                &format!("lines.{idx}.quantity"),
                "Quantity must be positive with at most 3 decimal places.",
            ));
        }

        let unit = crate::services::item_rates::resolve_unit(
            conn,
            &item.id,
            &item.unit_code,
            line_in.unit_code.as_deref(),
        )
        .map_err(|_| {
            field_err(
                &format!("lines.{idx}.unit_code"),
                "Select a unit configured for this item.",
            )
        })?;
        let base_qty_thousandths =
            crate::services::item_rates::to_base_quantity_thousandths(qty, unit.ratio_thousandths)
                .map_err(|msg| field_err(&format!("lines.{idx}.quantity"), msg))?;
        let is_alternate =
            unit.ratio_thousandths != crate::services::item_rates::BASE_UNIT_RATIO_THOUSANDTHS;

        let unit_price_paise = match line_in.unit_price.as_deref() {
            Some(p) if !p.trim().is_empty() => parse_money(p.trim()).map_err(|_| {
                field_err(
                    &format!("lines.{idx}.unit_price"),
                    "Enter a valid decimal unit price.",
                )
            })?,
            _ if is_alternate => crate::services::item_rates::scale_price_paise(
                item.purchase_price_paise,
                unit.ratio_thousandths,
            ),
            _ => item.purchase_price_paise,
        };
        if unit_price_paise < 0 {
            return Err(field_err(
                &format!("lines.{idx}.unit_price"),
                "Unit price cannot be negative.",
            ));
        }

        let (discount, discount_kind, discount_value) = match &line_in.discount {
            PreviewDiscount::None => (Discount::None, "none".into(), 0),
            PreviewDiscount::PercentBps(value) => {
                if *value > 10_000 {
                    return Err(field_err(
                        &format!("lines.{idx}.discount"),
                        "Discount percentage cannot exceed 100%.",
                    ));
                }
                (
                    Discount::PercentBps(i64::from(*value)),
                    "percent_bps".into(),
                    i64::from(*value),
                )
            }
            PreviewDiscount::Amount(value) => {
                let p = parse_money(value.trim()).map_err(|_| {
                    field_err(&format!("lines.{idx}.discount"), "Invalid discount amount.")
                })?;
                if p < 0 {
                    return Err(field_err(
                        &format!("lines.{idx}.discount"),
                        "Discount cannot be negative.",
                    ));
                }
                (Discount::AmountPaise(p), "amount_paise".into(), p)
            }
            // Compound discounts are an issued-sales feature; a purchase line
            // keeps the single-discount rule set it has always had.
            PreviewDiscount::Compound(compound) => {
                let steps: Vec<billing_core::tax::DiscountStep> = compound
                    .iter()
                    .map(|step| match step {
                        crate::services::gst_preview::PreviewDiscountStep::PercentBps(bps) => {
                            Ok(billing_core::tax::DiscountStep::PercentBps(i64::from(*bps)))
                        }
                        crate::services::gst_preview::PreviewDiscountStep::Amount(amt) => {
                            parse_money(amt.trim())
                                .map(billing_core::tax::DiscountStep::AmountPaise)
                                .map_err(|_| {
                                    field_err(
                                        &format!("lines.{idx}.discount"),
                                        "Invalid discount amount.",
                                    )
                                })
                        }
                    })
                    .collect::<Result<_, _>>()?;
                let discount = billing_core::tax::CompoundDiscount::new(&steps)
                    .map(Discount::Compound)
                    .ok_or_else(|| {
                        field_err(
                            &format!("lines.{idx}.discount"),
                            "A compound discount takes between one and four steps.",
                        )
                    })?;
                let first = steps[0];
                let (kind, value) = match first {
                    billing_core::tax::DiscountStep::PercentBps(bps) => ("percent_bps", bps),
                    billing_core::tax::DiscountStep::AmountPaise(paise) => ("amount_paise", paise),
                };
                (discount, kind.into(), value)
            }
        };

        let treatment_str = line_in
            .treatment
            .as_deref()
            .unwrap_or("taxable")
            .trim()
            .to_owned();
        let treatment = match treatment_str.as_str() {
            "taxable" => TaxTreatment::Taxable,
            "exempt" => TaxTreatment::Exempt,
            "nil_rated" => TaxTreatment::NilRated,
            "zero_rated" => TaxTreatment::ZeroRated,
            "non_gst" => TaxTreatment::NonGst,
            _ => {
                return Err(field_err(
                    &format!("lines.{idx}.treatment"),
                    "Invalid tax treatment.",
                ));
            }
        };

        let itc_elig = ItcEligibility::parse(&line_in.itc_eligibility).ok_or_else(|| {
            field_err(
                &format!("lines.{idx}.itc_eligibility"),
                "Select Eligible, Ineligible, or Blocked Section 17(5).",
            )
        })?;
        let itc_reason = opt_trimmed(line_in.itc_reason.clone());
        let required_by_date = opt_trimmed(line_in.required_by_date.clone());
        if let Some(ref date) = required_by_date
            && validate_iso_date(date).is_err()
        {
            return Err(field_err(
                &format!("lines.{idx}.required_by_date"),
                "Use YYYY-MM-DD format for the required-by date.",
            ));
        }
        let vendor_part_code = opt_trimmed(line_in.vendor_part_code.clone());
        let batch_no = opt_trimmed(line_in.batch_no.clone());
        let serial_no = opt_trimmed(line_in.serial_no.clone());
        let expiry_date = opt_trimmed(line_in.expiry_date.clone());
        if let Some(ref date) = expiry_date
            && validate_iso_date(date).is_err()
        {
            return Err(field_err(
                &format!("lines.{idx}.expiry_date"),
                "Use YYYY-MM-DD format for the expiry date.",
            ));
        }

        // If vendor is composition or unregistered and forward-charge (not RCM), ITC cannot be claimed
        if !input.is_reverse_charge
            && vendor_reg != RegistrationType::Regular
            && itc_elig == ItcEligibility::Eligible
        {
            return Err(field_err(
                &format!("lines.{idx}.itc_eligibility"),
                "Composition or unregistered vendor forward-charge purchases cannot claim eligible ITC.",
            ));
        }

        let tax_inclusive = line_in.tax_inclusive.unwrap_or(item.tax_inclusive);

        core_lines.push(LineInput {
            is_optional: false,
            hsn_sac: item.hsn_sac_code.clone(),
            quantity: qty,
            unit_price_paise,
            discount,
            gst_rate_bps: item.gst_rate_bps,
            cess_bps: item.cess_bps,
            tax_inclusive,
            treatment,
        });
        prepared_lines.push(PreparedPurchaseLine {
            item,
            quantity_str: qty.normalize().to_string(),
            unit_code: unit.unit_code,
            unit_ratio_thousandths: unit.ratio_thousandths,
            base_quantity_thousandths: base_qty_thousandths,
            discount_kind,
            discount_value,
            tax_inclusive,
            treatment_str,
            itc_eligibility: itc_elig,
            itc_reason,
            vendor_part_code,
            required_by_date,
            batch_no,
            serial_no,
            expiry_date,
        });
    }

    // For RCM purchases from unregistered/notified suppliers, the recipient self-assesses GST
    // at regular GST slabs while keeping vendor payable ex-tax.
    let calc_reg = if input.is_reverse_charge {
        if business.registration_type != "regular" {
            return Err(field_err(
                "is_reverse_charge",
                "Only regular GST businesses support reverse-charge purchase tax accounting.",
            ));
        }
        RegistrationType::Regular
    } else {
        vendor_reg
    };

    let buyer_type = if business.gstin.is_some() {
        BuyerType::Registered
    } else {
        BuyerType::Unregistered
    };

    let calc = calculate_invoice(&InvoiceInput {
        registration_type: calc_reg,
        supplier_state_code: vendor_state_code.clone(),
        place_of_supply_state_code: pos_state_code.clone(),
        buyer_type,
        is_reverse_charge: input.is_reverse_charge,
        round_off_enabled: input.round_off_enabled,
        lines: core_lines,
    })
    .map_err(|e| AppError {
        code: "VALIDATION_ERROR".into(),
        message: e.to_string(),
        fields: None,
    })?;

    let itc_lines: Vec<ItcLineInput> = prepared_lines
        .iter()
        .zip(calc.lines.iter())
        .map(|(p, l)| ItcLineInput {
            eligibility: p.itc_eligibility,
            reason: p.itc_reason.clone(),
            cgst_paise: l.cgst_paise,
            sgst_paise: l.sgst_paise,
            igst_paise: l.igst_paise,
            cess_paise: l.cess_paise,
        })
        .collect();

    let itc = aggregate_purchase_itc(&itc_lines).map_err(|e| AppError {
        code: "VALIDATION_ERROR".into(),
        message: e.to_string(),
        fields: Some(BTreeMap::from([(
            "lines".into(),
            "Blocked 17(5) or ineligible tax lines require a reason.".into(),
        )])),
    })?;

    // Vendor payable excludes RCM tax (buyer self-remits RCM tax directly to GST portal).
    let vendor_payable_paise = if input.is_reverse_charge {
        calc.total_taxable_paise
    } else {
        calc.grand_total_paise
    };

    let tax_regime_str = match calc.tax_regime {
        TaxRegime::IntraStateSgst => "intra_state_sgst".into(),
        TaxRegime::IntraStateUtgst => "intra_state_utgst".into(),
        TaxRegime::InterStateIgst => "inter_state_igst".into(),
        TaxRegime::NoTax => "no_tax".into(),
    };

    Ok(ComputedPurchaseBill {
        business,
        vendor,
        series_id,
        doc_type,
        linked_bill_id: linked_id,
        return_reason: opt_trimmed(input.return_reason.clone()),
        vendor_invoice_no,
        vendor_invoice_date,
        vendor_reg_str,
        pos_state_code,
        tax_regime_str,
        prepared_lines,
        calc,
        itc,
        vendor_payable_paise,
    })
}

fn insert_purchase_lines_tx(
    tx: &Connection,
    bill_id: &str,
    computed: &ComputedPurchaseBill,
    dev_id: &str,
    now: &str,
) -> Result<(), AppError> {
    for (i, (prep, res)) in computed
        .prepared_lines
        .iter()
        .zip(computed.calc.lines.iter())
        .enumerate()
    {
        let line_no = i64::try_from(i + 1).unwrap_or(1);
        tx.execute(
            "INSERT INTO purchase_bill_lines (
                id, bill_id, line_no, item_id,
                item_name_snapshot, item_sku_snapshot, hsn_sac_snapshot, unit_code_snapshot, is_service_snapshot,
                quantity_str, unit_price_paise, discount_kind, discount_value, discount_paise,
                gross_paise, taxable_value_paise, gst_rate_bps, cess_bps, tax_inclusive, treatment,
                cgst_paise, sgst_paise, igst_paise, cess_paise, total_tax_paise, line_total_paise,
                itc_eligibility, itc_reason, vendor_part_code, required_by_date,
                unit_conversion_ratio_thousandths, base_quantity_thousandths,
                batch_no, serial_no, expiry_date,
                device_id, created_at, updated_at
             ) VALUES (
                ?1, ?2, ?3, ?4,
                ?5, ?6, ?7, ?8, ?9,
                ?10, ?11, ?12, ?13, ?14,
                ?15, ?16, ?17, ?18, ?19, ?20,
                ?21, ?22, ?23, ?24, ?25, ?26,
                ?27, ?28, ?29, ?30, ?31, ?32,
                ?33, ?34, ?35,
                ?36, ?37, ?37
             )",
            params![
                uuid::Uuid::now_v7().to_string(),
                bill_id,
                line_no,
                prep.item.id,
                prep.item.name,
                prep.item.sku,
                prep.item.hsn_sac_code,
                prep.unit_code,
                i64::from(prep.item.is_service),
                prep.quantity_str,
                res.unit_price_paise,
                prep.discount_kind,
                prep.discount_value,
                res.discount_paise,
                res.gross_paise,
                res.taxable_value_paise,
                res.gst_rate_bps,
                res.cess_bps,
                i64::from(prep.tax_inclusive),
                prep.treatment_str,
                res.cgst_paise,
                res.sgst_paise,
                res.igst_paise,
                res.cess_paise,
                res.total_tax_paise,
                res.line_total_paise,
                prep.itc_eligibility.as_str(),
                prep.itc_reason,
                prep.vendor_part_code,
                prep.required_by_date,
                prep.unit_ratio_thousandths,
                prep.base_quantity_thousandths,
                prep.batch_no,
                prep.serial_no,
                prep.expiry_date,
                dev_id,
                now,
            ],
        )
        .map_err(|_| AppError::internal("insert_purchase_line"))?;
    }
    Ok(())
}

pub(super) fn query_purchase_bill_by_id(
    conn: &Connection,
    id: &str,
) -> Result<PurchaseBillDto, AppError> {
    let mut header = conn
        .query_row(
            "SELECT pb.id, pb.doc_type, pb.linked_bill_id, linked.doc_number, pb.return_reason,
                    pb.series_id, pb.doc_number, pb.vendor_invoice_no, pb.vendor_invoice_date,
                    pb.bill_date, pb.due_date, pb.financial_year_id, pb.business_id, pb.vendor_id,
                    pb.supplier_registration_type, pb.vendor_name_snapshot, pb.vendor_gstin_snapshot,
                    pb.vendor_pan_snapshot, pb.vendor_address_snapshot, pb.vendor_state_code_snapshot,
                    pb.place_of_supply_state_code, pb.buyer_gstin_snapshot, pb.buyer_state_code,
                    pb.tax_regime, pb.is_reverse_charge, pb.round_off_enabled,
                    pb.total_gross_paise, pb.total_discount_paise, pb.total_taxable_paise,
                    pb.total_cgst_paise, pb.total_sgst_paise, pb.total_igst_paise, pb.total_cess_paise,
                    pb.total_tax_paise, pb.round_off_paise, pb.grand_total_paise, pb.vendor_payable_paise,
                    pb.eligible_itc_paise, pb.ineligible_itc_paise, pb.blocked_itc_17_5_paise,
                    pb.notes, pb.status, pb.posted_at, pb.cancelled_at, pb.cancel_reason,
                    pb.created_at, pb.updated_at, pb.workflow_status,
                    pb.warehouse_id, w.name
             FROM purchase_bills pb
             LEFT JOIN purchase_bills linked ON linked.id = pb.linked_bill_id
             LEFT JOIN warehouses w ON w.id = pb.warehouse_id
             WHERE pb.id = ?1",
            [id],
            |r| {
                let grand_total_paise: i64 = r.get(35)?;
                Ok(PurchaseBillDto {
                    id: r.get(0)?,
                    doc_type: r.get(1)?,
                    linked_bill_id: r.get(2)?,
                    linked_bill_number: r.get(3)?,
                    return_reason: r.get(4)?,
                    series_id: r.get(5)?,
                    doc_number: r.get(6)?,
                    vendor_invoice_no: r.get(7)?,
                    vendor_invoice_date: r.get(8)?,
                    bill_date: r.get(9)?,
                    due_date: r.get(10)?,
                    financial_year_id: r.get(11)?,
                    business_id: r.get(12)?,
                    warehouse_id: r.get(48)?,
                    warehouse_name: r.get(49)?,
                    vendor_id: r.get(13)?,
                    supplier_registration_type: r.get(14)?,
                    vendor_name_snapshot: r.get(15)?,
                    vendor_gstin_snapshot: r.get(16)?,
                    vendor_pan_snapshot: r.get(17)?,
                    vendor_address_snapshot: r.get(18)?,
                    vendor_state_code_snapshot: r.get(19)?,
                    place_of_supply_state_code: r.get(20)?,
                    buyer_gstin_snapshot: r.get(21)?,
                    buyer_state_code: r.get(22)?,
                    tax_regime: r.get(23)?,
                    is_reverse_charge: r.get::<_, i64>(24)? != 0,
                    round_off_enabled: r.get::<_, i64>(25)? != 0,
                    total_gross: money_string(r.get::<_, i64>(26)?),
                    total_discount: money_string(r.get::<_, i64>(27)?),
                    total_taxable: money_string(r.get::<_, i64>(28)?),
                    total_cgst: money_string(r.get::<_, i64>(29)?),
                    total_sgst: money_string(r.get::<_, i64>(30)?),
                    total_igst: money_string(r.get::<_, i64>(31)?),
                    total_cess: money_string(r.get::<_, i64>(32)?),
                    total_tax: money_string(r.get::<_, i64>(33)?),
                    round_off: money_string(r.get::<_, i64>(34)?),
                    grand_total: money_string(grand_total_paise),
                    vendor_payable: money_string(r.get::<_, i64>(36)?),
                    eligible_itc: money_string(r.get::<_, i64>(37)?),
                    ineligible_itc: money_string(r.get::<_, i64>(38)?),
                    blocked_itc_17_5: money_string(r.get::<_, i64>(39)?),
                    amount_in_words: amount_in_words_inr(grand_total_paise),
                    hsn_summary: vec![],
                    notes: r.get(40)?,
                    status: r.get(41)?,
                    posted_at: r.get(42)?,
                    cancelled_at: r.get(43)?,
                    cancel_reason: r.get(44)?,
                    created_at: r.get(45)?,
                    updated_at: r.get(46)?,
                    lines: vec![],
                    workflow_status: r.get(47)?,
                    po_tracking: None,
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("get_purchase_bill"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Purchase bill not found.".into(),
            fields: None,
        })?;

    let mut stmt = conn
        .prepare(
            "SELECT id, line_no, item_id, item_name_snapshot, item_sku_snapshot,
                    hsn_sac_snapshot, unit_code_snapshot, is_service_snapshot,
                    quantity_str, unit_price_paise, discount_kind, discount_value, discount_paise,
                    gross_paise, taxable_value_paise, gst_rate_bps, cess_bps, tax_inclusive, treatment,
                    cgst_paise, sgst_paise, igst_paise, cess_paise, total_tax_paise, line_total_paise,
                    itc_eligibility, itc_reason, vendor_part_code, required_by_date,
                    unit_conversion_ratio_thousandths, base_quantity_thousandths,
                    batch_no, serial_no, expiry_date
             FROM purchase_bill_lines WHERE bill_id = ?1 ORDER BY line_no ASC",
        )
        .map_err(|_| AppError::internal("get_purchase_lines"))?;
    let rows = stmt
        .query_map([&header.id], |r| {
            let dto = PurchaseBillLineDto {
                id: r.get(0)?,
                line_no: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(1),
                item_id: r.get(2)?,
                item_name_snapshot: r.get(3)?,
                item_sku_snapshot: r.get(4)?,
                hsn_sac_snapshot: r.get(5)?,
                unit_code_snapshot: r.get(6)?,
                unit_conversion_ratio_thousandths: u32::try_from(r.get::<_, i64>(29)?)
                    .unwrap_or(1000),
                base_quantity_thousandths: u32::try_from(r.get::<_, i64>(30)?).unwrap_or(0),
                is_service_snapshot: r.get::<_, i64>(7)? != 0,
                quantity: r.get(8)?,
                unit_price: money_string(r.get::<_, i64>(9)?),
                discount_kind: r.get(10)?,
                discount_value: u32::try_from(r.get::<_, i64>(11)?).unwrap_or(0),
                discount_amount: money_string(r.get::<_, i64>(12)?),
                gross: money_string(r.get::<_, i64>(13)?),
                taxable_value: money_string(r.get::<_, i64>(14)?),
                gst_rate_bps: u32::try_from(r.get::<_, i64>(15)?).unwrap_or(0),
                cess_bps: u32::try_from(r.get::<_, i64>(16)?).unwrap_or(0),
                tax_inclusive: r.get::<_, i64>(17)? != 0,
                treatment: r.get(18)?,
                cgst: money_string(r.get::<_, i64>(19)?),
                sgst: money_string(r.get::<_, i64>(20)?),
                igst: money_string(r.get::<_, i64>(21)?),
                cess: money_string(r.get::<_, i64>(22)?),
                total_tax: money_string(r.get::<_, i64>(23)?),
                line_total: money_string(r.get::<_, i64>(24)?),
                itc_eligibility: r.get(25)?,
                itc_reason: r.get(26)?,
                vendor_part_code: r.get(27)?,
                required_by_date: r.get(28)?,
                batch_no: r.get(31)?,
                serial_no: r.get(32)?,
                expiry_date: r.get(33)?,
            };
            let core_row = LineResult {
                hsn_sac: dto.hsn_sac_snapshot.clone(),
                quantity: Decimal::from_str(&dto.quantity).unwrap_or(Decimal::ZERO),
                unit_price_paise: r.get(9)?,
                gross_paise: r.get(13)?,
                discount_paise: r.get(12)?,
                taxable_value_paise: r.get(14)?,
                gst_rate_bps: r.get(15)?,
                cess_bps: r.get(16)?,
                cgst_paise: r.get(19)?,
                sgst_paise: r.get(20)?,
                igst_paise: r.get(21)?,
                cess_paise: r.get(22)?,
                total_tax_paise: r.get(23)?,
                line_total_paise: r.get(24)?,
            };
            Ok((dto, core_row))
        })
        .map_err(|_| AppError::internal("get_purchase_lines"))?;

    let mut core_lines = Vec::new();
    for r in rows {
        let (dto, core_row) = r.map_err(|_| AppError::internal("get_purchase_lines"))?;
        header.lines.push(dto);
        core_lines.push(core_row);
    }

    let hsn_rows =
        summarize_hsn_rows(&core_lines).map_err(|_| AppError::internal("purchase_hsn"))?;
    header.hsn_summary = map_hsn_summary_rows(hsn_rows);
    if header.doc_type == "purchase_order" {
        header.po_tracking = crate::services::documents::load_po_commercial(conn, &header.id)?;
    }
    Ok(header)
}

pub fn create_purchase_draft(
    db: &Database,
    input: PurchaseBillInput,
) -> Result<PurchaseBillDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("purchase_draft_tx"))?;
    let dto = create_purchase_draft_tx(&tx, input)?;
    tx.commit()
        .map_err(|_| AppError::internal("commit_purchase_create"))?;
    Ok(dto)
}

/// Create a purchase draft inside an existing transaction. Conversion uses
/// this so the target bill, its links and the PO status change commit together.
pub(crate) fn create_purchase_draft_tx(
    conn: &Connection,
    input: PurchaseBillInput,
) -> Result<PurchaseBillDto, AppError> {
    if let Some(ref idem) = opt_trimmed(input.idempotency_key.clone())
        && let Some(existing_id) = conn
            .query_row(
                "SELECT id FROM purchase_bills WHERE idempotency_key = ?1",
                [idem],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|_| AppError::internal("purchase_idem"))?
    {
        return query_purchase_bill_by_id(conn, &existing_id);
    }

    let computed = compute_authoritative_purchase(conn, &input, None)?;
    let dev_id = load_device_id(conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let bill_id = uuid::Uuid::now_v7().to_string();
    let warehouse_id = crate::services::inventory::resolve_warehouse_pub(
        conn,
        opt_trimmed(input.warehouse_id.clone()).as_deref(),
    )?
    .0;

    conn.execute(
        "INSERT INTO purchase_bills (
            id, doc_type, linked_bill_id, return_reason, series_id, doc_number,
            vendor_invoice_no, vendor_invoice_date, bill_date, due_date,
            financial_year_id, business_id, vendor_id, supplier_registration_type,
            vendor_name_snapshot, vendor_gstin_snapshot, vendor_pan_snapshot,
            vendor_address_snapshot, vendor_state_code_snapshot,
            place_of_supply_state_code, buyer_gstin_snapshot, buyer_state_code,
            tax_regime, is_reverse_charge, round_off_enabled,
            total_gross_paise, total_discount_paise, total_taxable_paise,
            total_cgst_paise, total_sgst_paise, total_igst_paise, total_cess_paise,
            total_tax_paise, round_off_paise, grand_total_paise, vendor_payable_paise,
            eligible_itc_paise, ineligible_itc_paise, blocked_itc_17_5_paise,
            notes, status, idempotency_key, device_id, created_at, updated_at,
            warehouse_id
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, NULL,
            ?6, ?7, ?8, ?9,
            ?10, ?11, ?12, ?13,
            ?14, ?15, ?16,
            ?17, ?18,
            ?19, ?20, ?21,
            ?22, ?23, ?24,
            ?25, ?26, ?27,
            ?28, ?29, ?30, ?31,
            ?32, ?33, ?34, ?35,
            ?36, ?37, ?38,
            ?39, 'draft', ?40, ?41, ?42, ?43, ?44
         )",
        params![
            bill_id,
            computed.doc_type,
            computed.linked_bill_id,
            computed.return_reason,
            computed.series_id,
            computed.vendor_invoice_no,
            computed.vendor_invoice_date,
            input.bill_date.trim(),
            opt_trimmed(input.due_date),
            input.financial_year_id,
            computed.business.id,
            computed.vendor.id,
            computed.vendor_reg_str,
            computed.vendor.name,
            computed.vendor.gstin,
            computed.vendor.pan,
            computed.vendor.address,
            computed.vendor.state_code,
            computed.pos_state_code,
            computed.business.gstin,
            computed.business.state_code,
            computed.tax_regime_str,
            i64::from(input.is_reverse_charge),
            i64::from(input.round_off_enabled),
            computed.calc.total_gross_paise,
            computed.calc.total_discount_paise,
            computed.calc.total_taxable_paise,
            computed.calc.total_cgst_paise,
            computed.calc.total_sgst_paise,
            computed.calc.total_igst_paise,
            computed.calc.total_cess_paise,
            computed.calc.total_tax_paise,
            computed.calc.round_off_paise,
            computed.calc.grand_total_paise,
            computed.vendor_payable_paise,
            computed.itc.eligible_total_paise,
            computed.itc.ineligible_total_paise,
            computed.itc.blocked_17_5_total_paise,
            opt_trimmed(input.notes),
            opt_trimmed(input.idempotency_key),
            dev_id,
            now,
            now,
            warehouse_id
        ],
    )
    .map_err(|_| AppError::internal("insert_purchase_bill"))?;

    insert_purchase_lines_tx(conn, &bill_id, &computed, &dev_id, &now)?;
    record_audit(
        conn,
        "purchase_bills",
        &bill_id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "doc_type": computed.doc_type,
                "status": "draft",
                "vendor_payable_paise": computed.vendor_payable_paise,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_purchase_create"))?;

    query_purchase_bill_by_id(conn, &bill_id)
}

pub fn update_purchase_draft(
    db: &Database,
    id: String,
    input: PurchaseBillInput,
) -> Result<PurchaseBillDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let existing = query_purchase_bill_by_id(&conn, &id)?;
    if existing.status != "draft" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Posted or cancelled purchase bills cannot be edited.".into(),
            fields: None,
        });
    }

    let computed = compute_authoritative_purchase(&conn, &input, Some(&id))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let warehouse_id = crate::services::inventory::resolve_warehouse_pub(
        &conn,
        opt_trimmed(input.warehouse_id.clone()).as_deref(),
    )?
    .0;

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("purchase_update_tx"))?;

    tx.execute("DELETE FROM purchase_bill_lines WHERE bill_id = ?1", [&id])
        .map_err(|_| AppError::internal("delete_draft_purchase_lines"))?;

    tx.execute(
        "UPDATE purchase_bills SET
            doc_type = ?1, linked_bill_id = ?2, return_reason = ?3, series_id = ?4,
            vendor_invoice_no = ?5, vendor_invoice_date = ?6, bill_date = ?7, due_date = ?8,
            financial_year_id = ?9, vendor_id = ?10, supplier_registration_type = ?11,
            vendor_name_snapshot = ?12, vendor_gstin_snapshot = ?13, vendor_pan_snapshot = ?14,
            vendor_address_snapshot = ?15, vendor_state_code_snapshot = ?16,
            place_of_supply_state_code = ?17, buyer_gstin_snapshot = ?18, buyer_state_code = ?19,
            tax_regime = ?20, is_reverse_charge = ?21, round_off_enabled = ?22,
            total_gross_paise = ?23, total_discount_paise = ?24, total_taxable_paise = ?25,
            total_cgst_paise = ?26, total_sgst_paise = ?27, total_igst_paise = ?28, total_cess_paise = ?29,
            total_tax_paise = ?30, round_off_paise = ?31, grand_total_paise = ?32, vendor_payable_paise = ?33,
            eligible_itc_paise = ?34, ineligible_itc_paise = ?35, blocked_itc_17_5_paise = ?36,
            notes = ?37, updated_at = ?38,
            warehouse_id = ?40,
            version = version + 1
         WHERE id = ?39",
        params![
            computed.doc_type,
            computed.linked_bill_id,
            computed.return_reason,
            computed.series_id,
            computed.vendor_invoice_no,
            computed.vendor_invoice_date,
            input.bill_date.trim(),
            opt_trimmed(input.due_date),
            input.financial_year_id,
            computed.vendor.id,
            computed.vendor_reg_str,
            computed.vendor.name,
            computed.vendor.gstin,
            computed.vendor.pan,
            computed.vendor.address,
            computed.vendor.state_code,
            computed.pos_state_code,
            computed.business.gstin,
            computed.business.state_code,
            computed.tax_regime_str,
            i64::from(input.is_reverse_charge),
            i64::from(input.round_off_enabled),
            computed.calc.total_gross_paise,
            computed.calc.total_discount_paise,
            computed.calc.total_taxable_paise,
            computed.calc.total_cgst_paise,
            computed.calc.total_sgst_paise,
            computed.calc.total_igst_paise,
            computed.calc.total_cess_paise,
            computed.calc.total_tax_paise,
            computed.calc.round_off_paise,
            computed.calc.grand_total_paise,
            computed.vendor_payable_paise,
            computed.itc.eligible_total_paise,
            computed.itc.ineligible_total_paise,
            computed.itc.blocked_17_5_total_paise,
            opt_trimmed(input.notes),
            now,
            id,
            warehouse_id
        ],
    )
    .map_err(|_| AppError::internal("update_purchase_draft"))?;

    insert_purchase_lines_tx(&tx, &id, &computed, &dev_id, &now)?;
    record_audit(
        &tx,
        "purchase_bills",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "vendor_payable": existing.vendor_payable }).to_string()),
        Some(
            &serde_json::json!({ "vendor_payable_paise": computed.vendor_payable_paise })
                .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_purchase_update"))?;

    tx.commit()
        .map_err(|_| AppError::internal("commit_purchase_update"))?;
    query_purchase_bill_by_id(&conn, &id)
}

pub fn post_purchase_bill(db: &Database, id: String) -> Result<PurchaseBillDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let existing = query_purchase_bill_by_id(&conn, &id)?;
    if existing.status != "draft" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Only draft purchase bills can be posted.".into(),
            fields: None,
        });
    }
    if existing.lines.is_empty() {
        return Err(field_err("lines", "Cannot post an empty purchase bill."));
    }
    check_fy_open_and_dates(
        &conn,
        &existing.financial_year_id,
        &existing.bill_date,
        &existing.vendor_invoice_date,
        existing.due_date.as_deref(),
    )?;
    if existing.doc_type == "purchase_return" {
        if !existing
            .return_reason
            .as_deref()
            .is_some_and(|r| !r.trim().is_empty())
        {
            return Err(field_err(
                "return_reason",
                "Reason is required to post a purchase return / debit note.",
            ));
        }
        if let Some(ref orig_id) = existing.linked_bill_id {
            let orig_payable: i64 = conn
                .query_row(
                    "SELECT vendor_payable_paise FROM purchase_bills WHERE id = ?1",
                    [orig_id],
                    |r| r.get(0),
                )
                .map_err(|_| AppError::internal("orig_bill_payable"))?;
            let existing_returns: i64 = conn
                .query_row(
                    "SELECT COALESCE(SUM(vendor_payable_paise), 0)
                     FROM purchase_bills
                     WHERE linked_bill_id = ?1 AND doc_type = 'purchase_return' AND status = 'posted'",
                    [orig_id],
                    |r| r.get(0),
                )
                .map_err(|_| AppError::internal("existing_purchase_returns"))?;
            let this_payable = parse_money(&existing.vendor_payable)
                .map_err(|_| AppError::internal("this_bill_payable"))?;
            if existing_returns + this_payable > orig_payable {
                return Err(AppError {
                    code: "VALIDATION_ERROR".into(),
                    message: "Cumulative purchase returns cannot exceed the original bill payable amount.".into(),
                    fields: None,
                });
            }
        }
    }

    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("post_purchase_tx"))?;

    let (prefix, next_number): (String, i64) = tx
        .query_row(
            "SELECT prefix, next_number FROM document_series WHERE id = ?1",
            [&existing.series_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::internal("read_purchase_series"))?;

    let doc_number = if existing.doc_type == "purchase_return" {
        format!("PR-{prefix}-{next_number:04}")
    } else {
        format!("{prefix}-{next_number:04}")
    };

    tx.execute(
        "UPDATE document_series SET next_number = next_number + 1, updated_at = ?1 WHERE id = ?2",
        params![now, existing.series_id],
    )
    .map_err(|_| AppError::internal("bump_purchase_series"))?;

    tx.execute(
        "UPDATE purchase_bills SET doc_number = ?1, status = 'posted', posted_at = ?2, updated_at = ?3, version = version + 1 WHERE id = ?4",
        params![doc_number, now, now, id],
    )
    .map_err(|_| AppError::internal("mark_purchase_posted"))?;

    let posting = is_posting_purchase_doc_type(&existing.doc_type);
    if posting {
        apply_purchase_stock_hook(
            &tx,
            &PurchaseStockEvent::BillPosted {
                bill_id: id.clone(),
                doc_type: existing.doc_type.clone(),
                bill_date: existing.bill_date.clone(),
                device_id: dev_id.clone(),
                now: now.clone(),
            },
        )?;
    }

    record_audit(
        &tx,
        "purchase_bills",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": "draft" }).to_string()),
        Some(&serde_json::json!({ "status": "posted", "doc_number": doc_number }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_purchase_post"))?;

    if posting {
        crate::services::accounting::post_purchase_journal_tx(&tx, &id, &dev_id, &now, false)?;
    }

    // Receiving against a purchase order advances its status.
    if let Some(po_id) = crate::services::documents::source_po_for_bill(&tx, &id)? {
        crate::services::documents::refresh_po_status_tx(&tx, &existing.financial_year_id, &po_id)?;
    }

    tx.commit()
        .map_err(|_| AppError::internal("commit_purchase_post"))?;
    query_purchase_bill_by_id(&conn, &id)
}

pub fn cancel_purchase_bill(
    db: &Database,
    id: String,
    reason: String,
) -> Result<PurchaseBillDto, AppError> {
    let clean_reason = reason.trim().to_owned();
    if clean_reason.is_empty() {
        return Err(field_err("reason", "Cancellation reason is required."));
    }
    crate::services::approvals::require_approval_or_trigger(
        db,
        "cancel_purchase_bill",
        &id,
        &crate::services::approvals::payload_hash(&["cancel_purchase_bill", &id, &clean_reason]),
        &format!("Cancel purchase bill {id}: {clean_reason}"),
        None,
    )?;
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let existing = query_purchase_bill_by_id(&conn, &id)?;
    if existing.status != "posted" {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Only posted purchase bills can be cancelled.".into(),
            fields: None,
        });
    }
    check_fy_open_and_dates(
        &conn,
        &existing.financial_year_id,
        &existing.bill_date,
        &existing.vendor_invoice_date,
        existing.due_date.as_deref(),
    )?;

    let has_active_payments: bool = conn
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM payment_allocations pa
                JOIN payments p ON p.id = pa.payment_id
                WHERE pa.purchase_bill_id = ?1 AND pa.is_active = 1 AND p.status = 'posted'
             )",
            [&id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("check_bill_payments"))?;
    if has_active_payments {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "Reverse or unlink active vendor payments before cancelling this bill.".into(),
            fields: None,
        });
    }

    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("cancel_purchase_tx"))?;

    tx.execute(
        "UPDATE purchase_bills SET status = 'cancelled', cancelled_at = ?1, cancel_reason = ?2, updated_at = ?3, version = version + 1 WHERE id = ?4",
        params![now, clean_reason, now, id],
    )
    .map_err(|_| AppError::internal("mark_purchase_cancelled"))?;

    let posting = is_posting_purchase_doc_type(&existing.doc_type);
    if posting {
        apply_purchase_stock_hook(
            &tx,
            &PurchaseStockEvent::BillCancelled {
                bill_id: id.clone(),
                doc_type: existing.doc_type.clone(),
                bill_date: existing.bill_date.clone(),
                reason: clean_reason.clone(),
                device_id: dev_id.clone(),
                now: now.clone(),
            },
        )?;
    }

    record_audit(
        &tx,
        "purchase_bills",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": "posted" }).to_string()),
        Some(
            &serde_json::json!({ "status": "cancelled", "cancel_reason": clean_reason })
                .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_purchase_cancel"))?;

    if posting {
        crate::services::accounting::post_purchase_cancel_journal_tx(
            &tx,
            &id,
            &clean_reason,
            &dev_id,
            &now,
            false,
        )?;
    }

    tx.commit()
        .map_err(|_| AppError::internal("commit_purchase_cancel"))?;
    query_purchase_bill_by_id(&conn, &id)
}

pub fn duplicate_purchase_as_doc_type(
    db: &Database,
    source_id: String,
    target_doc_type: Option<String>,
    target_bill_date: String,
    target_financial_year_id: String,
) -> Result<PurchaseBillDto, AppError> {
    let source = get_purchase_bill(db, source_id)?;
    let doc_type = target_doc_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or(source.doc_type);
    let linked_bill_id = if doc_type == "purchase_return" {
        source.linked_bill_id
    } else {
        None
    };
    let vendor_invoice_no = if doc_type == "purchase_bill" && source.vendor_invoice_no == "PO-REF" {
        format!("FROM-{}", source.doc_number.unwrap_or_else(|| "PO".into()))
    } else {
        source.vendor_invoice_no
    };
    create_purchase_draft(
        db,
        PurchaseBillInput {
            doc_type,
            linked_bill_id,
            return_reason: source.return_reason,
            series_id: None,
            vendor_invoice_no,
            vendor_invoice_date: target_bill_date.clone(),
            bill_date: target_bill_date,
            due_date: None,
            financial_year_id: target_financial_year_id,
            warehouse_id: source.warehouse_id,
            vendor_id: source.vendor_id,
            supplier_registration_type: Some(source.supplier_registration_type),
            place_of_supply_state_code: Some(source.place_of_supply_state_code),
            is_reverse_charge: source.is_reverse_charge,
            round_off_enabled: source.round_off_enabled,
            notes: source.notes,
            idempotency_key: None,
            client_expected_grand_total: None,
            lines: source
                .lines
                .into_iter()
                .map(|l| PurchaseBillLineInput {
                    item_id: l.item_id,
                    quantity: l.quantity,
                    unit_code: Some(l.unit_code_snapshot),
                    unit_price: Some(l.unit_price),
                    discount: match l.discount_kind.as_str() {
                        "percent_bps" => PreviewDiscount::PercentBps(l.discount_value),
                        "amount_paise" => PreviewDiscount::Amount(l.discount_amount),
                        _ => PreviewDiscount::None,
                    },
                    tax_inclusive: Some(l.tax_inclusive),
                    treatment: Some(l.treatment),
                    itc_eligibility: l.itc_eligibility,
                    itc_reason: l.itc_reason,
                    vendor_part_code: l.vendor_part_code,
                    required_by_date: l.required_by_date,
                    batch_no: l.batch_no,
                    serial_no: l.serial_no,
                    expiry_date: l.expiry_date,
                })
                .collect(),
        },
    )
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct LastPoRateDto {
    pub item_id: String,
    pub unit_price: String,
    pub po_date: String,
    /// Average days from PO date to the linked posted vendor-bill date for this
    /// vendor and item; null when no completed receipt exists.
    pub average_lead_time_days: Option<u32>,
}

/// Last purchase-order rate and typical lead time per item for a vendor (PUR-02).
/// Read-only.
pub fn last_po_rates(
    db: &Database,
    vendor_id: String,
    item_ids: Vec<String>,
) -> Result<Vec<LastPoRateDto>, AppError> {
    let vendor_id = vendor_id.trim().to_owned();
    if vendor_id.is_empty() {
        return Err(field_err("vendor_id", "Select a vendor."));
    }
    let mut item_ids: Vec<String> = item_ids
        .into_iter()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .collect();
    item_ids.sort();
    item_ids.dedup();
    if item_ids.is_empty() {
        return Ok(vec![]);
    }
    if item_ids.len() > 500 {
        return Err(field_err(
            "item_ids",
            "Rate lookup supports at most 500 items at a time.",
        ));
    }

    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let placeholders = (0..item_ids.len())
        .map(|idx| format!("?{}", idx + 2))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "WITH ranked AS (
            SELECT pbl.item_id, pbl.unit_price_paise, pb.bill_date, pb.doc_number,
                   ROW_NUMBER() OVER (
                       PARTITION BY pbl.item_id
                       ORDER BY pb.bill_date DESC, COALESCE(pb.doc_number, '') DESC, pbl.line_no DESC
                   ) AS rn
            FROM purchase_bill_lines pbl
            JOIN purchase_bills pb ON pb.id = pbl.bill_id
            WHERE pb.vendor_id = ?1
              AND pb.doc_type = 'purchase_order'
              AND pbl.item_id IN ({placeholders})
        )
        SELECT item_id, unit_price_paise, bill_date
        FROM ranked WHERE rn = 1
        ORDER BY item_id"
    );
    let mut values: Vec<Value> = Vec::with_capacity(item_ids.len() + 1);
    values.push(Value::Text(vendor_id.clone()));
    values.extend(item_ids.iter().cloned().map(Value::Text));
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("last_po_rates_prepare"))?;
    let base: Vec<(String, i64, String)> = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(|_| AppError::internal("last_po_rates_query"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("last_po_rates_collect"))?;
    drop(stmt);

    // Lead time: source PO date -> linked posted vendor-bill date.
    let lead_sql = format!(
        "SELECT pbl.item_id, po.bill_date, pb.bill_date
         FROM document_line_links dll
         JOIN document_links dl ON dl.id = dll.link_id
         JOIN purchase_bill_lines pbl ON pbl.id = dll.source_line_id
         JOIN purchase_bills po ON po.id = dl.source_doc_id
         JOIN purchase_bills pb ON pb.id = dl.target_doc_id
         WHERE dl.source_doc_type = 'purchase_order'
           AND dl.target_doc_type = 'purchase_bill'
           AND po.doc_type = 'purchase_order'
           AND pb.doc_type = 'purchase_bill'
           AND pb.status = 'posted'
           AND po.vendor_id = ?1
           AND pbl.item_id IN ({placeholders})"
    );
    let mut lead_stmt = conn
        .prepare(&lead_sql)
        .map_err(|_| AppError::internal("last_po_lead_prepare"))?;
    let lead_rows: Vec<(String, String, String)> = lead_stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .map_err(|_| AppError::internal("last_po_lead_query"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("last_po_lead_collect"))?;
    drop(lead_stmt);

    let mut lead_totals: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for (item_id, po_date, bill_date) in lead_rows {
        let Ok(po_date) = chrono::NaiveDate::parse_from_str(&po_date, "%Y-%m-%d") else {
            continue;
        };
        let Ok(bill_date) = chrono::NaiveDate::parse_from_str(&bill_date, "%Y-%m-%d") else {
            continue;
        };
        let days = (bill_date - po_date).num_days().max(0);
        let entry = lead_totals.entry(item_id).or_insert((0, 0));
        entry.0 += days;
        entry.1 += 1;
    }

    Ok(base
        .into_iter()
        .map(|(item_id, unit_price_paise, po_date)| {
            let average_lead_time_days = lead_totals.get(&item_id).map(|(sum, count)| {
                let average = if *count > 0 {
                    (*sum + *count / 2) / *count
                } else {
                    0
                };
                u32::try_from(average.max(0)).unwrap_or(u32::MAX)
            });
            LastPoRateDto {
                item_id,
                unit_price: money_string(unit_price_paise),
                po_date,
                average_lead_time_days,
            }
        })
        .collect())
}

pub fn get_purchase_bill(db: &Database, id: String) -> Result<PurchaseBillDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    query_purchase_bill_by_id(&conn, &id)
}

pub fn check_vendor_invoice_duplicate(
    db: &Database,
    vendor_id: String,
    financial_year_id: String,
    vendor_invoice_no: String,
    doc_type: String,
    exclude_id: Option<String>,
) -> Result<bool, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let trimmed = vendor_invoice_no.trim();
    if trimmed.is_empty() {
        return Ok(false);
    }
    Ok(check_vendor_invoice_unique(
        &conn,
        &financial_year_id,
        &vendor_id,
        &doc_type,
        trimmed,
        exclude_id.as_deref(),
    )
    .is_err())
}

pub fn list_purchase_bills(
    db: &Database,
    input: ListPurchaseBillsInput,
) -> Result<ListPurchaseBillsResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut conditions = Vec::new();
    let mut values: Vec<Value> = Vec::new();

    if let Some(ref fy) = opt_trimmed(input.financial_year_id) {
        conditions.push("financial_year_id = ?".to_string());
        values.push(Value::Text(fy.clone()));
    }
    if let Some(ref dt) = opt_trimmed(input.doc_type)
        && dt != "all"
    {
        conditions.push("doc_type = ?".to_string());
        values.push(Value::Text(dt.clone()));
    }
    if let Some(ref st) = opt_trimmed(input.status)
        && st != "all"
    {
        conditions.push("status = ?".to_string());
        values.push(Value::Text(st.clone()));
    }
    if let Some(ref vid) = opt_trimmed(input.vendor_id) {
        conditions.push("vendor_id = ?".to_string());
        values.push(Value::Text(vid.clone()));
    }
    if let Some(ref df) = opt_trimmed(input.date_from) {
        conditions.push("bill_date >= ?".to_string());
        values.push(Value::Text(df.clone()));
    }
    if let Some(ref dt) = opt_trimmed(input.date_to) {
        conditions.push("bill_date <= ?".to_string());
        values.push(Value::Text(dt.clone()));
    }
    if let Some(ref search) = opt_trimmed(input.search) {
        let pattern = format!("%{}%", search.to_lowercase());
        conditions.push(
            "(lower(COALESCE(doc_number, '')) LIKE ? OR lower(vendor_invoice_no) LIKE ? OR lower(vendor_name_snapshot) LIKE ? OR lower(COALESCE(vendor_gstin_snapshot, '')) LIKE ?)"
                .to_string(),
        );
        values.push(Value::Text(pattern.clone()));
        values.push(Value::Text(pattern.clone()));
        values.push(Value::Text(pattern.clone()));
        values.push(Value::Text(pattern));
    }

    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conditions.join(" AND "))
    };

    let count_sql = format!("SELECT COUNT(*) FROM purchase_bills {where_clause}");
    let total: u32 = conn
        .query_row(&count_sql, rusqlite::params_from_iter(values.iter()), |r| {
            r.get(0)
        })
        .map_err(|_| AppError::internal("count_purchase_bills"))?;

    let order_col = match input.sort_by.as_deref() {
        Some("doc_number") => "doc_number",
        Some("vendor_invoice_no") => "vendor_invoice_no",
        Some("vendor_name") => "vendor_name_snapshot",
        Some("grand_total") => "grand_total_paise",
        Some("eligible_itc") => "eligible_itc_paise",
        Some("vendor_payable") => "vendor_payable_paise",
        Some("status") => "status",
        _ => "bill_date",
    };
    let order_dir = if matches!(input.sort_dir.as_deref(), Some("asc" | "ASC")) {
        "ASC"
    } else {
        "DESC"
    };
    let limit = i64::from(input.limit.unwrap_or(100).clamp(1, 500));
    let offset = i64::from(input.offset.unwrap_or(0));

    let sql = format!(
        "SELECT id, doc_type, doc_number, vendor_invoice_no, vendor_invoice_date, bill_date, due_date,
                vendor_id, vendor_name_snapshot, vendor_gstin_snapshot,
                total_taxable_paise, total_tax_paise, grand_total_paise, vendor_payable_paise,
                eligible_itc_paise, blocked_itc_17_5_paise, is_reverse_charge, status,
                workflow_status, expected_delivery_date
         FROM purchase_bills
         {where_clause}
         ORDER BY {order_col} {order_dir}, created_at {order_dir}, id {order_dir}
         LIMIT ? OFFSET ?"
    );
    let mut qvals = values;
    qvals.push(Value::Integer(limit));
    qvals.push(Value::Integer(offset));

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("list_purchase_bills"))?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(qvals.iter()), |r| {
            Ok(PurchaseBillSummaryDto {
                id: r.get(0)?,
                doc_type: r.get(1)?,
                doc_number: r.get(2)?,
                vendor_invoice_no: r.get(3)?,
                vendor_invoice_date: r.get(4)?,
                bill_date: r.get(5)?,
                due_date: r.get(6)?,
                vendor_id: r.get(7)?,
                vendor_name_snapshot: r.get(8)?,
                vendor_gstin_snapshot: r.get(9)?,
                total_taxable: money_string(r.get::<_, i64>(10)?),
                total_tax: money_string(r.get::<_, i64>(11)?),
                grand_total: money_string(r.get::<_, i64>(12)?),
                vendor_payable: money_string(r.get::<_, i64>(13)?),
                eligible_itc: money_string(r.get::<_, i64>(14)?),
                blocked_itc_17_5: money_string(r.get::<_, i64>(15)?),
                is_reverse_charge: r.get::<_, i64>(16)? != 0,
                status: r.get(17)?,
                workflow_status: r.get(18)?,
                expected_delivery_date: r.get(19)?,
                overdue: false,
            })
        })
        .map_err(|_| AppError::internal("list_purchase_bills"))?;

    let mut items = Vec::new();
    for r in rows {
        items.push(r.map_err(|_| AppError::internal("list_purchase_bills"))?);
    }
    // The overdue flag needs derived pending quantity, so fill it after the
    // row scan rather than adding a correlated aggregate to every list query.
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    for item in &mut items {
        if item.doc_type == "purchase_order"
            && item
                .expected_delivery_date
                .as_deref()
                .is_some_and(|date| date < today.as_str())
        {
            let (has_pending, _) = crate::services::documents::po_pending_summary(&conn, &item.id)?;
            item.overdue = has_pending;
        }
    }
    Ok(ListPurchaseBillsResult { items, total })
}
