// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Commercial document workflow for P07–P10.
//!
//! Quotations, proformas, delivery challans and purchase orders live in the
//! existing `sales_invoices` / `purchase_bills` rows but never post to the
//! ledger or move stock (except a challan's dispatch, which is stock *out*).
//! Their commercial lifecycle is stored in `workflow_status`, which is
//! deliberately mutable after issue so a conversion can mark the source as
//! converted/partially billed without touching the frozen invoice snapshot.
//!
//! Every function here is deterministic and integer-only. Money is parsed with
//! `billing_core::parse_money`; quantities use thousandths.

use crate::{db::Database, services::AppError};
use billing_core::parse_money;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

const SALES_DOC_TYPES: &[&str] = &[
    "sales_invoice",
    "credit_note",
    "debit_note",
    "proforma_invoice",
    "quotation",
    "delivery_challan",
    "sales_order",
];
const NON_ACCOUNTING_SALES: &[&str] = &[
    "proforma_invoice",
    "quotation",
    "delivery_challan",
    "sales_order",
];

/// Supplier-facing editable document types that carry a reference snapshot.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Sales,
    Purchase,
}

impl Kind {
    fn of(doc_type: &str) -> Result<Self, AppError> {
        match doc_type {
            t if SALES_DOC_TYPES.contains(&t) => Ok(Kind::Sales),
            "purchase_bill" | "purchase_order" => Ok(Kind::Purchase),
            _ => Err(field_err("doc_type", "Invalid document type.")),
        }
    }

    fn table(self) -> &'static str {
        match self {
            Kind::Sales => "sales_invoices",
            Kind::Purchase => "purchase_bills",
        }
    }
}

/// Statuses each document type may be in. Mirrors `docTypeConfig` in the UI.
fn statuses_for(doc_type: &str) -> Option<&'static [&'static str]> {
    const INVOICE: &[&str] = &["draft", "issued", "cancelled"];
    const PROFORMA: &[&str] = &[
        "draft",
        "sent",
        "paid",
        "rejected",
        "expired",
        "partially_converted",
        "converted",
        "cancelled",
    ];
    const QUOTATION: &[&str] = &[
        "draft",
        "sent",
        "accepted",
        "rejected",
        "expired",
        "partially_converted",
        "converted",
        "cancelled",
    ];
    const CHALLAN: &[&str] = &[
        "draft",
        "issued",
        "delivered",
        "returned",
        "partially_billed",
        "billed",
        "cancelled",
    ];
    const PO: &[&str] = &[
        "draft",
        "approved",
        "sent",
        "partially_received",
        "closed",
        "cancelled",
    ];
    const SALES_ORDER: &[&str] = &[
        "draft",
        "issued",
        "partially_fulfilled",
        "fulfilled",
        "cancelled",
    ];
    match doc_type {
        "sales_invoice" | "credit_note" | "debit_note" => Some(INVOICE),
        "proforma_invoice" => Some(PROFORMA),
        "quotation" => Some(QUOTATION),
        "delivery_challan" => Some(CHALLAN),
        "sales_order" => Some(SALES_ORDER),
        "purchase_order" => Some(PO),
        "purchase_bill" => Some(&["draft", "received", "cancelled"]),
        "purchase_return" => Some(&["draft", "received", "cancelled"]),
        _ => None,
    }
}

/// Allowed workflow transitions. A missing entry means "no forward transition";
/// cancellation and governed edits are handled separately.
fn allowed_transition(doc_type: &str, from: &str, to: &str) -> bool {
    match doc_type {
        "proforma_invoice" => matches!(
            (from, to),
            ("draft", "sent")
                | ("sent", "paid")
                | ("sent", "rejected")
                | ("draft", "expired")
                | ("sent", "expired")
                | ("paid", "converted")
        ),
        "quotation" => matches!(
            (from, to),
            ("draft", "sent")
                | ("sent", "accepted")
                | ("sent", "rejected")
                | ("draft", "expired")
                | ("sent", "expired")
                | ("accepted", "converted")
        ),
        "delivery_challan" => matches!(
            (from, to),
            ("draft", "issued")
                | ("issued", "delivered")
                | ("delivered", "returned")
                | ("issued", "partially_billed")
                | ("partially_billed", "billed")
                | ("delivered", "partially_billed")
                | ("delivered", "billed")
        ),
        "sales_order" => matches!(
            (from, to),
            ("draft", "issued")
                | ("issued", "cancelled")
                | ("issued", "partially_fulfilled")
                | ("issued", "fulfilled")
                | ("partially_fulfilled", "fulfilled")
        ),
        "purchase_order" => matches!(
            (from, to),
            ("draft", "approved")
                | ("approved", "sent")
                | ("sent", "partially_received")
                | ("partially_received", "closed")
                | ("sent", "closed")
                | ("draft", "cancelled")
                | ("approved", "cancelled")
                | ("sent", "cancelled")
        ),
        _ => false,
    }
}

fn opt_trimmed(value: Option<String>) -> Option<String> {
    value.and_then(|raw| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    })
}

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let message = message.into();
    let mut fields = BTreeMap::new();
    fields.insert(field.to_owned(), message.clone());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message,
        fields: Some(fields),
    }
}

fn internal(op: &'static str) -> AppError {
    AppError::internal(op)
}

fn device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| internal("document_workflow_device_identity"))
}

fn valid_date(value: &str) -> bool {
    chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
}

fn parse_amount(raw: Option<String>, field: &str) -> Result<i64, AppError> {
    match opt_trimmed(raw) {
        None => Ok(0),
        Some(value) => parse_money(&value).map_err(|_| field_err(field, "Enter a valid amount.")),
    }
}

/// Parse a quantity with up to three decimals into thousandths.
fn parse_qty_thousandths(raw: &str, field: &str) -> Result<i64, AppError> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok(0);
    }
    let (whole, frac) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || frac.len() > 3
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return Err(field_err(
            field,
            "Enter a quantity greater than or equal to 0 (max 3 decimals).",
        ));
    }
    let whole: i64 = whole
        .parse()
        .map_err(|_| field_err(field, "Enter a valid quantity."))?;
    let frac: i64 = if frac.is_empty() {
        0
    } else {
        format!("{frac:0<3}")
            .parse()
            .map_err(|_| field_err(field, "Enter a valid quantity."))?
    };
    Ok(whole * 1000 + frac)
}

fn format_qty(thousandths: i64) -> String {
    let whole = thousandths / 1000;
    let frac = thousandths % 1000;
    if frac == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{}", format!("{frac:03}").trim_end_matches('0'))
    }
}

// ---------------------------------------------------------------------------
// Workflow reads and transitions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct DocumentWorkflowDto {
    pub id: String,
    pub doc_type: String,
    pub doc_number: Option<String>,
    /// Accounting state: draft | issued | posted | cancelled.
    pub status: String,
    /// Commercial lifecycle state.
    pub workflow_status: String,
    pub allowed_statuses: Vec<String>,
    /// `valid_until` for quotation/proforma, null otherwise.
    pub valid_until: Option<String>,
    /// True when `valid_until` is in the past and the document is still open.
    pub expired: bool,
    pub allowed_transitions: Vec<String>,
    /// True when the document has a converted / part-converted successor.
    pub has_successor: bool,
}

struct DocRow {
    doc_type: String,
    status: String,
    workflow_status: String,
    valid_until: Option<String>,
    doc_number: Option<String>,
}

fn load_doc(conn: &Connection, kind: Kind, id: &str) -> Result<DocRow, AppError> {
    let valid_until = match kind {
        Kind::Sales => "valid_until",
        Kind::Purchase => "NULL AS valid_until",
    };
    conn.query_row(
        &format!(
            "SELECT doc_type, status, workflow_status, {valid_until}, doc_number FROM {} WHERE id = ?1",
            kind.table()
        ),
        [id],
        |r| {
            Ok(DocRow {
                doc_type: r.get(0)?,
                status: r.get(1)?,
                workflow_status: r.get(2)?,
                valid_until: r.get(3)?,
                doc_number: r.get(4)?,
            })
        },
    )
    .optional()
    .map_err(|_| internal("workflow_load_doc"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Document not found.".into(),
        fields: None,
    })
}

pub(crate) fn is_expired(valid_until: Option<&str>, workflow_status: &str, today: &str) -> bool {
    if matches!(
        workflow_status,
        "converted" | "partially_converted" | "paid" | "cancelled" | "rejected" | "accepted"
    ) {
        return false;
    }
    valid_until.is_some_and(|date| date < today)
}

fn build_workflow_dto(
    conn: &Connection,
    id: &str,
    row: &DocRow,
    today: &str,
) -> Result<DocumentWorkflowDto, AppError> {
    let statuses = statuses_for(&row.doc_type).unwrap_or(&[]);
    let allowed_transitions = statuses
        .iter()
        .filter(|to| allowed_transition(&row.doc_type, &row.workflow_status, to))
        .map(|s| (*s).to_owned())
        .collect();
    let has_successor: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM document_links WHERE source_doc_id = ?1)",
            [id],
            |r| r.get::<_, i64>(0).map(|v| v != 0),
        )
        .map_err(|_| internal("workflow_successor"))?;
    Ok(DocumentWorkflowDto {
        id: id.to_owned(),
        doc_type: row.doc_type.clone(),
        doc_number: row.doc_number.clone(),
        status: row.status.clone(),
        workflow_status: row.workflow_status.clone(),
        allowed_statuses: statuses.iter().map(|s| (*s).to_owned()).collect(),
        valid_until: row.valid_until.clone(),
        expired: is_expired(row.valid_until.as_deref(), &row.workflow_status, today),
        allowed_transitions,
        has_successor,
    })
}

pub fn get_document_workflow(
    db: &Database,
    doc_type: String,
    id: String,
) -> Result<DocumentWorkflowDto, AppError> {
    let kind = Kind::of(doc_type.trim())?;
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let row = load_doc(&conn, kind, &id)?;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    build_workflow_dto(&conn, &id, &row, &today)
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct TransitionDocumentInput {
    pub doc_type: String,
    pub id: String,
    pub to_status: String,
    pub note: Option<String>,
}

/// Advance the commercial lifecycle. Accounting status is *not* changed here:
/// issuing a proforma/quotation/challan uses the existing issue command, and
/// purchase-order approval sets `workflow_status` only.
pub fn transition_document(
    db: &Database,
    input: TransitionDocumentInput,
) -> Result<DocumentWorkflowDto, AppError> {
    let doc_type = input.doc_type.trim().to_owned();
    let kind = Kind::of(&doc_type)?;
    let to_status = input.to_status.trim().to_owned();
    let mut conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| internal("workflow_transition_tx"))?;
    let row = load_doc(&tx, kind, &input.id)?;
    let statuses = statuses_for(&row.doc_type).unwrap_or(&[]);
    if !statuses.contains(&to_status.as_str()) {
        return Err(field_err(
            "to_status",
            "That status is not valid for this document type.",
        ));
    }
    if row.status == "cancelled" {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "A cancelled document cannot change status.".into(),
            fields: None,
        });
    }
    // Cancelling is always allowed from an open state through the existing
    // cancel command; here we only govern forward commercial transitions.
    if to_status == "cancelled" {
        return Err(field_err(
            "to_status",
            "Use the cancel action to cancel a document.",
        ));
    }
    if !allowed_transition(&row.doc_type, &row.workflow_status, &to_status) {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: format!(
                "A {} document cannot move from {} to {}.",
                row.doc_type, row.workflow_status, to_status
            ),
            fields: None,
        });
    }
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        &format!(
            "UPDATE {table} SET workflow_status = ?1, updated_at = ?2 WHERE id = ?3",
            table = kind.table()
        ),
        params![to_status, now, input.id],
    )
    .map_err(|_| internal("workflow_transition_update"))?;
    crate::services::audit::record_audit(
        &tx,
        kind.table(),
        &input.id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "workflow_status": row.workflow_status }).to_string()),
        Some(
            &serde_json::json!({
                "workflow_status": to_status,
                "note": opt_trimmed(input.note),
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| internal("workflow_transition_audit"))?;
    tx.commit()
        .map_err(|_| internal("workflow_transition_commit"))?;

    let row = load_doc(&conn, kind, &input.id)?;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    build_workflow_dto(&conn, &input.id, &row, &today)
}

/// Clone a quotation into its next revision. The quotation number stays fixed;
/// `revision` increments, the new row starts as a draft and the previous
/// revision is marked `superseded` so it becomes read-only.
pub fn revise_quotation(
    db: &Database,
    quotation_id: String,
) -> Result<crate::services::sales::SalesInvoiceDto, AppError> {
    let mut conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| internal("revise_quotation_tx"))?;

    let row: Option<(String, String, String, i64, Option<String>)> = tx
        .query_row(
            "SELECT doc_type, status, workflow_status, revision, doc_number
             FROM sales_invoices WHERE id = ?1",
            [&quotation_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()
        .map_err(|_| internal("revise_quotation_read"))?;
    let Some((doc_type, status, workflow_status, revision, _doc_number)) = row else {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Quotation not found.".into(),
            fields: None,
        });
    };
    if doc_type != "quotation" {
        return Err(field_err("quotation_id", "Only quotations can be revised."));
    }
    if status == "cancelled" || !matches!(workflow_status.as_str(), "draft" | "sent" | "accepted") {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "Only a draft, sent or accepted quotation can be revised.".into(),
            fields: None,
        });
    }

    let new_id = uuid::Uuid::now_v7().to_string();
    let now = chrono::Utc::now().to_rfc3339();

    // Clone the header and all side tables with `SELECT *` into temporary
    // tables so the column list never drifts when new fields are added.
    tx.execute("DROP TABLE IF EXISTS temp.tmp_revision_header", [])
        .map_err(|_| internal("revise_quotation_clone_header"))?;
    tx.execute(
        "CREATE TEMP TABLE tmp_revision_header AS
             SELECT * FROM sales_invoices WHERE id = ?1",
        params![quotation_id],
    )
    .map_err(|_| internal("revise_quotation_clone_header"))?;
    tx.execute(
        "UPDATE tmp_revision_header SET
                id = ?2, revision = revision + 1, status = 'draft',
                workflow_status = 'draft', issued_at = NULL,
                cancelled_at = NULL, cancel_reason = NULL, idempotency_key = NULL,
                source_document_id = ?1, source_document_type = 'quotation',
                created_at = ?3, updated_at = ?3",
        params![quotation_id, new_id, now],
    )
    .map_err(|_| internal("revise_quotation_header_update"))?;
    tx.execute(
        "INSERT INTO sales_invoices SELECT * FROM tmp_revision_header",
        [],
    )
    .map_err(|_| internal("revise_quotation_header_insert"))?;

    tx.execute("DROP TABLE IF EXISTS temp.tmp_revision_lines", [])
        .map_err(|_| internal("revise_quotation_clone_lines"))?;
    tx.execute(
        "CREATE TEMP TABLE tmp_revision_lines AS
             SELECT * FROM sales_invoice_lines WHERE invoice_id = ?1",
        params![quotation_id],
    )
    .map_err(|_| internal("revise_quotation_clone_lines"))?;
    tx.execute(
        "UPDATE tmp_revision_lines SET
                id = 'ql-' || lower(hex(randomblob(16))),
                invoice_id = ?2, created_at = ?3, updated_at = ?3",
        params![quotation_id, new_id, now],
    )
    .map_err(|_| internal("revise_quotation_lines_update"))?;
    tx.execute(
        "INSERT INTO sales_invoice_lines SELECT * FROM tmp_revision_lines",
        [],
    )
    .map_err(|_| internal("revise_quotation_lines_insert"))?;

    tx.execute("DROP TABLE IF EXISTS temp.tmp_revision_transport", [])
        .map_err(|_| internal("revise_quotation_clone_transport"))?;
    tx.execute(
        "CREATE TEMP TABLE tmp_revision_transport AS
             SELECT * FROM sales_invoice_transport WHERE invoice_id = ?1",
        params![quotation_id],
    )
    .map_err(|_| internal("revise_quotation_clone_transport"))?;
    tx.execute(
        "UPDATE tmp_revision_transport SET invoice_id = ?2, created_at = ?3, updated_at = ?3",
        params![quotation_id, new_id, now],
    )
    .map_err(|_| internal("revise_quotation_transport_update"))?;
    tx.execute(
        "INSERT INTO sales_invoice_transport SELECT * FROM tmp_revision_transport",
        [],
    )
    .map_err(|_| internal("revise_quotation_transport_insert"))?;

    tx.execute(
        "UPDATE sales_invoices SET workflow_status = 'superseded', updated_at = ?1 WHERE id = ?2",
        params![now, quotation_id],
    )
    .map_err(|_| internal("revise_quotation_supersede"))?;

    for (id, before, after) in [
        (
            quotation_id.clone(),
            serde_json::json!({ "workflow_status": workflow_status }),
            serde_json::json!({ "workflow_status": "superseded", "revision": revision + 1 }),
        ),
        (
            new_id.clone(),
            serde_json::json!({ "revision": revision }),
            serde_json::json!({ "revision": revision + 1, "status": "draft" }),
        ),
    ] {
        crate::services::audit::record_audit(
            &tx,
            "sales_invoices",
            &id,
            "update",
            Some(&dev_id),
            Some(&before.to_string()),
            Some(&after.to_string()),
            &dev_id,
        )
        .map_err(|_| internal("revise_quotation_audit"))?;
    }

    tx.commit()
        .map_err(|_| internal("revise_quotation_commit"))?;
    drop(conn);

    crate::services::sales::get_sales_invoice(db, new_id)
}

/// Compute `expired` on read without a background job: an open quotation or
/// proforma past `valid_until` is reported expired, and the stored state is
/// updated lazily when it is still in an open state.
pub fn refresh_expiry(
    conn: &Connection,
    doc_type: &str,
    id: &str,
    today: &str,
) -> Result<(), AppError> {
    let table = match doc_type {
        "quotation" | "proforma_invoice" => "sales_invoices",
        _ => return Ok(()),
    };
    let row: Option<(String, Option<String>)> = conn
        .query_row(
            &format!("SELECT workflow_status, valid_until FROM {table} WHERE id = ?1"),
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| internal("refresh_expiry_read"))?;
    let Some((status, valid_until)) = row else {
        return Ok(());
    };
    if !matches!(status.as_str(), "draft" | "sent") {
        return Ok(());
    }
    if is_expired(valid_until.as_deref(), &status, today) {
        conn.execute(
            &format!(
                "UPDATE {table} SET workflow_status = 'expired', updated_at = ?1 WHERE id = ?2"
            ),
            params![chrono::Utc::now().to_rfc3339(), id],
        )
        .map_err(|_| internal("refresh_expiry_update"))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Linking and conversion
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct DocumentLineLinkDto {
    pub source_line_id: String,
    pub target_line_id: String,
    pub converted_qty: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct DocumentLinkDto {
    pub id: String,
    pub source_doc_type: String,
    pub source_doc_id: String,
    pub target_doc_type: String,
    pub target_doc_id: String,
    pub target_doc_number: Option<String>,
    pub moved_stock: bool,
    pub lines: Vec<DocumentLineLinkDto>,
}

/// A requested partial quantity for one source line.
#[derive(Debug, Clone, Deserialize, Type)]
pub struct LineQuantity {
    pub line_no: u32,
    /// Decimal quantity string, `0 < quantity <= remaining`.
    pub quantity: String,
}

/// Project and work-order selection required when a quotation is turned into a
/// construction invoice. Optional so every other conversion is unchanged.
#[derive(Debug, Clone, Deserialize, Type)]
pub struct ConstructionConversionInput {
    pub project_id: String,
    pub work_order_id: String,
    /// `running` | `final` | `advance` | `material_supply` | `variation`.
    /// Defaults to `running`, the normal RA-billing mode.
    #[serde(default)]
    pub bill_type: Option<String>,
    #[serde(default)]
    pub role_preset: Option<String>,
    #[serde(default)]
    pub bill_period_from: Option<String>,
    #[serde(default)]
    pub bill_period_to: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ConvertDocumentInput {
    pub source_doc_type: String,
    pub source_doc_id: String,
    /// `sales_invoice` | `proforma_invoice` | `purchase_bill` |
    /// `construction_invoice`
    pub target_doc_type: String,
    pub target_doc_date: String,
    pub target_financial_year_id: String,
    /// Line numbers to convert at their full remaining quantity. Ignored when
    /// `line_quantities` is set. Empty means all non-optional lines with a
    /// remaining quantity.
    #[serde(default)]
    pub line_numbers: Vec<u32>,
    /// Per-line partial quantities. When present these lines (and only these)
    /// are converted at the requested quantity; each must be positive and no
    /// greater than the line's remaining quantity.
    #[serde(default)]
    pub line_quantities: Vec<LineQuantity>,
    /// When true, quantities are copied as-is; false reuses only the selection.
    #[serde(default)]
    pub lock_quoted_prices: bool,
    /// Required when `target_doc_type` is `construction_invoice`.
    #[serde(default)]
    pub construction: Option<ConstructionConversionInput>,
}

/// Supported source → target conversions.
fn conversion_supported(source: &str, target: &str) -> bool {
    matches!(
        (source, target),
        ("quotation", "proforma_invoice")
            | ("quotation", "sales_invoice")
            | ("quotation", "construction_invoice")
            | ("proforma_invoice", "sales_invoice")
            | ("delivery_challan", "sales_invoice")
            | ("sales_order", "delivery_challan")
            | ("sales_order", "sales_invoice")
            | ("purchase_order", "purchase_bill")
    )
}

/// Challan purposes whose goods may be invoiced. Mirrors the `billable` entries
/// in `src/features/documents/doc-type-config.ts::challanPurposes`.
fn challan_purpose_billable(purpose: &str) -> bool {
    matches!(purpose, "supply_invoice_to_follow" | "on_approval")
}

/// One source line as the conversion planner needs it.
struct SourceLine {
    line_no: u32,
    line_id: String,
    quantity_thousandths: i64,
    is_optional: bool,
}

fn already_converted_qty(conn: &Connection, source_line_id: &str) -> Result<i64, AppError> {
    let mut stmt = conn
        .prepare("SELECT converted_qty FROM document_line_links WHERE source_line_id = ?1")
        .map_err(|_| internal("converted_qty_prepare"))?;
    let rows = stmt
        .query_map([source_line_id], |r| r.get::<_, String>(0))
        .map_err(|_| internal("converted_qty_query"))?;
    let mut total = 0i64;
    for row in rows {
        total += parse_qty_thousandths(
            &row.map_err(|_| internal("converted_qty_row"))?,
            "converted_qty",
        )?;
    }
    Ok(total)
}

/// Resolve the requested selection into `(source_line_no, quantity)` pairs and
/// enforce that no conversion exceeds the remaining quantity.
fn plan_conversion(
    conn: &Connection,
    lines: &[SourceLine],
    input: &ConvertDocumentInput,
) -> Result<Vec<(u32, i64)>, AppError> {
    let remaining_for = |line: &SourceLine| -> Result<i64, AppError> {
        Ok(line.quantity_thousandths - already_converted_qty(conn, &line.line_id)?)
    };

    if !input.line_quantities.is_empty() {
        let mut seen = std::collections::BTreeSet::new();
        let mut planned = Vec::with_capacity(input.line_quantities.len());
        for requested in &input.line_quantities {
            if !seen.insert(requested.line_no) {
                return Err(field_err(
                    "line_quantities",
                    "Each line can be converted only once per request.",
                ));
            }
            let line = lines
                .iter()
                .find(|l| l.line_no == requested.line_no)
                .ok_or_else(|| {
                    field_err(
                        "line_quantities",
                        format!(
                            "Line {} does not exist on the source document.",
                            requested.line_no
                        ),
                    )
                })?;
            let qty = parse_qty_thousandths(requested.quantity.trim(), "line_quantities")?;
            if qty <= 0 {
                return Err(field_err(
                    "line_quantities",
                    "Enter a quantity greater than zero.",
                ));
            }
            let remaining = remaining_for(line)?;
            if remaining <= 0 {
                return Err(field_err(
                    "line_quantities",
                    format!(
                        "Line {} has already been fully converted.",
                        requested.line_no
                    ),
                ));
            }
            if qty > remaining {
                return Err(field_err(
                    "line_quantities",
                    format!(
                        "Line {} has only {} remaining.",
                        requested.line_no,
                        format_qty(remaining)
                    ),
                ));
            }
            planned.push((requested.line_no, qty));
        }
        planned.sort_by_key(|(line_no, _)| *line_no);
        return Ok(planned);
    }

    if !input.line_numbers.is_empty() {
        let mut selection = input.line_numbers.clone();
        selection.sort_unstable();
        selection.dedup();
        let mut planned = Vec::with_capacity(selection.len());
        for line_no in selection {
            let line = lines.iter().find(|l| l.line_no == line_no).ok_or_else(|| {
                field_err(
                    "line_numbers",
                    format!("Line {line_no} does not exist on the source document."),
                )
            })?;
            let remaining = remaining_for(line)?;
            if remaining <= 0 {
                return Err(field_err(
                    "line_numbers",
                    format!("Line {line_no} has already been fully converted."),
                ));
            }
            planned.push((line_no, remaining));
        }
        return Ok(planned);
    }

    let mut planned = Vec::new();
    for line in lines.iter().filter(|l| !l.is_optional) {
        let remaining = remaining_for(line)?;
        if remaining > 0 {
            planned.push((line.line_no, remaining));
        }
    }
    if planned.is_empty() {
        return Err(field_err(
            "line_numbers",
            "Nothing remains to convert on this document.",
        ));
    }
    Ok(planned)
}

/// Build a sales input for the selected source lines at the requested
/// quantities. Only the selected lines and quantities are carried forward.
fn sales_input_from_source(
    source: &crate::services::sales::SalesInvoiceDto,
    target_type: &str,
    target_date: &str,
    target_fy_id: &str,
    planned: &[(u32, i64)],
    copy_received_now: bool,
) -> Result<crate::services::sales::SalesInvoiceInput, AppError> {
    use crate::services::gst_preview::PreviewDiscount;
    use crate::services::sales::{SalesInvoiceInput, SalesInvoiceLineInput};

    let mut lines = Vec::with_capacity(planned.len());
    for &(line_no, quantity) in planned {
        let line = source
            .lines
            .iter()
            .find(|line| line.line_no == line_no)
            .ok_or_else(|| internal("conversion_source_line_missing"))?;
        lines.push(SalesInvoiceLineInput {
            item_id: line.item_id.clone(),
            quantity: format_qty(quantity),
            unit_code: Some(line.unit_code_snapshot.clone()),
            unit_price: Some(line.unit_price.clone()),
            discount: match line.discount_kind.as_str() {
                "percent_bps" => PreviewDiscount::PercentBps(line.discount_value),
                "amount_paise" => PreviewDiscount::Amount(line.discount_amount.clone()),
                _ => PreviewDiscount::None,
            },
            tax_inclusive: Some(line.tax_inclusive),
            treatment: Some(line.treatment.clone()),
            is_optional: Some(line.is_optional),
            packages: line.packages,
            gross_weight: line.gross_weight.clone(),
            net_weight: line.net_weight.clone(),
            batch_no: line.batch_no.clone(),
            serial_no: line.serial_no.clone(),
            expiry_date: line.expiry_date.clone(),
            condition_note: line.condition_note.clone(),
            scheme_discount_steps: None,
        });
    }

    let linked_invoice_id = if matches!(target_type, "credit_note" | "debit_note") {
        source.linked_invoice_id.clone()
    } else {
        None
    };
    Ok(SalesInvoiceInput {
        doc_type: target_type.to_owned(),
        linked_invoice_id,
        note_reason: source.note_reason.clone(),
        series_id: None, // Use the default series in the target financial year.
        doc_date: target_date.to_owned(),
        due_date: None,
        financial_year_id: target_fy_id.to_owned(),
        warehouse_id: source.warehouse_id.clone(),
        party_id: source.party_id.clone(),
        buyer_type: Some(source.buyer_type.clone()),
        supply_type: Some(source.supply_type.clone()),
        place_of_supply_state_code: Some(source.place_of_supply_state_code.clone()),
        place_of_supply_reason: source.place_of_supply_reason.clone(),
        customer_po_no: source.customer_po_no.clone(),
        customer_po_date: source.customer_po_date.clone(),
        challan_ref: source.challan_ref.clone(),
        payment_mode: source.payment_mode.clone(),
        declaration_text: source.declaration_text.clone(),
        jurisdiction_text: source.jurisdiction_text.clone(),
        cheque_note: source.cheque_note.clone(),
        // Never duplicate an amount received at issue across partial targets.
        received_now: copy_received_now.then(|| source.received_now.clone()),
        transport: source.transport.clone(),
        is_reverse_charge: source.is_reverse_charge,
        round_off_enabled: source.round_off_enabled,
        notes: source.notes.clone(),
        idempotency_key: None,
        client_expected_grand_total: None,
        salesman_id: source.salesman_id.clone(),
        cost_centre_id: source.cost_centre_id.clone(),
        lines,
    })
}

/// Build a vendor-bill input from the selected purchase-order lines.
fn purchase_input_from_source(
    source: &crate::services::purchases::PurchaseBillDto,
    target_date: &str,
    target_fy_id: &str,
    planned: &[(u32, i64)],
    vendor_invoice_no: String,
) -> Result<crate::services::purchases::PurchaseBillInput, AppError> {
    use crate::services::gst_preview::PreviewDiscount;
    use crate::services::purchases::{PurchaseBillInput, PurchaseBillLineInput};

    let mut lines = Vec::with_capacity(planned.len());
    for &(line_no, quantity) in planned {
        let line = source
            .lines
            .iter()
            .find(|line| line.line_no == line_no)
            .ok_or_else(|| internal("conversion_source_line_missing"))?;
        lines.push(PurchaseBillLineInput {
            item_id: line.item_id.clone(),
            quantity: format_qty(quantity),
            unit_code: Some(line.unit_code_snapshot.clone()),
            unit_price: Some(line.unit_price.clone()),
            discount: match line.discount_kind.as_str() {
                "percent_bps" => PreviewDiscount::PercentBps(line.discount_value),
                "amount_paise" => PreviewDiscount::Amount(line.discount_amount.clone()),
                _ => PreviewDiscount::None,
            },
            tax_inclusive: Some(line.tax_inclusive),
            treatment: Some(line.treatment.clone()),
            itc_eligibility: line.itc_eligibility.clone(),
            itc_reason: line.itc_reason.clone(),
            vendor_part_code: line.vendor_part_code.clone(),
            required_by_date: line.required_by_date.clone(),
            batch_no: line.batch_no.clone(),
            serial_no: line.serial_no.clone(),
            expiry_date: line.expiry_date.clone(),
        });
    }

    // A PO's placeholder supplier number becomes a traceable "FROM-<PO>".
    // The caller disambiguates repeated partial conversions.

    Ok(PurchaseBillInput {
        doc_type: "purchase_bill".into(),
        linked_bill_id: None,
        return_reason: source.return_reason.clone(),
        series_id: None,
        vendor_invoice_no,
        vendor_invoice_date: target_date.to_owned(),
        bill_date: target_date.to_owned(),
        due_date: None,
        financial_year_id: target_fy_id.to_owned(),
        warehouse_id: source.warehouse_id.clone(),
        vendor_id: source.vendor_id.clone(),
        supplier_registration_type: Some(source.supplier_registration_type.clone()),
        place_of_supply_state_code: Some(source.place_of_supply_state_code.clone()),
        is_reverse_charge: source.is_reverse_charge,
        round_off_enabled: source.round_off_enabled,
        notes: source.notes.clone(),
        idempotency_key: None,
        client_expected_grand_total: None,
        lines,
    })
}

/// Pick a placeholder supplier bill number that does not collide with an
/// existing bill for the same vendor and financial year.
fn unique_vendor_invoice_no(
    conn: &Connection,
    vendor_id: &str,
    fy_id: &str,
    base: &str,
) -> Result<String, AppError> {
    let mut candidate = base.to_owned();
    let mut suffix = 1u32;
    loop {
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM purchase_bills
                 WHERE financial_year_id = ?1 AND vendor_id = ?2
                   AND doc_type = 'purchase_bill'
                   AND lower(trim(vendor_invoice_no)) = lower(trim(?3))
                   AND status != 'cancelled')",
                params![fy_id, vendor_id, candidate],
                |row| row.get::<_, i64>(0).map(|value| value != 0),
            )
            .map_err(|_| internal("convert_vendor_invoice_lookup"))?;
        if !exists {
            return Ok(candidate);
        }
        suffix += 1;
        candidate = format!("{base}-{suffix}");
    }
}

/// True when any non-optional source line would still have quantity left after
/// applying `planned` (which is not yet written to `document_line_links`).
fn conversion_leaves_remainder(
    conn: &Connection,
    lines: &[SourceLine],
    planned: &[(u32, i64)],
) -> Result<bool, AppError> {
    for line in lines.iter().filter(|line| !line.is_optional) {
        let mut converted = already_converted_qty(conn, &line.line_id)?;
        if let Some((_, quantity)) = planned.iter().find(|(line_no, _)| *line_no == line.line_no) {
            converted += *quantity;
        }
        if converted < line.quantity_thousandths {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Insert a `document_line_link` for every planned line. Target lines are in
/// `(line_no, id)` form so the mapping stays explicit.
fn write_line_links(
    conn: &Connection,
    link_id: &str,
    source_lines: &[SourceLine],
    target_lines: &[(u32, String)],
    planned: &[(u32, i64)],
    device_id: &str,
    now: &str,
) -> Result<(), AppError> {
    if target_lines.len() != planned.len() {
        return Err(internal("conversion_line_count_mismatch"));
    }
    for (index, &(line_no, quantity)) in planned.iter().enumerate() {
        let source_line = source_lines
            .iter()
            .find(|line| line.line_no == line_no)
            .ok_or_else(|| internal("conversion_source_line_missing"))?;
        let (_, target_line_id) = &target_lines[index];
        conn.execute(
            "INSERT INTO document_line_links (
                id, link_id, source_line_id, target_line_id, converted_qty, device_id, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                uuid::Uuid::now_v7().to_string(),
                link_id,
                source_line.line_id,
                target_line_id,
                format_qty(quantity),
                device_id,
                now,
            ],
        )
        .map_err(|_| internal("convert_insert_line_link"))?;
    }
    Ok(())
}

/// Convert a source document into a fresh *draft* of the target type, writing
/// the lineage. The returned document is always a draft; issuing it is the
/// user's separate action. The target, its line links and the source status
/// change all commit in one transaction, so a failure leaves no partial state.
pub fn convert_document(db: &Database, input: ConvertDocumentInput) -> Result<String, AppError> {
    convert_document_as(db, input, None)
}

/// As [`convert_document`], attributing the target's create audit and the
/// source update to `audit_actor`. Agent tools pass `agent:<session>`; the
/// target is still only ever a draft.
pub(crate) fn convert_document_as(
    db: &Database,
    input: ConvertDocumentInput,
    audit_actor: Option<&str>,
) -> Result<String, AppError> {
    let source_type = input.source_doc_type.trim().to_owned();
    let target_type = input.target_doc_type.trim().to_owned();
    if !conversion_supported(&source_type, &target_type) {
        return Err(field_err(
            "target_doc_type",
            "That conversion is not supported.",
        ));
    }
    if !valid_date(input.target_doc_date.trim()) {
        return Err(field_err("target_doc_date", "Use YYYY-MM-DD format."));
    }
    // A construction invoice is stored as a sales invoice with construction
    // side tables; the requested target type still drives the branch below.
    let target_storage_type = if target_type == "construction_invoice" {
        "sales_invoice"
    } else {
        target_type.as_str()
    };
    if target_type == "construction_invoice" {
        let construction = input.construction.as_ref().ok_or_else(|| {
            field_err(
                "construction",
                "Select a project and work order for the construction invoice.",
            )
        })?;
        if construction.project_id.trim().is_empty() {
            return Err(field_err("construction", "Select a project."));
        }
        if construction.work_order_id.trim().is_empty() {
            return Err(field_err("construction", "Select a work order."));
        }
    }

    let mut conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| internal("convert_tx"))?;
    let now = chrono::Utc::now().to_rfc3339();
    let source_kind = Kind::of(&source_type)?;

    let target_id;
    let partial;
    match (source_type.as_str(), target_type.as_str()) {
        ("quotation", "proforma_invoice")
        | ("quotation", "sales_invoice")
        | ("quotation", "construction_invoice")
        | ("proforma_invoice", "sales_invoice")
        | ("delivery_challan", "sales_invoice")
        | ("sales_order", "delivery_challan")
        | ("sales_order", "sales_invoice") => {
            let source = crate::services::sales::query_invoice_by_id(&tx, &input.source_doc_id)?;
            if source.doc_type != source_type {
                return Err(field_err(
                    "source_doc_type",
                    "The source document is not of the stated type.",
                ));
            }
            if source_type == "sales_order" && source.status != "issued" {
                return Err(field_err(
                    "source_doc_id",
                    "Issue the sales order before fulfilling it.",
                ));
            }
            if source_type == "delivery_challan" {
                // Only dispatched goods may be billed. Converting a draft
                // challan would record moved_stock = false and let the later
                // dispatch move stock a second time.
                if source.status != "issued" {
                    return Err(field_err(
                        "source_doc_id",
                        "Issue the delivery challan before converting it to an invoice.",
                    ));
                }
                let purpose: Option<String> = tx
                    .query_row(
                        "SELECT challan_purpose FROM sales_invoices WHERE id = ?1",
                        [&input.source_doc_id],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|_| internal("convert_challan_purpose"))?
                    .flatten();
                if !purpose.as_deref().is_some_and(challan_purpose_billable) {
                    return Err(field_err(
                        "challan_purpose",
                        "This challan purpose cannot be converted to an invoice.",
                    ));
                }
            }

            let source_lines: Vec<SourceLine> = source
                .lines
                .iter()
                .map(|line| {
                    Ok(SourceLine {
                        line_no: line.line_no,
                        line_id: line.id.clone(),
                        quantity_thousandths: parse_qty_thousandths(&line.quantity, "quantity")?,
                        is_optional: line.is_optional,
                    })
                })
                .collect::<Result<_, AppError>>()?;
            let planned = plan_conversion(&tx, &source_lines, &input)?;
            partial = conversion_leaves_remainder(&tx, &source_lines, &planned)?;

            let target_input = sales_input_from_source(
                &source,
                target_storage_type,
                input.target_doc_date.trim(),
                input.target_financial_year_id.trim(),
                &planned,
                !partial,
            )?;
            let target =
                crate::services::sales::create_sales_draft_tx_as(&tx, target_input, audit_actor)?;
            target_id = target.id;

            // A construction invoice carries project/work-order BOQ details on
            // top of the sales-invoice rows. Save them in the same transaction
            // so the draft is immediately complete, and pin the construction
            // layout so the editor opens in construction mode.
            if target_type == "construction_invoice" {
                let construction = input.construction.as_ref().ok_or_else(|| {
                    field_err(
                        "construction",
                        "Select a project and work order for the construction invoice.",
                    )
                })?;
                tx.execute(
                    "UPDATE sales_invoices SET layout_id = 'LAY-CWI' WHERE id = ?1",
                    [&target_id],
                )
                .map_err(|_| internal("convert_construction_layout"))?;
                let construction_lines = planned
                    .iter()
                    .enumerate()
                    .map(|(index, &(source_line_no, quantity))| {
                        let source_line = source_lines
                            .iter()
                            .find(|line| line.line_no == source_line_no)
                            .ok_or_else(|| internal("convert_construction_line_missing"))?;
                        Ok(crate::services::construction::ConstructionLineInput {
                            // Target lines are numbered 1..n in conversion order,
                            // which need not match the source line numbers when
                            // only selected lines are converted.
                            line_no: u32::try_from(index + 1).unwrap_or(1),
                            group_id: None,
                            boq_item_no: None,
                            // The quotation quantity becomes the BOQ contract
                            // quantity; only the converted quantity is billed.
                            contract_qty: Some(format_qty(source_line.quantity_thousandths)),
                            this_bill_qty: Some(format_qty(quantity)),
                            is_variation: false,
                        })
                    })
                    .collect::<Result<Vec<_>, AppError>>()?;
                let bill_type = construction
                    .bill_type
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .unwrap_or("running")
                    .to_owned();
                crate::services::construction::save_construction_tx(
                    &tx,
                    &target_id,
                    &crate::services::construction::ConstructionInvoiceInput {
                        project_id: construction.project_id.trim().to_owned(),
                        work_order_id: construction.work_order_id.trim().to_owned(),
                        bill_type,
                        bill_period_from: construction.bill_period_from.clone(),
                        bill_period_to: construction.bill_period_to.clone(),
                        role_preset: construction.role_preset.clone(),
                        retention_percent: None,
                        advance_recovery_amount: None,
                        other_deduction_amount: None,
                        other_deduction_label: None,
                        labour_cess_percent: None,
                        tds_info_amount: None,
                        groups: Vec::new(),
                        lines: construction_lines,
                    },
                    &dev_id,
                    &now,
                )?;
            }

            let link_id = uuid::Uuid::now_v7().to_string();
            // Carry the commercial terms and references that belong to the
            // deal, not to the document type. Document-specific fields (challan
            // purpose, acknowledgement, proforma advance request) stay behind.
            tx.execute(
                "UPDATE sales_invoices SET
                    kind_attention = (SELECT kind_attention FROM sales_invoices WHERE id = ?1),
                    subject = (SELECT subject FROM sales_invoices WHERE id = ?1),
                    project_name = (SELECT project_name FROM sales_invoices WHERE id = ?1),
                    enquiry_ref = (SELECT enquiry_ref FROM sales_invoices WHERE id = ?1),
                    enquiry_date = (SELECT enquiry_date FROM sales_invoices WHERE id = ?1),
                    delivery_time = (SELECT delivery_time FROM sales_invoices WHERE id = ?1),
                    delivery_basis = (SELECT delivery_basis FROM sales_invoices WHERE id = ?1),
                    payment_terms_text = (SELECT payment_terms_text FROM sales_invoices WHERE id = ?1),
                    gst_basis = (SELECT gst_basis FROM sales_invoices WHERE id = ?1),
                    warranty_text = (SELECT warranty_text FROM sales_invoices WHERE id = ?1),
                    inclusions_text = (SELECT inclusions_text FROM sales_invoices WHERE id = ?1),
                    exclusions_text = (SELECT exclusions_text FROM sales_invoices WHERE id = ?1),
                    reference_quotation_id = CASE WHEN ?3 = 'quotation' THEN ?1
                        ELSE (SELECT reference_quotation_id FROM sales_invoices WHERE id = ?1) END,
                    reference_text = CASE WHEN ?3 = 'quotation'
                        THEN COALESCE((SELECT doc_number FROM sales_invoices WHERE id = ?1), reference_text)
                        ELSE reference_text END,
                    lock_quoted_prices = CASE WHEN ?3 = 'quotation' THEN ?4
                        ELSE (SELECT lock_quoted_prices FROM sales_invoices WHERE id = ?1) END,
                    updated_at = ?5
                 WHERE id = ?2",
                params![
                    input.source_doc_id,
                    target_id,
                    source_type,
                    i64::from(input.lock_quoted_prices),
                    now,
                ],
            )
            .map_err(|_| internal("convert_copy_commercial_terms"))?;
            // `moved_stock` records whether the source already moved stock, so
            // the converted invoice never moves it a second time.
            let moved_stock = source_type == "delivery_challan"
                && challan_moved_stock(&tx, &input.source_doc_id)?;
            tx.execute(
                "INSERT INTO document_links (
                    id, source_doc_type, source_doc_id, target_doc_type, target_doc_id,
                    moved_stock, partial_conversion, device_id, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    link_id,
                    source_type,
                    input.source_doc_id,
                    target_storage_type,
                    target_id,
                    i64::from(moved_stock),
                    i64::from(partial),
                    dev_id,
                    now,
                ],
            )
            .map_err(|_| internal("convert_insert_link"))?;

            let mut target_lines: Vec<(u32, String)> = target
                .lines
                .iter()
                .map(|line| (line.line_no, line.id.clone()))
                .collect();
            target_lines.sort_by_key(|(line_no, _)| *line_no);
            write_line_links(
                &tx,
                &link_id,
                &source_lines,
                &target_lines,
                &planned,
                &dev_id,
                &now,
            )?;
        }
        ("purchase_order", "purchase_bill") => {
            let source =
                crate::services::purchases::query_purchase_bill_by_id(&tx, &input.source_doc_id)?;
            if source.doc_type != source_type {
                return Err(field_err(
                    "source_doc_type",
                    "The source document is not of the stated type.",
                ));
            }
            let source_lines: Vec<SourceLine> = source
                .lines
                .iter()
                .map(|line| {
                    Ok(SourceLine {
                        line_no: line.line_no,
                        line_id: line.id.clone(),
                        quantity_thousandths: parse_qty_thousandths(&line.quantity, "quantity")?,
                        is_optional: false,
                    })
                })
                .collect::<Result<_, AppError>>()?;
            let planned = plan_conversion(&tx, &source_lines, &input)?;
            partial = conversion_leaves_remainder(&tx, &source_lines, &planned)?;

            let target_input = purchase_input_from_source(
                &source,
                input.target_doc_date.trim(),
                input.target_financial_year_id.trim(),
                &planned,
                unique_vendor_invoice_no(
                    &tx,
                    &source.vendor_id,
                    input.target_financial_year_id.trim(),
                    &if source.vendor_invoice_no == "PO-REF" {
                        format!("FROM-{}", source.doc_number.as_deref().unwrap_or("PO"))
                    } else {
                        source.vendor_invoice_no.clone()
                    },
                )?,
            )?;
            let target = crate::services::purchases::create_purchase_draft_tx(&tx, target_input)?;
            target_id = target.id;

            let link_id = uuid::Uuid::now_v7().to_string();
            tx.execute(
                "INSERT INTO document_links (
                    id, source_doc_type, source_doc_id, target_doc_type, target_doc_id,
                    moved_stock, partial_conversion, device_id, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8)",
                params![
                    link_id,
                    source_type,
                    input.source_doc_id,
                    target_type,
                    target_id,
                    i64::from(partial),
                    dev_id,
                    now,
                ],
            )
            .map_err(|_| internal("convert_insert_link"))?;

            let mut target_lines: Vec<(u32, String)> = target
                .lines
                .iter()
                .map(|line| (line.line_no, line.id.clone()))
                .collect();
            target_lines.sort_by_key(|(line_no, _)| *line_no);
            write_line_links(
                &tx,
                &link_id,
                &source_lines,
                &target_lines,
                &planned,
                &dev_id,
                &now,
            )?;
        }
        _ => {
            return Err(field_err(
                "target_doc_type",
                "That conversion is not supported.",
            ));
        }
    }

    // Point the target at its source and carry the printed reference.
    let target_table = match Kind::of(target_storage_type)? {
        Kind::Sales => "sales_invoices",
        Kind::Purchase => "purchase_bills",
    };
    let source_number: Option<String> = match source_kind {
        Kind::Sales => tx
            .query_row(
                "SELECT doc_number FROM sales_invoices WHERE id = ?1",
                [&input.source_doc_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| internal("convert_source_number"))?
            .flatten(),
        Kind::Purchase => tx
            .query_row(
                "SELECT doc_number FROM purchase_bills WHERE id = ?1",
                [&input.source_doc_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| internal("convert_source_number"))?
            .flatten(),
    };
    tx.execute(
        &format!(
            "UPDATE {target_table} SET source_document_id = ?1, source_document_type = ?2 WHERE id = ?3"
        ),
        params![input.source_doc_id, source_type, target_id],
    )
    .map_err(|_| internal("convert_target_source"))?;
    if source_type == "proforma_invoice"
        && target_type == "sales_invoice"
        && let Some(ref number) = source_number
    {
        tx.execute(
            "UPDATE sales_invoices SET reference_text = COALESCE(reference_text, ?1) WHERE id = ?2",
            params![number, target_id],
        )
        .map_err(|_| internal("convert_target_reference"))?;
    }
    if source_type == "delivery_challan"
        && target_type == "sales_invoice"
        && let Some(ref number) = source_number
    {
        tx.execute(
            "UPDATE sales_invoices SET challan_ref = COALESCE(challan_ref, ?1) WHERE id = ?2",
            params![number, target_id],
        )
        .map_err(|_| internal("convert_target_challan_ref"))?;
    }

    // Advance the source lifecycle where the document type models it. Purchase
    // orders derive their receipt state from posted bills (`refresh_po_status_tx`)
    // and keep their current commercial status here.
    let new_source_status = match (source_type.as_str(), target_type.as_str()) {
        ("delivery_challan", "sales_invoice") => {
            if partial {
                "partially_billed"
            } else {
                "billed"
            }
        }
        ("quotation", _) | ("proforma_invoice", _) => {
            if partial {
                "partially_converted"
            } else {
                "converted"
            }
        }
        ("sales_order", _) => {
            if partial {
                "partially_fulfilled"
            } else {
                "fulfilled"
            }
        }
        _ => "",
    };
    if !new_source_status.is_empty() {
        // `workflow_status` is mutable post-issue, so this respects immutability.
        tx.execute(
            &format!(
                "UPDATE {} SET workflow_status = ?1, updated_at = ?2 WHERE id = ?3",
                source_kind.table()
            ),
            params![new_source_status, now, input.source_doc_id],
        )
        .map_err(|_| internal("convert_source_status"))?;
    }

    crate::services::audit::record_audit(
        &tx,
        source_kind.table(),
        &input.source_doc_id,
        "update",
        Some(audit_actor.unwrap_or(&dev_id)),
        None,
        Some(
            &serde_json::json!({
                "converted_to": target_type,
                "target_id": target_id,
                "lock_quoted_prices": input.lock_quoted_prices,
                "partial_conversion": partial,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| internal("convert_audit"))?;

    tx.commit().map_err(|_| internal("convert_commit"))?;
    Ok(target_id)
}

// ---------------------------------------------------------------------------
// Delivery challan delivery acknowledgement and pending returns
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct PendingReturnDto {
    pub id: String,
    pub doc_number: Option<String>,
    pub party_id: String,
    pub party_name: String,
    pub expected_return_date: String,
    pub days_overdue: i32,
}

fn valid_ack_timestamp(value: &str) -> bool {
    chrono::DateTime::parse_from_rfc3339(value).is_ok()
        || chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S").is_ok()
        || chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S").is_ok()
}

/// Record proof of delivery on a challan (DLC-10). Delivered is a commercial
/// state; the issued document itself stays immutable.
pub fn mark_challan_delivered(
    db: &Database,
    id: String,
    receiver_name: String,
    ack_at: String,
) -> Result<crate::services::sales::SalesInvoiceDto, AppError> {
    let receiver_name = receiver_name.trim().to_owned();
    if receiver_name.is_empty() {
        return Err(field_err(
            "receiver_name",
            "Enter the name of the person who received the goods.",
        ));
    }
    let ack_at = ack_at.trim().to_owned();
    if !valid_ack_timestamp(&ack_at) {
        return Err(field_err(
            "receiver_ack_at",
            "Enter a valid acknowledgement date and time.",
        ));
    }
    let mut conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| internal("mark_delivered_tx"))?;
    let row: Option<(String, String, String)> = tx
        .query_row(
            "SELECT doc_type, status, workflow_status FROM sales_invoices WHERE id = ?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| internal("mark_delivered_read"))?;
    let Some((doc_type, status, workflow_status)) = row else {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Delivery challan not found.".into(),
            fields: None,
        });
    };
    if doc_type != "delivery_challan" {
        return Err(field_err(
            "id",
            "Only a delivery challan can be marked delivered.",
        ));
    }
    if status != "issued"
        || !matches!(
            workflow_status.as_str(),
            "issued" | "partially_billed" | "billed"
        )
    {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "Only an issued challan that has not been returned can be marked delivered."
                .into(),
            fields: None,
        });
    }
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE sales_invoices SET
            receiver_name = ?1, receiver_ack_at = ?2,
            workflow_status = 'delivered', updated_at = ?3
         WHERE id = ?4",
        params![receiver_name, ack_at, now, id],
    )
    .map_err(|_| internal("mark_delivered_update"))?;
    crate::services::audit::record_audit(
        &tx,
        "sales_invoices",
        &id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "workflow_status": workflow_status }).to_string()),
        Some(
            &serde_json::json!({
                "workflow_status": "delivered",
                "receiver_name": receiver_name,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| internal("mark_delivered_audit"))?;
    tx.commit().map_err(|_| internal("mark_delivered_commit"))?;
    drop(conn);
    crate::services::sales::get_sales_invoice(db, id)
}

/// Returnable challans past their expected return date (DLC-07), with ageing.
pub fn list_pending_returns(
    db: &Database,
    as_of_date: String,
) -> Result<Vec<PendingReturnDto>, AppError> {
    let as_of = as_of_date.trim();
    if !valid_date(as_of) {
        return Err(field_err("as_of_date", "Use YYYY-MM-DD format."));
    }
    let as_of_parsed =
        chrono::NaiveDate::parse_from_str(as_of, "%Y-%m-%d").expect("validated date");
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let mut stmt = conn
        .prepare(
            "SELECT id, doc_number, party_id, party_name_snapshot, expected_return_date
             FROM sales_invoices
             WHERE doc_type = 'delivery_challan'
               AND status = 'issued'
               AND challan_purpose IN ('job_work_out', 'on_approval')
               AND workflow_status IN ('issued', 'delivered', 'partially_billed')
               AND expected_return_date IS NOT NULL
               AND expected_return_date < ?1
             ORDER BY expected_return_date ASC, doc_number ASC",
        )
        .map_err(|_| internal("pending_returns_prepare"))?;
    let rows: Vec<(String, Option<String>, String, String, String)> = stmt
        .query_map([as_of], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .map_err(|_| internal("pending_returns_query"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("pending_returns_collect"))?;
    drop(stmt);
    let mut out = Vec::with_capacity(rows.len());
    for (id, doc_number, party_id, party_name, expected_return_date) in rows {
        let expected = chrono::NaiveDate::parse_from_str(&expected_return_date, "%Y-%m-%d")
            .map_err(|_| internal("pending_returns_date"))?;
        out.push(PendingReturnDto {
            id,
            doc_number,
            party_id,
            party_name,
            expected_return_date,
            days_overdue: i32::try_from((as_of_parsed - expected).num_days().max(0))
                .unwrap_or(i32::MAX),
        });
    }
    Ok(out)
}

/// Raw `document_links` row joined with the target document number.
struct LinkRow {
    link_id: String,
    source_doc_type: String,
    source_doc_id: String,
    target_doc_type: String,
    target_doc_id: String,
    moved_stock: i64,
    target_number: Option<String>,
    created_at: String,
}

fn fetch_touching_links(
    stmt: &mut rusqlite::Statement<'_>,
    doc_type: &str,
    id: &str,
) -> Result<Vec<LinkRow>, AppError> {
    let rows = stmt
        .query_map(params![doc_type, id], |r| {
            Ok(LinkRow {
                link_id: r.get(0)?,
                source_doc_type: r.get(1)?,
                source_doc_id: r.get(2)?,
                target_doc_type: r.get(3)?,
                target_doc_id: r.get(4)?,
                moved_stock: r.get(5)?,
                target_number: r.get(6)?,
                created_at: r.get(7)?,
            })
        })
        .map_err(|_| internal("list_links_query"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("list_links_collect"))
}

/// Return the links in the document's connected lineage, not just its direct
/// edges. A chain such as QT-0012 -> PI-0007 -> INV-0101 therefore shows every
/// step, including the ancestor links that do not touch the current document.
pub fn list_document_links(
    db: &Database,
    doc_type: String,
    id: String,
) -> Result<Vec<DocumentLinkDto>, AppError> {
    let _ = Kind::of(doc_type.trim())?;
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let mut stmt = conn
        .prepare(
            "SELECT l.id, l.source_doc_type, l.source_doc_id, l.target_doc_type, l.target_doc_id,
                    l.moved_stock,
                    CASE l.target_doc_type
                        WHEN 'purchase_order' THEN (SELECT doc_number FROM purchase_bills WHERE id = l.target_doc_id)
                        WHEN 'purchase_bill' THEN (SELECT doc_number FROM purchase_bills WHERE id = l.target_doc_id)
                        ELSE (SELECT doc_number FROM sales_invoices WHERE id = l.target_doc_id)
                    END AS target_number,
                    l.created_at
             FROM document_links l
             WHERE (l.source_doc_type = ?1 AND l.source_doc_id = ?2)
                OR (l.target_doc_type = ?1 AND l.target_doc_id = ?2)
             ORDER BY l.created_at",
        )
        .map_err(|_| internal("list_links_prepare"))?;

    let mut seen_links = std::collections::BTreeSet::new();
    let mut visited_nodes = std::collections::BTreeSet::new();
    let mut frontier = vec![(doc_type.trim().to_owned(), id.clone())];
    let mut all: Vec<LinkRow> = Vec::new();
    // The cap keeps a pathological data set from stalling the detail page.
    while let Some((node_type, node_id)) = frontier.pop() {
        if !visited_nodes.insert((node_type.clone(), node_id.clone())) {
            continue;
        }
        for row in fetch_touching_links(&mut stmt, &node_type, &node_id)? {
            let is_new = seen_links.insert(row.link_id.clone());
            // Even an already-seen edge can introduce a new endpoint when the
            // graph was reached from its other side.
            for (end_type, end_id) in [
                (&row.source_doc_type, &row.source_doc_id),
                (&row.target_doc_type, &row.target_doc_id),
            ] {
                if Kind::of(end_type).is_ok()
                    && !visited_nodes.contains(&(end_type.clone(), end_id.clone()))
                {
                    frontier.push((end_type.clone(), end_id.clone()));
                }
            }
            if is_new {
                all.push(row);
            }
            if all.len() >= 200 {
                break;
            }
        }
        if all.len() >= 200 {
            break;
        }
    }
    drop(stmt);
    all.sort_by(|a, b| a.created_at.cmp(&b.created_at));

    let mut out = Vec::with_capacity(all.len());
    for row in all {
        let mut lstmt = conn
            .prepare(
                "SELECT source_line_id, target_line_id, converted_qty
                 FROM document_line_links WHERE link_id = ?1",
            )
            .map_err(|_| internal("list_line_links_prepare"))?;
        let lines = lstmt
            .query_map([&row.link_id], |r| {
                Ok(DocumentLineLinkDto {
                    source_line_id: r.get(0)?,
                    target_line_id: r.get(1)?,
                    converted_qty: r.get(2)?,
                })
            })
            .map_err(|_| internal("list_line_links_query"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| internal("list_line_links_collect"))?;
        out.push(DocumentLinkDto {
            id: row.link_id,
            source_doc_type: row.source_doc_type,
            source_doc_id: row.source_doc_id,
            target_doc_type: row.target_doc_type,
            target_doc_id: row.target_doc_id,
            target_doc_number: row.target_number,
            moved_stock: row.moved_stock != 0,
            lines,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Delivery challan stock
// ---------------------------------------------------------------------------

fn challan_moved_stock(conn: &Connection, challan_id: &str) -> Result<bool, AppError> {
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM stock_movements
             WHERE source_doc_type = 'delivery_challan' AND source_doc_id = ?1",
            [challan_id],
            |r| r.get(0),
        )
        .map_err(|_| internal("challan_moved_stock"))?;
    Ok(exists > 0)
}

/// Purpose-driven stock effect. Returns `Some(mode)` when the challan moves
/// stock at issue, `None` when it does not.
fn challan_stock_mode(purpose: &str) -> Option<&'static str> {
    match purpose {
        "supply_invoice_to_follow" => Some("out"),
        "job_work_out" => Some("to_at_party"),
        "job_work_in" => Some("from_at_party"),
        "stock_transfer" => Some("between_locations"),
        "on_approval" => Some("to_at_party"),
        "sales_return" => Some("in"),
        _ => None,
    }
}

/// One challan line as the stock hook reads it, including its batch snapshot.
type ChallanLine = (
    String,
    String,
    String,
    i64,
    i64,
    i64,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// One original challan movement as the reverse hook reads it.
type ChallanMove = (
    String,
    String,
    String,
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Apply the challan's stock movements inside the issue transaction.
pub fn apply_challan_stock_tx(conn: &Connection, challan_id: &str) -> Result<(), AppError> {
    let Some((purpose, doc_date, dev)) = conn
        .query_row(
            "SELECT challan_purpose, doc_date, device_id FROM sales_invoices WHERE id = ?1",
            [challan_id],
            |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )
        .optional()
        .map_err(|_| internal("challan_stock_read"))?
    else {
        return Ok(());
    };
    let Some(purpose) = purpose else {
        return Ok(());
    };
    let Some(mode) = challan_stock_mode(&purpose) else {
        return Ok(());
    };
    if challan_moved_stock(conn, challan_id)? {
        return Ok(());
    }
    let now = chrono::Utc::now().to_rfc3339();
    let mut stmt = conn
        .prepare(
            "SELECT l.id, l.item_id, l.quantity_str, l.is_service_snapshot, i.track_stock,
                    i.purchase_price_paise, l.batch_no, l.serial_no, l.expiry_date
             FROM sales_invoice_lines l
             JOIN items i ON i.id = l.item_id
             WHERE l.invoice_id = ?1
             ORDER BY l.line_no",
        )
        .map_err(|_| internal("challan_stock_lines_prepare"))?;
    let lines: Vec<ChallanLine> = stmt
        .query_map([challan_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
            ))
        })
        .map_err(|_| internal("challan_stock_lines_query"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("challan_stock_lines_collect"))?;
    drop(stmt);

    let (main_wh, _) = crate::services::inventory::resolve_warehouse_pub(conn, None)?;
    let transit_wh = "wh-at-party";
    for (
        line_id,
        item_id,
        qty_str,
        is_service,
        track_stock,
        purchase_price,
        batch_no,
        serial_no,
        expiry_date,
    ) in lines
    {
        if is_service != 0 || track_stock == 0 {
            continue;
        }
        let qty = parse_qty_thousandths(&qty_str, "quantity")?;
        if qty <= 0 {
            continue;
        }
        let inward_cost = crate::services::inventory::get_current_wac(conn, &item_id)
            .unwrap_or(0)
            .max(purchase_price);
        match mode {
            "out" => {
                crate::services::inventory::record_stock_movement_tx(
                    conn,
                    crate::services::inventory::RecordStockMovementParams {
                        item_id: &item_id,
                        warehouse_id: Some(&main_wh),
                        movement_date: &doc_date,
                        direction: billing_core::stock::StockDirection::Out,
                        quantity_thousandths: qty,
                        source_doc_type: "delivery_challan",
                        source_doc_id: Some(challan_id),
                        source_line_id: Some(&line_id),
                        unit_cost_paise: inward_cost,
                        outward_cost_mode:
                            crate::services::inventory::OutwardCostMode::IssueAtCurrentWac,
                        reason: None,
                        batch_no: batch_no.as_deref(),
                        serial_no: serial_no.as_deref(),
                        expiry_date: expiry_date.as_deref(),
                        idempotency_key: None,
                        device_id: &dev,
                        now: &now,
                    },
                )?;
            }
            "to_at_party" => {
                // Leaves on-hand but stays in valuation: out of main → into
                // the at-party transit location.
                crate::services::inventory::record_stock_movement_tx(
                    conn,
                    crate::services::inventory::RecordStockMovementParams {
                        item_id: &item_id,
                        warehouse_id: Some(&main_wh),
                        movement_date: &doc_date,
                        direction: billing_core::stock::StockDirection::Out,
                        quantity_thousandths: qty,
                        source_doc_type: "delivery_challan",
                        source_doc_id: Some(challan_id),
                        source_line_id: Some(&line_id),
                        unit_cost_paise: inward_cost,
                        outward_cost_mode:
                            crate::services::inventory::OutwardCostMode::IssueAtCurrentWac,
                        reason: Some("Returnable challan: at party"),
                        batch_no: batch_no.as_deref(),
                        serial_no: serial_no.as_deref(),
                        expiry_date: expiry_date.as_deref(),
                        idempotency_key: None,
                        device_id: &dev,
                        now: &now,
                    },
                )?;
                ensure_transit_warehouse(conn, &dev, &now)?;
                crate::services::inventory::record_stock_movement_tx(
                    conn,
                    crate::services::inventory::RecordStockMovementParams {
                        item_id: &item_id,
                        warehouse_id: Some(transit_wh),
                        movement_date: &doc_date,
                        direction: billing_core::stock::StockDirection::In,
                        quantity_thousandths: qty,
                        source_doc_type: "delivery_challan",
                        source_doc_id: Some(challan_id),
                        source_line_id: Some(&line_id),
                        unit_cost_paise: inward_cost,
                        outward_cost_mode:
                            crate::services::inventory::OutwardCostMode::IssueAtCurrentWac,
                        reason: Some("Received at party location"),
                        batch_no: batch_no.as_deref(),
                        serial_no: serial_no.as_deref(),
                        expiry_date: expiry_date.as_deref(),
                        idempotency_key: Some(&format!("{challan_id}:{line_id}:transit-in")),
                        device_id: &dev,
                        now: &now,
                    },
                )?;
            }
            "from_at_party" => {
                ensure_transit_warehouse(conn, &dev, &now)?;
                crate::services::inventory::record_stock_movement_tx(
                    conn,
                    crate::services::inventory::RecordStockMovementParams {
                        item_id: &item_id,
                        warehouse_id: Some(transit_wh),
                        movement_date: &doc_date,
                        direction: billing_core::stock::StockDirection::Out,
                        quantity_thousandths: qty,
                        source_doc_type: "delivery_challan",
                        source_doc_id: Some(challan_id),
                        source_line_id: Some(&line_id),
                        unit_cost_paise: inward_cost,
                        outward_cost_mode:
                            crate::services::inventory::OutwardCostMode::IssueAtCurrentWac,
                        reason: Some("Job work return"),
                        batch_no: batch_no.as_deref(),
                        serial_no: serial_no.as_deref(),
                        expiry_date: expiry_date.as_deref(),
                        idempotency_key: Some(&format!("{challan_id}:{line_id}:transit-out")),
                        device_id: &dev,
                        now: &now,
                    },
                )?;
                crate::services::inventory::record_stock_movement_tx(
                    conn,
                    crate::services::inventory::RecordStockMovementParams {
                        item_id: &item_id,
                        warehouse_id: Some(&main_wh),
                        movement_date: &doc_date,
                        direction: billing_core::stock::StockDirection::In,
                        quantity_thousandths: qty,
                        source_doc_type: "delivery_challan",
                        source_doc_id: Some(challan_id),
                        source_line_id: Some(&line_id),
                        unit_cost_paise: inward_cost,
                        outward_cost_mode:
                            crate::services::inventory::OutwardCostMode::IssueAtCurrentWac,
                        reason: Some("Returned from job worker"),
                        batch_no: batch_no.as_deref(),
                        serial_no: serial_no.as_deref(),
                        expiry_date: expiry_date.as_deref(),
                        idempotency_key: Some(&format!("{challan_id}:{line_id}:main-in")),
                        device_id: &dev,
                        now: &now,
                    },
                )?;
            }
            "in" => {
                crate::services::inventory::record_stock_movement_tx(
                    conn,
                    crate::services::inventory::RecordStockMovementParams {
                        item_id: &item_id,
                        warehouse_id: Some(&main_wh),
                        movement_date: &doc_date,
                        direction: billing_core::stock::StockDirection::In,
                        quantity_thousandths: qty,
                        source_doc_type: "delivery_challan",
                        source_doc_id: Some(challan_id),
                        source_line_id: Some(&line_id),
                        unit_cost_paise: inward_cost,
                        outward_cost_mode:
                            crate::services::inventory::OutwardCostMode::IssueAtCurrentWac,
                        reason: Some("Sales return challan"),
                        batch_no: batch_no.as_deref(),
                        serial_no: serial_no.as_deref(),
                        expiry_date: expiry_date.as_deref(),
                        idempotency_key: None,
                        device_id: &dev,
                        now: &now,
                    },
                )?;
            }
            // Stock transfer between locations is out of scope for the single
            // default warehouse; it is recorded as an out movement.
            _ => {}
        }
    }
    Ok(())
}

fn ensure_transit_warehouse(conn: &Connection, dev: &str, now: &str) -> Result<(), AppError> {
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM warehouses WHERE id = 'wh-at-party'",
            [],
            |r| r.get(0),
        )
        .map_err(|_| internal("transit_warehouse_check"))?;
    if exists == 0 {
        conn.execute(
            "INSERT INTO warehouses (id, name, code, address, is_default, is_active, device_id, created_at, updated_at)
             VALUES ('wh-at-party', 'At Party / In Transit', 'AT-PARTY', NULL, 0, 1, ?1, ?2, ?2)",
            params![dev, now],
        )
        .map_err(|_| internal("transit_warehouse_insert"))?;
    }
    Ok(())
}

/// Reverse the challan's stock movements (cancel / return).
pub fn reverse_challan_stock_tx(
    conn: &Connection,
    challan_id: &str,
    reason: &str,
) -> Result<(), AppError> {
    if !challan_moved_stock(conn, challan_id)? {
        return Ok(());
    }
    let now = chrono::Utc::now().to_rfc3339();
    let dev = device_id(conn)?;
    let mut stmt = conn
        .prepare(
            "SELECT item_id, warehouse_id, direction, quantity_thousandths, movement_date,
                    batch_no, serial_no, expiry_date
             FROM stock_movements
             WHERE source_doc_type = 'delivery_challan' AND source_doc_id = ?1",
        )
        .map_err(|_| internal("reverse_challan_prepare"))?;
    let rows: Vec<ChallanMove> = stmt
        .query_map([challan_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
            ))
        })
        .map_err(|_| internal("reverse_challan_query"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("reverse_challan_collect"))?;
    drop(stmt);
    for (item_id, warehouse_id, direction, qty, movement_date, batch_no, serial_no, expiry_date) in
        rows
    {
        let (dir, _) = if direction == "in" {
            (billing_core::stock::StockDirection::Out, ())
        } else {
            (billing_core::stock::StockDirection::In, ())
        };
        let wac = crate::services::inventory::get_current_wac(conn, &item_id).unwrap_or(0);
        crate::services::inventory::record_stock_movement_tx(
            conn,
            crate::services::inventory::RecordStockMovementParams {
                item_id: &item_id,
                warehouse_id: Some(&warehouse_id),
                movement_date: &movement_date,
                direction: dir,
                quantity_thousandths: qty,
                source_doc_type: "delivery_challan_cancel",
                source_doc_id: Some(challan_id),
                source_line_id: None,
                unit_cost_paise: wac,
                outward_cost_mode: crate::services::inventory::OutwardCostMode::IssueAtCurrentWac,
                reason: Some(reason),
                batch_no: batch_no.as_deref(),
                serial_no: serial_no.as_deref(),
                expiry_date: expiry_date.as_deref(),
                idempotency_key: None,
                device_id: &dev,
                now: &now,
            },
        )?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Purchase order received / pending quantities
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct PoLineTrackingDto {
    pub line_id: String,
    pub line_no: u32,
    pub item_id: String,
    pub item_name: String,
    pub ordered_qty: String,
    pub received_qty: String,
    pub pending_qty: String,
    /// Non-blocking warning: received quantity exceeds ordered quantity by more
    /// than the configurable tolerance (`po.over_receipt_tolerance_qty`).
    pub over_received: bool,
    pub vendor_part_code: Option<String>,
    pub required_by_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PurchaseOrderTrackingDto {
    pub po_id: String,
    pub status: String,
    pub lines: Vec<PoLineTrackingDto>,
}

/// Received quantity is derived from posted vendor bills linked to this PO.
pub fn po_tracking(db: &Database, po_id: String) -> Result<PurchaseOrderTrackingDto, AppError> {
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let status: Option<String> = conn
        .query_row(
            "SELECT workflow_status FROM purchase_bills WHERE id = ?1 AND doc_type = 'purchase_order'",
            [&po_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| internal("po_tracking_status"))?;
    let Some(status) = status else {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Purchase order not found.".into(),
            fields: None,
        });
    };
    Ok(PurchaseOrderTrackingDto {
        po_id: po_id.clone(),
        status,
        lines: load_po_lines(&conn, &po_id)?,
    })
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct OpenPurchaseOrderDto {
    pub id: String,
    pub doc_number: Option<String>,
    pub vendor_id: String,
    pub vendor_name: String,
    pub expected_delivery_date: Option<String>,
    pub total_pending_qty: String,
    pub has_pending_qty: bool,
    pub overdue: bool,
}

/// Open purchase orders (not closed/cancelled) with derived pending quantity
/// and an overdue flag (expected date in the past and quantity still pending).
pub fn list_open_purchase_orders(
    db: &Database,
    business_id: String,
    financial_year_id: String,
) -> Result<Vec<OpenPurchaseOrderDto>, AppError> {
    let business_id = business_id.trim().to_owned();
    let financial_year_id = financial_year_id.trim().to_owned();
    if business_id.is_empty() || financial_year_id.is_empty() {
        return Err(field_err(
            "business_id",
            "Select a business and financial year.",
        ));
    }
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut stmt = conn
        .prepare(
            "SELECT id, doc_number, vendor_id, vendor_name_snapshot, expected_delivery_date
             FROM purchase_bills
             WHERE doc_type = 'purchase_order'
               AND business_id = ?1
               AND financial_year_id = ?2
               AND status != 'cancelled'
               AND workflow_status NOT IN ('closed', 'cancelled')
             ORDER BY COALESCE(expected_delivery_date, '9999-12-31') ASC, created_at ASC",
        )
        .map_err(|_| internal("open_po_prepare"))?;
    type OpenPoRow = (String, Option<String>, String, String, Option<String>);
    let rows: Vec<OpenPoRow> = stmt
        .query_map(params![business_id, financial_year_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .map_err(|_| internal("open_po_query"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("open_po_collect"))?;
    drop(stmt);

    let mut out = Vec::with_capacity(rows.len());
    for (id, doc_number, vendor_id, vendor_name, expected_delivery_date) in rows {
        let (has_pending_qty, pending_thousandths) = po_pending_summary(&conn, &id)?;
        let overdue = has_pending_qty
            && expected_delivery_date
                .as_deref()
                .is_some_and(|date| date < today.as_str());
        out.push(OpenPurchaseOrderDto {
            id,
            doc_number,
            vendor_id,
            vendor_name,
            expected_delivery_date,
            total_pending_qty: format_qty(pending_thousandths),
            has_pending_qty,
            overdue,
        });
    }
    Ok(out)
}

/// Recompute a PO's workflow status from its receipts. Called after a vendor
/// bill is posted or cancelled.
pub fn refresh_po_status_tx(conn: &Connection, fy_id: &str, po_id: &str) -> Result<(), AppError> {
    let _ = fy_id;
    let tracking = {
        // Inline the small derivation to avoid re-locking the DB.
        let mut stmt = conn
            .prepare("SELECT l.id, l.quantity_str FROM purchase_bill_lines l WHERE l.bill_id = ?1")
            .map_err(|_| internal("refresh_po_lines_prepare"))?;
        let base: Vec<(String, String)> = stmt
            .query_map([po_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| internal("refresh_po_lines_query"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| internal("refresh_po_lines_collect"))?;
        drop(stmt);
        let mut any_received = false;
        let mut all_received = true;
        for (line_id, ordered_str) in base {
            let ordered = parse_qty_thousandths(&ordered_str, "ordered_qty")?;
            let mut rec_stmt = conn
                .prepare(
                    "SELECT dll.converted_qty
                     FROM document_line_links dll
                     JOIN document_links dl ON dl.id = dll.link_id
                     JOIN purchase_bills pb ON pb.id = dl.target_doc_id
                     WHERE dll.source_line_id = ?1
                       AND dl.source_doc_type = 'purchase_order'
                       AND dl.target_doc_type = 'purchase_bill'
                       AND pb.status = 'posted'",
                )
                .map_err(|_| internal("refresh_po_rec_prepare"))?;
            let raw: Vec<String> = rec_stmt
                .query_map([&line_id], |r| r.get::<_, String>(0))
                .map_err(|_| internal("refresh_po_rec_query"))?
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| internal("refresh_po_rec_collect"))?;
            drop(rec_stmt);
            let mut received = 0i64;
            for q in raw {
                received += parse_qty_thousandths(&q, "received_qty")?;
            }
            if received > 0 {
                any_received = true;
            }
            if received < ordered {
                all_received = false;
            }
        }
        (any_received, all_received)
    };
    let target = match tracking {
        (_, true) => "closed",
        (true, false) => "partially_received",
        _ => return Ok(()),
    };
    conn.execute(
        "UPDATE purchase_bills SET workflow_status = ?1 WHERE id = ?2 AND doc_type = 'purchase_order'",
        params![target, po_id],
    )
    .map_err(|_| internal("refresh_po_status_update"))?;
    Ok(())
}

/// Allocate advance receipts linked to a proforma onto the invoice created from
/// it. Called inside the issue transaction after the invoice is marked issued.
/// Links the receipt only; the receipt itself is already posted.
pub(crate) fn transfer_proforma_advance_tx(
    conn: &Connection,
    invoice_id: &str,
    party_id: &str,
    _fy_id: &str,
    dev_id: &str,
    now: &str,
) -> Result<(), AppError> {
    let source: Option<(String, String)> = conn
        .query_row(
            "SELECT COALESCE(source_document_type, ''), COALESCE(source_document_id, '')
             FROM sales_invoices WHERE id = ?1",
            [invoice_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| internal("advance_transfer_source"))?;
    let Some((source_type, proforma_id)) = source else {
        return Ok(());
    };
    if source_type != "proforma_invoice" || proforma_id.is_empty() {
        return Ok(());
    }

    let grand_total_paise: i64 = conn
        .query_row(
            "SELECT grand_total_paise FROM sales_invoices WHERE id = ?1",
            [invoice_id],
            |r| r.get(0),
        )
        .map_err(|_| internal("advance_transfer_total"))?;
    let already_allocated: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(amount_paise + tds_paise + discount_allowed_paise), 0)
             FROM payment_allocations
             WHERE invoice_id = ?1 AND is_active = 1",
            [invoice_id],
            |r| r.get(0),
        )
        .map_err(|_| internal("advance_transfer_allocated"))?;
    let mut remaining = grand_total_paise.saturating_sub(already_allocated).max(0);
    if remaining == 0 {
        return Ok(());
    }

    let payment_ids: Vec<String> = {
        let mut stmt = conn
            .prepare(
                "SELECT dl.target_doc_id FROM document_links dl
                 WHERE dl.source_doc_type = 'proforma_invoice'
                   AND dl.source_doc_id = ?1
                   AND dl.target_doc_type = 'payment'
                 ORDER BY dl.created_at",
            )
            .map_err(|_| internal("advance_transfer_links_prepare"))?;
        stmt.query_map([&proforma_id], |r| r.get::<_, String>(0))
            .map_err(|_| internal("advance_transfer_links_query"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| internal("advance_transfer_links_collect"))?
    };

    for payment_id in payment_ids {
        if remaining == 0 {
            break;
        }
        let payment: Option<(String, String, i64)> = conn
            .query_row(
                "SELECT payment_type, party_id, amount_paise FROM payments
                 WHERE id = ?1 AND status = 'posted' AND is_reversal = 0",
                [&payment_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|_| internal("advance_transfer_payment"))?;
        let Some((payment_type, payment_party, payment_amount)) = payment else {
            continue;
        };
        if payment_type != "receipt" || payment_party != party_id {
            continue;
        }
        let allocated: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(amount_paise + tds_paise + discount_allowed_paise), 0)
                 FROM payment_allocations
                 WHERE payment_id = ?1 AND is_active = 1",
                [&payment_id],
                |r| r.get(0),
            )
            .map_err(|_| internal("advance_transfer_payment_allocated"))?;
        let unallocated = payment_amount.saturating_sub(allocated).max(0);
        let amount = unallocated.min(remaining);
        if amount <= 0 {
            continue;
        }
        conn.execute(
            "INSERT INTO payment_allocations (
                id, payment_id, invoice_id, purchase_bill_id, amount_paise,
                tds_paise, discount_allowed_paise, is_active, device_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, NULL, ?4, 0, 0, 1, ?5, ?6, ?6)",
            params![
                uuid::Uuid::now_v7().to_string(),
                payment_id,
                invoice_id,
                amount,
                dev_id,
                now,
            ],
        )
        .map_err(|_| internal("advance_transfer_allocate"))?;
        crate::services::audit::record_audit(
            conn,
            "payments",
            &payment_id,
            "update",
            Some(dev_id),
            None,
            Some(
                &serde_json::json!({
                    "advance_allocated_to_invoice": invoice_id,
                    "amount_paise": amount,
                })
                .to_string(),
            ),
            dev_id,
        )
        .map_err(|_| internal("advance_transfer_audit"))?;
        remaining -= amount;
    }
    Ok(())
}

/// Proforma ↔ advance receipt linking.
pub fn link_advance_receipt(
    db: &Database,
    proforma_id: String,
    payment_id: String,
) -> Result<(), AppError> {
    let mut conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| internal("link_advance_receipt_tx"))?;
    let proforma: Option<(String, String, String)> = tx
        .query_row(
            "SELECT doc_type, status, workflow_status FROM sales_invoices WHERE id = ?1",
            [&proforma_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| internal("link_advance_receipt_proforma"))?;
    let Some((doc_type, status, workflow_status)) = proforma else {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Proforma not found.".into(),
            fields: None,
        });
    };
    if doc_type != "proforma_invoice" {
        return Err(field_err(
            "proforma_id",
            "Select a proforma invoice to link the advance receipt.",
        ));
    }
    if status == "cancelled" || !matches!(workflow_status.as_str(), "draft" | "sent") {
        return Err(AppError {
            code: "INVALID_STATE".into(),
            message: "An advance receipt can only be linked to a draft or sent proforma.".into(),
            fields: None,
        });
    }
    let is_receipt: Option<String> = tx
        .query_row(
            "SELECT payment_type FROM payments WHERE id = ?1 AND status = 'posted' AND is_reversal = 0",
            [&payment_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| internal("link_advance_receipt_payment"))?;
    if is_receipt.as_deref() != Some("receipt") {
        return Err(field_err("payment_id", "Select a posted receipt."));
    }
    tx.execute(
        "INSERT INTO document_links (
            id, source_doc_type, source_doc_id, target_doc_type, target_doc_id,
            moved_stock, device_id, created_at
         ) VALUES (?1, 'proforma_invoice', ?2, 'payment', ?3, 0, ?4, ?5)
         ON CONFLICT DO NOTHING",
        params![
            uuid::Uuid::now_v7().to_string(),
            proforma_id,
            payment_id,
            dev_id,
            chrono::Utc::now().to_rfc3339(),
        ],
    )
    .map_err(|_| internal("link_advance_receipt_insert"))?;
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE sales_invoices SET workflow_status = 'paid', updated_at = ?1 WHERE id = ?2",
        params![now, proforma_id],
    )
    .map_err(|_| internal("link_advance_receipt_paid"))?;
    crate::services::audit::record_audit(
        &tx,
        "sales_invoices",
        &proforma_id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "workflow_status": workflow_status }).to_string()),
        Some(
            &serde_json::json!({
                "workflow_status": "paid",
                "advance_receipt_id": payment_id,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| internal("link_advance_receipt_audit"))?;
    tx.commit()
        .map_err(|_| internal("link_advance_receipt_commit"))?;
    Ok(())
}

/// A proforma's advance amount: explicit amount, or percentage of grand total.
pub fn advance_amount_paise(
    grand_total_paise: i64,
    advance_requested_paise: i64,
    advance_percent_bps: i64,
) -> i64 {
    if advance_requested_paise > 0 {
        return advance_requested_paise;
    }
    if advance_percent_bps > 0 {
        let value = (i128::from(grand_total_paise) * i128::from(advance_percent_bps) + 5_000i128)
            / 10_000i128;
        return i64::try_from(value).unwrap_or(0);
    }
    grand_total_paise
}

// ---------------------------------------------------------------------------
// Commercial detail snapshot (persisted per document type)
// ---------------------------------------------------------------------------

/// Per-document commercial fields, shared by the editor panel and the print
/// layouts. Every field is optional; document-type validation happens in the
/// form schema and in `save_commercial_details`.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Default)]
pub struct CommercialDetailsDto {
    pub workflow_status: String,
    // Quotation / proforma
    pub valid_until: Option<String>,
    pub purpose: Option<String>,
    pub reference_quotation_id: Option<String>,
    pub reference_text: Option<String>,
    pub advance_requested: String,
    pub advance_requested_percent: String,
    pub advance_due_date: Option<String>,
    pub early_pay_discount_percent: String,
    pub early_pay_within_days: Option<u32>,
    pub revision: u32,
    pub lock_quoted_prices: bool,
    pub enquiry_ref: Option<String>,
    pub enquiry_date: Option<String>,
    pub kind_attention: Option<String>,
    pub subject: Option<String>,
    pub project_name: Option<String>,
    pub delivery_time: Option<String>,
    pub delivery_basis: Option<String>,
    pub payment_terms_text: Option<String>,
    pub gst_basis: Option<String>,
    pub warranty_text: Option<String>,
    pub inclusions_text: Option<String>,
    pub exclusions_text: Option<String>,
    // Delivery challan
    pub challan_purpose: Option<String>,
    pub consignee_type: Option<String>,
    pub ship_from_address: Option<String>,
    pub ship_to_address: Option<String>,
    pub expected_return_date: Option<String>,
    pub reference_doc: Option<String>,
    pub packages: Option<u32>,
    pub gross_weight: Option<String>,
    pub net_weight: Option<String>,
    pub receiver_name: Option<String>,
    pub receiver_ack_at: Option<String>,
    /// Sum of line values including tax, used for the e-way bill hint.
    pub consignment_value: String,
    // Purchase order (stored on purchase_bills)
    pub delivery_location: Option<String>,
    pub expected_delivery_date: Option<String>,
    pub vendor_quote_ref: Option<String>,
    pub vendor_quote_date: Option<String>,
    pub indent_no: Option<String>,
    pub cost_centre: Option<String>,
    pub advance_percent: String,
    pub net_days: Option<u32>,
    pub freight_paid_by: Option<String>,
    pub packing_terms: Option<String>,
    pub insurance_terms: Option<String>,
    pub quality_requirements: Option<String>,
    pub test_certificate_required: bool,
    pub approved_by: Option<String>,
    pub approved_on: Option<String>,
    /// Derived: ordered / received / pending per line (purchase order only).
    pub po_lines: Vec<PoLineTrackingDto>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SaveCommercialDetailsInput {
    pub doc_type: String,
    pub id: String,
    pub details: CommercialDetailsDto,
}

fn percent_bps(raw: &str, field: &str) -> Result<i64, AppError> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok(0);
    }
    let (whole, frac) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || frac.len() > 2
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return Err(field_err(field, "Enter a percentage between 0 and 100."));
    }
    let whole: i64 = whole
        .parse()
        .map_err(|_| field_err(field, "Enter a percentage between 0 and 100."))?;
    let frac: i64 = if frac.is_empty() {
        0
    } else {
        format!("{frac:0<2}")
            .parse()
            .map_err(|_| field_err(field, "Enter a percentage between 0 and 100."))?
    };
    let bps = whole * 100 + frac;
    if !(0..=10_000).contains(&bps) {
        return Err(field_err(field, "Enter a percentage between 0 and 100."));
    }
    Ok(bps)
}

fn bps_to_percent(bps: i64) -> String {
    let whole = bps / 100;
    let rem = bps % 100;
    if rem == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{rem:02}")
    }
}

fn parse_non_negative_u32(raw: Option<u32>, _field: &str) -> Result<Option<i64>, AppError> {
    Ok(raw.map(i64::from))
}

impl CommercialDetailsDto {
    fn validate(&mut self) -> Result<(), AppError> {
        if let Some(date) = self.valid_until.as_deref()
            && !valid_date(date)
        {
            return Err(field_err("valid_until", "Use YYYY-MM-DD format."));
        }
        if let Some(date) = self.advance_due_date.as_deref()
            && !valid_date(date)
        {
            return Err(field_err("advance_due_date", "Use YYYY-MM-DD format."));
        }
        if let Some(date) = self.enquiry_date.as_deref()
            && !valid_date(date)
        {
            return Err(field_err("enquiry_date", "Use YYYY-MM-DD format."));
        }
        if let Some(date) = self.expected_return_date.as_deref()
            && !valid_date(date)
        {
            return Err(field_err("expected_return_date", "Use YYYY-MM-DD format."));
        }
        if let Some(date) = self.expected_delivery_date.as_deref()
            && !valid_date(date)
        {
            return Err(field_err(
                "expected_delivery_date",
                "Use YYYY-MM-DD format.",
            ));
        }
        if let Some(date) = self.vendor_quote_date.as_deref()
            && !valid_date(date)
        {
            return Err(field_err("vendor_quote_date", "Use YYYY-MM-DD format."));
        }
        if let Some(date) = self.approved_on.as_deref()
            && !valid_date(date)
        {
            return Err(field_err("approved_on", "Use YYYY-MM-DD format."));
        }
        if let Some(purpose) = self.purpose.as_deref()
            && !matches!(
                purpose,
                "advance_request"
                    | "full_prepayment"
                    | "export_customs"
                    | "internal_approval"
                    | "credit_support"
            )
        {
            return Err(field_err("purpose", "Select a valid proforma purpose."));
        }
        if let Some(purpose) = self.challan_purpose.as_deref()
            && !matches!(
                purpose,
                "supply_invoice_to_follow"
                    | "job_work_out"
                    | "job_work_in"
                    | "stock_transfer"
                    | "on_approval"
                    | "sales_return"
                    | "other"
            )
        {
            return Err(field_err(
                "challan_purpose",
                "Select a valid challan purpose.",
            ));
        }
        if let Some(basis) = self.delivery_basis.as_deref()
            && !matches!(
                basis,
                "ex_works" | "for_destination" | "freight_extra" | "other"
            )
        {
            return Err(field_err(
                "delivery_basis",
                "Select a valid delivery basis.",
            ));
        }
        if let Some(basis) = self.gst_basis.as_deref()
            && !matches!(basis, "extra" | "inclusive")
        {
            return Err(field_err("gst_basis", "Select a valid GST basis."));
        }
        if let Some(freight) = self.freight_paid_by.as_deref()
            && !matches!(freight, "vendor" | "buyer")
        {
            return Err(field_err("freight_paid_by", "Select who pays freight."));
        }
        Ok(())
    }
}

/// Raw joined row shared by `load_commercial_sales`, `get_commercial_details`
/// and `load_po_commercial`, so the same column list maps once.
struct CommercialRow {
    workflow_status: String,
    valid_until: Option<String>,
    purpose: Option<String>,
    reference_quotation_id: Option<String>,
    reference_text: Option<String>,
    advance_paise: i64,
    advance_bps: i64,
    advance_due_date: Option<String>,
    early_bps: i64,
    early_days: Option<i64>,
    revision: i64,
    lock_quoted: i64,
    enquiry_ref: Option<String>,
    enquiry_date: Option<String>,
    kind_attention: Option<String>,
    subject: Option<String>,
    project_name: Option<String>,
    delivery_time: Option<String>,
    delivery_basis: Option<String>,
    payment_terms_text: Option<String>,
    gst_basis: Option<String>,
    warranty_text: Option<String>,
    inclusions_text: Option<String>,
    exclusions_text: Option<String>,
    challan_purpose: Option<String>,
    consignee_type: Option<String>,
    ship_from_address: Option<String>,
    ship_to_address: Option<String>,
    reference_doc: Option<String>,
    expected_return_date: Option<String>,
    packages: Option<i64>,
    gross_weight: Option<String>,
    net_weight: Option<String>,
    receiver_name: Option<String>,
    receiver_ack_at: Option<String>,
}

fn load_commercial_sales(
    conn: &Connection,
    id: &str,
) -> Result<Option<CommercialDetailsDto>, AppError> {
    let row: Option<CommercialRow> = conn
        .query_row(
            "SELECT workflow_status, valid_until, purpose, reference_quotation_id, reference_text,
                    advance_requested_paise, advance_requested_percent_bps, advance_due_date,
                    early_pay_discount_percent_bps, early_pay_within_days, revision,
                    lock_quoted_prices, enquiry_ref, enquiry_date, kind_attention, subject,
                    project_name, delivery_time, delivery_basis, payment_terms_text, gst_basis,
                    warranty_text, inclusions_text, exclusions_text, challan_purpose,
                    consignee_type, ship_from_address, ship_to_address, reference_doc,
                    expected_return_date, packages, gross_weight, net_weight, receiver_name,
                    receiver_ack_at
             FROM sales_invoices WHERE id = ?1",
            [id],
            |r| {
                Ok(CommercialRow {
                    workflow_status: r.get(0)?,
                    valid_until: r.get(1)?,
                    purpose: r.get(2)?,
                    reference_quotation_id: r.get(3)?,
                    reference_text: r.get(4)?,
                    advance_paise: r.get(5)?,
                    advance_bps: r.get(6)?,
                    advance_due_date: r.get(7)?,
                    early_bps: r.get(8)?,
                    early_days: r.get(9)?,
                    revision: r.get(10)?,
                    lock_quoted: r.get(11)?,
                    enquiry_ref: r.get(12)?,
                    enquiry_date: r.get(13)?,
                    kind_attention: r.get(14)?,
                    subject: r.get(15)?,
                    project_name: r.get(16)?,
                    delivery_time: r.get(17)?,
                    delivery_basis: r.get(18)?,
                    payment_terms_text: r.get(19)?,
                    gst_basis: r.get(20)?,
                    warranty_text: r.get(21)?,
                    inclusions_text: r.get(22)?,
                    exclusions_text: r.get(23)?,
                    challan_purpose: r.get(24)?,
                    consignee_type: r.get(25)?,
                    ship_from_address: r.get(26)?,
                    ship_to_address: r.get(27)?,
                    reference_doc: r.get(28)?,
                    expected_return_date: r.get(29)?,
                    packages: r.get(30)?,
                    gross_weight: r.get(31)?,
                    net_weight: r.get(32)?,
                    receiver_name: r.get(33)?,
                    receiver_ack_at: r.get(34)?,
                })
            },
        )
        .optional()
        .map_err(|_| internal("load_commercial_sales"))?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(CommercialDetailsDto {
        workflow_status: row.workflow_status,
        valid_until: row.valid_until,
        purpose: row.purpose,
        reference_quotation_id: row.reference_quotation_id,
        reference_text: row.reference_text,
        advance_requested: billing_core::money_string(row.advance_paise),
        advance_requested_percent: bps_to_percent(row.advance_bps),
        advance_due_date: row.advance_due_date,
        early_pay_discount_percent: bps_to_percent(row.early_bps),
        early_pay_within_days: row.early_days.and_then(|v| u32::try_from(v).ok()),
        revision: u32::try_from(row.revision).unwrap_or(0),
        lock_quoted_prices: row.lock_quoted != 0,
        enquiry_ref: row.enquiry_ref,
        enquiry_date: row.enquiry_date,
        kind_attention: row.kind_attention,
        subject: row.subject,
        project_name: row.project_name,
        delivery_time: row.delivery_time,
        delivery_basis: row.delivery_basis,
        payment_terms_text: row.payment_terms_text,
        gst_basis: row.gst_basis,
        warranty_text: row.warranty_text,
        inclusions_text: row.inclusions_text,
        exclusions_text: row.exclusions_text,
        challan_purpose: row.challan_purpose,
        consignee_type: row.consignee_type,
        ship_from_address: row.ship_from_address,
        ship_to_address: row.ship_to_address,
        expected_return_date: row.expected_return_date,
        reference_doc: row.reference_doc,
        packages: row.packages.and_then(|v| u32::try_from(v).ok()),
        gross_weight: row.gross_weight,
        net_weight: row.net_weight,
        receiver_name: row.receiver_name,
        receiver_ack_at: row.receiver_ack_at,
        consignment_value: "0.00".into(),
        ..CommercialDetailsDto::default()
    }))
}

pub fn get_commercial_details(
    db: &Database,
    doc_type: String,
    id: String,
) -> Result<CommercialDetailsDto, AppError> {
    let kind = Kind::of(doc_type.trim())?;
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    match kind {
        Kind::Sales => load_commercial_sales(&conn, &id)?.ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Document not found.".into(),
            fields: None,
        }),
        Kind::Purchase => {
            // Purchase orders store their fields on purchase_bills.
            load_po_commercial(&conn, &id)?.ok_or_else(|| AppError {
                code: "NOT_FOUND".into(),
                message: "Purchase order not found.".into(),
                fields: None,
            })
        }
    }
}

/// Persist commercial fields. Draft only; issued documents can still change
/// `workflow_status` through `transition_document` but not their commercial
/// terms.
pub fn save_commercial_details(
    db: &Database,
    input: SaveCommercialDetailsInput,
) -> Result<CommercialDetailsDto, AppError> {
    let doc_type = input.doc_type.trim().to_owned();
    let kind = Kind::of(&doc_type)?;
    let mut details = input.details;
    details.validate()?;
    let mut conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| internal("save_commercial_tx"))?;
    let row = load_doc(&tx, kind, &input.id)?;
    let editable = match kind {
        Kind::Purchase => row.status == "draft",
        Kind::Sales => {
            row.workflow_status != "superseded"
                && (row.status == "draft"
                    || (NON_ACCOUNTING_SALES.contains(&row.doc_type.as_str())
                        && matches!(
                            row.workflow_status.as_str(),
                            "draft"
                                | "sent"
                                | "accepted"
                                | "issued"
                                | "approved"
                                | "delivered"
                                | "partially_billed"
                        )))
        }
    };
    if !editable {
        return Err(AppError {
            code: "IMMUTABLE_DOCUMENT".into(),
            message: "Commercial details can only be edited while the document is still open."
                .into(),
            fields: None,
        });
    }
    let now = chrono::Utc::now().to_rfc3339();
    match kind {
        Kind::Sales => {
            let advance_paise =
                parse_amount(Some(details.advance_requested.clone()), "advance_requested")?;
            tx.execute(
                "UPDATE sales_invoices SET
                    valid_until = ?1, purpose = ?2, reference_quotation_id = ?3,
                    reference_text = ?4, advance_requested_paise = ?5,
                    advance_requested_percent_bps = ?6, advance_due_date = ?7,
                    early_pay_discount_percent_bps = ?8, early_pay_within_days = ?9,
                    lock_quoted_prices = ?10, enquiry_ref = ?11, enquiry_date = ?12,
                    kind_attention = ?13, subject = ?14, project_name = ?15,
                    delivery_time = ?16, delivery_basis = ?17, payment_terms_text = ?18,
                    gst_basis = ?19, warranty_text = ?20, inclusions_text = ?21,
                    exclusions_text = ?22, challan_purpose = ?23, consignee_type = ?24,
                    ship_from_address = ?25, ship_to_address = ?26, reference_doc = ?27,
                    expected_return_date = ?28, packages = ?29, gross_weight = ?30,
                    net_weight = ?31, updated_at = ?32
                 WHERE id = ?33",
                params![
                    opt_trimmed(details.valid_until.clone()),
                    opt_trimmed(details.purpose.clone()),
                    opt_trimmed(details.reference_quotation_id.clone()),
                    opt_trimmed(details.reference_text.clone()),
                    advance_paise,
                    percent_bps(
                        &details.advance_requested_percent,
                        "advance_requested_percent"
                    )?,
                    opt_trimmed(details.advance_due_date.clone()),
                    percent_bps(
                        &details.early_pay_discount_percent,
                        "early_pay_discount_percent"
                    )?,
                    parse_non_negative_u32(details.early_pay_within_days, "early_pay_within_days")?,
                    i64::from(details.lock_quoted_prices),
                    opt_trimmed(details.enquiry_ref.clone()),
                    opt_trimmed(details.enquiry_date.clone()),
                    opt_trimmed(details.kind_attention.clone()),
                    opt_trimmed(details.subject.clone()),
                    opt_trimmed(details.project_name.clone()),
                    opt_trimmed(details.delivery_time.clone()),
                    opt_trimmed(details.delivery_basis.clone()),
                    opt_trimmed(details.payment_terms_text.clone()),
                    opt_trimmed(details.gst_basis.clone()),
                    opt_trimmed(details.warranty_text.clone()),
                    opt_trimmed(details.inclusions_text.clone()),
                    opt_trimmed(details.exclusions_text.clone()),
                    opt_trimmed(details.challan_purpose.clone()),
                    opt_trimmed(details.consignee_type.clone()),
                    opt_trimmed(details.ship_from_address.clone()),
                    opt_trimmed(details.ship_to_address.clone()),
                    opt_trimmed(details.reference_doc.clone()),
                    opt_trimmed(details.expected_return_date.clone()),
                    parse_non_negative_u32(details.packages, "packages")?,
                    opt_trimmed(details.gross_weight.clone()),
                    opt_trimmed(details.net_weight.clone()),
                    now,
                    input.id,
                ],
            )
            .map_err(|_| internal("save_commercial_sales"))?;
        }
        Kind::Purchase => {
            tx.execute(
                "UPDATE purchase_bills SET
                    delivery_location = ?1, expected_delivery_date = ?2, vendor_quote_ref = ?3,
                    vendor_quote_date = ?4, indent_no = ?5, cost_centre = ?6,
                    advance_percent_bps = ?7, net_days = ?8, freight_paid_by = ?9,
                    packing_terms = ?10, insurance_terms = ?11, quality_requirements = ?12,
                    test_certificate_required = ?13, approved_by = ?14, approved_on = ?15,
                    updated_at = ?16
                 WHERE id = ?17",
                params![
                    opt_trimmed(details.delivery_location.clone()),
                    opt_trimmed(details.expected_delivery_date.clone()),
                    opt_trimmed(details.vendor_quote_ref.clone()),
                    opt_trimmed(details.vendor_quote_date.clone()),
                    opt_trimmed(details.indent_no.clone()),
                    opt_trimmed(details.cost_centre.clone()),
                    percent_bps(&details.advance_percent, "advance_percent")?,
                    parse_non_negative_u32(details.net_days, "net_days")?,
                    opt_trimmed(details.freight_paid_by.clone()),
                    opt_trimmed(details.packing_terms.clone()),
                    opt_trimmed(details.insurance_terms.clone()),
                    opt_trimmed(details.quality_requirements.clone()),
                    i64::from(details.test_certificate_required),
                    opt_trimmed(details.approved_by.clone()),
                    opt_trimmed(details.approved_on.clone()),
                    now,
                    input.id,
                ],
            )
            .map_err(|_| internal("save_commercial_purchase"))?;
        }
    }
    crate::services::audit::record_audit(
        &tx,
        kind.table(),
        &input.id,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "commercial_details": true }).to_string()),
        &dev_id,
    )
    .map_err(|_| internal("save_commercial_audit"))?;
    tx.commit()
        .map_err(|_| internal("save_commercial_commit"))?;
    drop(conn);
    get_commercial_details(db, doc_type, input.id)
}

/// Fill the workflow fields and, for quotation/proforma/challan, the commercial
/// snapshot and the challan consignment value on a sales DTO. Called from
/// `sales::query_invoice_by_id` after the base row is loaded.
pub fn populate_commercial(
    conn: &Connection,
    dto: &mut crate::services::sales::SalesInvoiceDto,
) -> Result<(), AppError> {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let statuses = statuses_for(&dto.doc_type).unwrap_or(&[]);
    dto.allowed_workflow_transitions = statuses
        .iter()
        .filter(|to| allowed_transition(&dto.doc_type, &dto.workflow_status, to))
        .map(|s| (*s).to_owned())
        .collect();
    dto.workflow_expired = is_expired(
        sales_valid_until(conn, &dto.id)?.as_deref(),
        &dto.workflow_status,
        &today,
    );
    dto.has_successor = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM document_links WHERE source_doc_id = ?1)",
            [&dto.id],
            |r| r.get::<_, i64>(0).map(|v| v != 0),
        )
        .map_err(|_| internal("populate_successor"))?;
    if NON_ACCOUNTING_SALES.contains(&dto.doc_type.as_str()) {
        let mut commercial = load_commercial_sales(conn, &dto.id)?.unwrap_or_default();
        if dto.doc_type == "delivery_challan" {
            let consignment: i64 = dto
                .lines
                .iter()
                .filter_map(|l| parse_money(&l.line_total).ok())
                .sum();
            commercial.consignment_value = billing_core::money_string(consignment);
        }
        dto.commercial = Some(commercial);
    }
    Ok(())
}

fn sales_valid_until(conn: &Connection, id: &str) -> Result<Option<String>, AppError> {
    let row: Option<Option<String>> = conn
        .query_row(
            "SELECT valid_until FROM sales_invoices WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| internal("sales_valid_until"))?;
    Ok(row.flatten())
}

/// Raw purchase-order commercial row.
struct PoCommercialRow {
    workflow_status: String,
    delivery_location: Option<String>,
    expected_delivery_date: Option<String>,
    vendor_quote_ref: Option<String>,
    vendor_quote_date: Option<String>,
    indent_no: Option<String>,
    cost_centre: Option<String>,
    advance_bps: i64,
    net_days: Option<i64>,
    freight_paid_by: Option<String>,
    packing_terms: Option<String>,
    insurance_terms: Option<String>,
    quality_requirements: Option<String>,
    test_cert: i64,
    approved_by: Option<String>,
    approved_on: Option<String>,
}

/// Load a purchase order's commercial snapshot, including derived
/// received/pending quantities per line.
pub fn load_po_commercial(
    conn: &Connection,
    po_id: &str,
) -> Result<Option<CommercialDetailsDto>, AppError> {
    let row: Option<PoCommercialRow> = conn
        .query_row(
            "SELECT workflow_status, delivery_location, expected_delivery_date,
                    vendor_quote_ref, vendor_quote_date, indent_no, cost_centre,
                    advance_percent_bps, net_days, freight_paid_by, packing_terms,
                    insurance_terms, quality_requirements, test_certificate_required,
                    approved_by, approved_on
             FROM purchase_bills WHERE id = ?1 AND doc_type = 'purchase_order'",
            [po_id],
            |r| {
                Ok(PoCommercialRow {
                    workflow_status: r.get(0)?,
                    delivery_location: r.get(1)?,
                    expected_delivery_date: r.get(2)?,
                    vendor_quote_ref: r.get(3)?,
                    vendor_quote_date: r.get(4)?,
                    indent_no: r.get(5)?,
                    cost_centre: r.get(6)?,
                    advance_bps: r.get(7)?,
                    net_days: r.get(8)?,
                    freight_paid_by: r.get(9)?,
                    packing_terms: r.get(10)?,
                    insurance_terms: r.get(11)?,
                    quality_requirements: r.get(12)?,
                    test_cert: r.get(13)?,
                    approved_by: r.get(14)?,
                    approved_on: r.get(15)?,
                })
            },
        )
        .optional()
        .map_err(|_| internal("load_po_commercial"))?;
    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(CommercialDetailsDto {
        workflow_status: row.workflow_status,
        delivery_location: row.delivery_location,
        expected_delivery_date: row.expected_delivery_date,
        vendor_quote_ref: row.vendor_quote_ref,
        vendor_quote_date: row.vendor_quote_date,
        indent_no: row.indent_no,
        cost_centre: row.cost_centre,
        advance_percent: bps_to_percent(row.advance_bps),
        net_days: row.net_days.and_then(|v| u32::try_from(v).ok()),
        freight_paid_by: row.freight_paid_by,
        packing_terms: row.packing_terms,
        insurance_terms: row.insurance_terms,
        quality_requirements: row.quality_requirements,
        test_certificate_required: row.test_cert != 0,
        approved_by: row.approved_by,
        approved_on: row.approved_on,
        po_lines: load_po_lines(conn, po_id)?,
        ..CommercialDetailsDto::default()
    }))
}

/// Raw purchase-order line row.
struct PoLineRow {
    line_id: String,
    line_no: u32,
    item_id: String,
    item_name: String,
    ordered_str: String,
    vendor_part_code: Option<String>,
    required_by_date: Option<String>,
}

fn load_po_lines(conn: &Connection, po_id: &str) -> Result<Vec<PoLineTrackingDto>, AppError> {
    let tolerance = po_over_receipt_tolerance_thousandths(conn);
    let mut stmt = conn
        .prepare(
            "SELECT l.id, l.line_no, l.item_id, l.item_name_snapshot, l.quantity_str,
                    l.vendor_part_code, l.required_by_date
             FROM purchase_bill_lines l WHERE l.bill_id = ?1 ORDER BY l.line_no",
        )
        .map_err(|_| internal("po_lines_prepare"))?;
    let base: Vec<PoLineRow> = stmt
        .query_map([po_id], |r| {
            Ok(PoLineRow {
                line_id: r.get(0)?,
                line_no: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(1),
                item_id: r.get(2)?,
                item_name: r.get(3)?,
                ordered_str: r.get(4)?,
                vendor_part_code: r.get(5)?,
                required_by_date: r.get(6)?,
            })
        })
        .map_err(|_| internal("po_lines_query"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("po_lines_collect"))?;
    drop(stmt);
    let mut lines = Vec::with_capacity(base.len());
    for row in base {
        let ordered = parse_qty_thousandths(&row.ordered_str, "ordered_qty")?;
        let received = received_qty_for_line(conn, &row.line_id)?;
        let pending = (ordered - received).max(0);
        lines.push(PoLineTrackingDto {
            line_id: row.line_id,
            line_no: row.line_no,
            item_id: row.item_id,
            item_name: row.item_name,
            ordered_qty: format_qty(ordered),
            received_qty: format_qty(received),
            pending_qty: format_qty(pending),
            over_received: received > ordered + tolerance,
            vendor_part_code: row.vendor_part_code,
            required_by_date: row.required_by_date,
        });
    }
    Ok(lines)
}

/// Configurable non-blocking over-receipt tolerance, in quantity thousandths.
fn po_over_receipt_tolerance_thousandths(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT value FROM app_meta WHERE key = 'po.over_receipt_tolerance_qty'",
        [],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .and_then(|value| parse_qty_thousandths(&value, "over_receipt_tolerance").ok())
    .unwrap_or(0)
}

/// Total pending quantity for a purchase order, with a boolean "any pending".
pub(crate) fn po_pending_summary(conn: &Connection, po_id: &str) -> Result<(bool, i64), AppError> {
    let mut total = 0i64;
    for line in load_po_lines(conn, po_id)? {
        total += parse_qty_thousandths(&line.pending_qty, "pending_qty")?;
    }
    Ok((total > 0, total))
}

fn received_qty_for_line(conn: &Connection, line_id: &str) -> Result<i64, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT dll.converted_qty
             FROM document_line_links dll
             JOIN document_links dl ON dl.id = dll.link_id
             JOIN purchase_bills pb ON pb.id = dl.target_doc_id
             WHERE dll.source_line_id = ?1
               AND dl.source_doc_type = 'purchase_order'
               AND dl.target_doc_type = 'purchase_bill'
               AND pb.status = 'posted'",
        )
        .map_err(|_| internal("received_qty_prepare"))?;
    let raw: Vec<String> = stmt
        .query_map([line_id], |r| r.get::<_, String>(0))
        .map_err(|_| internal("received_qty_query"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("received_qty_collect"))?;
    let mut total = 0i64;
    for q in raw {
        total += parse_qty_thousandths(&q, "received_qty")?;
    }
    Ok(total)
}

/// Return the purchase order a vendor bill was converted from, if any.
pub fn source_po_for_bill(conn: &Connection, bill_id: &str) -> Result<Option<String>, AppError> {
    conn.query_row(
        "SELECT source_document_id FROM purchase_bills
         WHERE id = ?1 AND source_document_type = 'purchase_order'",
        [bill_id],
        |r| r.get::<_, Option<String>>(0),
    )
    .optional()
    .map(|v| v.flatten())
    .map_err(|_| internal("source_po_for_bill"))
}
