// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B13: GSTR-1 pre-filing checks, prepared working sections with document
//! drill-down, GSTR-3B summary (ITC from B12a where imported) and a
//! books-versus-return difference report.
//!
//! Everything here is read-only. No official GSTR-1 export format has been
//! verified, so the export entry point refuses to generate a file and reports
//! the blocked status instead of guessing a government schema.

use crate::{
    db::Database,
    services::{AppError, item_rates::resolve_item_tax},
};
use billing_core::{gstin::validate_gstin, money_string};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use specta::Type;

pub const GSTR1_EXPORT_STATUS: &str = "unverified";

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(field.to_owned(), message.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: "Some fields need attention.".into(),
        fields: Some(fields),
    }
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct GstfilingInput {
    pub business_id: String,
    pub financial_year_id: String,
    /// `YYYY-MM`
    pub period: String,
}

fn parse_period(period: &str) -> Result<(String, String), AppError> {
    let v = period.trim();
    let parts: Vec<&str> = v.split('-').collect();
    if parts.len() != 2 || parts[0].len() != 4 || parts[1].len() != 2 {
        return Err(field_err("period", "Enter the return period as YYYY-MM."));
    }
    let year: i32 = parts[0]
        .parse()
        .map_err(|_| field_err("period", "Enter the return period as YYYY-MM."))?;
    let month: u32 = parts[1]
        .parse()
        .map_err(|_| field_err("period", "Enter the return period as YYYY-MM."))?;
    let start = chrono::NaiveDate::from_ymd_opt(year, month, 1)
        .ok_or_else(|| field_err("period", "Enter the return period as YYYY-MM."))?;
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let next = chrono::NaiveDate::from_ymd_opt(ny, nm, 1)
        .ok_or_else(|| field_err("period", "Enter the return period as YYYY-MM."))?;
    let end = next - chrono::Duration::days(1);
    Ok((start.to_string(), end.to_string()))
}

fn check_scope(
    conn: &Connection,
    input: &GstfilingInput,
) -> Result<(String, String, String, String), AppError> {
    let (from, to) = parse_period(&input.period)?;
    let fy: Option<String> = conn
        .query_row(
            "SELECT id FROM financial_years WHERE id = ?1",
            [&input.financial_year_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("gst_prep_fy"))?;
    if fy.is_none() {
        return Err(field_err(
            "financial_year_id",
            "Choose an existing financial year.",
        ));
    }
    let biz: Option<(String, String, String, String, i64, i64)> = conn
        .query_row(
            "SELECT id, COALESCE(gstin, ''), COALESCE(state_code, ''), COALESCE(registration_type, ''),
                    COALESCE(einvoice_applicable, 0), COALESCE(turnover_10cr_or_more, 0)
             FROM business_profile WHERE id = ?1 AND is_active = 1",
            [&input.business_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("gst_prep_biz"))?;
    let Some((id, gstin, state, reg, einv, turnover)) = biz else {
        return Err(field_err("business_id", "Select an active business."));
    };
    Ok((
        id,
        from,
        to,
        format!("{gstin}|{state}|{reg}|{einv}|{turnover}"),
    ))
}

fn business_info(raw: &str) -> (String, String, String, bool, bool) {
    let parts: Vec<&str> = raw.split('|').collect();
    (
        parts.first().copied().unwrap_or("").to_owned(),
        parts.get(1).copied().unwrap_or("").to_owned(),
        parts.get(2).copied().unwrap_or("").to_owned(),
        parts.get(3).copied().unwrap_or("0") == "1",
        parts.get(4).copied().unwrap_or("0") == "1",
    )
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PreflightDocumentDto {
    pub document_id: String,
    pub doc_type: String,
    pub doc_number: Option<String>,
    pub doc_date: String,
    pub party_name: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PreflightCheckDto {
    /// `missing_or_invalid_gstin` | `missing_or_invalid_hsn` | `rate_mismatch` |
    /// `numbering_gap` | `cancelled_document` | `pending_irn`
    pub code: String,
    /// `error` blocks GSTR-1 export; `warning` is for review.
    pub severity: String,
    pub message: String,
    pub count: u32,
    pub documents: Vec<PreflightDocumentDto>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Gstr1PreflightDto {
    pub period: String,
    pub blocking_error_count: u32,
    pub warning_count: u32,
    pub checks: Vec<PreflightCheckDto>,
}

struct DocRow {
    id: String,
    doc_type: String,
    doc_number: Option<String>,
    doc_date: String,
    party_name: String,
    gstin: String,
    buyer_type: String,
    supplier_registration_type: String,
    supplier_gstin: String,
    supplier_state: String,
    pos: String,
    document_kind: String,
    taxable: i64,
    cgst: i64,
    sgst: i64,
    igst: i64,
    cess: i64,
    grand_total: i64,
}

fn load_docs(
    conn: &Connection,
    business_id: &str,
    fy: &str,
    from: &str,
    to: &str,
) -> Result<Vec<DocRow>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, doc_type, doc_number, doc_date, party_name_snapshot,
                    COALESCE(party_gstin_snapshot, ''), buyer_type, supplier_registration_type,
                    COALESCE(supplier_gstin, ''), supplier_state_code, place_of_supply_state_code,
                    document_kind, total_taxable_paise, total_cgst_paise,
                    total_sgst_paise, total_igst_paise, total_cess_paise, grand_total_paise
             FROM sales_invoices
             WHERE business_id = ?1 AND financial_year_id = ?2 AND status = 'issued'
               AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
               AND doc_date BETWEEN ?3 AND ?4
             ORDER BY doc_date, COALESCE(doc_number, ''), id",
        )
        .map_err(|_| AppError::internal("gstr1_docs_prepare"))?;
    let rows = stmt
        .query_map(params![business_id, fy, from, to], |r| {
            Ok(DocRow {
                id: r.get(0)?,
                doc_type: r.get(1)?,
                doc_number: r.get(2)?,
                doc_date: r.get(3)?,
                party_name: r.get(4)?,
                gstin: r.get(5)?,
                buyer_type: r.get(6)?,
                supplier_registration_type: r.get(7)?,
                supplier_gstin: r.get(8)?,
                supplier_state: r.get(9)?,
                pos: r.get(10)?,
                document_kind: r.get(11)?,
                taxable: r.get(12)?,
                cgst: r.get(13)?,
                sgst: r.get(14)?,
                igst: r.get(15)?,
                cess: r.get(16)?,
                grand_total: r.get(17)?,
            })
        })
        .map_err(|_| AppError::internal("gstr1_docs_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("gstr1_docs_collect"))?;
    Ok(rows)
}

struct LineRow {
    invoice_id: String,
    hsn: String,
    gst_rate_bps: i64,
    treatment: String,
    item_id: String,
}

pub fn get_gstr1_preflight(
    db: &Database,
    input: GstfilingInput,
) -> Result<Gstr1PreflightDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (business_id, from, to, info) = check_scope(&conn, &input)?;
    let (biz_gstin, _, _, einvoice_applicable, _) = business_info(&info);
    let docs = load_docs(&conn, &business_id, &input.financial_year_id, &from, &to)?;
    let min_digits: usize = conn
        .query_row(
            "SELECT hsn_min_digits FROM business_profile WHERE id = ?1",
            [&business_id],
            |r| r.get::<_, i64>(0),
        )
        .optional()
        .map_err(|_| AppError::internal("gstr1_hsn_digits"))?
        .unwrap_or(4)
        .clamp(4, 8) as usize;

    let mut checks: Vec<PreflightCheckDto> = Vec::new();
    let mk_check =
        |code: &str, severity: &str, message: String, documents: Vec<PreflightDocumentDto>| {
            let count = u32::try_from(documents.len()).unwrap_or(0);
            PreflightCheckDto {
                code: code.to_owned(),
                severity: severity.to_owned(),
                message,
                count,
                documents,
            }
        };
    let doc_ref = |d: &DocRow, detail: String| PreflightDocumentDto {
        document_id: d.id.clone(),
        doc_type: d.doc_type.clone(),
        doc_number: d.doc_number.clone(),
        doc_date: d.doc_date.clone(),
        party_name: d.party_name.clone(),
        detail,
    };

    // 1. GSTIN checks: registered/SEZ/export buyers must have a valid GSTIN;
    // a registered supplier must have a valid supplier GSTIN.
    let mut bad_gstin: Vec<PreflightDocumentDto> = Vec::new();
    for d in &docs {
        if matches!(
            d.buyer_type.as_str(),
            "registered" | "sez_with_payment" | "sez_without_payment"
        ) && validate_gstin(d.gstin.trim()).is_err()
        {
            bad_gstin.push(doc_ref(
                d,
                if d.gstin.trim().is_empty() {
                    "Buyer GSTIN is missing.".into()
                } else {
                    format!("Buyer GSTIN '{}' is not a valid GSTIN.", d.gstin)
                },
            ));
        } else if d.supplier_registration_type == "regular"
            && validate_gstin(d.supplier_gstin.trim()).is_err()
        {
            bad_gstin.push(doc_ref(
                d,
                format!(
                    "Supplier GSTIN '{}' is not a valid GSTIN.",
                    d.supplier_gstin
                ),
            ));
        } else if d.supplier_registration_type == "regular"
            && !biz_gstin.is_empty()
            && !biz_gstin.eq_ignore_ascii_case(d.supplier_gstin.trim())
        {
            bad_gstin.push(doc_ref(
                d,
                "Supplier GSTIN differs from the active business GSTIN.".into(),
            ));
        }
    }
    checks.push(mk_check(
        "missing_or_invalid_gstin",
        "error",
        "Missing or invalid GSTIN on registered documents.".into(),
        bad_gstin,
    ));

    // 2. HSN checks and 3. rate vs effective HSN rate.
    let mut stmt = conn
        .prepare(
            "SELECT l.invoice_id, l.hsn_sac_snapshot, l.gst_rate_bps, l.treatment, l.item_id
             FROM sales_invoice_lines l
             JOIN sales_invoices i ON i.id = l.invoice_id
             WHERE i.business_id = ?1 AND i.financial_year_id = ?2 AND i.status = 'issued'
               AND i.doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
               AND i.doc_date BETWEEN ?3 AND ?4 AND l.is_optional = 0
             ORDER BY i.doc_date, l.line_no",
        )
        .map_err(|_| AppError::internal("gstr1_lines_prepare"))?;
    let lines: Vec<LineRow> = stmt
        .query_map(
            params![business_id, &input.financial_year_id, &from, &to],
            |r| {
                Ok(LineRow {
                    invoice_id: r.get(0)?,
                    hsn: r.get(1)?,
                    gst_rate_bps: r.get(2)?,
                    treatment: r.get(3)?,
                    item_id: r.get(4)?,
                })
            },
        )
        .map_err(|_| AppError::internal("gstr1_lines_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("gstr1_lines_collect"))?;
    let doc_by_id: std::collections::HashMap<&str, &DocRow> =
        docs.iter().map(|d| (d.id.as_str(), d)).collect();
    let mut bad_hsn: Vec<PreflightDocumentDto> = Vec::new();
    let mut rate_mismatch: Vec<PreflightDocumentDto> = Vec::new();
    let mut seen_hsn: std::collections::HashSet<(String, String)> =
        std::collections::HashSet::new();
    let mut seen_rate: std::collections::HashSet<(String, i64)> = std::collections::HashSet::new();
    for line in &lines {
        let hsn = line.hsn.trim();
        let bad_hsn_value = hsn.is_empty()
            || hsn.len() < min_digits
            || hsn.len() > 8
            || !hsn.bytes().all(|b| b.is_ascii_digit());
        if bad_hsn_value
            && let Some(d) = doc_by_id.get(line.invoice_id.as_str())
            && seen_hsn.insert((d.id.clone(), hsn.to_owned()))
        {
            bad_hsn.push(doc_ref(
                d,
                if hsn.is_empty() {
                    "HSN/SAC is missing on a line.".into()
                } else {
                    format!("HSN/SAC '{hsn}' must be {min_digits} to 8 digits.")
                },
            ));
        }
        if line.treatment == "taxable"
            && let Some(d) = doc_by_id.get(line.invoice_id.as_str())
        {
            let item_tax_rate: Option<String> = conn
                .query_row(
                    "SELECT i.tax_rate_id FROM items i WHERE i.id = ?1",
                    [&line.item_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|_| AppError::internal("gstr1_item_rate"))?
                .flatten();
            let hsn_id: Option<String> = conn
                .query_row(
                    "SELECT id FROM hsn_sac_master WHERE code = ?1",
                    [hsn],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|_| AppError::internal("gstr1_hsn_id"))?;
            if let Ok((_, expected_rate, _)) = resolve_item_tax(
                &conn,
                hsn_id.as_deref(),
                item_tax_rate.as_deref(),
                &d.doc_date,
            ) && expected_rate != line.gst_rate_bps
                && seen_rate.insert((d.id.clone(), line.gst_rate_bps))
            {
                rate_mismatch.push(doc_ref(
                    d,
                    format!(
                        "Billed GST rate {} bps differs from the effective HSN rate {} bps on {}.",
                        line.gst_rate_bps, expected_rate, d.doc_date
                    ),
                ));
            }
        }
    }
    checks.push(mk_check(
        "missing_or_invalid_hsn",
        "error",
        "Missing or invalid HSN/SAC on document lines.".into(),
        bad_hsn,
    ));
    checks.push(mk_check(
        "rate_mismatch",
        "warning",
        "Billed GST rate differs from the effective HSN rate on the document date.".into(),
        rate_mismatch,
    ));

    // 4. Numbering gaps per series: expected prefix-0001..next_number-1 must
    // all be present among non-draft documents (issued or cancelled).
    let mut gap_docs: Vec<PreflightDocumentDto> = Vec::new();
    for doc_type in ["sales_invoice", "credit_note", "debit_note"] {
        let series: Option<(String, String, i64)> = conn
            .query_row(
                "SELECT id, prefix, next_number FROM document_series
                 WHERE financial_year_id = ?1 AND doc_type = ?2 LIMIT 1",
                params![input.financial_year_id, doc_type],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("gstr1_series"))?;
        let Some((_, prefix, next_number)) = series else {
            continue;
        };
        let mut stmt = conn
            .prepare(
                "SELECT doc_number FROM sales_invoices
                 WHERE financial_year_id = ?1 AND doc_type = ?2 AND status != 'draft'
                   AND doc_number IS NOT NULL",
            )
            .map_err(|_| AppError::internal("gstr1_series_numbers"))?;
        let used: std::collections::HashSet<String> = stmt
            .query_map(params![input.financial_year_id, doc_type], |r| {
                r.get::<_, String>(0)
            })
            .map_err(|_| AppError::internal("gstr1_series_numbers"))?
            .collect::<Result<_, _>>()
            .map_err(|_| AppError::internal("gstr1_series_numbers"))?;
        for n in 1..next_number.max(1) {
            let expected = format!("{prefix}-{n:04}");
            if !used.contains(&expected) {
                gap_docs.push(PreflightDocumentDto {
                    document_id: format!("gap:{doc_type}:{expected}"),
                    doc_type: doc_type.to_owned(),
                    doc_number: Some(expected.clone()),
                    doc_date: String::new(),
                    party_name: String::new(),
                    detail: format!("Number {expected} is missing from the {doc_type} series."),
                });
            }
        }
    }
    checks.push(mk_check(
        "numbering_gap",
        "warning",
        "Document numbers missing from a series in this financial year.".into(),
        gap_docs,
    ));

    // 5. Cancelled documents in the period (Table 13 review).
    let mut cancelled: Vec<PreflightDocumentDto> = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT id, doc_type, doc_number, doc_date, party_name_snapshot,
                        COALESCE(cancel_reason, '')
                 FROM sales_invoices
                 WHERE business_id = ?1 AND financial_year_id = ?2 AND status = 'cancelled'
                   AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
                   AND doc_date BETWEEN ?3 AND ?4
                 ORDER BY doc_date, doc_number",
            )
            .map_err(|_| AppError::internal("gstr1_cancelled_prepare"))?;
        let rows = stmt
            .query_map(
                params![business_id, &input.financial_year_id, &from, &to],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                    ))
                },
            )
            .map_err(|_| AppError::internal("gstr1_cancelled_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("gstr1_cancelled_collect"))?;
        for (id, doc_type, doc_number, doc_date, party_name, reason) in rows {
            cancelled.push(PreflightDocumentDto {
                document_id: id,
                doc_type,
                doc_number,
                doc_date,
                party_name,
                detail: format!(
                    "Cancelled: {}",
                    if reason.is_empty() {
                        "no reason recorded"
                    } else {
                        &reason
                    }
                ),
            });
        }
    }
    checks.push(mk_check(
        "cancelled_document",
        "warning",
        "Cancelled documents in the period; review for GSTR-1 Table 13 amendment reporting.".into(),
        cancelled,
    ));

    // 6. Pending IRN when e-invoicing applies to this business.
    let mut pending_irn: Vec<PreflightDocumentDto> = Vec::new();
    if einvoice_applicable {
        for d in &docs {
            let eligible = d.document_kind == "tax_invoice"
                && d.supplier_registration_type == "regular"
                && d.buyer_type == "registered";
            if !eligible {
                continue;
            }
            let has: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM einvoice_registrations WHERE invoice_id = ?1)",
                    [&d.id],
                    |r| r.get(0),
                )
                .map_err(|_| AppError::internal("gstr1_irn_check"))?;
            if !has {
                pending_irn.push(doc_ref(
                    d,
                    "No IRN registration imported for this document.".into(),
                ));
            }
        }
    }
    checks.push(mk_check(
        "pending_irn",
        "warning",
        "E-invoice eligible documents with no imported IRN registration.".into(),
        pending_irn,
    ));

    let blocking_error_count: u32 = checks
        .iter()
        .filter(|c| c.severity == "error")
        .map(|c| c.count)
        .sum();
    let warning_count: u32 = checks
        .iter()
        .filter(|c| c.severity == "warning")
        .map(|c| c.count)
        .sum();
    Ok(Gstr1PreflightDto {
        period: input.period,
        blocking_error_count,
        warning_count,
        checks,
    })
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Gstr1ExportStatusDto {
    pub export_available: bool,
    pub official_format_status: String,
    pub blocking_error_count: u32,
    pub message: String,
}

pub fn get_gstr1_export_status(
    db: &Database,
    input: GstfilingInput,
) -> Result<Gstr1ExportStatusDto, AppError> {
    let preflight = get_gstr1_preflight(db, input)?;
    let message = if preflight.blocking_error_count > 0 {
        "GSTR-1 export is blocked: resolve the blocking pre-filing errors first. No official GSTR-1 file format has been verified, so no export file is generated.".to_owned()
    } else {
        "No verified official GSTR-1 export format (offline tool or JSON schema) is available. No export file is generated; use the working sections and the existing CSV export for review.".to_owned()
    };
    Ok(Gstr1ExportStatusDto {
        export_available: false,
        official_format_status: GSTR1_EXPORT_STATUS.to_owned(),
        blocking_error_count: preflight.blocking_error_count,
        message,
    })
}

/// Refuses to generate an official GSTR-1 file. Blocking pre-filing errors are
/// reported first; otherwise the unverified-format status is returned. Nothing
/// is written to disk.
pub fn request_gstr1_export(db: &Database, input: GstfilingInput) -> Result<(), AppError> {
    let preflight = get_gstr1_preflight(db, input)?;
    if preflight.blocking_error_count > 0 {
        return Err(AppError {
            code: "GSTR1_PREFLIGHT_BLOCKED".into(),
            message: format!(
                "GSTR-1 export is refused while {} blocking pre-filing error(s) exist.",
                preflight.blocking_error_count
            ),
            fields: None,
        });
    }
    Err(AppError {
        code: "GST_FORMAT_UNVERIFIED".into(),
        message: "No verified official GSTR-1 export format is available; no file was generated."
            .into(),
        fields: None,
    })
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct DocumentRefDto {
    pub document_id: String,
    pub doc_type: String,
    pub doc_number: Option<String>,
    pub doc_date: String,
    pub party_name: String,
    pub gstin: String,
    pub taxable_value: String,
    pub cgst: String,
    pub sgst: String,
    pub igst: String,
    pub cess: String,
    pub total: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Gstr1SectionDto {
    /// `b2b`, `b2cl`, `b2cs`, `cdnr`, `cdnur`, `excluded`
    pub section: String,
    pub label: String,
    pub document_count: u32,
    pub taxable_value: String,
    pub cgst: String,
    pub sgst: String,
    pub igst: String,
    pub cess: String,
    pub total: String,
    pub documents: Vec<DocumentRefDto>,
}

fn ref_from_doc(d: &DocRow, detail: &str, sign: i64) -> DocumentRefDto {
    DocumentRefDto {
        document_id: d.id.clone(),
        doc_type: d.doc_type.clone(),
        doc_number: d.doc_number.clone(),
        doc_date: d.doc_date.clone(),
        party_name: d.party_name.clone(),
        gstin: d.gstin.clone(),
        taxable_value: money_string(sign * d.taxable),
        cgst: money_string(sign * d.cgst),
        sgst: money_string(sign * d.sgst),
        igst: money_string(sign * d.igst),
        cess: money_string(sign * d.cess),
        total: money_string(sign * d.grand_total),
        detail: detail.to_owned(),
    }
}

fn b2cl_cutoff(doc_date: &str) -> i64 {
    // ₹2,50,000 before August 2024, ₹1,00,000 from August 2024 (tax-inclusive,
    // strictly greater than). Matches the existing B2CL worksheet rule.
    if doc_date >= "2024-08-01" {
        10_000_000
    } else {
        25_000_000
    }
}

fn classify_doc(d: &DocRow) -> &'static str {
    if d.supplier_registration_type != "regular" {
        return "excluded";
    }
    let registered = matches!(
        d.buyer_type.as_str(),
        "registered" | "sez_with_payment" | "sez_without_payment"
    );
    match d.doc_type.as_str() {
        "sales_invoice" => {
            if registered {
                "b2b"
            } else if d.buyer_type == "unregistered"
                && d.supplier_state != d.pos
                && d.grand_total > b2cl_cutoff(&d.doc_date)
            {
                "b2cl"
            } else if matches!(
                d.buyer_type.as_str(),
                "export_with_payment" | "export_without_payment"
            ) {
                "cdnur"
            } else {
                "b2cs"
            }
        }
        "credit_note" | "debit_note" => {
            if registered {
                "cdnr"
            } else {
                "cdnur"
            }
        }
        _ => "excluded",
    }
}

fn sum_docs(docs: &[&DocRow], sign: i64) -> (i64, i64, i64, i64, i64, i64) {
    let mut t = (0i64, 0i64, 0i64, 0i64, 0i64, 0i64);
    for d in docs {
        let s = if d.doc_type == "credit_note" {
            -1
        } else {
            sign
        };
        t.0 += s * d.taxable;
        t.1 += s * d.cgst;
        t.2 += s * d.sgst;
        t.3 += s * d.igst;
        t.4 += s * d.cess;
        t.5 += s * d.grand_total;
    }
    t
}

pub fn get_gstr1_prepared_sections(
    db: &Database,
    input: GstfilingInput,
) -> Result<Vec<Gstr1SectionDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (business_id, from, to, _) = check_scope(&conn, &input)?;
    let docs = load_docs(&conn, &business_id, &input.financial_year_id, &from, &to)?;
    let labels = [
        ("b2b", "B2B invoices (registered / SEZ)"),
        ("b2cl", "B2CL invoices (large inter-state consumer)"),
        ("b2cs", "B2CS invoices (other consumer supplies)"),
        ("cdnr", "CDNR credit/debit notes (registered)"),
        ("cdnur", "CDNUR credit/debit notes (consumer / export)"),
        (
            "excluded",
            "Not included (composition or non-regular supplies)",
        ),
    ];
    let mut out = Vec::new();
    for (section, label) in labels {
        let group: Vec<&DocRow> = docs.iter().filter(|d| classify_doc(d) == section).collect();
        let totals = sum_docs(&group, 1);
        let documents = group
            .iter()
            .map(|d| {
                let detail = match section {
                    "b2cl" => "Inter-state unregistered above the B2CL cutoff",
                    "cdnr" | "cdnur" => "Credit/debit note",
                    "excluded" => "Supplier registration is not regular",
                    _ => "",
                };
                ref_from_doc(d, detail, 1)
            })
            .collect::<Vec<_>>();
        out.push(Gstr1SectionDto {
            section: section.to_owned(),
            label: label.to_owned(),
            document_count: u32::try_from(group.len()).unwrap_or(0),
            taxable_value: money_string(totals.0),
            cgst: money_string(totals.1),
            sgst: money_string(totals.2),
            igst: money_string(totals.3),
            cess: money_string(totals.4),
            total: money_string(totals.5),
            documents,
        });
    }
    Ok(out)
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Gstr3bBucketDto {
    /// `3.1` | `3.2` | `4` | `5`
    pub section: String,
    pub bucket: String,
    pub taxable_value: String,
    pub cgst: String,
    pub sgst: String,
    pub igst: String,
    pub cess: String,
    pub documents: Vec<DocumentRefDto>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BooksReturnDifferenceDto {
    pub line: String,
    pub books: String,
    pub prepared_return: String,
    pub difference: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Gstr3bSummaryDto {
    pub period: String,
    pub gstin: String,
    pub buckets: Vec<Gstr3bBucketDto>,
    pub books_eligible_itc: String,
    pub itc_2b_available: String,
    pub itc_2b_ineligible: String,
    pub itc_source: String,
    pub ims_reject_count: u32,
    pub ims_pending_count: u32,
    pub ims_undecided_count: u32,
    pub differences: Vec<BooksReturnDifferenceDto>,
}

pub fn get_gstr3b_summary(
    db: &Database,
    input: GstfilingInput,
) -> Result<Gstr3bSummaryDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (business_id, from, to, info) = check_scope(&conn, &input)?;
    let (biz_gstin, _, _, _, _) = business_info(&info);
    let docs = load_docs(&conn, &business_id, &input.financial_year_id, &from, &to)?;

    // Outward buckets from issued posting documents (regular supplier, forward
    // charge). Taxable is split by buyer type; nil/exempt/non-GST documents are
    // classified by their header/line treatment via line query below.
    let mut line_stmt = conn
        .prepare(
            "SELECT i.id, i.doc_type, i.doc_number, i.doc_date, i.party_name_snapshot,
                    COALESCE(i.party_gstin_snapshot, ''), i.supplier_registration_type,
                    i.buyer_type, i.is_reverse_charge, i.supplier_state_code,
                    i.place_of_supply_state_code, l.treatment, l.cgst_paise, l.sgst_paise,
                    l.igst_paise, l.cess_paise, l.taxable_value_paise, l.line_total_paise
             FROM sales_invoice_lines l JOIN sales_invoices i ON i.id = l.invoice_id
             WHERE i.business_id = ?1 AND i.financial_year_id = ?2 AND i.status = 'issued'
               AND i.doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
               AND i.doc_date BETWEEN ?3 AND ?4 AND l.is_optional = 0
             ORDER BY i.doc_date, i.doc_number, l.line_no",
        )
        .map_err(|_| AppError::internal("gstr3b_lines_prepare"))?;
    type LineAgg = (
        String,
        String,
        Option<String>,
        String,
        String,
        String,
        String,
        String,
        bool,
        String,
        String,
        String,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    );
    let sales_lines: Vec<LineAgg> = line_stmt
        .query_map(
            params![business_id, &input.financial_year_id, &from, &to],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get::<_, i64>(8)? != 0,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                    r.get(12)?,
                    r.get(13)?,
                    r.get(14)?,
                    r.get(15)?,
                    r.get(16)?,
                    r.get(17)?,
                ))
            },
        )
        .map_err(|_| AppError::internal("gstr3b_lines_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("gstr3b_lines_collect"))?;

    struct BucketAcc {
        section: String,
        bucket: String,
        taxable: i64,
        cgst: i64,
        sgst: i64,
        igst: i64,
        cess: i64,
        docs: Vec<DocumentRefDto>,
        seen: std::collections::HashSet<String>,
    }
    let mut buckets: Vec<BucketAcc> = Vec::new();
    let mut add = |section: &str,
                   bucket: &str,
                   sign: i64,
                   taxable: i64,
                   cgst: i64,
                   sgst: i64,
                   igst: i64,
                   cess: i64,
                   doc: DocumentRefDto| {
        if let Some(acc) = buckets
            .iter_mut()
            .find(|b| b.section == section && b.bucket == bucket)
        {
            acc.taxable += sign * taxable;
            acc.cgst += sign * cgst;
            acc.sgst += sign * sgst;
            acc.igst += sign * igst;
            acc.cess += sign * cess;
            if acc.seen.insert(doc.document_id.clone()) {
                acc.docs.push(doc);
            }
        } else {
            let mut seen = std::collections::HashSet::new();
            seen.insert(doc.document_id.clone());
            buckets.push(BucketAcc {
                section: section.to_owned(),
                bucket: bucket.to_owned(),
                taxable: sign * taxable,
                cgst: sign * cgst,
                sgst: sign * sgst,
                igst: sign * igst,
                cess: sign * cess,
                docs: vec![doc],
                seen,
            });
        }
    };

    for l in &sales_lines {
        let (
            id,
            doc_type,
            doc_number,
            doc_date,
            party,
            gstin,
            supplier_reg,
            buyer_type,
            is_rcm,
            supplier_state,
            pos,
            treatment,
            cgst,
            sgst,
            igst,
            cess,
            taxable,
            line_total,
        ) = l;
        if supplier_reg != "regular" {
            continue;
        }
        let sign = if doc_type == "credit_note" { -1 } else { 1 };
        let doc = DocumentRefDto {
            document_id: id.clone(),
            doc_type: doc_type.clone(),
            doc_number: doc_number.clone(),
            doc_date: doc_date.clone(),
            party_name: party.clone(),
            gstin: gstin.clone(),
            taxable_value: money_string(sign * taxable),
            cgst: money_string(sign * cgst),
            sgst: money_string(sign * sgst),
            igst: money_string(sign * igst),
            cess: money_string(sign * cess),
            total: money_string(sign * line_total),
            detail: treatment.clone(),
        };
        let zero_rated_buyer = matches!(
            buyer_type.as_str(),
            "export_with_payment"
                | "export_without_payment"
                | "sez_with_payment"
                | "sez_without_payment"
        );
        if *is_rcm {
            add(
                "3.1",
                "Review: outward reverse charge",
                sign,
                *taxable,
                *cgst,
                *sgst,
                *igst,
                *cess,
                doc,
            );
        } else if treatment == "non_gst" {
            add(
                "3.1",
                "(e) Non-GST outward",
                sign,
                *taxable,
                *cgst,
                *sgst,
                *igst,
                *cess,
                doc,
            );
        } else if treatment == "exempt" || treatment == "nil_rated" {
            add(
                "3.1",
                "(c) Nil-rated or exempt outward",
                sign,
                *taxable,
                *cgst,
                *sgst,
                *igst,
                *cess,
                doc,
            );
        } else if zero_rated_buyer || treatment == "zero_rated" {
            add(
                "3.1",
                "(b) Zero-rated outward",
                sign,
                *taxable,
                *cgst,
                *sgst,
                *igst,
                *cess,
                doc,
            );
        } else {
            if buyer_type == "unregistered" && supplier_state != pos {
                add(
                    "3.2",
                    "Inter-state unregistered (subset of 3.1(a))",
                    sign,
                    *taxable,
                    *cgst,
                    *sgst,
                    *igst,
                    *cess,
                    doc.clone(),
                );
            }
            add(
                "3.1",
                "(a) Taxable outward",
                sign,
                *taxable,
                *cgst,
                *sgst,
                *igst,
                *cess,
                doc,
            );
        }
    }

    // Inward reverse charge and ITC buckets from posted purchase lines.
    let mut purchase_stmt = conn
        .prepare(
            "SELECT p.id, p.doc_type, p.doc_number, p.bill_date, p.vendor_name_snapshot,
                    COALESCE(p.vendor_gstin_snapshot, ''), p.is_reverse_charge, l.treatment,
                    p.supplier_registration_type, l.itc_eligibility,
                    l.cgst_paise, l.sgst_paise, l.igst_paise, l.cess_paise, l.taxable_value_paise,
                    l.line_total_paise
             FROM purchase_bill_lines l JOIN purchase_bills p ON p.id = l.bill_id
             WHERE p.business_id = ?1 AND p.status = 'posted'
               AND p.doc_type IN ('purchase_bill', 'purchase_return')
               AND p.bill_date BETWEEN ?2 AND ?3
             ORDER BY p.bill_date, p.doc_number, l.line_no",
        )
        .map_err(|_| AppError::internal("gstr3b_purchase_prepare"))?;
    type PLine = (
        String,
        String,
        Option<String>,
        String,
        String,
        String,
        bool,
        String,
        String,
        String,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    );
    let purchase_lines: Vec<PLine> = purchase_stmt
        .query_map(params![business_id, &from, &to], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get::<_, i64>(6)? != 0,
                r.get(7)?,
                r.get(8)?,
                r.get(9)?,
                r.get(10)?,
                r.get(11)?,
                r.get(12)?,
                r.get(13)?,
                r.get(14)?,
                r.get(15)?,
            ))
        })
        .map_err(|_| AppError::internal("gstr3b_purchase_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("gstr3b_purchase_collect"))?;
    for p in &purchase_lines {
        let (
            id,
            doc_type,
            doc_number,
            date,
            vendor,
            gstin,
            is_rcm,
            treatment,
            supplier_reg,
            eligibility,
            cgst,
            sgst,
            igst,
            cess,
            taxable,
            line_total,
        ) = p;
        let sign = if doc_type == "purchase_return" { -1 } else { 1 };
        let doc = DocumentRefDto {
            document_id: id.clone(),
            doc_type: doc_type.clone(),
            doc_number: doc_number.clone(),
            doc_date: date.clone(),
            party_name: vendor.clone(),
            gstin: gstin.clone(),
            taxable_value: money_string(sign * taxable),
            cgst: money_string(sign * cgst),
            sgst: money_string(sign * sgst),
            igst: money_string(sign * igst),
            cess: money_string(sign * cess),
            total: money_string(sign * line_total),
            detail: eligibility.clone(),
        };
        if *is_rcm && treatment == "taxable" {
            add(
                "3.1",
                "(d) Inward reverse charge (books)",
                sign,
                *taxable,
                *cgst,
                *sgst,
                *igst,
                *cess,
                doc.clone(),
            );
        }
        if matches!(treatment.as_str(), "exempt" | "nil_rated" | "non_gst")
            || (supplier_reg == "composition" && !*is_rcm)
        {
            let bucket = if treatment == "non_gst" {
                "Non-GST inward"
            } else {
                "Composition, exempt or nil-rated inward"
            };
            add(
                "5",
                bucket,
                sign,
                *taxable,
                *cgst,
                *sgst,
                *igst,
                *cess,
                doc.clone(),
            );
        }
        let bucket = if eligibility == "blocked_17_5" {
            "Book blocked ITC (17(5))"
        } else if eligibility == "ineligible" {
            "Book ineligible ITC"
        } else if *is_rcm {
            "Book eligible RCM tax (verify payment)"
        } else {
            "Book eligible supplier tax (verify against GSTR-2B)"
        };
        add("4", bucket, sign, *taxable, *cgst, *sgst, *igst, *cess, doc);
    }

    let bucket_dtos = buckets
        .into_iter()
        .map(|b| Gstr3bBucketDto {
            section: b.section,
            bucket: b.bucket,
            taxable_value: money_string(b.taxable),
            cgst: money_string(b.cgst),
            sgst: money_string(b.sgst),
            igst: money_string(b.igst),
            cess: money_string(b.cess),
            documents: b.docs,
        })
        .collect::<Vec<_>>();

    // Register totals for the period.
    let (reg_taxable, reg_cgst, reg_sgst, reg_igst, reg_cess): (i64, i64, i64, i64, i64) = {
        let mut t = (0i64, 0i64, 0i64, 0i64, 0i64);
        for d in &docs {
            let s = if d.doc_type == "credit_note" { -1 } else { 1 };
            t.0 += s * d.taxable;
            t.1 += s * d.cgst;
            t.2 += s * d.sgst;
            t.3 += s * d.igst;
            t.4 += s * d.cess;
        }
        t
    };
    let sum_bucket = |section: &str, bucket: &str| -> (i64, i64, i64, i64, i64) {
        bucket_dtos
            .iter()
            .find(|b| b.section == section && b.bucket == bucket)
            .map(|b| {
                (
                    billing_core::parse_money(&b.taxable_value).unwrap_or(0),
                    billing_core::parse_money(&b.cgst).unwrap_or(0),
                    billing_core::parse_money(&b.sgst).unwrap_or(0),
                    billing_core::parse_money(&b.igst).unwrap_or(0),
                    billing_core::parse_money(&b.cess).unwrap_or(0),
                )
            })
            .unwrap_or((0, 0, 0, 0, 0))
    };
    let (a_taxable, a_cgst, a_sgst, a_igst, a_cess) = sum_bucket("3.1", "(a) Taxable outward");
    let (b_taxable, b_cgst, b_sgst, b_igst, b_cess) = sum_bucket("3.1", "(b) Zero-rated outward");
    let (c_taxable, c_cgst, c_sgst, c_igst, c_cess) =
        sum_bucket("3.1", "(c) Nil-rated or exempt outward");
    let (e_taxable, e_cgst, e_sgst, e_igst, e_cess) = sum_bucket("3.1", "(e) Non-GST outward");
    let (d_taxable, d_cgst, d_sgst, d_igst, d_cess) =
        sum_bucket("3.1", "(d) Inward reverse charge (books)");

    // Journals: output tax movement for sales postings in the period.
    let journal_tax = |account: &str| -> Result<i64, AppError> {
        conn.query_row(
            "SELECT COALESCE(SUM(jl.credit_paise - jl.debit_paise), 0)
             FROM journal_lines jl JOIN journal_entries je ON je.id = jl.journal_entry_id
             WHERE jl.account_id = ?1 AND je.entry_date BETWEEN ?2 AND ?3
               AND je.source_doc_type IN ('sales_invoice', 'credit_note', 'debit_note',
                                          'sales_invoice_cancel', 'credit_note_cancel', 'debit_note_cancel')",
            params![account, from, to],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("gstr3b_journal_tax"))
    };
    let j_cgst = journal_tax(billing_core::accounting::system_accounts::OUTPUT_CGST)?;
    let j_sgst = journal_tax(billing_core::accounting::system_accounts::OUTPUT_SGST)?;
    let j_igst = journal_tax(billing_core::accounting::system_accounts::OUTPUT_IGST)?;
    let j_cess = journal_tax(billing_core::accounting::system_accounts::OUTPUT_CESS)?;

    let prepared_taxable = a_taxable + b_taxable + c_taxable + e_taxable;
    let prepared_tax = (a_cgst + b_cgst + c_cgst + e_cgst)
        + (a_sgst + b_sgst + c_sgst + e_sgst)
        + (a_igst + b_igst + c_igst + e_igst)
        + (a_cess + b_cess + c_cess + e_cess);
    let mut differences = vec![
        BooksReturnDifferenceDto {
            line: "Outward taxable + exempt value".into(),
            books: money_string(reg_taxable),
            prepared_return: money_string(prepared_taxable),
            difference: money_string(reg_taxable - prepared_taxable),
            note: "Sales register (issued invoices and notes) versus GSTR-3B 3.1 buckets.".into(),
        },
        BooksReturnDifferenceDto {
            line: "Output CGST".into(),
            books: money_string(reg_cgst),
            prepared_return: money_string(j_cgst),
            difference: money_string(reg_cgst - j_cgst),
            note: "Sales register versus output CGST journal movement in the period.".into(),
        },
        BooksReturnDifferenceDto {
            line: "Output SGST".into(),
            books: money_string(reg_sgst),
            prepared_return: money_string(j_sgst),
            difference: money_string(reg_sgst - j_sgst),
            note: "Sales register versus output SGST journal movement in the period.".into(),
        },
        BooksReturnDifferenceDto {
            line: "Output IGST".into(),
            books: money_string(reg_igst),
            prepared_return: money_string(j_igst),
            difference: money_string(reg_igst - j_igst),
            note: "Sales register versus output IGST journal movement in the period.".into(),
        },
        BooksReturnDifferenceDto {
            line: "Output Cess".into(),
            books: money_string(reg_cess),
            prepared_return: money_string(j_cess),
            difference: money_string(reg_cess - j_cess),
            note: "Sales register versus output cess journal movement in the period.".into(),
        },
        BooksReturnDifferenceDto {
            line: "Prepared return total tax less sales register tax".into(),
            books: money_string(prepared_tax),
            prepared_return: money_string(reg_cgst + reg_sgst + reg_igst + reg_cess),
            difference: money_string(prepared_tax - (reg_cgst + reg_sgst + reg_igst + reg_cess)),
            note: format!(
                "Inward RCM ({} taxable, tax {} {}) is reported separately from outward supply values.",
                money_string(d_taxable),
                money_string(d_cgst + d_sgst + d_igst + d_cess),
                ""
            ),
        },
    ];

    // ITC: book eligible from the '4' bucket; 2B from B12a when imported.
    let itc_bucket_tax = |bucket: &str| -> i64 {
        let (_, c, s, i, ce) = sum_bucket("4", bucket);
        c + s + i + ce
    };
    let book_eligible = itc_bucket_tax("Book eligible supplier tax (verify against GSTR-2B)")
        + itc_bucket_tax("Book eligible RCM tax (verify payment)");
    let mut itc_2b_available = 0i64;
    let mut itc_2b_ineligible = 0i64;
    let mut itc_source = "books_only".to_owned();
    let mut ims_reject = 0u32;
    let mut ims_pending = 0u32;
    let mut ims_undecided = 0u32;
    let received_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM received_invoices WHERE gstin = ?1 AND tax_period = ?2",
            params![biz_gstin, input.period.trim()],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("gstr3b_received_count"))?;
    if received_count > 0 && !biz_gstin.is_empty() {
        // Read the B12a received-invoice totals on the same connection (never
        // re-lock the database inside an open connection).
        let (avail, inelig): (i64, i64) = conn
            .query_row(
                "SELECT COALESCE(SUM(CASE WHEN itc_eligible = 1
                             THEN cgst_paise + sgst_paise + igst_paise + cess_paise ELSE 0 END), 0),
                        COALESCE(SUM(CASE WHEN itc_eligible = 0
                             THEN cgst_paise + sgst_paise + igst_paise + cess_paise ELSE 0 END), 0)
                 FROM received_invoices WHERE gstin = ?1 AND tax_period = ?2",
                params![biz_gstin, input.period.trim()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| AppError::internal("gstr3b_2b_itc"))?;
        let (reject_n, pending_n, undecided_n): (i64, i64, i64) = conn
            .query_row(
                "SELECT COALESCE(SUM(CASE WHEN d.status = 'reject' THEN 1 ELSE 0 END), 0),
                        COALESCE(SUM(CASE WHEN d.status = 'pending' THEN 1 ELSE 0 END), 0),
                        COALESCE(SUM(CASE WHEN d.status IS NULL THEN 1 ELSE 0 END), 0)
                 FROM received_invoices r
                 LEFT JOIN ims_decisions d
                   ON d.gstin = r.gstin AND d.tax_period = r.tax_period AND d.source_key = r.source_key
                 WHERE r.gstin = ?1 AND r.tax_period = ?2",
                params![biz_gstin, input.period.trim()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(|_| AppError::internal("gstr3b_2b_ims"))?;
        itc_2b_available = avail;
        itc_2b_ineligible = inelig;
        itc_source = "gstr_2b_b12a".to_owned();
        ims_reject = u32::try_from(reject_n).unwrap_or(0);
        ims_pending = u32::try_from(pending_n).unwrap_or(0);
        ims_undecided = u32::try_from(undecided_n).unwrap_or(0);
    }
    differences.push(BooksReturnDifferenceDto {
        line: "Eligible ITC: books versus GSTR-2B (imported)".into(),
        books: money_string(book_eligible),
        prepared_return: money_string(itc_2b_available),
        difference: money_string(book_eligible - itc_2b_available),
        note: if itc_source == "gstr_2b_b12a" {
            format!(
                "ITC from B12a GSTR-2B import. IMS rejected: {}; pending: {}; undecided: {}.",
                ims_reject, ims_pending, ims_undecided
            )
        } else {
            "No GSTR-2B received-invoice import exists for this GSTIN and period; import it in the GSTR-2B & IMS tab to compare.".into()
        },
    });

    Ok(Gstr3bSummaryDto {
        period: input.period,
        gstin: biz_gstin,
        buckets: bucket_dtos,
        books_eligible_itc: money_string(book_eligible),
        itc_2b_available: money_string(itc_2b_available),
        itc_2b_ineligible: money_string(itc_2b_ineligible),
        itc_source,
        ims_reject_count: ims_reject,
        ims_pending_count: ims_pending,
        ims_undecided_count: ims_undecided,
        differences,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_and_b2cl_cutoff_rules() {
        assert_eq!(
            parse_period("2026-05").unwrap(),
            ("2026-05-01".into(), "2026-05-31".into())
        );
        assert_eq!(
            parse_period("2026-02").unwrap(),
            ("2026-02-01".into(), "2026-02-28".into())
        );
        assert!(parse_period("2026-13").is_err());
        assert!(parse_period("May-26").is_err());
        assert_eq!(b2cl_cutoff("2024-07-31"), 25_000_000);
        assert_eq!(b2cl_cutoff("2024-08-01"), 10_000_000);
        assert_eq!(GSTR1_EXPORT_STATUS, "unverified");
    }
}
