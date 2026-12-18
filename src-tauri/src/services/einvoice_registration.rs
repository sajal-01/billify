// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Offline IRN registration: import the IRP signed response, expose it to the
//! print path, list invoices with no IRN, and record a portal cancellation
//! separately from the local sales-invoice cancellation.
//!
//! The official response sample (einvoice1.gst.gov.in/Documents/SampleJson.json,
//! fetched 2026-12-14) has only Irn, AckNo, AckDt, SignedInvoice, SignedQRCode,
//! Status and e-way fields. Supplier GSTIN, document type/number/date live in
//! the signed JWT payloads. NIC's current public key is not reliably published
//! offline, so the payload is decoded for matching only and the registration is
//! stored as `unverified_no_key`; decoding is never presented as verification.

use std::collections::BTreeMap;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, TimeZone, Utc};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use specta::Type;

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};

const RESPONSE_LIMIT: usize = 2_000_000;
const REPORTING_LIMIT_DAYS: i64 = 30;

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ImportEinvoiceResponseInput {
    pub invoice_id: String,
    pub business_id: String,
    pub financial_year_id: String,
    pub response_json: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct EinvoiceRegistrationDto {
    pub id: String,
    pub invoice_id: String,
    pub business_id: String,
    pub irn: String,
    pub ack_no: String,
    pub ack_date: String,
    pub signed_qr: String,
    pub doc_type: Option<String>,
    pub irp_doc_type: Option<String>,
    pub doc_number: Option<String>,
    pub doc_date: Option<String>,
    pub financial_year_id: Option<String>,
    pub supplier_gstin: Option<String>,
    pub buyer_gstin: Option<String>,
    pub portal_status: Option<String>,
    pub jwt_kid: Option<String>,
    pub verification_status: String,
    pub response_sha256: Option<String>,
    pub imported_at: Option<String>,
    pub created_at: String,
    pub cancellation: Option<PortalCancellationDto>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PortalCancellationDto {
    pub id: String,
    pub invoice_id: String,
    pub irn: String,
    pub cancelled_at: String,
    pub reason_code: String,
    pub remarks: Option<String>,
    pub reference: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct RecordPortalCancellationInput {
    pub invoice_id: String,
    pub cancelled_at: String,
    /// NIC CnlRsn: 1 duplicate, 2 data-entry mistake, 3 order cancelled, 4 other.
    pub reason_code: String,
    pub remarks: Option<String>,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListPendingIrnInput {
    pub business_id: String,
    pub financial_year_id: Option<String>,
    /// `YYYY-MM-DD`; defaults to today in IST.
    pub as_of_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PendingIrnInvoiceDto {
    pub id: String,
    pub doc_number: Option<String>,
    pub doc_date: String,
    pub party_name: String,
    pub grand_total: String,
    pub deadline_applies: bool,
    pub reportable_until: Option<String>,
    /// 30 minus days since the document date. Negative means the limit passed.
    pub days_left: Option<i32>,
}

fn internal(op: &'static str) -> AppError {
    AppError::internal(op)
}

fn invalid(message: impl Into<String>) -> AppError {
    AppError {
        code: "EINVOICE_RESPONSE_INVALID".into(),
        message: message.into(),
        fields: None,
    }
}

fn mismatch(field: &str, expected: &str, found: &str) -> AppError {
    let mut fields = BTreeMap::new();
    fields.insert(
        field.to_owned(),
        format!("Expected {expected}, response says {found}."),
    );
    AppError {
        code: "EINVOICE_RESPONSE_MISMATCH".into(),
        message: "The IRP response does not belong to this invoice.".into(),
        fields: Some(fields),
    }
}

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = BTreeMap::new();
    fields.insert(field.to_owned(), message.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: "The IRP response could not be imported.".into(),
        fields: Some(fields),
    }
}

fn text(value: &Value, names: &[&str]) -> Option<String> {
    for name in names {
        if let Some(found) = value.get(*name) {
            let text = match found {
                Value::String(value) => Some(value.trim().to_owned()),
                Value::Number(value) => Some(value.to_string()),
                _ => None,
            };
            if let Some(text) = text.filter(|value| !value.is_empty()) {
                return Some(text);
            }
        }
    }
    None
}

fn nested_text(value: &Value, path: &[&str], names: &[&str]) -> Option<String> {
    let mut current = value;
    for key in path {
        current = current.get(*key)?;
    }
    text(current, names)
}

fn jwt_claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let padded = payload.trim_end_matches('=');
    let bytes = URL_SAFE_NO_PAD.decode(padded).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn jwt_kid(token: &str) -> Option<String> {
    let header = token.split('.').next()?;
    let bytes = URL_SAFE_NO_PAD.decode(header.trim_end_matches('=')).ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    text(&value, &["kid"])
}

#[derive(Debug)]
struct Identity {
    seller_gstin: String,
    buyer_gstin: String,
    irp_doc_type: String,
    doc_number: String,
    doc_date: String,
}

fn identity_from_signed_invoice(signed: &str) -> Option<Identity> {
    let claims = jwt_claims(signed)?;
    let data = claims.get("data")?.as_str()?;
    let invoice: Value = serde_json::from_str(data).ok()?;
    Some(Identity {
        seller_gstin: nested_text(&invoice, &["SellerDtls"], &["Gstin", "GSTIN"])?,
        buyer_gstin: nested_text(&invoice, &["BuyerDtls"], &["Gstin", "GSTIN"])?,
        irp_doc_type: nested_text(&invoice, &["DocDtls"], &["Typ", "Type"])?,
        doc_number: nested_text(&invoice, &["DocDtls"], &["No", "Number"])?,
        doc_date: normalize_doc_date(&nested_text(&invoice, &["DocDtls"], &["Dt", "Date"])?)?,
    })
}

fn identity_from_qr(signed_qr: &str) -> Option<Identity> {
    let claims = jwt_claims(signed_qr)?;
    Some(Identity {
        seller_gstin: text(&claims, &["SellerGstin", "SellerGSTIN"])?,
        buyer_gstin: text(&claims, &["BuyerGstin", "BuyerGSTIN"])?,
        irp_doc_type: text(&claims, &["DocTyp", "DocType"])?,
        doc_number: text(&claims, &["DocNo", "DocNumber"])?,
        doc_date: normalize_doc_date(&text(&claims, &["DocDt", "DocDate"])?)?,
    })
}

fn normalize_doc_date(input: &str) -> Option<String> {
    for format in ["%d/%m/%Y", "%Y-%m-%d", "%d-%m-%Y"] {
        if let Ok(date) = NaiveDate::parse_from_str(input.trim(), format) {
            return Some(date.format("%Y-%m-%d").to_string());
        }
    }
    None
}

fn local_doc_type(irp: &str) -> Option<&'static str> {
    match irp.trim().to_ascii_uppercase().as_str() {
        "INV" | "SALES_INVOICE" => Some("sales_invoice"),
        "CRN" | "CREDIT_NOTE" => Some("credit_note"),
        "DBN" | "DEBIT_NOTE" => Some("debit_note"),
        _ => None,
    }
}

fn parse_ack_date(input: &str) -> Option<DateTime<FixedOffset>> {
    if let Ok(value) = DateTime::parse_from_rfc3339(input) {
        return Some(value);
    }
    for format in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S"] {
        if let Ok(value) = NaiveDateTime::parse_from_str(input.trim(), format) {
            let ist = FixedOffset::east_opt(19_800)?;
            return ist.from_local_datetime(&value).single();
        }
    }
    None
}

fn parse_cancel_date(input: &str) -> Option<DateTime<FixedOffset>> {
    parse_ack_date(input)
}

struct InvoiceRow {
    doc_type: String,
    doc_number: Option<String>,
    doc_date: String,
    supplier_gstin: Option<String>,
    buyer_gstin: Option<String>,
    financial_year_id: String,
}

fn load_invoice(
    conn: &Connection,
    invoice_id: &str,
    business_id: &str,
    financial_year_id: &str,
) -> Result<InvoiceRow, AppError> {
    conn.query_row(
        "SELECT doc_type, doc_number, doc_date, supplier_gstin, party_gstin_snapshot,
                financial_year_id
         FROM sales_invoices
         WHERE id = ?1 AND business_id = ?2 AND financial_year_id = ?3
           AND status = 'issued'
           AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
           AND document_kind = 'tax_invoice'",
        params![invoice_id, business_id, financial_year_id],
        |r| {
            Ok(InvoiceRow {
                doc_type: r.get(0)?,
                doc_number: r.get(1)?,
                doc_date: r.get(2)?,
                supplier_gstin: r.get(3)?,
                buyer_gstin: r.get(4)?,
                financial_year_id: r.get(5)?,
            })
        },
    )
    .optional()
    .map_err(|_| internal("irn_invoice_lookup"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "An issued tax invoice was not found in the selected business and financial year."
            .into(),
        fields: None,
    })
}

fn verify_identity(
    conn: &Connection,
    invoice: &InvoiceRow,
    identity: &Identity,
) -> Result<(), AppError> {
    let seller = invoice
        .supplier_gstin
        .as_deref()
        .ok_or_else(|| mismatch("supplier_gstin", "a GSTIN", "missing on the invoice"))?;
    if !seller.eq_ignore_ascii_case(&identity.seller_gstin) {
        return Err(mismatch("supplier_gstin", seller, &identity.seller_gstin));
    }
    let buyer = invoice
        .buyer_gstin
        .as_deref()
        .ok_or_else(|| mismatch("buyer_gstin", "a GSTIN", "missing on the invoice"))?;
    if !buyer.eq_ignore_ascii_case(&identity.buyer_gstin) {
        return Err(mismatch("buyer_gstin", buyer, &identity.buyer_gstin));
    }
    let expected_type = local_doc_type(&identity.irp_doc_type)
        .ok_or_else(|| invalid("The response uses an unknown document type."))?;
    if expected_type != invoice.doc_type {
        return Err(mismatch(
            "doc_type",
            &invoice.doc_type,
            &identity.irp_doc_type,
        ));
    }
    let number = invoice
        .doc_number
        .as_deref()
        .ok_or_else(|| mismatch("doc_number", "an issued number", "missing"))?;
    if !number.eq_ignore_ascii_case(&identity.doc_number) {
        return Err(mismatch("doc_number", number, &identity.doc_number));
    }
    if invoice.doc_date != identity.doc_date {
        return Err(mismatch("doc_date", &invoice.doc_date, &identity.doc_date));
    }
    let fy_matches: bool = conn
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM financial_years
              WHERE id = ?1 AND start_date <= ?2 AND end_date >= ?2)",
            params![invoice.financial_year_id, identity.doc_date],
            |r| Ok(r.get::<_, i64>(0)? != 0),
        )
        .map_err(|_| internal("irn_fy_lookup"))?;
    if !fy_matches {
        return Err(mismatch(
            "financial_year_id",
            &invoice.financial_year_id,
            &identity.doc_date,
        ));
    }
    Ok(())
}

fn dto_with_cancellation(
    conn: &Connection,
    mut dto: EinvoiceRegistrationDto,
) -> Result<EinvoiceRegistrationDto, AppError> {
    dto.cancellation = conn
        .query_row(
            "SELECT id, invoice_id, irn, cancelled_at, reason_code, remarks, reference, created_at
             FROM einvoice_portal_cancellations WHERE invoice_id = ?1",
            [&dto.invoice_id],
            |r| {
                Ok(PortalCancellationDto {
                    id: r.get(0)?,
                    invoice_id: r.get(1)?,
                    irn: r.get(2)?,
                    cancelled_at: r.get(3)?,
                    reason_code: r.get(4)?,
                    remarks: r.get(5)?,
                    reference: r.get(6)?,
                    created_at: r.get(7)?,
                })
            },
        )
        .optional()
        .map_err(|_| internal("irn_cancellation_lookup"))?;
    Ok(dto)
}

fn row_to_dto(r: &rusqlite::Row<'_>) -> rusqlite::Result<EinvoiceRegistrationDto> {
    Ok(EinvoiceRegistrationDto {
        id: r.get(0)?,
        invoice_id: r.get(1)?,
        business_id: r.get(2)?,
        irn: r.get(3)?,
        ack_no: r.get(4)?,
        ack_date: r.get(5)?,
        signed_qr: r.get(6)?,
        doc_type: r.get(7)?,
        irp_doc_type: r.get(8)?,
        doc_number: r.get(9)?,
        doc_date: r.get(10)?,
        financial_year_id: r.get(11)?,
        supplier_gstin: r.get(12)?,
        buyer_gstin: r.get(13)?,
        portal_status: r.get(14)?,
        jwt_kid: r.get(15)?,
        verification_status: r.get(16)?,
        response_sha256: r.get(17)?,
        imported_at: r.get(18)?,
        created_at: r.get(19)?,
        cancellation: None,
    })
}

const SELECT_REGISTRATION: &str = "SELECT id, invoice_id, business_id, irn, ack_no, ack_date,
        signed_qr, doc_type, irp_doc_type, doc_number, doc_date, financial_year_id,
        supplier_gstin, buyer_gstin, portal_status, jwt_kid, verification_status,
        response_sha256, imported_at, created_at
 FROM einvoice_registrations";

pub fn get_for_invoice(
    db: &Database,
    invoice_id: String,
) -> Result<Option<EinvoiceRegistrationDto>, AppError> {
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let registration = conn
        .query_row(
            &format!("{SELECT_REGISTRATION} WHERE invoice_id = ?1"),
            [invoice_id],
            row_to_dto,
        )
        .optional()
        .map_err(|_| internal("irn_registration_lookup"))?;
    match registration {
        Some(dto) => Ok(Some(dto_with_cancellation(&conn, dto)?)),
        None => Ok(None),
    }
}

pub fn import_response(
    db: &Database,
    input: ImportEinvoiceResponseInput,
) -> Result<EinvoiceRegistrationDto, AppError> {
    if input.response_json.len() > RESPONSE_LIMIT {
        return Err(field_err(
            "response_json",
            "The response file exceeds the 2 MB limit.",
        ));
    }
    let response: Value = serde_json::from_str(&input.response_json)
        .map_err(|_| invalid("The file is not valid JSON."))?;
    if !response.is_object() {
        return Err(invalid("The response must be a JSON object."));
    }
    if response.get("Data").is_some() && response.get("Status").is_some() {
        return Err(invalid(
            "Encrypted IRP envelopes are not supported offline. Save the signed response JSON from the portal.",
        ));
    }
    let irn =
        text(&response, &["Irn", "IRN"]).ok_or_else(|| field_err("Irn", "IRN is missing."))?;
    if irn.len() != 64 || !irn.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(field_err(
            "Irn",
            "The IRN must be 64 hexadecimal characters.",
        ));
    }
    let ack_no = text(&response, &["AckNo", "AckNumber"])
        .ok_or_else(|| field_err("AckNo", "Acknowledgement number is missing."))?;
    let ack_date = text(&response, &["AckDt", "AckDate"])
        .ok_or_else(|| field_err("AckDt", "Acknowledgement date is missing."))?;
    let signed_qr = text(&response, &["SignedQRCode", "SignedQrCode"])
        .ok_or_else(|| field_err("SignedQRCode", "Signed QR code is missing."))?;
    let signed_invoice = text(&response, &["SignedInvoice"]);

    let identity = signed_invoice
        .as_deref()
        .and_then(identity_from_signed_invoice)
        .or_else(|| identity_from_qr(&signed_qr))
        .ok_or_else(|| {
            field_err(
                "response_json",
                "The signed response has no decodable document identity.",
            )
        })?;
    let kid = signed_invoice
        .as_deref()
        .and_then(jwt_kid)
        .or_else(|| jwt_kid(&signed_qr));
    let portal_status = text(&response, &["Status"]);
    let hash = format!("{:x}", Sha256::digest(input.response_json.as_bytes()));

    let mut conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| internal("irn_import_tx"))?;
    let invoice = load_invoice(
        &tx,
        &input.invoice_id,
        &input.business_id,
        &input.financial_year_id,
    )?;
    verify_identity(&tx, &invoice, &identity)?;

    let existing = tx
        .query_row(
            &format!("{SELECT_REGISTRATION} WHERE invoice_id = ?1"),
            [&input.invoice_id],
            row_to_dto,
        )
        .optional()
        .map_err(|_| internal("irn_existing_lookup"))?;
    if let Some(existing) = existing {
        if existing.irn == irn
            && existing.ack_no == ack_no
            && existing.response_sha256.as_deref() == Some(hash.as_str())
        {
            tx.commit().map_err(|_| internal("irn_import_commit"))?;
            return dto_with_cancellation(&conn, existing);
        }
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "A different IRP response is already stored for this invoice.".into(),
            fields: None,
        });
    }
    let irn_taken: bool = tx
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM einvoice_registrations WHERE irn = ?1)",
            [&irn],
            |r| Ok(r.get::<_, i64>(0)? != 0),
        )
        .map_err(|_| internal("irn_duplicate_lookup"))?;
    if irn_taken {
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "This IRN is already attached to another invoice.".into(),
            fields: None,
        });
    }

    let device_id: String = tx
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton=1",
            [],
            |r| r.get(0),
        )
        .map_err(|_| internal("irn_device"))?;
    let now = Utc::now().to_rfc3339();
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO einvoice_registrations (
            id, invoice_id, business_id, irn, ack_no, ack_date, signed_qr,
            device_id, created_at, updated_at, doc_type, irp_doc_type, doc_number,
            doc_date, financial_year_id, supplier_gstin, buyer_gstin, portal_status,
            jwt_kid, verification_status, response_sha256, imported_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?10, ?11, ?12, ?13, ?14,
            ?15, ?16, ?17, ?18, 'unverified_no_key', ?19, ?9
         )",
        params![
            id,
            input.invoice_id,
            input.business_id,
            irn,
            ack_no,
            ack_date,
            signed_qr,
            device_id,
            now,
            local_doc_type(&identity.irp_doc_type).unwrap_or("sales_invoice"),
            identity.irp_doc_type.to_ascii_uppercase(),
            identity.doc_number,
            identity.doc_date,
            invoice.financial_year_id,
            identity.seller_gstin,
            identity.buyer_gstin,
            portal_status,
            kid,
            hash,
        ],
    )
    .map_err(|_| internal("irn_insert"))?;
    record_audit(
        &tx,
        "einvoice_registrations",
        &id,
        "create",
        Some(&device_id),
        None,
        Some(
            &serde_json::json!({
                "event": "import_irn",
                "invoice_id": input.invoice_id,
                "irn": irn,
                "verification_status": "unverified_no_key",
            })
            .to_string(),
        ),
        &device_id,
    )
    .map_err(|_| internal("irn_audit"))?;
    tx.commit().map_err(|_| internal("irn_import_commit"))?;
    let dto = conn
        .query_row(
            &format!("{SELECT_REGISTRATION} WHERE id = ?1"),
            [&id],
            row_to_dto,
        )
        .map_err(|_| internal("irn_reload"))?;
    dto_with_cancellation(&conn, dto)
}

pub fn list_pending(
    db: &Database,
    input: ListPendingIrnInput,
) -> Result<Vec<PendingIrnInvoiceDto>, AppError> {
    let as_of = match input.as_of_date.as_deref() {
        Some(value) => NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d")
            .map_err(|_| field_err("as_of_date", "Use YYYY-MM-DD format."))?,
        None => {
            let ist = FixedOffset::east_opt(19_800).expect("valid IST offset");
            Utc::now().with_timezone(&ist).date_naive()
        }
    };
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let mut stmt = conn
        .prepare(
            "SELECT i.id, i.doc_number, i.doc_date, i.party_name_snapshot,
                    i.grand_total_paise, b.turnover_10cr_or_more
             FROM sales_invoices i
             JOIN business_profile b ON b.id = i.business_id
             WHERE i.business_id = ?1
               AND (?2 IS NULL OR i.financial_year_id = ?2)
               AND i.status = 'issued'
               AND i.doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
               AND i.document_kind = 'tax_invoice'
               AND i.supplier_registration_type = 'regular'
               AND i.buyer_type = 'registered'
               AND b.einvoice_applicable = 1
               AND NOT EXISTS (
                   SELECT 1 FROM einvoice_registrations r WHERE r.invoice_id = i.id
               )
             ORDER BY i.doc_date ASC, i.doc_number ASC",
        )
        .map_err(|_| internal("irn_pending_prepare"))?;
    let rows = stmt
        .query_map(params![input.business_id, input.financial_year_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, i64>(5)? != 0,
            ))
        })
        .map_err(|_| internal("irn_pending_query"))?;
    let mut out = Vec::new();
    for row in rows {
        let (id, doc_number, doc_date, party_name, grand_total, turnover) =
            row.map_err(|_| internal("irn_pending_row"))?;
        let date = NaiveDate::parse_from_str(&doc_date, "%Y-%m-%d")
            .map_err(|_| internal("irn_pending_date"))?;
        let limit_end = date
            .checked_add_signed(chrono::Duration::days(REPORTING_LIMIT_DAYS))
            .ok_or_else(|| internal("irn_pending_date"))?;
        let (reportable_until, days_left) = if turnover {
            (
                Some(limit_end.format("%Y-%m-%d").to_string()),
                Some(
                    i32::try_from(REPORTING_LIMIT_DAYS - (as_of - date).num_days())
                        .unwrap_or(i32::MAX),
                ),
            )
        } else {
            (None, None)
        };
        out.push(PendingIrnInvoiceDto {
            id,
            doc_number,
            doc_date,
            party_name,
            grand_total: billing_core::money_string(grand_total),
            deadline_applies: turnover,
            reportable_until,
            days_left,
        });
    }
    Ok(out)
}

fn load_cancellation(
    conn: &Connection,
    invoice_id: &str,
) -> Result<Option<PortalCancellationDto>, AppError> {
    conn.query_row(
        "SELECT id, invoice_id, irn, cancelled_at, reason_code, remarks, reference, created_at
         FROM einvoice_portal_cancellations WHERE invoice_id = ?1",
        [invoice_id],
        |r| {
            Ok(PortalCancellationDto {
                id: r.get(0)?,
                invoice_id: r.get(1)?,
                irn: r.get(2)?,
                cancelled_at: r.get(3)?,
                reason_code: r.get(4)?,
                remarks: r.get(5)?,
                reference: r.get(6)?,
                created_at: r.get(7)?,
            })
        },
    )
    .optional()
    .map_err(|_| internal("irn_cancellation_lookup"))
}

pub fn record_portal_cancellation(
    db: &Database,
    input: RecordPortalCancellationInput,
) -> Result<PortalCancellationDto, AppError> {
    if !matches!(input.reason_code.as_str(), "1" | "2" | "3" | "4") {
        return Err(field_err(
            "reason_code",
            "Use 1 duplicate, 2 data-entry mistake, 3 order cancelled, or 4 other.",
        ));
    }
    let cancelled_at = parse_cancel_date(&input.cancelled_at)
        .ok_or_else(|| field_err("cancelled_at", "Use an ISO timestamp."))?;
    let mut conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| internal("irn_cancel_tx"))?;
    let (registration_id, business_id, irn, ack_date): (String, String, String, String) = tx
        .query_row(
            "SELECT id, business_id, irn, ack_date FROM einvoice_registrations
             WHERE invoice_id = ?1",
            [&input.invoice_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(|_| internal("irn_cancel_registration"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Import the IRP response before recording a portal cancellation.".into(),
            fields: None,
        })?;
    let ack_at = parse_ack_date(&ack_date).ok_or_else(|| {
        field_err(
            "ack_date",
            "The stored acknowledgement date cannot be used for the 24-hour check.",
        )
    })?;
    let hours = (cancelled_at - ack_at).num_hours();
    if !(0..24).contains(&hours) {
        return Err(field_err(
            "cancelled_at",
            "An IRN can only be cancelled within 24 hours of acknowledgement.",
        ));
    }
    if let Some(existing) = load_cancellation(&tx, &input.invoice_id)? {
        if existing.irn == irn
            && existing.cancelled_at == input.cancelled_at
            && existing.reason_code == input.reason_code
        {
            tx.commit().map_err(|_| internal("irn_cancel_commit"))?;
            return Ok(existing);
        }
        return Err(AppError {
            code: "CONFLICT".into(),
            message: "A different portal cancellation is already recorded for this IRN.".into(),
            fields: None,
        });
    }
    let device_id: String = tx
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton=1",
            [],
            |r| r.get(0),
        )
        .map_err(|_| internal("irn_device"))?;
    let now = Utc::now().to_rfc3339();
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO einvoice_portal_cancellations (
            id, invoice_id, registration_id, business_id, irn, cancelled_at,
            reason_code, remarks, reference, device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
        params![
            id,
            input.invoice_id,
            registration_id,
            business_id,
            irn,
            input.cancelled_at,
            input.reason_code,
            input.remarks,
            input.reference,
            device_id,
            now,
        ],
    )
    .map_err(|_| internal("irn_cancel_insert"))?;
    record_audit(
        &tx,
        "einvoice_portal_cancellations",
        &id,
        "create",
        Some(&device_id),
        None,
        Some(
            &serde_json::json!({
                "event": "portal_cancel_irn",
                "invoice_id": input.invoice_id,
                "irn": irn,
                "reason_code": input.reason_code,
            })
            .to_string(),
        ),
        &device_id,
    )
    .map_err(|_| internal("irn_cancel_audit"))?;
    let dto = PortalCancellationDto {
        id,
        invoice_id: input.invoice_id,
        irn,
        cancelled_at: input.cancelled_at,
        reason_code: input.reason_code,
        remarks: input.remarks,
        reference: input.reference,
        created_at: now,
    };
    tx.commit().map_err(|_| internal("irn_cancel_commit"))?;
    Ok(dto)
}

#[cfg(test)]
mod tests {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use billing_core::gstin::compute_gstin_checksum;
    use rusqlite::types::Value as SqlValue;
    use serde_json::{Value as JsonValue, json};
    use tempfile::TempDir;

    use super::{
        EinvoiceRegistrationDto, ImportEinvoiceResponseInput, ListPendingIrnInput,
        RecordPortalCancellationInput, import_response, list_pending, record_portal_cancellation,
    };
    use crate::{
        db::Database,
        services::{
            AppError,
            catalog::{ItemInput, create_item, search_hsn_sac},
            gst_preview::PreviewDiscount,
            parties::{PartyInput, create_party},
            sales::{
                SalesInvoiceDto, SalesInvoiceInput, SalesInvoiceLineInput, cancel_sales_invoice,
                create_sales_draft, issue_sales_invoice,
            },
            setup::{CompleteSetupInput, complete_setup},
        },
    };

    fn valid_gstin(state: &str, pan: &str) -> String {
        let prefix = format!("{state}{pan}1Z");
        let checksum = compute_gstin_checksum(&prefix).unwrap();
        format!("{prefix}{checksum}")
    }

    struct Seed {
        db: Database,
        _dir: TempDir,
        business_id: String,
        fy_id: String,
        party_id: String,
        item_id: String,
        supplier_gstin: String,
        buyer_gstin: String,
    }

    impl Seed {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let db = crate::db::open(&dir.path().join("billing.sqlite")).unwrap();
            let supplier_gstin = valid_gstin("27", "AAPFU0939F");
            let buyer_gstin = valid_gstin("27", "BBPFU0939F");

            let setup = complete_setup(
                &db,
                CompleteSetupInput {
                    legal_name: "Tectune Enterprises".into(),
                    trade_name: None,
                    registration_type: "regular".into(),
                    gstin: Some(supplier_gstin.clone()),
                    pan: Some("AAPFU0939F".into()),
                    address_line1: Some("MIDC".into()),
                    address_line2: None,
                    city: Some("Pune".into()),
                    state_code: "27".into(),
                    pincode: Some("411001".into()),
                    phone: None,
                    email: None,
                    bank_name: None,
                    bank_account_no: None,
                    bank_ifsc: None,
                    bank_branch: None,
                    bank_upi_id: None,
                    invoice_terms: None,
                    invoice_footer: None,
                    fy_label: "2026-27".into(),
                    fy_start_date: "2026-04-01".into(),
                    fy_end_date: "2027-03-31".into(),
                    sales_invoice_prefix: "INV".into(),
                    credit_note_prefix: "CN".into(),
                    debit_note_prefix: "DN".into(),
                    quotation_prefix: "QT".into(),
                    purchase_invoice_prefix: "PINV".into(),
                    receipt_prefix: "RCPT".into(),
                    payment_prefix: "PAY".into(),
                },
            )
            .unwrap();

            let party_id = create_party(
                &db,
                PartyInput {
                    is_prospect: None,
                    name: "Buyer Corp".into(),
                    party_type: "customer".into(),
                    gstin: Some(buyer_gstin.clone()),
                    pan: None,
                    billing_address_line1: Some("10 FC Road".into()),
                    billing_address_line2: None,
                    billing_city: Some("Pune".into()),
                    billing_state_code: Some("27".into()),
                    billing_pincode: Some("411004".into()),
                    shipping_address_line1: None,
                    shipping_address_line2: None,
                    shipping_city: None,
                    shipping_state_code: None,
                    shipping_pincode: None,
                    phone: None,
                    email: None,
                    credit_days: 30,
                    credit_limit: "0.00".into(),
                    opening_balance: "0.00".into(),
                    opening_balance_type: "dr".into(),
                    price_list_id: None,
                    msme_type: None,
                    udyam_number: None,
                },
            )
            .unwrap()
            .party
            .id;

            let hsn_id = search_hsn_sac(&db, Some("8471".into()), None).unwrap()[0]
                .id
                .clone();
            let item_id = create_item(
                &db,
                ItemInput {
                    name: "Router X".into(),
                    sku: Some("RTR-X".into()),
                    hsn_sac_id: Some(hsn_id),
                    unit_code: "NOS".into(),
                    tax_rate_id: Some("tr-18".into()),
                    sale_price: "100.00".into(),
                    purchase_price: "70.00".into(),
                    is_service: false,
                    track_stock: true,
                    reorder_level: 0,
                    tax_inclusive: false,
                    category: None,
                    brand: None,
                    mrp: None,
                    mrp_inclusive: None,
                    alternate_units: None,
                    barcodes: None,
                    parent_item_id: None,
                    variant_attributes: None,
                },
            )
            .unwrap()
            .id;

            Self {
                db,
                _dir: dir,
                business_id: setup.business_id.unwrap(),
                fy_id: setup.financial_year_id.unwrap(),
                party_id,
                item_id,
                supplier_gstin,
                buyer_gstin,
            }
        }

        fn input(&self, doc_date: &str) -> SalesInvoiceInput {
            SalesInvoiceInput {
                doc_type: "sales_invoice".into(),
                linked_invoice_id: None,
                note_reason: None,
                series_id: None,
                doc_date: doc_date.into(),
                due_date: None,
                financial_year_id: self.fy_id.clone(),
                warehouse_id: None,
                party_id: self.party_id.clone(),
                buyer_type: Some("registered".into()),
                supply_type: None,
                place_of_supply_reason: None,
                customer_po_no: None,
                customer_po_date: None,
                challan_ref: None,
                payment_mode: None,
                declaration_text: None,
                jurisdiction_text: None,
                cheque_note: None,
                received_now: None,
                transport: None,
                place_of_supply_state_code: Some("27".into()),
                is_reverse_charge: false,
                round_off_enabled: false,
                notes: None,
                idempotency_key: None,
                client_expected_grand_total: None,
                salesman_id: None,
                cost_centre_id: None,
                lines: vec![SalesInvoiceLineInput {
                    is_optional: None,
                    packages: None,
                    gross_weight: None,
                    net_weight: None,
                    batch_no: None,
                    serial_no: None,
                    expiry_date: None,
                    condition_note: None,
                    item_id: self.item_id.clone(),
                    quantity: "1".into(),
                    unit_code: None,
                    unit_price: Some("100.00".into()),
                    discount: PreviewDiscount::None,
                    tax_inclusive: Some(false),
                    treatment: Some("taxable".into()),
                    scheme_discount_steps: None,
                }],
            }
        }

        fn issue(&self, doc_date: &str) -> SalesInvoiceDto {
            let draft = create_sales_draft(&self.db, self.input(doc_date)).unwrap();
            issue_sales_invoice(&self.db, draft.id).unwrap()
        }
    }

    fn segment(value: &JsonValue) -> String {
        URL_SAFE_NO_PAD.encode(serde_json::to_vec(value).unwrap())
    }

    fn signed_invoice(invoice: &JsonValue) -> String {
        let header = json!({"alg": "RS256", "kid": "test-kid"});
        let payload = json!({"data": invoice.to_string()});
        format!("{}.{}.signature", segment(&header), segment(&payload))
    }

    fn invoice_payload(seller: &str, buyer: &str, number: &str, date: &str) -> JsonValue {
        json!({
            "SellerDtls": {"Gstin": seller},
            "BuyerDtls": {"Gstin": buyer},
            "DocDtls": {"Typ": "INV", "No": number, "Dt": date},
        })
    }

    fn response_json(irn: &str, invoice: &JsonValue) -> String {
        let signed = signed_invoice(invoice);
        json!({
            "Irn": irn,
            "AckNo": "112233445566",
            "AckDt": "2026-06-15T10:00:00+05:30",
            "SignedInvoice": signed,
            "SignedQRCode": signed,
            "Status": "ACT",
        })
        .to_string()
    }

    fn hex_irn(byte: u8) -> String {
        format!("{byte:02x}").repeat(32)
    }

    fn import(
        seed: &Seed,
        invoice: &SalesInvoiceDto,
        response_json: String,
    ) -> Result<EinvoiceRegistrationDto, AppError> {
        import_response(
            &seed.db,
            ImportEinvoiceResponseInput {
                invoice_id: invoice.id.clone(),
                business_id: seed.business_id.clone(),
                financial_year_id: seed.fy_id.clone(),
                response_json,
            },
        )
    }

    fn canonical_response(seed: &Seed, invoice: &SalesInvoiceDto, irn: &str) -> String {
        response_json(
            irn,
            &invoice_payload(
                &seed.supplier_gstin,
                &seed.buyer_gstin,
                invoice.doc_number.as_deref().unwrap(),
                "15/06/2026",
            ),
        )
    }

    fn invoice_snapshot(db: &Database, invoice_id: &str) -> Vec<SqlValue> {
        let conn = db.0.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT * FROM sales_invoices WHERE id = ?1")
            .unwrap();
        let columns = stmt.column_count();
        stmt.query_row([invoice_id], |row| {
            (0..columns)
                .map(|index| row.get::<_, SqlValue>(index))
                .collect()
        })
        .unwrap()
    }

    #[test]
    fn import_rejects_wrong_supplier_gstin() {
        let seed = Seed::new();
        let invoice = seed.issue("2026-06-15");
        let wrong_seller = valid_gstin("29", "AAPFU0939F");
        let response = response_json(
            &hex_irn(0x10),
            &invoice_payload(
                &wrong_seller,
                &seed.buyer_gstin,
                invoice.doc_number.as_deref().unwrap(),
                "15/06/2026",
            ),
        );
        let error = import(&seed, &invoice, response).unwrap_err();
        assert_eq!(error.code, "EINVOICE_RESPONSE_MISMATCH");
        assert!(
            error
                .fields
                .as_ref()
                .is_some_and(|fields| fields.contains_key("supplier_gstin")),
            "expected a supplier_gstin field error: {error:?}"
        );
    }

    #[test]
    fn import_rejects_wrong_document_number() {
        let seed = Seed::new();
        let invoice = seed.issue("2026-06-15");
        let response = response_json(
            &hex_irn(0x11),
            &invoice_payload(
                &seed.supplier_gstin,
                &seed.buyer_gstin,
                "INV-9999",
                "15/06/2026",
            ),
        );
        let error = import(&seed, &invoice, response).unwrap_err();
        assert_eq!(error.code, "EINVOICE_RESPONSE_MISMATCH");
        assert!(
            error
                .fields
                .as_ref()
                .is_some_and(|fields| fields.contains_key("doc_number")),
            "expected a doc_number field error: {error:?}"
        );
    }

    #[test]
    fn import_rejects_irn_reused_by_another_invoice() {
        let seed = Seed::new();
        let first = seed.issue("2026-06-15");
        let second = seed.issue("2026-06-15");
        assert_ne!(first.doc_number, second.doc_number);

        let irn = hex_irn(0x12);
        import(&seed, &first, canonical_response(&seed, &first, &irn)).unwrap();

        let error = import(&seed, &second, canonical_response(&seed, &second, &irn)).unwrap_err();
        assert_eq!(error.code, "CONFLICT");
    }

    #[test]
    fn import_is_idempotent_and_never_edits_the_invoice() {
        let seed = Seed::new();
        let invoice = seed.issue("2026-06-15");
        let response = canonical_response(&seed, &invoice, &hex_irn(0x13));

        let before = invoice_snapshot(&seed.db, &invoice.id);
        let first = import(&seed, &invoice, response.clone()).unwrap();
        assert_eq!(first.invoice_id, invoice.id);
        assert_eq!(invoice_snapshot(&seed.db, &invoice.id), before);

        let second = import(&seed, &invoice, response).unwrap();
        assert_eq!(second.id, first.id);
        assert_eq!(second.irn, first.irn);
        assert_eq!(second.ack_no, first.ack_no);
        assert_eq!(invoice_snapshot(&seed.db, &invoice.id), before);

        let conn = seed.db.0.lock().unwrap();
        let registrations: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM einvoice_registrations WHERE invoice_id = ?1",
                [&invoice.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(registrations, 1);
    }

    #[test]
    fn pending_irn_days_left_at_29_30_and_31() {
        let seed = Seed::new();
        let invoice = seed.issue("2026-06-15");
        {
            let conn = seed.db.0.lock().unwrap();
            conn.execute(
                "UPDATE business_profile
                 SET einvoice_applicable = 1, turnover_10cr_or_more = 1
                 WHERE id = ?1",
                [&seed.business_id],
            )
            .unwrap();
        }

        let pending = |as_of: &str| {
            list_pending(
                &seed.db,
                ListPendingIrnInput {
                    business_id: seed.business_id.clone(),
                    financial_year_id: Some(seed.fy_id.clone()),
                    as_of_date: Some(as_of.into()),
                },
            )
            .unwrap()
        };

        for (as_of, expected_days_left) in
            [("2026-07-14", 1_i32), ("2026-07-15", 0), ("2026-07-16", -1)]
        {
            let rows = pending(as_of);
            let row = rows
                .iter()
                .find(|row| row.id == invoice.id)
                .unwrap_or_else(|| panic!("invoice missing from pending list on {as_of}"));
            assert!(row.deadline_applies, "deadline must apply on {as_of}");
            assert_eq!(
                row.days_left,
                Some(expected_days_left),
                "days left on {as_of}"
            );
            assert_eq!(row.reportable_until.as_deref(), Some("2026-07-15"));
        }

        {
            let conn = seed.db.0.lock().unwrap();
            conn.execute(
                "UPDATE business_profile SET turnover_10cr_or_more = 0 WHERE id = ?1",
                [&seed.business_id],
            )
            .unwrap();
        }
        let rows = pending("2026-07-16");
        let row = rows.iter().find(|row| row.id == invoice.id).unwrap();
        assert!(!row.deadline_applies);
        assert_eq!(row.days_left, None);
        assert_eq!(row.reportable_until, None);
    }

    fn local_mutation_audits(db: &Database) -> i64 {
        let conn = db.0.lock().unwrap();
        conn.query_row(
            "SELECT COUNT(*) FROM audit_log
             WHERE entity IN ('sales_invoices', 'einvoice_registrations')
               AND action IN ('update', 'delete')",
            [],
            |r| r.get(0),
        )
        .unwrap()
    }

    #[test]
    fn portal_cancellation_requires_24_hours_and_audits_separately() {
        let seed = Seed::new();
        let invoice = seed.issue("2026-06-15");
        import(
            &seed,
            &invoice,
            canonical_response(&seed, &invoice, &hex_irn(0x14)),
        )
        .unwrap();

        let mutations_before = local_mutation_audits(&seed.db);
        let accepted = record_portal_cancellation(
            &seed.db,
            RecordPortalCancellationInput {
                invoice_id: invoice.id.clone(),
                cancelled_at: "2026-06-16T09:59:00+05:30".into(),
                reason_code: "3".into(),
                remarks: Some("Order cancelled on the portal".into()),
                reference: Some("CNL-1".into()),
            },
        )
        .unwrap();
        assert_eq!(accepted.invoice_id, invoice.id);
        assert_eq!(
            local_mutation_audits(&seed.db),
            mutations_before,
            "recording a portal cancellation must not rewrite the invoice or registration"
        );

        let rejected = record_portal_cancellation(
            &seed.db,
            RecordPortalCancellationInput {
                invoice_id: invoice.id.clone(),
                cancelled_at: "2026-06-16T10:00:00+05:30".into(),
                reason_code: "3".into(),
                remarks: None,
                reference: None,
            },
        )
        .unwrap_err();
        assert_eq!(rejected.code, "VALIDATION_ERROR");

        let portal_events: i64 = {
            let conn = seed.db.0.lock().unwrap();
            conn.query_row(
                "SELECT COUNT(*) FROM audit_log
                 WHERE entity = 'einvoice_portal_cancellations' AND action = 'create'",
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(portal_events, 1);

        cancel_sales_invoice(&seed.db, invoice.id.clone(), "Customer request".into()).unwrap();

        let conn = seed.db.0.lock().unwrap();
        let local_event: (String, String) = conn
            .query_row(
                "SELECT entity, action FROM audit_log
                 WHERE entity = 'sales_invoices' AND action = 'update'
                   AND json_extract(after_json, '$.status') = 'cancelled'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let portal_event: (String, String) = conn
            .query_row(
                "SELECT entity, action FROM audit_log
                 WHERE entity = 'einvoice_portal_cancellations'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(local_event, ("sales_invoices".into(), "update".into()));
        assert_eq!(
            portal_event,
            ("einvoice_portal_cancellations".into(), "create".into())
        );
        assert_ne!(
            local_event, portal_event,
            "local and portal cancellations must be separate audit events"
        );
    }
}
