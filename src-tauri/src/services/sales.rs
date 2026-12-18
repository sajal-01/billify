// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Sales invoices, credit notes, and debit notes backend services.
//!
//! Enforces:
//! - Server-authoritative recalculation using `billing_core::tax` (client totals ignored).
//! - Full party, supplier, and item snapshots persisted at draft/issue time.
//! - Atomic gapless numbering per `(series, financial_year, device_id)` using
//!   `TransactionBehavior::Immediate`.
//! - Financial-year lock (`is_locked = 1`) and calendar-range enforcement.
//! - Immutability of issued/cancelled documents (mirrored by SQLite triggers in `0004.sql`).

use crate::{
    db::Database,
    services::{
        AppError,
        audit::record_audit,
        einvoice_snapshot,
        gst_preview::{PreviewDiscount, PreviewHsnSummaryRow, map_hsn_summary_rows},
        inventory::{SalesStockEvent, apply_sales_stock_hook},
    },
};
use billing_core::{
    Decimal, amount_in_words_inr,
    gstin::{is_valid_gst_state_code, validate_gstin},
    money_string, parse_money,
    tax::{
        BuyerType, Discount, DiscountStep, DocumentKind, InvoiceInput, LineInput, LineResult,
        RegistrationType, TaxRegime, TaxTreatment, calculate_invoice, summarize_hsn_rows,
    },
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params, types::Value};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{collections::BTreeMap, str::FromStr};

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct InvoiceTransport {
    pub transporter_name: Option<String>,
    pub transporter_id: Option<String>,
    /// `"road"` | `"rail"` | `"air"` | `"ship"`
    pub transport_mode: Option<String>,
    pub vehicle_no: Option<String>,
    /// `"regular"` | `"over_dimensional"`
    pub vehicle_type: Option<String>,
    pub driver_name: Option<String>,
    pub driver_mobile: Option<String>,
    /// `"lr"` | `"rr"` | `"awb"` | `"bl"`
    pub transport_doc_type: Option<String>,
    pub transport_doc_no: Option<String>,
    pub transport_doc_date: Option<String>,
    pub dispatch_from: Option<String>,
    pub destination: Option<String>,
    pub eway_bill_no: Option<String>,
    pub eway_bill_valid_until: Option<String>,
    pub supplier_ref: Option<String>,
    pub other_ref: Option<String>,
    pub distance_km: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SalesInvoiceLineInput {
    pub item_id: String,
    /// Decimal string up to 3 decimal places (`> 0`).
    pub quantity: String,
    /// Optional alternate unit code; base unit when `None`.
    #[serde(default)]
    pub unit_code: Option<String>,
    /// Optional decimal rupee price override; uses catalog `sale_price` when `None`.
    pub unit_price: Option<String>,
    pub discount: PreviewDiscount,
    /// Optional override; uses catalog `tax_inclusive` when `None`.
    pub tax_inclusive: Option<bool>,
    /// `"taxable"` | `"exempt"` | `"nil_rated"` | `"zero_rated"` | `"non_gst"`
    pub treatment: Option<String>,
    /// Quotation optional/alternative line: printed but excluded from totals.
    #[serde(default)]
    pub is_optional: Option<bool>,
    /// Dispatch / quotation line extras stored since migration 0021.
    #[serde(default)]
    pub packages: Option<u32>,
    #[serde(default)]
    pub gross_weight: Option<String>,
    #[serde(default)]
    pub net_weight: Option<String>,
    #[serde(default)]
    pub batch_no: Option<String>,
    #[serde(default)]
    pub serial_no: Option<String>,
    #[serde(default)]
    pub expiry_date: Option<String>,
    #[serde(default)]
    pub condition_note: Option<String>,
    /// Discount steps resolved from schemes, in application order.
    #[serde(default)]
    pub scheme_discount_steps: Option<Vec<DiscountStepInput>>,
}

/// One scheme discount step sent by the editor. A compound discount is these
/// steps in order; a single step behaves exactly like a plain percentage.
#[derive(Debug, Clone, Deserialize, Type)]
pub struct DiscountStepInput {
    /// `percent_bps` | `amount_paise`
    pub kind: String,
    pub value: u32,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SalesInvoiceInput {
    /// `"sales_invoice"` | `"credit_note"` | `"debit_note"`
    pub doc_type: String,
    pub linked_invoice_id: Option<String>,
    pub note_reason: Option<String>,
    pub series_id: Option<String>,
    /// Calendar date `YYYY-MM-DD` within the target financial year.
    pub doc_date: String,
    pub due_date: Option<String>,
    pub financial_year_id: String,
    /// Godown whose stock this document moves. NULL selects the default godown.
    pub warehouse_id: Option<String>,
    pub party_id: String,
    /// `"registered"` | `"unregistered"` | `"export_with_payment"` | `"export_without_payment"` | `"sez_with_payment"` | `"sez_without_payment"`
    pub buyer_type: Option<String>,
    /// Optional P03 supply classification. When omitted, derived from `buyer_type`.
    pub supply_type: Option<String>,
    pub place_of_supply_state_code: Option<String>,
    pub place_of_supply_reason: Option<String>,
    pub customer_po_no: Option<String>,
    pub customer_po_date: Option<String>,
    pub challan_ref: Option<String>,
    /// `"cash"` | `"upi"` | `"cheque"` | `"neft_rtgs"` | `"credit"`
    pub payment_mode: Option<String>,
    pub declaration_text: Option<String>,
    pub jurisdiction_text: Option<String>,
    pub cheque_note: Option<String>,
    /// Optional amount received at issue, as a decimal rupee string.
    pub received_now: Option<String>,
    pub transport: Option<InvoiceTransport>,
    pub is_reverse_charge: bool,
    pub round_off_enabled: bool,
    pub notes: Option<String>,
    pub idempotency_key: Option<String>,
    /// Optional client preview grand total; ignored for calculation, triggers safe warn log on drift.
    pub client_expected_grand_total: Option<String>,
    /// Optional salesman/broker (B14 ORD-02). Stored on the document; commission is report-only.
    #[serde(default)]
    pub salesman_id: Option<String>,
    /// Optional cost centre / project tag (B14 ORD-03). Reporting only.
    #[serde(default)]
    pub cost_centre_id: Option<String>,
    pub lines: Vec<SalesInvoiceLineInput>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SalesInvoiceLineDto {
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
    /// Quotation optional/alternative line: printed but excluded from totals.
    pub is_optional: bool,
    pub packages: Option<u32>,
    pub gross_weight: Option<String>,
    pub net_weight: Option<String>,
    pub batch_no: Option<String>,
    pub serial_no: Option<String>,
    pub expiry_date: Option<String>,
    pub condition_note: Option<String>,
    /// Why this line was priced as it was: `manual` | `item_price` |
    /// `party_item_price` | `party_price_list` | `default_price_list`.
    pub price_source: Option<String>,
    pub price_list_id: Option<String>,
    pub scheme_id: Option<String>,
    pub scheme_label: Option<String>,
    /// The ordered discount steps, so a reader can replay the calculation.
    pub discount_detail: Vec<DiscountStepDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct DiscountStepDto {
    pub kind: String,
    pub value: u32,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SalesInvoiceDto {
    pub id: String,
    pub doc_type: String,
    pub linked_invoice_id: Option<String>,
    pub linked_invoice_number: Option<String>,
    pub linked_invoice_date: Option<String>,
    pub note_reason: Option<String>,
    pub series_id: String,
    pub doc_number: Option<String>,
    pub doc_date: String,
    pub due_date: Option<String>,
    pub financial_year_id: String,
    pub business_id: String,
    /// Resolved godown this document moves stock in (NULL for non-stock documents).
    pub warehouse_id: Option<String>,
    pub warehouse_name: Option<String>,
    pub party_id: String,
    pub buyer_type: String,
    pub supply_type: String,
    pub supplier_gstin: Option<String>,
    pub supplier_state_code: String,
    pub supplier_registration_type: String,
    pub party_name_snapshot: String,
    pub party_gstin_snapshot: Option<String>,
    pub party_pan_snapshot: Option<String>,
    pub party_billing_address_snapshot: Option<String>,
    pub party_billing_state_code_snapshot: Option<String>,
    pub party_shipping_address_snapshot: Option<String>,
    pub party_shipping_state_code_snapshot: Option<String>,
    pub place_of_supply_state_code: String,
    pub place_of_supply_reason: Option<String>,
    pub document_kind: String,
    pub tax_regime: String,
    pub is_reverse_charge: bool,
    pub round_off_enabled: bool,
    pub customer_po_no: Option<String>,
    pub customer_po_date: Option<String>,
    pub challan_ref: Option<String>,
    pub payment_mode: Option<String>,
    pub declaration_text: Option<String>,
    pub jurisdiction_text: Option<String>,
    pub cheque_note: Option<String>,
    pub received_now: String,
    /// Cash, TDS and settlement discount allocated by posted, non-reversed receipts.
    pub settled_amount: String,
    /// `grand_total - settled_amount`, floored at zero, in integer paise.
    pub balance_due: String,
    pub transport: Option<InvoiceTransport>,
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
    pub hsn_summary: Vec<PreviewHsnSummaryRow>,
    pub notes: Option<String>,
    pub status: String,
    pub issued_at: Option<String>,
    pub cancelled_at: Option<String>,
    pub cancel_reason: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub lines: Vec<SalesInvoiceLineDto>,
    /// Present only when the invoice carries construction work billing data.
    pub construction: Option<crate::services::construction::ConstructionInvoiceDto>,
    /// Commercial workflow state (sent, paid, expired, converted, …). Always
    /// present so the UI can render the status badge without a second call.
    pub workflow_status: String,
    /// True when a quotation/proforma is past its validity but still open.
    pub workflow_expired: bool,
    /// Commercial statuses this document may move to next.
    pub allowed_workflow_transitions: Vec<String>,
    /// True when this document has been converted into another document.
    pub has_successor: bool,
    /// Commercial detail snapshot for quotation / proforma / challan.
    pub commercial: Option<crate::services::documents::CommercialDetailsDto>,
    /// True for a draft created by the in-app assistant and not yet edited by
    /// the user. Drives the "Created by assistant" badge.
    pub created_by_agent: bool,
    pub salesman_id: Option<String>,
    pub salesman_name: Option<String>,
    pub cost_centre_id: Option<String>,
    pub cost_centre_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SalesInvoiceSummaryDto {
    pub id: String,
    pub doc_type: String,
    pub linked_invoice_id: Option<String>,
    pub doc_number: Option<String>,
    pub doc_date: String,
    pub due_date: Option<String>,
    pub party_id: String,
    pub party_name_snapshot: String,
    pub party_gstin_snapshot: Option<String>,
    pub total_taxable: String,
    pub total_tax: String,
    pub grand_total: String,
    pub status: String,
    /// Commercial lifecycle state, so lists can filter quotations/proformas.
    pub workflow_status: String,
    /// Validity date for quotations/proformas, null otherwise.
    pub valid_until: Option<String>,
    /// True when an open quotation/proforma is past its validity date.
    pub expired: bool,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    /// True when the document was created by the assistant and not yet saved
    /// by a user. Used for the "Created by assistant" badge and filter.
    pub created_by_agent: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListSalesInvoicesInput {
    pub financial_year_id: Option<String>,
    /// `"all"` | `"sales_invoice"` | `"credit_note"` | `"debit_note"`
    pub doc_type: Option<String>,
    /// `"all"` | `"draft"` | `"issued"` | `"cancelled"`
    pub status: Option<String>,
    /// Optional commercial workflow filter (draft, sent, accepted, paid,
    /// expired, converted, delivered, approved, partially_received, closed, …)
    /// or `"all"`.
    pub workflow_status: Option<String>,
    pub party_id: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub min_amount: Option<String>,
    pub max_amount: Option<String>,
    pub search: Option<String>,
    /// Optional construction project filter.
    pub project_id: Option<String>,
    pub sort_by: Option<String>,
    pub sort_dir: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ListSalesInvoicesResult {
    pub items: Vec<SalesInvoiceSummaryDto>,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct LastSaleRateDto {
    pub item_id: String,
    pub unit_price: String,
    pub doc_date: String,
    pub doc_number: String,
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

fn validation_error(fields: BTreeMap<String, String>, message: &str) -> AppError {
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: message.into(),
        fields: Some(fields),
    }
}

fn field_err(field: &str, msg: impl Into<String>) -> AppError {
    let mut fields = BTreeMap::new();
    let message = msg.into();
    fields.insert(field.to_owned(), message.clone());
    validation_error(fields, &message)
}

fn device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

fn is_valid_date(s: &str) -> bool {
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}

fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

struct BusinessSnapshot {
    id: String,
    gstin: Option<String>,
    state_code: String,
    registration_type: String,
}

struct PartySnapshot {
    id: String,
    name: String,
    gstin: Option<String>,
    pan: Option<String>,
    billing_address: Option<String>,
    billing_state_code: Option<String>,
    shipping_address: Option<String>,
    shipping_state_code: Option<String>,
}

#[derive(Clone)]
struct ItemSnapshot {
    id: String,
    name: String,
    sku: Option<String>,
    hsn_sac_id: Option<String>,
    hsn_sac_code: String,
    unit_code: String,
    is_service: bool,
    tax_rate_id: Option<String>,
    gst_rate_bps: i64,
    cess_bps: i64,
    tax_inclusive: bool,
    mrp_inclusive: bool,
}

fn load_business_snapshot(conn: &Connection) -> Result<BusinessSnapshot, AppError> {
    conn.query_row(
        "SELECT id, gstin, state_code, registration_type
         FROM business_profile WHERE is_active = 1 LIMIT 1",
        [],
        |r| {
            Ok(BusinessSnapshot {
                id: r.get(0)?,
                gstin: r.get(1)?,
                state_code: r
                    .get::<_, Option<String>>(2)?
                    .unwrap_or_else(|| "27".into()),
                registration_type: r.get(3)?,
            })
        },
    )
    .optional()
    .map_err(|_| AppError::internal("load_business"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Business profile must be configured before creating invoices.".into(),
        fields: None,
    })
}

fn load_and_check_fy(
    conn: &Connection,
    fy_id: &str,
    doc_date: &str,
) -> Result<(String, String), AppError> {
    let row: Option<(String, String, bool)> = conn
        .query_row(
            "SELECT start_date, end_date, is_locked FROM financial_years WHERE id = ?1",
            [fy_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)),
        )
        .optional()
        .map_err(|_| AppError::internal("load_fy"))?;

    let Some((start_date, end_date, is_locked)) = row else {
        return Err(field_err("financial_year_id", "Financial year not found."));
    };
    if is_locked {
        return Err(AppError {
            code: "FY_LOCKED".into(),
            message: "This financial year is locked and cannot be modified.".into(),
            fields: None,
        });
    }
    if doc_date < start_date.as_str() || doc_date > end_date.as_str() {
        return Err(field_err(
            "doc_date",
            "Document date falls outside the selected financial year.",
        ));
    }
    Ok((start_date, end_date))
}

fn join_addr(
    l1: Option<String>,
    l2: Option<String>,
    city: Option<String>,
    state: Option<String>,
    pin: Option<String>,
) -> Option<String> {
    let parts: Vec<String> = [l1, l2, city, state, pin].into_iter().flatten().collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(", "))
    }
}

fn load_party_snapshot(conn: &Connection, party_id: &str) -> Result<PartySnapshot, AppError> {
    conn.query_row(
        "SELECT id, name, gstin, pan,
                billing_address_line1, billing_address_line2, billing_city, billing_state_code, billing_pincode,
                shipping_address_line1, shipping_address_line2, shipping_city, shipping_state_code, shipping_pincode
         FROM parties WHERE id = ?1 AND is_active = 1",
        [party_id],
        |r| {
            let b_state: Option<String> = r.get(7)?;
            let s_state: Option<String> = r.get(12)?;
            Ok(PartySnapshot {
                id: r.get(0)?,
                name: r.get(1)?,
                gstin: r.get(2)?,
                pan: r.get(3)?,
                billing_address: join_addr(r.get(4)?, r.get(5)?, r.get(6)?, b_state.clone(), r.get(8)?),
                billing_state_code: b_state,
                shipping_address: join_addr(r.get(9)?, r.get(10)?, r.get(11)?, s_state.clone(), r.get(13)?),
                shipping_state_code: s_state,
            })
        },
    )
    .optional()
    .map_err(|_| AppError::internal("load_party"))?
    .ok_or_else(|| field_err("party_id", "Selected active party was not found."))
}

fn load_item_snapshot(
    conn: &Connection,
    item_id: &str,
    idx: usize,
    on_date: &str,
) -> Result<ItemSnapshot, AppError> {
    let mut snapshot = conn
        .query_row(
            "SELECT i.id, i.name, i.sku, COALESCE(h.code, ''), i.unit_code, i.is_service,
                    COALESCE(t.rate_bps, 0), COALESCE(t.cess_bps, 0),
                    i.tax_inclusive, i.hsn_sac_id, i.tax_rate_id, i.mrp_inclusive
             FROM items i
             LEFT JOIN hsn_sac_master h ON h.id = i.hsn_sac_id
             LEFT JOIN tax_rates t ON t.id = i.tax_rate_id
             WHERE i.id = ?1 AND i.is_active = 1",
            [item_id],
            |r| {
                Ok(ItemSnapshot {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    sku: r.get(2)?,
                    hsn_sac_code: r.get(3)?,
                    unit_code: r.get(4)?,
                    is_service: r.get::<_, i64>(5)? != 0,
                    gst_rate_bps: r.get(6)?,
                    cess_bps: r.get(7)?,
                    tax_inclusive: r.get::<_, i64>(8)? != 0,
                    hsn_sac_id: r.get(9)?,
                    tax_rate_id: r.get(10)?,
                    mrp_inclusive: r.get::<_, i64>(11)? != 0,
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("load_item"))?
        .ok_or_else(|| field_err(&format!("lines.{idx}.item_id"), "Active item not found."))?;

    // Effective-dated GST rate: the newest row on or before the document date wins.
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

fn resolve_series_id(
    conn: &Connection,
    series_id: Option<&str>,
    doc_type: &str,
    fy_id: &str,
) -> Result<String, AppError> {
    if let Some(sid) = series_id {
        let ok: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM document_series WHERE id = ?1 AND financial_year_id = ?2 AND doc_type = ?3)",
                params![sid, fy_id, doc_type],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("check_series"))?;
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
        params![fy_id, doc_type],
        |r| r.get(0),
    )
    .optional()
    .map_err(|_| AppError::internal("find_series"))?
    .ok_or_else(|| {
        field_err(
            "series_id",
            "No document series configured for this financial year.",
        )
    })
}

fn parse_registration_type(s: &str) -> Result<RegistrationType, AppError> {
    match s {
        "regular" => Ok(RegistrationType::Regular),
        "composition" => Ok(RegistrationType::Composition),
        "unregistered" => Ok(RegistrationType::Unregistered),
        _ => Err(AppError::internal("invalid_registration_type")),
    }
}

fn parse_buyer_type(s: &str) -> Result<BuyerType, AppError> {
    match s {
        "registered" => Ok(BuyerType::Registered),
        "unregistered" => Ok(BuyerType::Unregistered),
        "export_with_payment" => Ok(BuyerType::ExportWithPayment),
        "export_without_payment" => Ok(BuyerType::ExportWithoutPayment),
        "sez_with_payment" => Ok(BuyerType::SezWithPayment),
        "sez_without_payment" => Ok(BuyerType::SezWithoutPayment),
        _ => Err(field_err("buyer_type", "Invalid buyer type.")),
    }
}

fn supply_type_for_buyer_type(buyer_type: &str) -> &'static str {
    match buyer_type {
        "unregistered" => "b2c",
        "export_with_payment" | "export_without_payment" => "export",
        "sez_with_payment" | "sez_without_payment" => "sez",
        _ => "b2b",
    }
}

fn default_buyer_type_for_supply(supply_type: &str, has_gstin: bool) -> &'static str {
    match supply_type {
        "b2c" => "unregistered",
        "sez" => "sez_without_payment",
        "export" => "export_without_payment",
        "nil_rated" if !has_gstin => "unregistered",
        _ => "registered",
    }
}

fn buyer_type_matches_supply_type(supply_type: &str, buyer_type: &str) -> bool {
    match supply_type {
        "b2b" | "deemed_export" => buyer_type == "registered",
        "b2c" => buyer_type == "unregistered",
        "sez" => matches!(buyer_type, "sez_with_payment" | "sez_without_payment"),
        "export" => matches!(buyer_type, "export_with_payment" | "export_without_payment"),
        "nil_rated" => matches!(buyer_type, "registered" | "unregistered"),
        _ => false,
    }
}

fn normalize_transport(
    input: Option<&InvoiceTransport>,
) -> Result<Option<InvoiceTransport>, AppError> {
    let Some(raw) = input else {
        return Ok(None);
    };
    let transport = InvoiceTransport {
        transporter_name: opt_trimmed(raw.transporter_name.clone()),
        transporter_id: opt_trimmed(raw.transporter_id.clone()).map(|v| v.to_uppercase()),
        transport_mode: opt_trimmed(raw.transport_mode.clone()).map(|v| v.to_lowercase()),
        vehicle_no: opt_trimmed(raw.vehicle_no.clone()).map(|v| {
            v.chars()
                .filter(|c| !c.is_whitespace() && *c != '-')
                .collect::<String>()
                .to_uppercase()
        }),
        vehicle_type: opt_trimmed(raw.vehicle_type.clone()).map(|v| v.to_lowercase()),
        driver_name: opt_trimmed(raw.driver_name.clone()),
        driver_mobile: opt_trimmed(raw.driver_mobile.clone()),
        transport_doc_type: opt_trimmed(raw.transport_doc_type.clone()).map(|v| v.to_lowercase()),
        transport_doc_no: opt_trimmed(raw.transport_doc_no.clone()),
        transport_doc_date: opt_trimmed(raw.transport_doc_date.clone()),
        dispatch_from: opt_trimmed(raw.dispatch_from.clone()),
        destination: opt_trimmed(raw.destination.clone()),
        eway_bill_no: opt_trimmed(raw.eway_bill_no.clone()),
        eway_bill_valid_until: opt_trimmed(raw.eway_bill_valid_until.clone()),
        supplier_ref: opt_trimmed(raw.supplier_ref.clone()),
        other_ref: opt_trimmed(raw.other_ref.clone()),
        distance_km: raw.distance_km,
    };

    for (field, value) in [
        (
            "transport_doc_date",
            transport.transport_doc_date.as_deref(),
        ),
        (
            "eway_bill_valid_until",
            transport.eway_bill_valid_until.as_deref(),
        ),
    ] {
        if value.is_some_and(|date| !is_valid_date(date)) {
            return Err(field_err(field, "Use YYYY-MM-DD format."));
        }
    }
    if let Some(mode) = transport.transport_mode.as_deref()
        && !matches!(mode, "road" | "rail" | "air" | "ship")
    {
        return Err(field_err(
            "transport.transport_mode",
            "Invalid transport mode.",
        ));
    }
    if let Some(vehicle_type) = transport.vehicle_type.as_deref()
        && !matches!(vehicle_type, "regular" | "over_dimensional")
    {
        return Err(field_err("transport.vehicle_type", "Invalid vehicle type."));
    }
    if let Some(doc_type) = transport.transport_doc_type.as_deref()
        && !matches!(doc_type, "lr" | "rr" | "awb" | "bl")
    {
        return Err(field_err(
            "transport.transport_doc_type",
            "Invalid transport document type.",
        ));
    }
    if let Some(distance) = transport.distance_km
        && !(1..=4000).contains(&distance)
    {
        return Err(field_err(
            "transport.distance_km",
            "Distance must be between 1 and 4000 km.",
        ));
    }
    let empty = transport.transporter_name.is_none()
        && transport.transporter_id.is_none()
        && transport.transport_mode.is_none()
        && transport.vehicle_no.is_none()
        && transport.vehicle_type.is_none()
        && transport.driver_name.is_none()
        && transport.driver_mobile.is_none()
        && transport.transport_doc_type.is_none()
        && transport.transport_doc_no.is_none()
        && transport.transport_doc_date.is_none()
        && transport.dispatch_from.is_none()
        && transport.destination.is_none()
        && transport.eway_bill_no.is_none()
        && transport.eway_bill_valid_until.is_none()
        && transport.supplier_ref.is_none()
        && transport.other_ref.is_none()
        && transport.distance_km.is_none();
    if empty {
        return Ok(None);
    }
    Ok(Some(transport))
}

/// Rebuilds a line's discount from its stored snapshot. A compound discount is
/// stored in `discount_detail`; a single-step discount falls back to the legacy
/// `discount_kind` / `discount_value` pair. Used wherever a draft or a converted
/// document is recomputed, so a compound never collapses to "none".
fn discount_from_line(l: &SalesInvoiceLineDto) -> PreviewDiscount {
    if l.discount_detail.len() > 1 {
        return PreviewDiscount::Compound(
            l.discount_detail
                .iter()
                .filter_map(|step| match step.kind.as_str() {
                    "percent_bps" => Some(
                        crate::services::gst_preview::PreviewDiscountStep::PercentBps(step.value),
                    ),
                    "amount_paise" => {
                        Some(crate::services::gst_preview::PreviewDiscountStep::Amount(
                            money_string(i64::from(step.value)),
                        ))
                    }
                    _ => None,
                })
                .collect(),
        );
    }
    match l.discount_kind.as_str() {
        "percent_bps" => PreviewDiscount::PercentBps(l.discount_value),
        "amount_paise" => PreviewDiscount::Amount(l.discount_amount.clone()),
        _ => PreviewDiscount::None,
    }
}

/// The configured GST treatment for a scheme's free line, defaulting to the
/// item's own rate until the CA confirms otherwise.
fn scheme_free_treatment(conn: &Connection, scheme_id: Option<&str>) -> Result<String, AppError> {
    let Some(scheme_id) = scheme_id else {
        return Ok("same_as_item".into());
    };
    conn.query_row(
        "SELECT free_line_gst_treatment FROM schemes WHERE id = ?1",
        [scheme_id],
        |r| r.get(0),
    )
    .optional()
    .map_err(|_| AppError::internal("scheme_free_treatment"))
    .map(|v| v.unwrap_or_else(|| "same_as_item".to_owned()))
}

fn parse_treatment(s: &str, idx: usize) -> Result<TaxTreatment, AppError> {
    match s {
        "taxable" => Ok(TaxTreatment::Taxable),
        "exempt" => Ok(TaxTreatment::Exempt),
        "nil_rated" => Ok(TaxTreatment::NilRated),
        "zero_rated" => Ok(TaxTreatment::ZeroRated),
        "non_gst" => Ok(TaxTreatment::NonGst),
        _ => Err(field_err(
            &format!("lines.{idx}.treatment"),
            "Invalid tax treatment.",
        )),
    }
}

struct PreparedLine {
    item: ItemSnapshot,
    quantity_str: String,
    unit_code: String,
    unit_ratio_thousandths: i64,
    base_quantity_thousandths: i64,
    discount_kind: String,
    discount_value: i64,
    tax_inclusive: bool,
    treatment_str: String,
    is_optional: bool,
    packages: Option<i64>,
    gross_weight: Option<String>,
    net_weight: Option<String>,
    batch_no: Option<String>,
    serial_no: Option<String>,
    expiry_date: Option<String>,
    condition_note: Option<String>,
    price_source: String,
    price_list_id: Option<String>,
    scheme_id: Option<String>,
    scheme_label: Option<String>,
    discount_detail: Vec<DiscountStepDto>,
}

struct ComputedInvoice {
    business: BusinessSnapshot,
    party: PartySnapshot,
    series_id: String,
    doc_type: String,
    linked_invoice_id: Option<String>,
    note_reason: Option<String>,
    buyer_type_str: String,
    supply_type_str: String,
    pos_state_code: String,
    pos_reason: Option<String>,
    customer_po_no: Option<String>,
    customer_po_date: Option<String>,
    challan_ref: Option<String>,
    payment_mode: Option<String>,
    declaration_text: Option<String>,
    jurisdiction_text: Option<String>,
    cheque_note: Option<String>,
    received_now_paise: i64,
    transport: Option<InvoiceTransport>,
    document_kind_str: String,
    tax_regime_str: String,
    prepared_lines: Vec<PreparedLine>,
    calc: billing_core::tax::InvoiceResult,
}

pub(crate) fn is_posting_sales_doc_type(doc_type: &str) -> bool {
    matches!(doc_type, "sales_invoice" | "credit_note" | "debit_note")
}

/// True when this document was converted from a source that already moved
/// stock (recorded on `document_links.moved_stock`).
fn converted_stock_already_moved(conn: &Connection, id: &str) -> Result<bool, AppError> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM document_links WHERE target_doc_id = ?1 AND moved_stock = 1)",
        [id],
        |r| r.get::<_, i64>(0).map(|v| v != 0),
    )
    .map_err(|_| AppError::internal("converted_stock_flag"))
}

/// Validate a draft without writing, through the same authoritative
/// computation the save path uses. Agent tools call this rather than
/// reimplementing tax, party or series rules.
pub(crate) fn validate_sales_input(
    conn: &Connection,
    input: &SalesInvoiceInput,
) -> Result<(), AppError> {
    compute_authoritative_invoice(conn, input, false).map(|_| ())
}

fn compute_authoritative_invoice(
    conn: &Connection,
    input: &SalesInvoiceInput,
    require_lines: bool,
) -> Result<ComputedInvoice, AppError> {
    let doc_type = input.doc_type.trim().to_owned();
    if !matches!(
        doc_type.as_str(),
        "sales_invoice"
            | "credit_note"
            | "debit_note"
            | "proforma_invoice"
            | "quotation"
            | "delivery_challan"
            | "sales_order"
    ) {
        return Err(field_err("doc_type", "Invalid sales document type."));
    }

    if let Some(salesman_id) = opt_trimmed(input.salesman_id.clone()) {
        let ok: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM salesmen WHERE id = ?1 AND is_active = 1)",
                [&salesman_id],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("salesman_check"))?;
        if !ok {
            return Err(field_err(
                "salesman_id",
                "Select an active salesman or broker.",
            ));
        }
    }
    if let Some(cc_id) = opt_trimmed(input.cost_centre_id.clone()) {
        let ok: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM cost_centres WHERE id = ?1 AND is_active = 1)",
                [&cc_id],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("cost_centre_check"))?;
        if !ok {
            return Err(field_err("cost_centre_id", "Select an active cost centre."));
        }
    }

    if !is_valid_date(&input.doc_date) {
        return Err(field_err("doc_date", "Use YYYY-MM-DD format."));
    }
    if let Some(ref dd) = input.due_date
        && !dd.trim().is_empty()
    {
        if !is_valid_date(dd.trim()) {
            return Err(field_err("due_date", "Use YYYY-MM-DD format."));
        }
        if dd.trim() < input.doc_date.as_str() {
            return Err(field_err(
                "due_date",
                "Due date cannot be earlier than document date.",
            ));
        }
    }

    load_and_check_fy(conn, &input.financial_year_id, &input.doc_date)?;

    let linked_id = opt_trimmed(input.linked_invoice_id.clone());
    if !matches!(doc_type.as_str(), "credit_note" | "debit_note") && linked_id.is_some() {
        return Err(field_err(
            "linked_invoice_id",
            "Only credit and debit notes can link to an invoice.",
        ));
    }
    if matches!(doc_type.as_str(), "credit_note" | "debit_note") {
        let Some(ref lid) = linked_id else {
            return Err(field_err(
                "linked_invoice_id",
                "Credit and debit notes must reference an issued sales invoice.",
            ));
        };
        let linked_row: Option<(String, String, String, String)> = conn
            .query_row(
                "SELECT doc_type, status, doc_date, party_id FROM sales_invoices WHERE id = ?1",
                [lid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("load_linked_invoice"))?;
        let Some((l_type, l_status, l_date, l_party)) = linked_row else {
            return Err(field_err("linked_invoice_id", "Linked invoice not found."));
        };
        if l_type != "sales_invoice" || l_status != "issued" {
            return Err(field_err(
                "linked_invoice_id",
                "Linked document must be an issued sales invoice.",
            ));
        }
        if input.doc_date < l_date {
            return Err(field_err(
                "doc_date",
                "Note date cannot precede the linked invoice date.",
            ));
        }
        if l_party != input.party_id {
            return Err(field_err(
                "party_id",
                "Note party must match the linked invoice party.",
            ));
        }
    }

    let business = load_business_snapshot(conn)?;
    let party = load_party_snapshot(conn, &input.party_id)?;
    let series_id = resolve_series_id(
        conn,
        opt_trimmed(input.series_id.clone()).as_deref(),
        &doc_type,
        &input.financial_year_id,
    )?;

    let buyer_type_from_input = opt_trimmed(input.buyer_type.clone());
    let supply_type_from_input = opt_trimmed(input.supply_type.clone());
    let derived_supply_type = buyer_type_from_input
        .as_deref()
        .map(supply_type_for_buyer_type)
        .unwrap_or("b2b");
    let supply_type_str = supply_type_from_input.unwrap_or_else(|| derived_supply_type.into());
    if !matches!(
        supply_type_str.as_str(),
        "b2b" | "b2c" | "sez" | "export" | "deemed_export" | "nil_rated"
    ) {
        return Err(field_err("supply_type", "Select a valid supply type."));
    }

    let buyer_type_str = match buyer_type_from_input {
        Some(value) => value,
        None => default_buyer_type_for_supply(&supply_type_str, party.gstin.is_some()).into(),
    };
    if !buyer_type_matches_supply_type(&supply_type_str, &buyer_type_str) {
        return Err(field_err(
            "supply_type",
            "Supply type and buyer GST status do not match.",
        ));
    }
    let buyer_type = parse_buyer_type(&buyer_type_str)?;
    if matches!(supply_type_str.as_str(), "b2b" | "deemed_export") {
        let valid_gstin = party
            .gstin
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_some_and(|value| validate_gstin(&value.to_uppercase()).is_ok());
        if !valid_gstin {
            return Err(field_err(
                "party_id",
                "A B2B or deemed-export invoice requires the buyer's valid GSTIN.",
            ));
        }
    }

    let pos_state_code = opt_trimmed(input.place_of_supply_state_code.clone())
        .or_else(|| party.shipping_state_code.clone())
        .or_else(|| party.billing_state_code.clone())
        .unwrap_or_else(|| business.state_code.clone());
    if !is_valid_gst_state_code(&pos_state_code) {
        return Err(field_err(
            "place_of_supply_state_code",
            "Select a valid GST place-of-supply state code.",
        ));
    }
    let pos_reason = opt_trimmed(input.place_of_supply_reason.clone());
    if let Some(ref bill_to_state) = party.billing_state_code
        && pos_state_code != *bill_to_state
        && pos_reason.is_none()
    {
        return Err(field_err(
            "place_of_supply_reason",
            "Explain why the place of supply differs from the buyer's billing state.",
        ));
    }

    let customer_po_no = opt_trimmed(input.customer_po_no.clone());
    if let Some(ref po) = customer_po_no
        && po.chars().count() > 30
    {
        return Err(field_err(
            "customer_po_no",
            "Customer PO number must be 30 characters or fewer.",
        ));
    }
    let customer_po_date = opt_trimmed(input.customer_po_date.clone());
    if let Some(ref po_date) = customer_po_date
        && !is_valid_date(po_date)
    {
        return Err(field_err(
            "customer_po_date",
            "Use YYYY-MM-DD format for the customer PO date.",
        ));
    }
    let challan_ref = opt_trimmed(input.challan_ref.clone());

    let payment_mode = opt_trimmed(input.payment_mode.clone()).map(|s| s.to_lowercase());
    if let Some(ref mode) = payment_mode
        && !matches!(
            mode.as_str(),
            "cash" | "upi" | "cheque" | "neft_rtgs" | "credit"
        )
    {
        return Err(field_err("payment_mode", "Select a valid payment mode."));
    }

    let declaration_text = opt_trimmed(input.declaration_text.clone());
    let jurisdiction_text = opt_trimmed(input.jurisdiction_text.clone());
    let cheque_note = opt_trimmed(input.cheque_note.clone());
    for (field, value) in [
        ("declaration_text", declaration_text.as_deref()),
        ("jurisdiction_text", jurisdiction_text.as_deref()),
        ("cheque_note", cheque_note.as_deref()),
    ] {
        if value.is_some_and(|text| text.chars().count() > 4000) {
            return Err(field_err(
                field,
                "Printed text must be 4000 characters or fewer.",
            ));
        }
    }

    let received_now_paise = match opt_trimmed(input.received_now.clone()) {
        Some(raw) => parse_money(&raw)
            .map_err(|_| field_err("received_now", "Enter a valid received amount."))?,
        None => 0,
    };
    if received_now_paise < 0 {
        return Err(field_err(
            "received_now",
            "Received amount cannot be negative.",
        ));
    }
    if received_now_paise > 0
        && !payment_mode
            .as_deref()
            .is_some_and(|mode| matches!(mode, "cash" | "upi" | "cheque" | "neft_rtgs"))
    {
        return Err(field_err(
            "payment_mode",
            "Select a non-credit payment mode when an amount is received now.",
        ));
    }
    let transport = normalize_transport(input.transport.as_ref())?;

    if require_lines && input.lines.is_empty() {
        return Err(field_err("lines", "At least one line item is required."));
    }

    let mut prepared_lines = Vec::with_capacity(input.lines.len());
    let mut core_lines = Vec::with_capacity(input.lines.len());

    for (idx, line_in) in input.lines.iter().enumerate() {
        let item = load_item_snapshot(conn, &line_in.item_id, idx, &input.doc_date)?;
        let qty = Decimal::from_str(line_in.quantity.trim())
            .map_err(|_| field_err(&format!("lines.{idx}.quantity"), "Invalid quantity."))?;
        if qty <= Decimal::ZERO || qty.scale() > 3 {
            return Err(field_err(
                &format!("lines.{idx}.quantity"),
                "Quantity must be greater than zero with at most 3 decimal places.",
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
        // B07: a typed price always wins (manual entry is the top precedence).
        // Otherwise resolve through the single price engine, which checks the
        // party-item price, the party's list, the default list, then the item.
        let manual_price = line_in
            .unit_price
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let mut resolved_price: Option<crate::services::pricing::ResolvePriceResult> = None;
        let unit_price_paise = match manual_price {
            Some(s) => parse_money(s).map_err(|_| {
                field_err(&format!("lines.{idx}.unit_price"), "Invalid unit price.")
            })?,
            _ => {
                let resolved = crate::services::pricing::resolve_price_tx(
                    conn,
                    Some(&party.id),
                    &item.id,
                    base_qty_thousandths,
                    &input.doc_date,
                )?;
                let resolved_paise = parse_money(&resolved.unit_price)
                    .map_err(|_| AppError::internal("resolved_price_parse"))?;
                // An alternate unit scales the base price; a resolved price is
                // per base unit, so scale it the same way the item price is.
                let paise = if is_alternate {
                    crate::services::item_rates::scale_price_paise(
                        resolved_paise,
                        unit.ratio_thousandths,
                    )
                } else {
                    resolved_paise
                };
                resolved_price = Some(resolved);
                paise
            }
        };
        // MRP-inclusive items default to inclusive pricing only when no
        // explicit tax-inclusive choice was supplied.
        let default_inclusive = item.tax_inclusive || item.mrp_inclusive;

        // Scheme steps arrive as an ordered list; the manual discount (when
        // present) is the last step, so a typed 5% stacks on top of a scheme.
        let mut steps: Vec<DiscountStep> = Vec::new();
        let mut detail: Vec<DiscountStepDto> = Vec::new();
        if let Some(scheme_steps) = line_in.scheme_discount_steps.as_ref() {
            for (step_idx, step) in scheme_steps.iter().enumerate() {
                match step.kind.trim() {
                    "percent_bps" => {
                        steps.push(DiscountStep::PercentBps(i64::from(step.value)));
                        detail.push(DiscountStepDto {
                            kind: "percent_bps".into(),
                            value: step.value,
                            label: format!("Scheme step {}", step_idx + 1),
                        });
                    }
                    "amount_paise" => {
                        steps.push(DiscountStep::AmountPaise(i64::from(step.value)));
                        detail.push(DiscountStepDto {
                            kind: "amount_paise".into(),
                            value: step.value,
                            label: format!("Scheme step {}", step_idx + 1),
                        });
                    }
                    _ => {
                        return Err(field_err(
                            &format!("lines.{idx}.scheme_discount_steps.{step_idx}.kind"),
                            "Invalid discount step kind.",
                        ));
                    }
                }
            }
        }
        match &line_in.discount {
            PreviewDiscount::None => {}
            PreviewDiscount::PercentBps(bps) => {
                steps.push(DiscountStep::PercentBps(i64::from(*bps)));
                detail.push(DiscountStepDto {
                    kind: "percent_bps".into(),
                    value: *bps,
                    label: "Line discount".into(),
                });
            }
            PreviewDiscount::Amount(amt) => {
                let paise = parse_money(amt.trim()).map_err(|_| {
                    field_err(&format!("lines.{idx}.discount"), "Invalid discount amount.")
                })?;
                steps.push(DiscountStep::AmountPaise(paise));
                detail.push(DiscountStepDto {
                    kind: "amount_paise".into(),
                    value: u32::try_from(paise).unwrap_or(0),
                    label: "Line discount".into(),
                });
            }
            PreviewDiscount::Compound(steps_in) => {
                for step in steps_in {
                    match step {
                        crate::services::gst_preview::PreviewDiscountStep::PercentBps(bps) => {
                            steps.push(DiscountStep::PercentBps(i64::from(*bps)));
                            detail.push(DiscountStepDto {
                                kind: "percent_bps".into(),
                                value: *bps,
                                label: "Line discount".into(),
                            });
                        }
                        crate::services::gst_preview::PreviewDiscountStep::Amount(amt) => {
                            let paise = parse_money(amt.trim()).map_err(|_| {
                                field_err(
                                    &format!("lines.{idx}.discount"),
                                    "Invalid discount amount.",
                                )
                            })?;
                            steps.push(DiscountStep::AmountPaise(paise));
                            detail.push(DiscountStepDto {
                                kind: "amount_paise".into(),
                                value: u32::try_from(paise).unwrap_or(0),
                                label: "Line discount".into(),
                            });
                        }
                    }
                }
            }
        }
        // One step keeps the legacy single-discount storage; two or more become
        // a compound discount applied in order.
        let (discount, discount_kind, discount_value) = match steps.len() {
            0 => (Discount::None, "none".to_owned(), 0),
            1 => match steps[0] {
                DiscountStep::PercentBps(bps) => {
                    (Discount::PercentBps(bps), "percent_bps".into(), bps)
                }
                DiscountStep::AmountPaise(paise) => {
                    (Discount::AmountPaise(paise), "amount_paise".into(), paise)
                }
            },
            _ => {
                let compound =
                    billing_core::tax::CompoundDiscount::new(&steps).ok_or_else(|| {
                        field_err(
                            &format!("lines.{idx}.discount"),
                            "A compound discount takes between one and four steps.",
                        )
                    })?;
                let first = steps[0];
                let (kind, value) = match first {
                    DiscountStep::PercentBps(bps) => ("percent_bps", bps),
                    DiscountStep::AmountPaise(paise) => ("amount_paise", paise),
                };
                (Discount::Compound(compound), kind.into(), value)
            }
        };

        let tax_inclusive = line_in.tax_inclusive.unwrap_or(default_inclusive);
        let treatment_str = line_in
            .treatment
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("taxable")
            .to_owned();
        let treatment = parse_treatment(&treatment_str, idx)?;

        let expiry_date = opt_trimmed(line_in.expiry_date.clone());
        if let Some(ref date) = expiry_date
            && !is_valid_date(date)
        {
            return Err(field_err(
                &format!("lines.{idx}.expiry_date"),
                "Use YYYY-MM-DD format for the expiry date.",
            ));
        }

        let core_line = LineInput {
            is_optional: line_in.is_optional.unwrap_or(false),
            hsn_sac: item.hsn_sac_code.clone(),
            quantity: qty,
            unit_price_paise,
            discount,
            gst_rate_bps: item.gst_rate_bps,
            cess_bps: item.cess_bps,
            tax_inclusive,
            treatment,
        };
        core_lines.push(core_line);
        let free_item = item.clone();
        let free_unit_code = unit.unit_code.clone();
        prepared_lines.push(PreparedLine {
            item,
            quantity_str: qty.normalize().to_string(),
            unit_code: unit.unit_code,
            unit_ratio_thousandths: unit.ratio_thousandths,
            base_quantity_thousandths: base_qty_thousandths,
            discount_kind,
            discount_value,
            tax_inclusive,
            treatment_str,
            is_optional: line_in.is_optional.unwrap_or(false),
            packages: line_in.packages.map(i64::from),
            gross_weight: opt_trimmed(line_in.gross_weight.clone()),
            net_weight: opt_trimmed(line_in.net_weight.clone()),
            batch_no: opt_trimmed(line_in.batch_no.clone()),
            serial_no: opt_trimmed(line_in.serial_no.clone()),
            expiry_date,
            condition_note: opt_trimmed(line_in.condition_note.clone()),
            price_source: match (&resolved_price, manual_price) {
                (Some(resolved), _) => resolved.price_source.clone(),
                (None, Some(_)) => "manual".to_owned(),
                (None, None) => "item_price".to_owned(),
            },
            price_list_id: resolved_price
                .as_ref()
                .and_then(|r| r.price_list_id.clone()),
            scheme_id: resolved_price.as_ref().and_then(|r| r.scheme_id.clone()),
            scheme_label: resolved_price.as_ref().and_then(|r| r.scheme_label.clone()),
            discount_detail: {
                let mut detail = detail;
                // Name the scheme on its own steps when one applied.
                if let Some(label) = resolved_price.as_ref().and_then(|r| r.scheme_label.clone()) {
                    for step in detail.iter_mut() {
                        if step.label.starts_with("Scheme step") {
                            step.label = label.clone();
                        }
                    }
                }
                detail
            },
        });

        // B07: a buy-X-get-Y scheme prints the free quantity as its own line at
        // zero price, so the shopkeeper and the customer both see it. Free
        // lines carry an explicit "0.00" price, which means they are manual and
        // will not re-trigger a scheme when the draft is reissued.
        if manual_price.is_none()
            && let Some(ref resolved) = resolved_price
            && resolved.free_quantity != "0"
            && resolved.free_quantity != "0.000"
        {
            let free_qty = billing_core::stock::parse_quantity_thousandths(&resolved.free_quantity)
                .map_err(|_| AppError::internal("scheme_free_quantity"))?;
            if free_qty > 0 {
                let free_decimal = Decimal::from_i128_with_scale(i128::from(free_qty), 3);
                // The free line follows the scheme's GST treatment. Until the CA
                // confirms it, the default keeps the item's own rate.
                let (free_treatment, free_rate, free_cess) =
                    match scheme_free_treatment(conn, resolved.scheme_id.as_deref())?.as_str() {
                        "zero_rated" => (TaxTreatment::ZeroRated, 0, 0),
                        "exempt" => (TaxTreatment::Exempt, 0, 0),
                        "nil_rated" => (TaxTreatment::NilRated, 0, 0),
                        _ => (
                            TaxTreatment::Taxable,
                            free_item.gst_rate_bps,
                            free_item.cess_bps,
                        ),
                    };
                core_lines.push(LineInput {
                    is_optional: false,
                    hsn_sac: free_item.hsn_sac_code.clone(),
                    quantity: free_decimal,
                    unit_price_paise: 0,
                    discount: Discount::None,
                    gst_rate_bps: free_rate,
                    cess_bps: free_cess,
                    tax_inclusive: false,
                    treatment: free_treatment,
                });
                prepared_lines.push(PreparedLine {
                    item: free_item.clone(),
                    quantity_str: free_decimal.normalize().to_string(),
                    unit_code: free_unit_code.clone(),
                    unit_ratio_thousandths: unit.ratio_thousandths,
                    base_quantity_thousandths: free_qty.saturating_mul(unit.ratio_thousandths)
                        / 1000,
                    discount_kind: "none".into(),
                    discount_value: 0,
                    tax_inclusive: false,
                    treatment_str: match free_treatment {
                        TaxTreatment::ZeroRated => "zero_rated",
                        TaxTreatment::Exempt => "exempt",
                        TaxTreatment::NilRated => "nil_rated",
                        _ => "taxable",
                    }
                    .into(),
                    is_optional: false,
                    packages: None,
                    gross_weight: None,
                    net_weight: None,
                    batch_no: None,
                    serial_no: None,
                    expiry_date: None,
                    condition_note: Some("Scheme free goods".into()),
                    price_source: "scheme_free".to_owned(),
                    price_list_id: None,
                    scheme_id: resolved.scheme_id.clone(),
                    scheme_label: resolved.scheme_label.clone(),
                    discount_detail: Vec::new(),
                });
            }
        }
    }

    let calc = calculate_invoice(&InvoiceInput {
        registration_type: parse_registration_type(&business.registration_type)?,
        supplier_state_code: business.state_code.clone(),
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

    if matches!(buyer_type, BuyerType::Unregistered) && calc.grand_total_paise >= 5_000_000 {
        let buyer_state = party
            .billing_state_code
            .as_deref()
            .map(str::trim)
            .filter(|state| is_valid_gst_state_code(state));
        if buyer_state.is_none() {
            return Err(field_err(
                "party_id",
                "An unregistered-buyer invoice of ₹50,000 or more requires the buyer's state and state code.",
            ));
        }
    }

    if received_now_paise > calc.grand_total_paise {
        return Err(field_err(
            "received_now",
            "Received amount cannot exceed the invoice grand total.",
        ));
    }

    if let Some(ref expected_str) = input.client_expected_grand_total
        && let Ok(expected_paise) = parse_money(expected_str.trim())
        && expected_paise != calc.grand_total_paise
    {
        // Safe static warning only — never log party names, amounts, or PII
        tracing::warn!(
            operation = "invoice_total_mismatch",
            "Client preview total differed from authoritative server calculation"
        );
    }

    let document_kind_str = match calc.document_kind {
        DocumentKind::TaxInvoice => "tax_invoice".into(),
        DocumentKind::BillOfSupply => "bill_of_supply".into(),
        DocumentKind::NonGstInvoice => "non_gst_invoice".into(),
    };
    let tax_regime_str = match calc.tax_regime {
        TaxRegime::IntraStateSgst => "intra_state_sgst".into(),
        TaxRegime::IntraStateUtgst => "intra_state_utgst".into(),
        TaxRegime::InterStateIgst => "inter_state_igst".into(),
        TaxRegime::NoTax => "no_tax".into(),
    };

    Ok(ComputedInvoice {
        business,
        party,
        series_id,
        doc_type,
        linked_invoice_id: linked_id,
        note_reason: opt_trimmed(input.note_reason.clone()),
        buyer_type_str,
        supply_type_str,
        pos_state_code,
        pos_reason,
        customer_po_no,
        customer_po_date,
        challan_ref,
        payment_mode,
        declaration_text,
        jurisdiction_text,
        cheque_note,
        received_now_paise,
        transport,
        document_kind_str,
        tax_regime_str,
        prepared_lines,
        calc,
    })
}

fn write_transport_tx(
    tx: &Connection,
    invoice_id: &str,
    transport: Option<&InvoiceTransport>,
    dev_id: &str,
    now: &str,
) -> Result<(), AppError> {
    let Some(t) = transport else {
        tx.execute(
            "DELETE FROM sales_invoice_transport WHERE invoice_id = ?1",
            [invoice_id],
        )
        .map_err(|_| AppError::internal("delete_invoice_transport"))?;
        return Ok(());
    };
    tx.execute(
        "INSERT INTO sales_invoice_transport (
            invoice_id, transporter_name, transporter_id, transport_mode, vehicle_no,
            vehicle_type, driver_name, driver_mobile, transport_doc_type, transport_doc_no,
            transport_doc_date, dispatch_from, destination, eway_bill_no,
            eway_bill_valid_until, supplier_ref, other_ref, distance_km,
            device_id, created_at, updated_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
            ?19, ?20, ?20
         )
         ON CONFLICT(invoice_id) DO UPDATE SET
            transporter_name = excluded.transporter_name,
            transporter_id = excluded.transporter_id,
            transport_mode = excluded.transport_mode,
            vehicle_no = excluded.vehicle_no,
            vehicle_type = excluded.vehicle_type,
            driver_name = excluded.driver_name,
            driver_mobile = excluded.driver_mobile,
            transport_doc_type = excluded.transport_doc_type,
            transport_doc_no = excluded.transport_doc_no,
            transport_doc_date = excluded.transport_doc_date,
            dispatch_from = excluded.dispatch_from,
            destination = excluded.destination,
            eway_bill_no = excluded.eway_bill_no,
            eway_bill_valid_until = excluded.eway_bill_valid_until,
            supplier_ref = excluded.supplier_ref,
            other_ref = excluded.other_ref,
            distance_km = excluded.distance_km,
            updated_at = excluded.updated_at",
        params![
            invoice_id,
            t.transporter_name,
            t.transporter_id,
            t.transport_mode,
            t.vehicle_no,
            t.vehicle_type,
            t.driver_name,
            t.driver_mobile,
            t.transport_doc_type,
            t.transport_doc_no,
            t.transport_doc_date,
            t.dispatch_from,
            t.destination,
            t.eway_bill_no,
            t.eway_bill_valid_until,
            t.supplier_ref,
            t.other_ref,
            t.distance_km,
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("upsert_invoice_transport"))?;
    Ok(())
}

fn insert_lines_tx(
    tx: &Connection,
    invoice_id: &str,
    computed: &ComputedInvoice,
    dev_id: &str,
    now: &str,
    reuse_ids: Option<&[String]>,
) -> Result<Vec<String>, AppError> {
    let mut line_ids = Vec::with_capacity(computed.prepared_lines.len());
    for (i, (prep, res)) in computed
        .prepared_lines
        .iter()
        .zip(computed.calc.lines.iter())
        .enumerate()
    {
        let line_no = i64::try_from(i + 1).unwrap_or(1);
        let line_id = reuse_ids
            .and_then(|ids| ids.get(i).cloned())
            .unwrap_or_else(|| uuid::Uuid::now_v7().to_string());
        if reuse_ids.is_some() {
            // Issue-time recompute keeps the same line ids so construction
            // line details (keyed by line id) stay attached.
            tx.execute(
                "UPDATE sales_invoice_lines SET
                    item_id = ?1, item_name_snapshot = ?2, item_sku_snapshot = ?3,
                    hsn_sac_snapshot = ?4, unit_code_snapshot = ?5, is_service_snapshot = ?6,
                    quantity_str = ?7, unit_price_paise = ?8, discount_kind = ?9,
                    discount_value = ?10, discount_paise = ?11, gross_paise = ?12,
                    taxable_value_paise = ?13, gst_rate_bps = ?14, cess_bps = ?15,
                    tax_inclusive = ?16, treatment = ?17, cgst_paise = ?18,
                    sgst_paise = ?19, igst_paise = ?20, cess_paise = ?21,
                    total_tax_paise = ?22, line_total_paise = ?23, is_optional = ?24,
                    packages = ?25, gross_weight = ?26, net_weight = ?27,
                    batch_no = ?28, serial_no = ?29, expiry_date = ?30,
                    condition_note = ?31,
                    unit_conversion_ratio_thousandths = ?32,
                    base_quantity_thousandths = ?33, updated_at = ?34,
                    price_source = ?36, price_list_id = ?37, scheme_id = ?38,
                    scheme_label = ?39, discount_detail_json = ?40
                 WHERE id = ?35",
                params![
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
                    i64::from(prep.is_optional),
                    prep.packages,
                    prep.gross_weight,
                    prep.net_weight,
                    prep.batch_no,
                    prep.serial_no,
                    prep.expiry_date,
                    prep.condition_note,
                    prep.unit_ratio_thousandths,
                    prep.base_quantity_thousandths,
                    now,
                    line_id,
                    prep.price_source,
                    prep.price_list_id,
                    prep.scheme_id,
                    prep.scheme_label,
                    serde_json::to_string(&prep.discount_detail).ok(),
                ],
            )
            .map_err(|_| AppError::internal("update_sales_line"))?;
            line_ids.push(line_id);
            continue;
        }
        tx.execute(
            "INSERT INTO sales_invoice_lines (
                id, invoice_id, line_no, item_id,
                item_name_snapshot, item_sku_snapshot, hsn_sac_snapshot, unit_code_snapshot, is_service_snapshot,
                quantity_str, unit_price_paise, discount_kind, discount_value, discount_paise,
                gross_paise, taxable_value_paise, gst_rate_bps, cess_bps, tax_inclusive, treatment,
                cgst_paise, sgst_paise, igst_paise, cess_paise, total_tax_paise, line_total_paise,
                is_optional, packages, gross_weight, net_weight, batch_no, serial_no,
                expiry_date, condition_note,
                unit_conversion_ratio_thousandths, base_quantity_thousandths,
                price_source, price_list_id, scheme_id, scheme_label, discount_detail_json,
                device_id, created_at, updated_at
            ) VALUES (
                ?1, ?2, ?3, ?4,
                ?5, ?6, ?7, ?8, ?9,
                ?10, ?11, ?12, ?13, ?14,
                ?15, ?16, ?17, ?18, ?19, ?20,
                ?21, ?22, ?23, ?24, ?25, ?26,
                ?27, ?28, ?29, ?30, ?31, ?32,
                ?33, ?34, ?35, ?36,
                ?37, ?38, ?39, ?40, ?41,
                ?42, ?43, ?43
            )",
            params![
                line_id,
                invoice_id,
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
                i64::from(prep.is_optional),
                prep.packages,
                prep.gross_weight,
                prep.net_weight,
                prep.batch_no,
                prep.serial_no,
                prep.expiry_date,
                prep.condition_note,
                prep.unit_ratio_thousandths,
                prep.base_quantity_thousandths,
                prep.price_source,
                prep.price_list_id,
                prep.scheme_id,
                prep.scheme_label,
                serde_json::to_string(&prep.discount_detail).ok(),
                dev_id,
                now,
            ],
        )
        .map_err(|_| AppError::internal("insert_sales_line"))?;
        line_ids.push(line_id);
    }
    Ok(line_ids)
}

/// Template helper for B14 recurring invoices: query an invoice on a caller's connection.
pub(crate) fn get_invoice_for_template(
    conn: &Connection,
    id: &str,
) -> Result<SalesInvoiceDto, AppError> {
    query_invoice_by_id(conn, id)
}

pub(super) fn query_invoice_by_id(
    conn: &Connection,
    id: &str,
) -> Result<SalesInvoiceDto, AppError> {
    let header = conn
        .query_row(
            "SELECT si.id, si.doc_type, si.linked_invoice_id, linked.doc_number, linked.doc_date,
                    si.note_reason, si.series_id, si.doc_number,
                    si.doc_date, si.due_date, si.financial_year_id, si.business_id, si.party_id, si.buyer_type,
                    si.supplier_gstin, si.supplier_state_code, si.supplier_registration_type,
                    si.party_name_snapshot, si.party_gstin_snapshot, si.party_pan_snapshot,
                    si.party_billing_address_snapshot, si.party_billing_state_code_snapshot,
                    si.party_shipping_address_snapshot, si.party_shipping_state_code_snapshot,
                    si.place_of_supply_state_code, si.document_kind, si.tax_regime,
                    si.is_reverse_charge, si.round_off_enabled,
                    si.total_gross_paise, si.total_discount_paise, si.total_taxable_paise,
                    si.total_cgst_paise, si.total_sgst_paise, si.total_igst_paise, si.total_cess_paise,
                    si.total_tax_paise, si.round_off_paise, si.grand_total_paise,
                    si.notes, si.status, si.issued_at, si.cancelled_at, si.cancel_reason, si.created_at, si.updated_at,
                    COALESCE(si.supply_type, CASE si.buyer_type
                        WHEN 'unregistered' THEN 'b2c'
                        WHEN 'export_with_payment' THEN 'export'
                        WHEN 'export_without_payment' THEN 'export'
                        WHEN 'sez_with_payment' THEN 'sez'
                        WHEN 'sez_without_payment' THEN 'sez'
                        ELSE 'b2b' END),
                    si.place_of_supply_reason, si.customer_po_no, si.customer_po_date,
                    si.challan_ref, si.payment_mode, si.declaration_text,
                    si.jurisdiction_text, si.cheque_note, si.received_now_paise,
                    si.workflow_status,
                    (
                        EXISTS(SELECT 1 FROM audit_log a
                               WHERE a.entity = 'sales_invoices' AND a.entity_id = si.id
                                 AND a.action = 'create' AND a.actor LIKE 'agent:%')
                        AND NOT EXISTS(SELECT 1 FROM audit_log a
                                       WHERE a.entity = 'sales_invoices' AND a.entity_id = si.id
                                         AND a.action IN ('create', 'update')
                                         AND (a.actor IS NULL OR a.actor NOT LIKE 'agent:%'))
                    ),
                    si.warehouse_id, w.name, si.salesman_id, sm.name, si.cost_centre_id, cc.name
             FROM sales_invoices si
             LEFT JOIN sales_invoices linked ON linked.id = si.linked_invoice_id
             LEFT JOIN warehouses w ON w.id = si.warehouse_id
             LEFT JOIN salesmen sm ON sm.id = si.salesman_id
             LEFT JOIN cost_centres cc ON cc.id = si.cost_centre_id
             WHERE si.id = ?1",
            [id],
            |r| {
                let grand_total_paise: i64 = r.get(38)?;
                Ok(SalesInvoiceDto {
                    id: r.get(0)?,
                    doc_type: r.get(1)?,
                    linked_invoice_id: r.get(2)?,
                    linked_invoice_number: r.get(3)?,
                    linked_invoice_date: r.get(4)?,
                    note_reason: r.get(5)?,
                    series_id: r.get(6)?,
                    doc_number: r.get(7)?,
                    doc_date: r.get(8)?,
                    due_date: r.get(9)?,
                    financial_year_id: r.get(10)?,
                    business_id: r.get(11)?,
                    warehouse_id: r.get(58)?,
                    warehouse_name: r.get(59)?,
                    party_id: r.get(12)?,
                    buyer_type: r.get(13)?,
                    supply_type: r.get(46)?,
                    supplier_gstin: r.get(14)?,
                    supplier_state_code: r.get(15)?,
                    supplier_registration_type: r.get(16)?,
                    party_name_snapshot: r.get(17)?,
                    party_gstin_snapshot: r.get(18)?,
                    party_pan_snapshot: r.get(19)?,
                    party_billing_address_snapshot: r.get(20)?,
                    party_billing_state_code_snapshot: r.get(21)?,
                    party_shipping_address_snapshot: r.get(22)?,
                    party_shipping_state_code_snapshot: r.get(23)?,
                    place_of_supply_state_code: r.get(24)?,
                    place_of_supply_reason: r.get(47)?,
                    document_kind: r.get(25)?,
                    tax_regime: r.get(26)?,
                    is_reverse_charge: r.get::<_, i64>(27)? != 0,
                    round_off_enabled: r.get::<_, i64>(28)? != 0,
                    customer_po_no: r.get(48)?,
                    customer_po_date: r.get(49)?,
                    challan_ref: r.get(50)?,
                    payment_mode: r.get(51)?,
                    declaration_text: r.get(52)?,
                    jurisdiction_text: r.get(53)?,
                    cheque_note: r.get(54)?,
                    received_now: money_string(r.get::<_, i64>(55)?),
                    settled_amount: "0.00".to_owned(),
                    balance_due: money_string(grand_total_paise),
                    transport: None,
                    total_gross: money_string(r.get::<_, i64>(29)?),
                    total_discount: money_string(r.get::<_, i64>(30)?),
                    total_taxable: money_string(r.get::<_, i64>(31)?),
                    total_cgst: money_string(r.get::<_, i64>(32)?),
                    total_sgst: money_string(r.get::<_, i64>(33)?),
                    total_igst: money_string(r.get::<_, i64>(34)?),
                    total_cess: money_string(r.get::<_, i64>(35)?),
                    total_tax: money_string(r.get::<_, i64>(36)?),
                    round_off: money_string(r.get::<_, i64>(37)?),
                    grand_total: money_string(grand_total_paise),
                    amount_in_words: amount_in_words_inr(grand_total_paise),
                    hsn_summary: vec![],
                    notes: r.get(39)?,
                    status: r.get(40)?,
                    issued_at: r.get(41)?,
                    cancelled_at: r.get(42)?,
                    cancel_reason: r.get(43)?,
                    created_at: r.get(44)?,
                    updated_at: r.get(45)?,
                    lines: vec![],
                    construction: None,
                    workflow_status: r.get(56)?,
                    workflow_expired: false,
                    allowed_workflow_transitions: vec![],
                    has_successor: false,
                    commercial: None,
                    created_by_agent: r.get::<_, i64>(57)? != 0,
                    salesman_id: r.get(60)?,
                    salesman_name: r.get(61)?,
                    cost_centre_id: r.get(62)?,
                    cost_centre_name: r.get(63)?,
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("get_sales_invoice"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Sales invoice not found.".into(),
            fields: None,
        })?;

    let mut stmt = conn
        .prepare(
            "SELECT id, line_no, item_id, item_name_snapshot, item_sku_snapshot,
                    hsn_sac_snapshot, unit_code_snapshot, is_service_snapshot,
                    quantity_str, unit_price_paise, discount_kind, discount_value, discount_paise,
                    gross_paise, taxable_value_paise, gst_rate_bps, cess_bps, tax_inclusive, treatment,
                    cgst_paise, sgst_paise, igst_paise, cess_paise, total_tax_paise, line_total_paise,
                    is_optional, packages, gross_weight, net_weight, batch_no, serial_no,
                    expiry_date, condition_note,
                    unit_conversion_ratio_thousandths, base_quantity_thousandths,
                    price_source, price_list_id, scheme_id, scheme_label, discount_detail_json
             FROM sales_invoice_lines WHERE invoice_id = ?1 ORDER BY line_no ASC",
        )
        .map_err(|_| AppError::internal("get_sales_lines"))?;
    let rows = stmt
        .query_map([&header.id], |r| {
            let dto = SalesInvoiceLineDto {
                id: r.get(0)?,
                line_no: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(1),
                item_id: r.get(2)?,
                item_name_snapshot: r.get(3)?,
                item_sku_snapshot: r.get(4)?,
                hsn_sac_snapshot: r.get(5)?,
                unit_code_snapshot: r.get(6)?,
                unit_conversion_ratio_thousandths: u32::try_from(r.get::<_, i64>(33)?)
                    .unwrap_or(1000),
                base_quantity_thousandths: u32::try_from(r.get::<_, i64>(34)?).unwrap_or(0),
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
                is_optional: r.get::<_, i64>(25)? != 0,
                packages: r
                    .get::<_, Option<i64>>(26)?
                    .and_then(|v| u32::try_from(v).ok()),
                gross_weight: r.get(27)?,
                net_weight: r.get(28)?,
                batch_no: r.get(29)?,
                serial_no: r.get(30)?,
                expiry_date: r.get(31)?,
                condition_note: r.get(32)?,
                price_source: r.get(35)?,
                price_list_id: r.get(36)?,
                scheme_id: r.get(37)?,
                scheme_label: r.get(38)?,
                discount_detail: r
                    .get::<_, Option<String>>(39)?
                    .and_then(|raw| serde_json::from_str::<Vec<DiscountStepDto>>(&raw).ok())
                    .unwrap_or_default(),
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
        .map_err(|_| AppError::internal("get_sales_lines"))?;

    let mut lines = Vec::new();
    let mut core_lines = Vec::new();
    for r in rows {
        let (dto, core_row) = r.map_err(|_| AppError::internal("get_sales_lines"))?;
        // Optional quotation lines stay printable but must not leak into the
        // persisted HSN summary.
        if !dto.is_optional {
            core_lines.push(core_row);
        }
        lines.push(dto);
    }

    let hsn_rows =
        summarize_hsn_rows(&core_lines).map_err(|_| AppError::internal("hsn_summary"))?;

    let mut dto = header;
    dto.hsn_summary = map_hsn_summary_rows(hsn_rows);
    dto.lines = lines;
    dto.transport = conn
        .query_row(
            "SELECT transporter_name, transporter_id, transport_mode, vehicle_no,
                    vehicle_type, driver_name, driver_mobile, transport_doc_type,
                    transport_doc_no, transport_doc_date, dispatch_from, destination,
                    eway_bill_no, eway_bill_valid_until, supplier_ref, other_ref, distance_km
             FROM sales_invoice_transport WHERE invoice_id = ?1",
            [id],
            |r| {
                Ok(InvoiceTransport {
                    transporter_name: r.get(0)?,
                    transporter_id: r.get(1)?,
                    transport_mode: r.get(2)?,
                    vehicle_no: r.get(3)?,
                    vehicle_type: r.get(4)?,
                    driver_name: r.get(5)?,
                    driver_mobile: r.get(6)?,
                    transport_doc_type: r.get(7)?,
                    transport_doc_no: r.get(8)?,
                    transport_doc_date: r.get(9)?,
                    dispatch_from: r.get(10)?,
                    destination: r.get(11)?,
                    eway_bill_no: r.get(12)?,
                    eway_bill_valid_until: r.get(13)?,
                    supplier_ref: r.get(14)?,
                    other_ref: r.get(15)?,
                    distance_km: r.get(16)?,
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("get_invoice_transport"))?;

    // Receipts and settlement adjustments reduce what the buyer still owes.
    let settled_paise: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(a.amount_paise + a.tds_paise + a.discount_allowed_paise), 0)
             FROM payment_allocations a
             JOIN payments p ON p.id = a.payment_id
             WHERE a.invoice_id = ?1 AND a.is_active = 1
               AND p.status = 'posted' AND p.is_reversal = 0",
            [id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("get_invoice_settled"))?;
    let grand_total_paise = parse_money(&dto.grand_total).unwrap_or(0);
    dto.settled_amount = money_string(settled_paise);
    dto.balance_due = money_string(grand_total_paise.saturating_sub(settled_paise).max(0));
    dto.construction = crate::services::construction::load_construction_for_invoice(conn, id)?;
    crate::services::documents::populate_commercial(conn, &mut dto)?;
    Ok(dto)
}

pub fn create_sales_draft(
    db: &Database,
    input: SalesInvoiceInput,
) -> Result<SalesInvoiceDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("create_draft_tx"))?;
    let dto = create_sales_draft_tx(&tx, input)?;
    tx.commit()
        .map_err(|_| AppError::internal("create_draft_commit"))?;
    Ok(dto)
}

/// Agent-facing draft creation: the same service, with the audit row attributed
/// to the assistant session. The returned document is always a draft.
pub(crate) fn create_sales_draft_as(
    db: &Database,
    input: SalesInvoiceInput,
    audit_actor: &str,
) -> Result<SalesInvoiceDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("create_draft_tx"))?;
    let dto = create_sales_draft_tx_as(&tx, input, Some(audit_actor))?;
    tx.commit()
        .map_err(|_| AppError::internal("create_draft_commit"))?;
    Ok(dto)
}

/// Create a sales draft inside an existing transaction. The caller owns the
/// transaction, which lets document conversion create the target, its links and
/// the source status change atomically.
pub(crate) fn create_sales_draft_tx(
    conn: &Connection,
    input: SalesInvoiceInput,
) -> Result<SalesInvoiceDto, AppError> {
    create_sales_draft_tx_as(conn, input, None)
}

/// As [`create_sales_draft_tx`], but the create audit row is attributed to
/// `audit_actor`. Agent tools pass `agent:<session>` so the draft can be marked
/// as assistant-created without weakening the normal device attribution.
pub(crate) fn create_sales_draft_tx_as(
    conn: &Connection,
    input: SalesInvoiceInput,
    audit_actor: Option<&str>,
) -> Result<SalesInvoiceDto, AppError> {
    let dev_id = device_id(conn)?;

    let idempotency = opt_trimmed(input.idempotency_key.clone());
    if let Some(ref key) = idempotency
        && let Some(existing_id) = conn
            .query_row(
                "SELECT id FROM sales_invoices WHERE idempotency_key = ?1",
                [key],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|_| AppError::internal("idempotency_lookup"))?
    {
        return query_invoice_by_id(conn, &existing_id);
    }

    let computed = compute_authoritative_invoice(conn, &input, false)?;
    let id = uuid::Uuid::now_v7().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    let due_date = opt_trimmed(input.due_date.clone());
    let notes = opt_trimmed(input.notes.clone());
    let warehouse_id = crate::services::inventory::resolve_warehouse_pub(
        conn,
        opt_trimmed(input.warehouse_id.clone()).as_deref(),
    )?
    .0;

    conn.execute(
        "INSERT INTO sales_invoices (
            id, doc_type, linked_invoice_id, note_reason, series_id, doc_number,
            doc_date, due_date, financial_year_id, business_id, party_id, buyer_type,
            supplier_gstin, supplier_state_code, supplier_registration_type,
            party_name_snapshot, party_gstin_snapshot, party_pan_snapshot,
            party_billing_address_snapshot, party_billing_state_code_snapshot,
            party_shipping_address_snapshot, party_shipping_state_code_snapshot,
            place_of_supply_state_code, document_kind, tax_regime,
            is_reverse_charge, round_off_enabled,
            total_gross_paise, total_discount_paise, total_taxable_paise,
            total_cgst_paise, total_sgst_paise, total_igst_paise, total_cess_paise,
            total_tax_paise, round_off_paise, grand_total_paise,
            supply_type, place_of_supply_reason, customer_po_no, customer_po_date,
            challan_ref, payment_mode, declaration_text, jurisdiction_text, cheque_note,
            received_now_paise,
            notes, status, idempotency_key, device_id, created_at, updated_at,
            warehouse_id, salesman_id, cost_centre_id
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, NULL,
            ?6, ?7, ?8, ?9, ?10, ?11,
            ?12, ?13, ?14,
            ?15, ?16, ?17,
            ?18, ?19,
            ?20, ?21,
            ?22, ?23, ?24,
            ?25, ?26,
            ?27, ?28, ?29,
            ?30, ?31, ?32, ?33,
            ?34, ?35, ?36,
            ?37, ?38, ?39, ?40,
            ?41, ?42, ?43, ?44, ?45,
            ?46,
            ?47, 'draft', ?48, ?49, ?50, ?50, ?51, ?52, ?53
        )",
        params![
            id,
            computed.doc_type,
            computed.linked_invoice_id,
            computed.note_reason,
            computed.series_id,
            input.doc_date.trim(),
            due_date,
            input.financial_year_id,
            computed.business.id,
            computed.party.id,
            computed.buyer_type_str,
            computed.business.gstin,
            computed.business.state_code,
            computed.business.registration_type,
            computed.party.name,
            computed.party.gstin,
            computed.party.pan,
            computed.party.billing_address,
            computed.party.billing_state_code,
            computed.party.shipping_address,
            computed.party.shipping_state_code,
            computed.pos_state_code,
            computed.document_kind_str,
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
            computed.supply_type_str,
            computed.pos_reason,
            computed.customer_po_no,
            computed.customer_po_date,
            computed.challan_ref,
            computed.payment_mode,
            computed.declaration_text,
            computed.jurisdiction_text,
            computed.cheque_note,
            computed.received_now_paise,
            notes,
            idempotency,
            dev_id,
            now,
            warehouse_id,
            opt_trimmed(input.salesman_id.clone()),
            opt_trimmed(input.cost_centre_id.clone()),
        ],
    )
    .map_err(|_| AppError::internal("insert_sales_draft"))?;

    insert_lines_tx(conn, &id, &computed, &dev_id, &now, None)?;
    write_transport_tx(conn, &id, computed.transport.as_ref(), &dev_id, &now)?;
    record_audit(
        conn,
        "sales_invoices",
        &id,
        "create",
        Some(audit_actor.unwrap_or(&dev_id)),
        None,
        Some(
            &serde_json::json!({ "id": id, "doc_type": computed.doc_type, "status": "draft" })
                .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_create_draft"))?;

    query_invoice_by_id(conn, &id)
}

pub fn update_sales_draft(
    db: &Database,
    id: String,
    input: SalesInvoiceInput,
) -> Result<SalesInvoiceDto, AppError> {
    update_sales_draft_as(db, id, input, None)
}

/// As [`update_sales_draft`], with an optional audit actor. Agent tools pass
/// `agent:<session>` so a subsequent user save is the event that clears the
/// "Created by assistant" badge.
pub(crate) fn update_sales_draft_as(
    db: &Database,
    id: String,
    input: SalesInvoiceInput,
    audit_actor: Option<&str>,
) -> Result<SalesInvoiceDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("update_draft_tx"))?;

    let existing = query_invoice_by_id(&tx, &id)?;
    // Draft documents are always editable. An issued commercial document
    // (proforma, quotation, challan) stays editable until its workflow reaches
    // a terminal state; the update never changes `status` or `doc_number`, so
    // the issued snapshot stays governed by the 0022 trigger.
    let commercial_open = existing.status == "issued"
        && matches!(
            existing.doc_type.as_str(),
            "proforma_invoice" | "quotation" | "delivery_challan"
        )
        && !matches!(
            existing.workflow_status.as_str(),
            "paid" | "converted" | "rejected" | "expired" | "cancelled" | "billed" | "superseded"
        );
    if existing.status != "draft" && !commercial_open {
        return Err(AppError {
            code: "IMMUTABLE_DOCUMENT".into(),
            message: "Issued or cancelled documents cannot be edited.".into(),
            fields: None,
        });
    }
    if existing.workflow_status == "superseded" {
        return Err(AppError {
            code: "IMMUTABLE_DOCUMENT".into(),
            message: "A superseded quotation revision is read-only.".into(),
            fields: None,
        });
    }
    if existing.status != "draft" && existing.doc_type != input.doc_type.trim() {
        return Err(field_err(
            "doc_type",
            "The document type of an issued document cannot be changed.",
        ));
    }
    load_and_check_fy(&tx, &existing.financial_year_id, &existing.doc_date)?;

    let computed = compute_authoritative_invoice(&tx, &input, false)?;
    let now = chrono::Utc::now().to_rfc3339();
    let due_date = opt_trimmed(input.due_date.clone());
    let notes = opt_trimmed(input.notes.clone());
    let warehouse_id = crate::services::inventory::resolve_warehouse_pub(
        &tx,
        opt_trimmed(input.warehouse_id.clone()).as_deref(),
    )?
    .0;

    // A full draft rewrite replaces construction side tables too.
    crate::services::construction::delete_construction_tx(&tx, &id)?;
    tx.execute(
        "DELETE FROM sales_invoice_lines WHERE invoice_id = ?1",
        [&id],
    )
    .map_err(|_| AppError::internal("delete_draft_lines"))?;

    tx.execute(
        "UPDATE sales_invoices SET
            doc_type = ?1, linked_invoice_id = ?2, note_reason = ?3, series_id = ?4,
            doc_date = ?5, due_date = ?6, financial_year_id = ?7, business_id = ?8,
            party_id = ?9, buyer_type = ?10,
            supplier_gstin = ?11, supplier_state_code = ?12, supplier_registration_type = ?13,
            party_name_snapshot = ?14, party_gstin_snapshot = ?15, party_pan_snapshot = ?16,
            party_billing_address_snapshot = ?17, party_billing_state_code_snapshot = ?18,
            party_shipping_address_snapshot = ?19, party_shipping_state_code_snapshot = ?20,
            place_of_supply_state_code = ?21, document_kind = ?22, tax_regime = ?23,
            is_reverse_charge = ?24, round_off_enabled = ?25,
            total_gross_paise = ?26, total_discount_paise = ?27, total_taxable_paise = ?28,
            total_cgst_paise = ?29, total_sgst_paise = ?30, total_igst_paise = ?31, total_cess_paise = ?32,
            total_tax_paise = ?33, round_off_paise = ?34, grand_total_paise = ?35,
            supply_type = ?36, place_of_supply_reason = ?37, customer_po_no = ?38,
            customer_po_date = ?39, challan_ref = ?40, payment_mode = ?41,
            declaration_text = ?42, jurisdiction_text = ?43, cheque_note = ?44,
            received_now_paise = ?45,
            notes = ?46, updated_at = ?47,
            warehouse_id = ?49,
            salesman_id = ?50, cost_centre_id = ?51,
            version = version + 1
         WHERE id = ?48",
        params![
            computed.doc_type,
            computed.linked_invoice_id,
            computed.note_reason,
            computed.series_id,
            input.doc_date.trim(),
            due_date,
            input.financial_year_id,
            computed.business.id,
            computed.party.id,
            computed.buyer_type_str,
            computed.business.gstin,
            computed.business.state_code,
            computed.business.registration_type,
            computed.party.name,
            computed.party.gstin,
            computed.party.pan,
            computed.party.billing_address,
            computed.party.billing_state_code,
            computed.party.shipping_address,
            computed.party.shipping_state_code,
            computed.pos_state_code,
            computed.document_kind_str,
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
            computed.supply_type_str,
            computed.pos_reason,
            computed.customer_po_no,
            computed.customer_po_date,
            computed.challan_ref,
            computed.payment_mode,
            computed.declaration_text,
            computed.jurisdiction_text,
            computed.cheque_note,
            computed.received_now_paise,
            notes,
            now,
            id,
            warehouse_id,
            opt_trimmed(input.salesman_id.clone()),
            opt_trimmed(input.cost_centre_id.clone()),
        ],
    )
    .map_err(|_| AppError::internal("update_sales_draft"))?;

    insert_lines_tx(&tx, &id, &computed, &dev_id, &now, None)?;
    write_transport_tx(&tx, &id, computed.transport.as_ref(), &dev_id, &now)?;
    record_audit(
        &tx,
        "sales_invoices",
        &id,
        "update",
        Some(audit_actor.unwrap_or(&dev_id)),
        Some(&serde_json::json!({ "grand_total": existing.grand_total }).to_string()),
        Some(
            &serde_json::json!({ "grand_total_paise": computed.calc.grand_total_paise })
                .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_update_draft"))?;

    tx.commit()
        .map_err(|_| AppError::internal("update_draft_commit"))?;
    query_invoice_by_id(&conn, &id)
}

pub fn issue_sales_invoice(db: &Database, id: String) -> Result<SalesInvoiceDto, AppError> {
    // B11: a non-owner issuing an invoice whose total discount exceeds the
    // configured limit needs an owner-approved request first.
    let discount_paise: Option<i64> = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        conn.query_row(
            "SELECT total_discount_paise FROM sales_invoices WHERE id = ?1",
            [&id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("issue_discount_lookup"))?
    };
    if let Some(discount_paise) = discount_paise
        && discount_paise > 0
    {
        let summary = format!(
            "Issue invoice with discount {}",
            money_string(discount_paise)
        );
        crate::services::approvals::require_approval_or_trigger(
            db,
            "discount_above_limit",
            &id,
            &crate::services::approvals::payload_hash(&["issue", &id, &discount_paise.to_string()]),
            &summary,
            Some(discount_paise),
        )?;
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("issue_invoice_tx"))?;
    let dto = issue_sales_invoice_tx(&tx, &id)?;
    tx.commit()
        .map_err(|_| AppError::internal("issue_invoice_commit"))?;
    Ok(dto)
}

/// Issues a draft inside a caller-owned transaction.
///
/// B08: the POS checkout needs the issue and every tender to commit or roll
/// back together, so the body is split out of the lock. The public
/// [`issue_sales_invoice`] keeps the previous behaviour exactly (lock, begin,
/// commit) and is what every existing caller uses.
pub(crate) fn issue_sales_invoice_tx(
    tx: &rusqlite::Transaction<'_>,
    id: &str,
) -> Result<SalesInvoiceDto, AppError> {
    let dev_id = device_id(tx)?;

    let existing = query_invoice_by_id(tx, id)?;
    if existing.status != "draft" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "Only draft documents can be issued.".into(),
            fields: None,
        });
    }
    if existing.workflow_status == "superseded" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "A superseded quotation revision cannot be issued.".into(),
            fields: None,
        });
    }
    if existing.lines.is_empty() {
        return Err(field_err("lines", "Cannot issue a document with no lines."));
    }
    if matches!(existing.doc_type.as_str(), "credit_note" | "debit_note")
        && existing
            .note_reason
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
    {
        return Err(field_err(
            "note_reason",
            "Reason is required before issuing a credit or debit note.",
        ));
    }

    // Reconstruct input from draft and recompute authoritatively at issue time
    let recompute_input = SalesInvoiceInput {
        doc_type: existing.doc_type.clone(),
        linked_invoice_id: existing.linked_invoice_id.clone(),
        note_reason: existing.note_reason.clone(),
        series_id: Some(existing.series_id.clone()),
        doc_date: existing.doc_date.clone(),
        due_date: existing.due_date.clone(),
        financial_year_id: existing.financial_year_id.clone(),
        warehouse_id: existing.warehouse_id.clone(),
        party_id: existing.party_id.clone(),
        buyer_type: Some(existing.buyer_type.clone()),
        supply_type: Some(existing.supply_type.clone()),
        place_of_supply_state_code: Some(existing.place_of_supply_state_code.clone()),
        place_of_supply_reason: existing.place_of_supply_reason.clone(),
        customer_po_no: existing.customer_po_no.clone(),
        customer_po_date: existing.customer_po_date.clone(),
        challan_ref: existing.challan_ref.clone(),
        payment_mode: existing.payment_mode.clone(),
        declaration_text: existing.declaration_text.clone(),
        jurisdiction_text: existing.jurisdiction_text.clone(),
        cheque_note: existing.cheque_note.clone(),
        received_now: Some(existing.received_now.clone()),
        transport: existing.transport.clone(),
        is_reverse_charge: existing.is_reverse_charge,
        round_off_enabled: existing.round_off_enabled,
        notes: existing.notes.clone(),
        idempotency_key: None,
        client_expected_grand_total: None,
        salesman_id: existing.salesman_id.clone(),
        cost_centre_id: existing.cost_centre_id.clone(),
        lines: existing
            .lines
            .iter()
            .map(|l| SalesInvoiceLineInput {
                item_id: l.item_id.clone(),
                quantity: l.quantity.clone(),
                unit_code: Some(l.unit_code_snapshot.clone()),
                unit_price: Some(l.unit_price.clone()),
                discount: discount_from_line(l),
                tax_inclusive: Some(l.tax_inclusive),
                treatment: Some(l.treatment.clone()),
                is_optional: Some(l.is_optional),
                packages: l.packages,
                gross_weight: l.gross_weight.clone(),
                net_weight: l.net_weight.clone(),
                batch_no: l.batch_no.clone(),
                serial_no: l.serial_no.clone(),
                expiry_date: l.expiry_date.clone(),
                condition_note: l.condition_note.clone(),
                scheme_discount_steps: None,
            })
            .collect(),
    };
    let computed = compute_authoritative_invoice(tx, &recompute_input, true)?;

    // B07: credit limit and overdue checks run on the authoritative total,
    // before any number is allocated or stock moves. `warn` surfaces a code the
    // caller confirms; `block` is final.
    if computed.doc_type == "sales_invoice" && !computed.calc.grand_total_paise.eq(&0) {
        let check = crate::services::pricing::credit_check_tx(
            tx,
            &computed.party.id,
            computed.calc.grand_total_paise,
        )?;
        if check.exceeded && check.credit_action == "block" {
            return Err(AppError {
                code: "CREDIT_LIMIT_EXCEEDED".into(),
                message: format!(
                    "This bill takes the party {} over their {} credit limit. Raise the limit or record a receipt first.",
                    check.projected, check.credit_limit
                ),
                fields: None,
            });
        }
        if check.overdue_invoices > 0 && check.overdue_action == "block" {
            return Err(AppError {
                code: "OVERDUE_INVOICES".into(),
                message: format!(
                    "{} overdue invoice(s) totalling {} must be settled before issuing a new bill.",
                    check.overdue_invoices, check.overdue_amount
                ),
                fields: None,
            });
        }
    }

    if computed.doc_type == "credit_note"
        && let Some(ref linked_id) = computed.linked_invoice_id
    {
        let linked_total: i64 = tx
            .query_row(
                "SELECT grand_total_paise FROM sales_invoices WHERE id = ?1",
                [linked_id],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("linked_total_check"))?;
        let already_credited: i64 = tx
            .query_row(
                "SELECT COALESCE(SUM(grand_total_paise), 0) FROM sales_invoices
                 WHERE linked_invoice_id = ?1 AND doc_type = 'credit_note' AND status = 'issued'",
                [linked_id],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("credited_sum_check"))?;
        if already_credited + computed.calc.grand_total_paise > linked_total {
            return Err(AppError {
                code: "CREDIT_LIMIT_EXCEEDED".into(),
                message: "Cumulative credit notes cannot exceed the linked invoice grand total."
                    .into(),
                fields: None,
            });
        }
    }

    // Allocate gapless document number atomically within the Immediate transaction.
    // A revised quotation keeps the number of its earlier revision (P08).
    let (revision, existing_number): (i64, Option<String>) = tx
        .query_row(
            "SELECT revision, doc_number FROM sales_invoices WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| AppError::internal("allocate_revision_read"))?;
    let keep_number = computed.doc_type == "quotation" && revision > 0 && existing_number.is_some();
    let doc_number = if keep_number {
        existing_number.unwrap_or_default()
    } else {
        let (prefix, next_number): (String, i64) = tx
            .query_row(
                "SELECT prefix, next_number FROM document_series WHERE id = ?1",
                [&computed.series_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| AppError::internal("allocate_series_read"))?;
        format!("{prefix}-{next_number:04}")
    };
    let now = chrono::Utc::now().to_rfc3339();

    if !keep_number {
        tx.execute(
            "UPDATE document_series SET next_number = next_number + 1, updated_at = ?1 WHERE id = ?2",
            params![now, computed.series_id],
        )
        .map_err(|_| AppError::internal("allocate_series_increment"))?;
    }

    // Reuse the draft line ids so construction line details survive the
    // authoritative issue-time recompute.
    let existing_line_ids: Vec<String> = {
        let mut stmt = tx
            .prepare("SELECT id FROM sales_invoice_lines WHERE invoice_id = ?1 ORDER BY line_no")
            .map_err(|_| AppError::internal("issue_line_ids_prepare"))?;
        let rows = stmt
            .query_map([id], |r| r.get::<_, String>(0))
            .map_err(|_| AppError::internal("issue_line_ids_query"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("issue_line_ids_collect"))?
    };
    if existing_line_ids.len() != computed.prepared_lines.len() {
        return Err(AppError::internal("issue_line_count_mismatch"));
    }
    insert_lines_tx(tx, id, &computed, &dev_id, &now, Some(&existing_line_ids))?;

    // Construction running bills are validated and numbered before the status
    // flips: previous quantity is derived from already-issued bills.
    let is_construction = crate::services::construction::prepare_issue_tx(tx, id)?;

    // Delivery challans move stock by purpose but never post a journal.
    if computed.doc_type == "delivery_challan" {
        crate::services::documents::apply_challan_stock_tx(tx, id)?;
    }

    let posting = is_posting_sales_doc_type(&computed.doc_type);
    // P06: construction invoices post to the ledger and GST, but material
    // lines never move stock.
    // A challan → invoice chain already moved stock at dispatch; the link's
    // `moved_stock` flag stops the converted invoice moving it a second time.
    if posting && !is_construction && !converted_stock_already_moved(tx, id)? {
        apply_sales_stock_hook(
            tx,
            &SalesStockEvent::Issued {
                invoice_id: id.to_owned(),
                doc_type: computed.doc_type.clone(),
                doc_date: recompute_input.doc_date.clone(),
                device_id: dev_id.clone(),
                now: now.clone(),
            },
        )?;
    }

    // Do not mix the active profile with a draft belonging to another business.
    if posting
        && existing.business_id == computed.business.id
        && computed.doc_type == "sales_invoice"
        && computed.business.registration_type == "regular"
        && computed.buyer_type_str == "registered"
        && computed.document_kind_str == "tax_invoice"
    {
        einvoice_snapshot::capture(tx, id, &computed.business.id, &dev_id, &now)?;
    }

    tx.execute(
        "UPDATE sales_invoices SET
            doc_number = ?1, status = 'issued', issued_at = ?2, updated_at = ?2,
            version = version + 1,
            supplier_gstin = ?3, supplier_state_code = ?4, supplier_registration_type = ?5,
            party_name_snapshot = ?6, party_gstin_snapshot = ?7, party_pan_snapshot = ?8,
            party_billing_address_snapshot = ?9, party_billing_state_code_snapshot = ?10,
            party_shipping_address_snapshot = ?11, party_shipping_state_code_snapshot = ?12,
            document_kind = ?13, tax_regime = ?14, buyer_type = ?15, supply_type = ?16,
            place_of_supply_reason = ?17, customer_po_no = ?18, customer_po_date = ?19,
            challan_ref = ?20, payment_mode = ?21, declaration_text = ?22,
            jurisdiction_text = ?23, cheque_note = ?24, received_now_paise = ?25,
            total_gross_paise = ?26, total_discount_paise = ?27, total_taxable_paise = ?28,
            total_cgst_paise = ?29, total_sgst_paise = ?30, total_igst_paise = ?31, total_cess_paise = ?32,
            total_tax_paise = ?33, round_off_paise = ?34, grand_total_paise = ?35
         WHERE id = ?36",
        params![
            doc_number,
            now,
            computed.business.gstin,
            computed.business.state_code,
            computed.business.registration_type,
            computed.party.name,
            computed.party.gstin,
            computed.party.pan,
            computed.party.billing_address,
            computed.party.billing_state_code,
            computed.party.shipping_address,
            computed.party.shipping_state_code,
            computed.document_kind_str,
            computed.tax_regime_str,
            computed.buyer_type_str,
            computed.supply_type_str,
            computed.pos_reason,
            computed.customer_po_no,
            computed.customer_po_date,
            computed.challan_ref,
            computed.payment_mode,
            computed.declaration_text,
            computed.jurisdiction_text,
            computed.cheque_note,
            computed.received_now_paise,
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
            id,
        ],
    )
    .map_err(|_| AppError::internal("issue_invoice_update"))?;

    // A challan's commercial lifecycle starts at issued; unlike a quotation or
    // proforma, "issued" is its first post-draft state. Sales orders also start
    // their fulfilment lifecycle at issued and never post to the books.
    if matches!(
        computed.doc_type.as_str(),
        "delivery_challan" | "sales_order"
    ) {
        tx.execute(
            "UPDATE sales_invoices SET workflow_status = 'issued', updated_at = ?1 WHERE id = ?2",
            params![now, id],
        )
        .map_err(|_| AppError::internal("issue_challan_workflow"))?;
    }

    record_audit(
        tx,
        "sales_invoices",
        id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": "draft" }).to_string()),
        Some(
            &serde_json::json!({
                "status": "issued",
                "doc_number": doc_number,
                "grand_total_paise": computed.calc.grand_total_paise
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_issue_invoice"))?;

    if posting {
        crate::services::accounting::post_sales_journal_tx(tx, id, &dev_id, &now, false)?;
    }

    if computed.received_now_paise > 0 && computed.doc_type != "sales_order" {
        let payment_mode = computed.payment_mode.as_deref().ok_or_else(|| {
            field_err(
                "payment_mode",
                "Select a payment mode for the amount received at issue.",
            )
        })?;
        crate::services::payments::record_receipt_for_invoice_tx(
            tx,
            id,
            &doc_number,
            &computed.party.id,
            &existing.financial_year_id,
            existing.doc_date.trim(),
            computed.received_now_paise,
            payment_mode,
            &dev_id,
            &now,
        )?;
    }

    // A proforma → invoice conversion auto-allocates any advance receipt that
    // was linked to the proforma (PRF-05). This runs after the invoice status
    // flips to issued, which allocation validation requires.
    if computed.doc_type == "sales_invoice" {
        crate::services::documents::transfer_proforma_advance_tx(
            tx,
            id,
            &computed.party.id,
            &existing.financial_year_id,
            &dev_id,
            &now,
        )?;
        // A prospect stops being quote-only once it is invoiced.
        tx.execute(
            "UPDATE parties SET is_prospect = 0, updated_at = ?1 WHERE id = ?2 AND is_prospect = 1",
            params![now, computed.party.id],
        )
        .map_err(|_| AppError::internal("clear_party_prospect"))?;
    }

    query_invoice_by_id(tx, id)
}

pub fn cancel_sales_invoice(
    db: &Database,
    id: String,
    reason: String,
) -> Result<SalesInvoiceDto, AppError> {
    let clean_reason = reason.trim().to_owned();
    if clean_reason.is_empty() {
        return Err(field_err("reason", "Cancellation reason is required."));
    }

    crate::services::approvals::require_approval_or_trigger(
        db,
        "cancel_sales_invoice",
        &id,
        &crate::services::approvals::payload_hash(&["cancel_sales_invoice", &id, &clean_reason]),
        &format!("Cancel invoice {id}: {clean_reason}"),
        None,
    )?;
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("cancel_invoice_tx"))?;

    let existing = query_invoice_by_id(&tx, &id)?;
    if existing.status != "issued" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "Only issued invoices can be cancelled.".into(),
            fields: None,
        });
    }
    load_and_check_fy(&tx, &existing.financial_year_id, &existing.doc_date)?;

    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE sales_invoices SET status = 'cancelled', cancelled_at = ?1, cancel_reason = ?2, updated_at = ?1,
            version = version + 1
         WHERE id = ?3",
        params![now, clean_reason, id],
    )
    .map_err(|_| AppError::internal("cancel_invoice_exec"))?;

    let posting = is_posting_sales_doc_type(&existing.doc_type);
    if existing.doc_type == "delivery_challan" {
        crate::services::documents::reverse_challan_stock_tx(&tx, &id, &clean_reason)?;
    }
    let is_construction = crate::services::construction::is_construction_invoice(&tx, &id)?;
    if posting && !is_construction {
        apply_sales_stock_hook(
            &tx,
            &SalesStockEvent::Cancelled {
                invoice_id: id.clone(),
                doc_type: existing.doc_type.clone(),
                doc_date: existing.doc_date.clone(),
                reason: clean_reason.clone(),
                device_id: dev_id.clone(),
                now: now.clone(),
            },
        )?;
    }

    record_audit(
        &tx,
        "sales_invoices",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "status": "issued" }).to_string()),
        Some(
            &serde_json::json!({ "status": "cancelled", "cancel_reason": clean_reason })
                .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_cancel_invoice"))?;

    if posting {
        crate::services::accounting::post_sales_cancel_journal_tx(
            &tx,
            &id,
            &clean_reason,
            &dev_id,
            &now,
            false,
        )?;
    }

    tx.commit()
        .map_err(|_| AppError::internal("cancel_invoice_commit"))?;
    query_invoice_by_id(&conn, &id)
}

pub fn duplicate_sales_invoice_as_draft(
    db: &Database,
    source_id: String,
    target_doc_date: String,
    target_financial_year_id: String,
) -> Result<SalesInvoiceDto, AppError> {
    duplicate_sales_document_as_type(
        db,
        source_id,
        None,
        target_doc_date,
        target_financial_year_id,
    )
}

pub fn duplicate_sales_document_as_type(
    db: &Database,
    source_id: String,
    target_doc_type: Option<String>,
    target_doc_date: String,
    target_financial_year_id: String,
) -> Result<SalesInvoiceDto, AppError> {
    let source = get_sales_invoice(db, source_id)?;
    let doc_type = target_doc_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or(source.doc_type);
    let linked_invoice_id = if matches!(doc_type.as_str(), "credit_note" | "debit_note") {
        source.linked_invoice_id
    } else {
        None
    };
    let input = SalesInvoiceInput {
        doc_type,
        linked_invoice_id,
        note_reason: source.note_reason,
        series_id: None, // Use default series in target FY
        doc_date: target_doc_date,
        due_date: None,
        financial_year_id: target_financial_year_id,
        warehouse_id: source.warehouse_id,
        party_id: source.party_id,
        buyer_type: Some(source.buyer_type),
        supply_type: Some(source.supply_type),
        place_of_supply_state_code: Some(source.place_of_supply_state_code),
        place_of_supply_reason: source.place_of_supply_reason,
        customer_po_no: source.customer_po_no,
        customer_po_date: source.customer_po_date,
        challan_ref: source.challan_ref,
        payment_mode: source.payment_mode,
        declaration_text: source.declaration_text,
        jurisdiction_text: source.jurisdiction_text,
        cheque_note: source.cheque_note,
        received_now: Some(source.received_now),
        transport: source.transport,
        is_reverse_charge: source.is_reverse_charge,
        round_off_enabled: source.round_off_enabled,
        notes: source.notes,
        idempotency_key: None,
        client_expected_grand_total: None,
        salesman_id: source.salesman_id,
        cost_centre_id: source.cost_centre_id,
        lines: source
            .lines
            .into_iter()
            .map(|l| {
                let discount = discount_from_line(&l);
                SalesInvoiceLineInput {
                    item_id: l.item_id,
                    quantity: l.quantity,
                    unit_code: Some(l.unit_code_snapshot),
                    unit_price: Some(l.unit_price),
                    discount,
                    tax_inclusive: Some(l.tax_inclusive),
                    treatment: Some(l.treatment),
                    is_optional: Some(l.is_optional),
                    packages: l.packages,
                    gross_weight: l.gross_weight,
                    net_weight: l.net_weight,
                    batch_no: l.batch_no,
                    serial_no: l.serial_no,
                    expiry_date: l.expiry_date,
                    condition_note: l.condition_note,
                    scheme_discount_steps: None,
                }
            })
            .collect(),
    };
    create_sales_draft(db, input)
}

pub fn get_last_sale_rates(
    db: &Database,
    party_id: String,
    item_ids: Vec<String>,
) -> Result<Vec<LastSaleRateDto>, AppError> {
    let party_id = party_id.trim().to_owned();
    if party_id.is_empty() {
        return Err(field_err("party_id", "Select a customer/party."));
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

    let placeholders = (0..item_ids.len())
        .map(|idx| format!("?{}", idx + 2))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "WITH ranked AS (
            SELECT sil.item_id, sil.unit_price_paise, si.doc_date, si.doc_number,
                   ROW_NUMBER() OVER (
                       PARTITION BY sil.item_id
                       ORDER BY si.doc_date DESC, si.doc_number DESC, sil.line_no DESC
                   ) AS rn
            FROM sales_invoice_lines sil
            JOIN sales_invoices si ON si.id = sil.invoice_id
            WHERE si.party_id = ?1
              AND si.status = 'issued'
              AND si.doc_type = 'sales_invoice'
              AND sil.item_id IN ({placeholders})
        )
        SELECT item_id, unit_price_paise, doc_date, doc_number
        FROM ranked WHERE rn = 1"
    );

    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("last_sale_rates_prepare"))?;
    let mut values: Vec<Value> = Vec::with_capacity(item_ids.len() + 1);
    values.push(Value::Text(party_id));
    values.extend(item_ids.into_iter().map(Value::Text));
    let rows = stmt
        .query_map(rusqlite::params_from_iter(values), |r| {
            Ok(LastSaleRateDto {
                item_id: r.get(0)?,
                unit_price: money_string(r.get::<_, i64>(1)?),
                doc_date: r.get(2)?,
                doc_number: r.get(3)?,
            })
        })
        .map_err(|_| AppError::internal("last_sale_rates_query"))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|_| AppError::internal("last_sale_rates_row"))?);
    }
    Ok(out)
}

pub fn get_sales_invoice(db: &Database, id: String) -> Result<SalesInvoiceDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    query_invoice_by_id(&conn, &id)
}

pub fn list_sales_invoices(
    db: &Database,
    input: ListSalesInvoicesInput,
) -> Result<ListSalesInvoicesResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut where_clauses: Vec<&str> = Vec::new();
    let mut sql_params: Vec<Value> = Vec::new();

    if let Some(fy) = opt_trimmed(input.financial_year_id) {
        where_clauses.push("financial_year_id = ?");
        sql_params.push(Value::Text(fy));
    }
    match input.doc_type.as_deref().unwrap_or("all") {
        "all" => {}
        t @ ("sales_invoice" | "credit_note" | "debit_note" | "proforma_invoice" | "quotation"
        | "delivery_challan" | "sales_order") => {
            where_clauses.push("doc_type = ?");
            sql_params.push(Value::Text(t.to_owned()));
        }
        _ => return Err(field_err("doc_type", "Invalid doc_type filter.")),
    }
    match input.status.as_deref().unwrap_or("all") {
        "all" => {}
        s @ ("draft" | "issued" | "cancelled") => {
            where_clauses.push("status = ?");
            sql_params.push(Value::Text(s.to_owned()));
        }
        _ => return Err(field_err("status", "Invalid status filter.")),
    }
    if let Some(pid) = opt_trimmed(input.party_id) {
        where_clauses.push("party_id = ?");
        sql_params.push(Value::Text(pid));
    }
    match opt_trimmed(input.workflow_status)
        .as_deref()
        .unwrap_or("all")
    {
        "all" => {}
        status @ ("draft"
        | "issued"
        | "sent"
        | "accepted"
        | "rejected"
        | "expired"
        | "paid"
        | "converted"
        | "delivered"
        | "returned"
        | "partially_billed"
        | "billed"
        | "superseded"
        | "cancelled"
        | "approved"
        | "closed"
        | "partially_received"
        | "partially_fulfilled"
        | "fulfilled") => {
            where_clauses.push("workflow_status = ?");
            sql_params.push(Value::Text(status.to_owned()));
        }
        _ => {
            return Err(field_err(
                "workflow_status",
                "Invalid workflow status filter.",
            ));
        }
    }
    if let Some(project) = opt_trimmed(input.project_id) {
        where_clauses.push(
            "EXISTS (SELECT 1 FROM construction_invoice_details cid
                     WHERE cid.invoice_id = sales_invoices.id AND cid.project_id = ?)",
        );
        sql_params.push(Value::Text(project));
    }
    if let Some(df) = opt_trimmed(input.date_from) {
        where_clauses.push("doc_date >= ?");
        sql_params.push(Value::Text(df));
    }
    if let Some(dt) = opt_trimmed(input.date_to) {
        where_clauses.push("doc_date <= ?");
        sql_params.push(Value::Text(dt));
    }
    if let Some(min_s) = opt_trimmed(input.min_amount) {
        let min_p = parse_money(&min_s).map_err(|_| field_err("min_amount", "Invalid amount."))?;
        where_clauses.push("grand_total_paise >= ?");
        sql_params.push(Value::Integer(min_p));
    }
    if let Some(max_s) = opt_trimmed(input.max_amount) {
        let max_p = parse_money(&max_s).map_err(|_| field_err("max_amount", "Invalid amount."))?;
        where_clauses.push("grand_total_paise <= ?");
        sql_params.push(Value::Integer(max_p));
    }
    if let Some(q) = opt_trimmed(input.search) {
        let pat = format!("%{}%", escape_like(&q));
        where_clauses.push(
            "(COALESCE(doc_number, '') LIKE ? ESCAPE '\\' OR party_name_snapshot LIKE ? ESCAPE '\\')",
        );
        sql_params.push(Value::Text(pat.clone()));
        sql_params.push(Value::Text(pat));
    }

    let where_sql = if where_clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", where_clauses.join(" AND "))
    };

    let sort_col = match input.sort_by.as_deref().unwrap_or("doc_date") {
        "doc_number" => "COALESCE(doc_number, '')",
        "party_name" => "party_name_snapshot COLLATE NOCASE",
        "grand_total" => "grand_total_paise",
        "status" => "status",
        _ => "doc_date",
    };
    let sort_dir = match input.sort_dir.as_deref().unwrap_or("desc") {
        "asc" => "ASC",
        _ => "DESC",
    };

    let count_sql = format!("SELECT COUNT(*) FROM sales_invoices {where_sql}");
    let total: i64 = conn
        .query_row(
            &count_sql,
            rusqlite::params_from_iter(sql_params.iter()),
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("count_sales_invoices"))?;

    let limit = i64::from(input.limit.unwrap_or(100).clamp(1, 500));
    let offset = i64::from(input.offset.unwrap_or(0));

    let list_sql = format!(
        "SELECT id, doc_type, linked_invoice_id, doc_number, doc_date, due_date,
                party_id, party_name_snapshot, party_gstin_snapshot,
                total_taxable_paise, total_tax_paise, grand_total_paise, status,
                workflow_status, valid_until,
                (SELECT cid.project_id FROM construction_invoice_details cid
                 WHERE cid.invoice_id = sales_invoices.id),
                (SELECT pr.name FROM construction_invoice_details cid
                 JOIN projects pr ON pr.id = cid.project_id
                 WHERE cid.invoice_id = sales_invoices.id),
                (EXISTS (SELECT 1 FROM audit_log a
                         WHERE a.entity = 'sales_invoices' AND a.entity_id = sales_invoices.id
                           AND a.action = 'create' AND a.actor LIKE 'agent:%')
                 AND NOT EXISTS (SELECT 1 FROM audit_log a
                         WHERE a.entity = 'sales_invoices' AND a.entity_id = sales_invoices.id
                           AND a.action IN ('create', 'update')
                           AND (a.actor IS NULL OR a.actor NOT LIKE 'agent:%')))
         FROM sales_invoices {where_sql}
         ORDER BY {sort_col} {sort_dir}, id DESC LIMIT ? OFFSET ?"
    );
    let mut query_params = sql_params;
    query_params.push(Value::Integer(limit));
    query_params.push(Value::Integer(offset));

    let mut stmt = conn
        .prepare(&list_sql)
        .map_err(|_| AppError::internal("list_sales_invoices_prepare"))?;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let rows = stmt
        .query_map(rusqlite::params_from_iter(query_params.iter()), |r| {
            let status: String = r.get(12)?;
            let workflow_status: String = r.get(13)?;
            let valid_until: Option<String> = r.get(14)?;
            Ok(SalesInvoiceSummaryDto {
                id: r.get(0)?,
                doc_type: r.get(1)?,
                linked_invoice_id: r.get(2)?,
                doc_number: r.get(3)?,
                doc_date: r.get(4)?,
                due_date: r.get(5)?,
                party_id: r.get(6)?,
                party_name_snapshot: r.get(7)?,
                party_gstin_snapshot: r.get(8)?,
                total_taxable: money_string(r.get::<_, i64>(9)?),
                total_tax: money_string(r.get::<_, i64>(10)?),
                grand_total: money_string(r.get::<_, i64>(11)?),
                status,
                expired: crate::services::documents::is_expired(
                    valid_until.as_deref(),
                    &workflow_status,
                    &today,
                ),
                workflow_status,
                valid_until,
                project_id: r.get(15)?,
                project_name: r.get(16)?,
                created_by_agent: r.get::<_, i64>(17)? != 0,
            })
        })
        .map_err(|_| AppError::internal("list_sales_invoices_query"))?;

    let mut items = Vec::new();
    for r in rows {
        items.push(r.map_err(|_| AppError::internal("list_sales_invoices_row"))?);
    }
    Ok(ListSalesInvoicesResult {
        items,
        total: u32::try_from(total).unwrap_or(0),
    })
}
