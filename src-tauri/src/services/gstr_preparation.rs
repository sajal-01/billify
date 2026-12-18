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
        "GSTR-1 export is blocked: resolve the blocking pre-filing errors first. No verified official GSTR-1 direct JSON format is available, so no portal JSON file is generated.".to_owned()
    } else {
        "No verified official GSTR-1 direct JSON format (offline tool or JSON schema) is available; direct portal JSON remains blocked for GSTR-1 and GSTR-3B until a JSON generated by the official tool is supplied. Official section CSV files in the V2.2 template layout and the GSTR-3B CSV/printable working report are available.".to_owned()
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

/// Reads the effective-dated B2CL invoice-value threshold (in paise) for a
/// document date from `gst_thresholds` configuration. Missing configuration
/// returns `None`, in which case nothing is classified as B2CL (safe fallback).
fn b2cl_threshold_for_date(conn: &Connection, doc_date: &str) -> Result<Option<i64>, AppError> {
    conn.query_row(
        "SELECT amount_paise FROM gst_thresholds
         WHERE threshold_key = 'b2cl_invoice_value' AND effective_from <= ?1
         ORDER BY effective_from DESC LIMIT 1",
        [doc_date],
        |r| r.get(0),
    )
    .optional()
    .map_err(|_| AppError::internal("gstr1_threshold"))
}

fn classify_doc(d: &DocRow, b2cl_threshold: Option<i64>) -> &'static str {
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
            } else if matches!(
                d.buyer_type.as_str(),
                "export_with_payment" | "export_without_payment"
            ) {
                "exp"
            } else if d.buyer_type == "unregistered"
                && d.supplier_state != d.pos
                && b2cl_threshold.is_some_and(|limit| d.grand_total > limit)
            {
                "b2cl"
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
    let mut threshold_cache: std::collections::HashMap<String, Option<i64>> =
        std::collections::HashMap::new();
    let mut classes: Vec<&'static str> = Vec::with_capacity(docs.len());
    for d in &docs {
        let threshold = match threshold_cache.get(&d.doc_date) {
            Some(v) => *v,
            None => {
                let v = b2cl_threshold_for_date(&conn, &d.doc_date)?;
                threshold_cache.insert(d.doc_date.clone(), v);
                v
            }
        };
        classes.push(classify_doc(d, threshold));
    }
    let labels = [
        ("b2b", "B2B invoices (registered / SEZ)"),
        ("b2cl", "B2CL invoices (large inter-state consumer)"),
        ("b2cs", "B2CS invoices (other consumer supplies)"),
        ("cdnr", "CDNR credit/debit notes (registered)"),
        ("cdnur", "CDNUR credit/debit notes (consumer / export)"),
        ("exp", "Export invoices"),
        (
            "excluded",
            "Not included (composition or non-regular supplies)",
        ),
    ];
    let mut out = Vec::new();
    for (section, label) in labels {
        let group: Vec<&DocRow> = docs
            .iter()
            .zip(classes.iter())
            .filter(|(_, class)| **class == section)
            .map(|(d, _)| d)
            .collect();
        let totals = sum_docs(&group, 1);
        let documents = group
            .iter()
            .map(|d| {
                let detail = match section {
                    "b2cl" => "Inter-state unregistered above the B2CL cutoff",
                    "cdnr" | "cdnur" => "Credit/debit note",
                    "exp" => "Export invoice",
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

// ---------------------------------------------------------------------------
// B13 completion: GSTR-3B values by official V5.8 table / row / column labels
// (with ITC from B12 where imported), GSTR-3B CSV, and GSTR-1 section CSV
// export in the official V2.2 template CSV layout.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct Gstr3bTableRowDto {
    pub row_key: String,
    pub label: String,
    /// Values aligned with `Gstr3bTableDto::columns`; empty for heading rows.
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Gstr3bTableDto {
    pub table: String,
    pub title: String,
    pub columns: Vec<String>,
    pub rows: Vec<Gstr3bTableRowDto>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Gstr3bTablesDto {
    pub period: String,
    pub gstin: String,
    pub legal_name: String,
    pub itc_source: String,
    pub tables: Vec<Gstr3bTableDto>,
    pub notes: Vec<String>,
    pub direct_json_status: String,
    pub direct_json_message: String,
}

fn add5(x: [i64; 5], y: [i64; 5]) -> [i64; 5] {
    [
        x[0] + y[0],
        x[1] + y[1],
        x[2] + y[2],
        x[3] + y[3],
        x[4] + y[4],
    ]
}

fn sub5(x: [i64; 5], y: [i64; 5]) -> [i64; 5] {
    [
        x[0] - y[0],
        x[1] - y[1],
        x[2] - y[2],
        x[3] - y[3],
        x[4] - y[4],
    ]
}

fn heads4(v: [i64; 5]) -> [i64; 4] {
    [v[1], v[2], v[3], v[4]]
}

fn money4(v: [i64; 4]) -> Vec<String> {
    v.iter().map(|x| money_string(*x)).collect()
}

fn row3b(row_key: &str, label: &str, values: Vec<String>) -> Gstr3bTableRowDto {
    Gstr3bTableRowDto {
        row_key: row_key.to_owned(),
        label: label.to_owned(),
        values,
    }
}

const GSTR3B_STATES: [(&str, &str); 38] = [
    ("01", "01-Jammu & Kashmir"),
    ("02", "02-Himachal Pradesh"),
    ("03", "03-Punjab"),
    ("04", "04-Chandigarh"),
    ("05", "05-Uttarakhand"),
    ("06", "06-Haryana"),
    ("07", "07-Delhi"),
    ("08", "08-Rajasthan"),
    ("09", "09-Uttar Pradesh"),
    ("10", "10-Bihar"),
    ("11", "11-Sikkim"),
    ("12", "12-Arunachal Pradesh"),
    ("13", "13-Nagaland"),
    ("14", "14-Manipur"),
    ("15", "15-Mizoram"),
    ("16", "16-Tripura"),
    ("17", "17-Meghalaya"),
    ("18", "18-Assam"),
    ("19", "19-West Bengal"),
    ("20", "20-Jharkhand"),
    ("21", "21-Odisha"),
    ("22", "22-Chhattisgarh"),
    ("23", "23-Madhya Pradesh"),
    ("24", "24-Gujarat"),
    ("25", "25-Daman & Diu"),
    ("26", "26-Dadra and Nagar Haveli and Daman and Diu"),
    ("27", "27-Maharashtra"),
    ("29", "29-Karnataka"),
    ("30", "30-Goa"),
    ("31", "31-Lakshdweep"),
    ("32", "32-Kerala"),
    ("33", "33-Tamil Nadu"),
    ("34", "34-Puducherry"),
    ("35", "35-Andaman & Nicobar Islands"),
    ("36", "36-Telengana"),
    ("37", "37-Andhra Pradesh"),
    ("38", "38-Ladakh"),
    ("97", "97-Other Territory"),
];

const GSTR1_POS_LABELS: [(&str, &str); 38] = [
    ("01", "01-Jammu & Kashmir"),
    ("02", "02-Himachal Pradesh"),
    ("03", "03-Punjab"),
    ("04", "04-Chandigarh"),
    ("05", "05-Uttarakhand"),
    ("06", "06-Haryana"),
    ("07", "07-Delhi"),
    ("08", "08-Rajasthan"),
    ("09", "09-Uttar Pradesh"),
    ("10", "10-Bihar"),
    ("11", "11-Sikkim"),
    ("12", "12-Arunachal Pradesh"),
    ("13", "13-Nagaland"),
    ("14", "14-Manipur"),
    ("15", "15-Mizoram"),
    ("16", "16-Tripura"),
    ("17", "17-Meghalaya"),
    ("18", "18-Assam"),
    ("19", "19-West Bengal"),
    ("20", "20-Jharkhand"),
    ("21", "21-Odisha"),
    ("22", "22-Chhattisgarh"),
    ("23", "23-Madhya Pradesh"),
    ("24", "24-Gujarat"),
    ("25", "25-Daman & Diu"),
    ("26", "26-Dadra & Nagar Haveli & Daman & Diu"),
    ("27", "27-Maharashtra"),
    ("29", "29-Karnataka"),
    ("30", "30-Goa"),
    ("31", "31-Lakshdweep"),
    ("32", "32-Kerala"),
    ("33", "33-Tamil Nadu"),
    ("34", "34-Puducherry"),
    ("35", "35-Andaman & Nicobar Islands"),
    ("36", "36-Telangana"),
    ("37", "37-Andhra Pradesh"),
    ("38", "38-Ladakh"),
    ("97", "97-Other Territory"),
];

const GSTR1_UQC: [&str; 45] = [
    "BAG-BAGS",
    "BAL-BALE",
    "BDL-BUNDLES",
    "BKL-BUCKLES",
    "BOU-BILLION OF UNITS",
    "BOX-BOX",
    "BTL-BOTTLES",
    "BUN-BUNCHES",
    "CAN-CANS",
    "CBM-CUBIC METERS",
    "CCM-CUBIC CENTIMETERS",
    "CMS-CENTIMETERS",
    "CTN-CARTONS",
    "DOZ-DOZENS",
    "DRM-DRUMS",
    "GGK-GREAT GROSS",
    "GMS-GRAMMES",
    "GRS-GROSS",
    "GYD-GROSS YARDS",
    "KGS-KILOGRAMS",
    "KLR-KILOLITRE",
    "KME-KILOMETRE",
    "LTR-LITRES",
    "MLT-MILILITRE",
    "MTR-METERS",
    "MTS-METRIC TON",
    "NOS-NUMBERS",
    "PAC-PACKS",
    "PCS-PIECES",
    "PRS-PAIRS",
    "QTL-QUINTAL",
    "ROL-ROLLS",
    "SET-SETS",
    "SQF-SQUARE FEET",
    "SQM-SQUARE METERS",
    "SQY-SQUARE YARDS",
    "TBS-TABLETS",
    "TGM-TEN GROSS",
    "THD-THOUSANDS",
    "TON-TONNES",
    "TUB-TUBES",
    "UGS-US GALLONS",
    "UNT-UNITS",
    "YDS-YARDS",
    "OTH-OTHERS",
];

fn pos_label(code: &str) -> String {
    GSTR1_POS_LABELS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, label)| (*label).to_owned())
        .unwrap_or_else(|| code.to_owned())
}

fn uqc_label(unit_code: &str) -> String {
    let prefix = format!("{unit_code}-");
    GSTR1_UQC
        .iter()
        .find(|entry| entry.starts_with(&prefix))
        .map(|entry| (*entry).to_owned())
        .unwrap_or_else(|| "OTH-OTHERS".to_owned())
}

fn rate_percent_string(bps: i64) -> String {
    let whole = bps / 100;
    let frac = bps % 100;
    if frac == 0 {
        format!("{whole}")
    } else if frac % 10 == 0 {
        format!("{whole}.{}", frac / 10)
    } else {
        format!("{whole}.{frac:02}")
    }
}

fn date_dmmyy(date: &str) -> String {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map(|d| d.format("%-d-%b-%y").to_string())
        .unwrap_or_else(|_| date.to_owned())
}

fn yn(value: bool) -> String {
    if value { "Y".into() } else { "N".into() }
}

fn quantity_2dp_from_thousandths(thou: i64) -> String {
    let rounded = if thou >= 0 {
        (thou + 5) / 10
    } else {
        (thou - 5) / 10
    };
    let sign = if rounded < 0 { "-" } else { "" };
    let abs = rounded.abs();
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

pub fn get_gstr3b_tables(
    db: &Database,
    input: GstfilingInput,
) -> Result<Gstr3bTablesDto, AppError> {
    let summary = get_gstr3b_summary(db, input.clone())?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (business_id, from, to, info) = check_scope(&conn, &input)?;
    let (gstin, _, _, _, _) = business_info(&info);
    let legal_name: String = conn
        .query_row(
            "SELECT legal_name FROM business_profile WHERE id = ?1",
            [&business_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("gstr3b_legal_name"))?
        .unwrap_or_default();
    let bucket = |section: &str, name: &str| -> [i64; 5] {
        // [taxable, igst, cgst, sgst, cess]
        summary
            .buckets
            .iter()
            .find(|b| b.section == section && b.bucket == name)
            .map(|b| {
                [
                    billing_core::parse_money(&b.taxable_value).unwrap_or(0),
                    billing_core::parse_money(&b.igst).unwrap_or(0),
                    billing_core::parse_money(&b.cgst).unwrap_or(0),
                    billing_core::parse_money(&b.sgst).unwrap_or(0),
                    billing_core::parse_money(&b.cess).unwrap_or(0),
                ]
            })
            .unwrap_or([0; 5])
    };

    // ---- Table 3.1 --------------------------------------------------------
    let a = add5(
        bucket("3.1", "(a) Taxable outward"),
        bucket("3.1", "Review: outward reverse charge"),
    );
    let b = bucket("3.1", "(b) Zero-rated outward");
    let c = bucket("3.1", "(c) Nil-rated or exempt outward");
    let d = bucket("3.1", "(d) Inward reverse charge (books)");
    let e = bucket("3.1", "(e) Non-GST outward");
    let total_31 = add5(add5(add5(a, b), add5(c, d)), e);
    let cols5 = vec![
        "Total Taxable value".to_owned(),
        "Integrated Tax".to_owned(),
        "Central Tax".to_owned(),
        "State/UT Tax".to_owned(),
        "Cess".to_owned(),
    ];
    let mut rows31 = Vec::new();
    for (key, label, vals) in [
        (
            "3.1.a",
            "(a) Outward Taxable  supplies  (other than zero rated, nil rated and exempted)",
            a,
        ),
        ("3.1.b", "(b) Outward Taxable  supplies  (zero rated )", b),
        (
            "3.1.c",
            "(c) Other Outward Taxable  supplies (Nil rated, exempted)",
            c,
        ),
        (
            "3.1.d",
            "(d) Inward supplies (liable to reverse charge) ",
            d,
        ),
        ("3.1.e", "(e) Non-GST Outward supplies", e),
        ("3.1.total", "Total", total_31),
    ] {
        rows31.push(row3b(key, label, money_vec(&vals)));
    }

    // ---- Table 3.1.1 (not modelled: zeros) --------------------------------
    let zero5 = vec!["0.00".to_owned(); 5];
    let rows311 = vec![
        row3b(
            "3.1.1.i",
            "(i) Taxable supplies on which electronic commerce operator pays tax u/s 9(5)\n[to be furnished by electronic commerce operator]",
            zero5.clone(),
        ),
        row3b(
            "3.1.1.ii",
            "(ii) Taxable supplies made by registered person through electronic commerce operator, on which electronic commerce operator is required to pay tax u/s 9(5)\n[to be furnished by registered person making supplies through electronic commerce operator]",
            zero5.clone(),
        ),
        row3b("3.1.1.total", "Total", zero5),
    ];

    // ---- Table 3.2 (inter-state supplies to unregistered persons) ---------
    let mut pos_rows: std::collections::BTreeMap<String, (i64, i64)> =
        std::collections::BTreeMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT i.place_of_supply_state_code,
                        SUM(CASE WHEN i.doc_type = 'credit_note' THEN -l.taxable_value_paise
                                 ELSE l.taxable_value_paise END),
                        SUM(CASE WHEN i.doc_type = 'credit_note' THEN -l.igst_paise
                                 ELSE l.igst_paise END)
                 FROM sales_invoice_lines l JOIN sales_invoices i ON i.id = l.invoice_id
                 WHERE i.business_id = ?1 AND i.financial_year_id = ?2
                   AND i.status = 'issued'
                   AND i.doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
                   AND i.doc_date BETWEEN ?3 AND ?4 AND l.is_optional = 0
                   AND i.supplier_registration_type = 'regular'
                   AND i.is_reverse_charge = 0
                   AND i.buyer_type = 'unregistered'
                   AND i.supplier_state_code <> i.place_of_supply_state_code
                   AND l.treatment = 'taxable'
                 GROUP BY i.place_of_supply_state_code",
            )
            .map_err(|_| AppError::internal("gstr3b_32_prepare"))?;
        let mapped = stmt
            .query_map(
                params![business_id, input.financial_year_id, from, to],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                },
            )
            .map_err(|_| AppError::internal("gstr3b_32_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("gstr3b_32_collect"))?;
        for (code, taxable, igst) in mapped {
            pos_rows.insert(code, (taxable, igst));
        }
    }
    let mut rows32 = Vec::new();
    let mut total32 = (0i64, 0i64);
    for (code, label) in GSTR3B_STATES {
        let (taxable, igst) = pos_rows.get(code).copied().unwrap_or((0, 0));
        total32.0 += taxable;
        total32.1 += igst;
        rows32.push(row3b(
            &format!("3.2.{code}"),
            label,
            vec![
                money_string(taxable),
                money_string(igst),
                "0.00".into(),
                "0.00".into(),
                "0.00".into(),
                "0.00".into(),
            ],
        ));
    }
    rows32.push(row3b(
        "3.2.total",
        "Total",
        vec![
            money_string(total32.0),
            money_string(total32.1),
            "0.00".into(),
            "0.00".into(),
            "0.00".into(),
            "0.00".into(),
        ],
    ));

    // ---- Table 4 (Eligible ITC, with ITC from B12 when imported) ----------
    let itc_rcm = bucket("4", "Book eligible RCM tax (verify payment)");
    let book_eligible_supplier = bucket("4", "Book eligible supplier tax (verify against GSTR-2B)");
    let blocked = bucket("4", "Book blocked ITC (17(5))");
    let book_ineligible = bucket("4", "Book ineligible ITC");
    let has_b12 = summary.itc_source == "gstr_2b_b12a";
    let (a5, d2) = if has_b12 {
        let t: [i64; 8] = conn
            .query_row(
                "SELECT
                    COALESCE(SUM(CASE WHEN r.itc_eligible = 1 AND COALESCE(d.status, '') <> 'reject' THEN r.igst_paise ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN r.itc_eligible = 1 AND COALESCE(d.status, '') <> 'reject' THEN r.cgst_paise ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN r.itc_eligible = 1 AND COALESCE(d.status, '') <> 'reject' THEN r.sgst_paise ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN r.itc_eligible = 1 AND COALESCE(d.status, '') <> 'reject' THEN r.cess_paise ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN r.itc_eligible = 0 THEN r.igst_paise ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN r.itc_eligible = 0 THEN r.cgst_paise ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN r.itc_eligible = 0 THEN r.sgst_paise ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN r.itc_eligible = 0 THEN r.cess_paise ELSE 0 END), 0)
                 FROM received_invoices r
                 LEFT JOIN ims_decisions d
                   ON d.gstin = r.gstin AND d.tax_period = r.tax_period
                  AND d.source_key = r.source_key
                 WHERE r.gstin = ?1 AND r.tax_period = ?2",
                params![gstin, input.period.trim()],
                |r| {
                    Ok([
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                    ])
                },
            )
            .map_err(|_| AppError::internal("gstr3b_2b_itc"))?;
        ([0, t[0], t[1], t[2], t[3]], [0, t[4], t[5], t[6], t[7]])
    } else {
        (book_eligible_supplier, book_ineligible)
    };
    let zero_head = [0i64; 4];
    let a3 = itc_rcm;
    let a_total = add5(a3, a5);
    let b_total = blocked;
    let c_net = sub5(a_total, b_total);
    let cols4 = vec![
        "Integrated Tax".to_owned(),
        "Central Tax".to_owned(),
        "State/UT Tax".to_owned(),
        "Cess".to_owned(),
    ];
    let rows4 = vec![
        row3b(
            "4.A",
            "(A) ITC Available (Whether in full or part)",
            Vec::new(),
        ),
        row3b(
            "4.A.1",
            "(1)\u{a0}\u{a0} Import of goods ",
            money4(zero_head),
        ),
        row3b(
            "4.A.2",
            "(2)\u{a0}\u{a0} Import of services",
            money4(zero_head),
        ),
        row3b(
            "4.A.3",
            "(3)\u{a0}\u{a0} Inward supplies liable to reverse charge\n        (other than 1 &2 above)",
            money4(heads4(a3)),
        ),
        row3b(
            "4.A.4",
            "(4)\u{a0}\u{a0} Inward supplies from ISD",
            money4(zero_head),
        ),
        row3b("4.A.5", "(5)\u{a0}\u{a0} All other ITC", money4(heads4(a5))),
        row3b("4.B", " (B) ITC Reversed", Vec::new()),
        row3b(
            "4.B.1",
            "(1) As per rules 38,42 & 43 of CGST Rules and section 17(5)",
            money4(heads4(blocked)),
        ),
        row3b("4.B.2", "(2)\u{a0}\u{a0} Others", money4(zero_head)),
        row3b(
            "4.C",
            " (C) Net ITC Available (A)-(B)",
            money4(heads4(c_net)),
        ),
        row3b("4.D", "(D) Other Details", Vec::new()),
        row3b(
            "4.D.1",
            "(1) ITC reclaimed which was reversed under Table 4(B)(2) in earlier tax period",
            money4(zero_head),
        ),
        row3b(
            "4.D.2",
            "(2) Ineligible ITC under section 16(4) & ITC restricted due to PoS rules",
            money4(heads4(d2)),
        ),
    ];

    // ---- Table 5 (exempt / nil / non-GST inward supplies) -----------------
    let mut t5: std::collections::BTreeMap<(bool, bool), i64> = std::collections::BTreeMap::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT CASE WHEN COALESCE(p.vendor_state_code_snapshot, '')
                                  <> p.place_of_supply_state_code THEN 1 ELSE 0 END,
                        CASE WHEN l.treatment = 'non_gst' THEN 1 ELSE 0 END,
                        SUM(CASE WHEN p.doc_type = 'purchase_return'
                                 THEN -l.taxable_value_paise ELSE l.taxable_value_paise END)
                 FROM purchase_bill_lines l JOIN purchase_bills p ON p.id = l.bill_id
                 WHERE p.business_id = ?1 AND p.status = 'posted'
                   AND p.doc_type IN ('purchase_bill', 'purchase_return')
                   AND p.bill_date BETWEEN ?2 AND ?3
                   AND (l.treatment IN ('exempt', 'nil_rated', 'non_gst')
                        OR (p.supplier_registration_type = 'composition'
                            AND p.is_reverse_charge = 0))
                 GROUP BY 1, 2",
            )
            .map_err(|_| AppError::internal("gstr3b_5_prepare"))?;
        let mapped = stmt
            .query_map(params![business_id, from, to], |r| {
                Ok((
                    r.get::<_, i64>(0)? != 0,
                    r.get::<_, i64>(1)? != 0,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(|_| AppError::internal("gstr3b_5_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("gstr3b_5_collect"))?;
        for (is_inter, is_non_gst, amount) in mapped {
            *t5.entry((is_inter, is_non_gst)).or_insert(0) += amount;
        }
    }
    let t5_get =
        |is_inter: bool, is_non_gst: bool| t5.get(&(is_inter, is_non_gst)).copied().unwrap_or(0);
    let t5_exempt = [t5_get(true, false), t5_get(false, false)];
    let t5_non_gst = [t5_get(true, true), t5_get(false, true)];
    let t5_total = [t5_exempt[0] + t5_non_gst[0], t5_exempt[1] + t5_non_gst[1]];
    let cols5v2 = vec![
        "Inter-State supplies".to_owned(),
        "Intra-state supplies".to_owned(),
    ];
    let rows5 = vec![
        row3b(
            "5.1",
            "From a supplier under composition scheme, Exempt  and Nil rated supply",
            money_vec(&t5_exempt),
        ),
        row3b("5.2", "Non GST supply", money_vec(&t5_non_gst)),
        row3b("5.total", "Total", money_vec(&t5_total)),
    ];

    // ---- Table 5.1 (Interest and late fee: not computed) ------------------
    let zero_head = [0i64; 4];
    let rows51 = vec![
        row3b("5.1.interest", "Interest", money4(zero_head)),
        row3b("5.1.late_fee", "Late fee", money4(zero_head)),
    ];

    // ---- Table 6 (Payment of tax) -----------------------------------------
    let non_rcm_pay = heads4(add5(a, b));
    let rcm_pay = heads4(d);
    let mut credit = [
        heads4(c_net)[0].max(0),
        heads4(c_net)[1].max(0),
        heads4(c_net)[2].max(0),
        heads4(c_net)[3].max(0),
    ];
    let use_credit = |credit: &mut [i64; 4], idx: usize, want: i64| -> i64 {
        let used = credit[idx].min(want.max(0));
        credit[idx] -= used;
        used
    };
    let u_ii = use_credit(&mut credit, 0, non_rcm_pay[0]);
    let u_ic = use_credit(&mut credit, 0, non_rcm_pay[1]);
    let u_is = use_credit(&mut credit, 0, non_rcm_pay[2]);
    let u_cc = use_credit(&mut credit, 1, non_rcm_pay[1] - u_ic);
    let u_ss = use_credit(&mut credit, 2, non_rcm_pay[2] - u_is);
    let u_xx = use_credit(&mut credit, 3, non_rcm_pay[3]);
    let cash_igst = non_rcm_pay[0] - u_ii;
    let cash_cgst = non_rcm_pay[1] - u_ic - u_cc;
    let cash_sgst = non_rcm_pay[2] - u_is - u_ss;
    let cash_cess = non_rcm_pay[3] - u_xx;
    let zero = money_string(0);
    let row6 =
        |key: &str, label: &str, payable: i64, itc: [i64; 4], cash: i64| -> Gstr3bTableRowDto {
            row3b(
                key,
                label,
                vec![
                    money_string(payable),
                    money_string(itc[0]),
                    money_string(itc[1]),
                    money_string(itc[2]),
                    money_string(itc[3]),
                    zero.clone(),
                    money_string(cash),
                    zero.clone(),
                    zero.clone(),
                ],
            )
        };
    let cols6 = vec![
        "Tax payable".to_owned(),
        "Paid through ITC - Integrated Tax".to_owned(),
        "Paid through ITC - Central Tax".to_owned(),
        "Paid through ITC - State/UT Tax".to_owned(),
        "Paid through ITC - Cess".to_owned(),
        "Tax paid TDS/TCS".to_owned(),
        "Tax/Cess paid in cash".to_owned(),
        "Interest*".to_owned(),
        "Late Fee".to_owned(),
    ];
    let rows6 = vec![
        row3b("6.nrc", "Non reverse charge", Vec::new()),
        row6(
            "6.nrc.igst",
            "Integrated Tax",
            non_rcm_pay[0],
            [u_ii, 0, 0, 0],
            cash_igst,
        ),
        row6(
            "6.nrc.cgst",
            "Central Tax",
            non_rcm_pay[1],
            [u_ic, u_cc, 0, 0],
            cash_cgst,
        ),
        row6(
            "6.nrc.sgst",
            "State/UT Tax",
            non_rcm_pay[2],
            [u_is, 0, u_ss, 0],
            cash_sgst,
        ),
        row6(
            "6.nrc.cess",
            "Cess",
            non_rcm_pay[3],
            [0, 0, 0, u_xx],
            cash_cess,
        ),
        row3b("6.rc", "Reverse charge", Vec::new()),
        row6(
            "6.rc.igst",
            "Integrated Tax",
            rcm_pay[0],
            [0; 4],
            rcm_pay[0],
        ),
        row6("6.rc.cgst", "Central Tax", rcm_pay[1], [0; 4], rcm_pay[1]),
        row6("6.rc.sgst", "State/UT Tax", rcm_pay[2], [0; 4], rcm_pay[2]),
        row6("6.rc.cess", "Cess", rcm_pay[3], [0; 4], rcm_pay[3]),
    ];

    let tables = vec![
        Gstr3bTableDto {
            table: "3.1".into(),
            title: "3.1 Details of Outward Supplies and inward supplies liable to reverse charge"
                .into(),
            columns: cols5,
            rows: rows31,
        },
        Gstr3bTableDto {
            table: "3.1.1".into(),
            title: "3.1.1 Details of supplies notified under section 9(5) of the CGST Act, 2017 and corresponding provision in IGST/UTGST/SGST Acts".into(),
            columns: vec![
                "Total Taxable value".into(),
                "Integrated Tax".into(),
                "Central Tax".into(),
                "State/UT Tax".into(),
                "Cess".into(),
            ],
            rows: rows311,
        },
        Gstr3bTableDto {
            table: "3.2".into(),
            title: "3.2 Of the supplies shown in 3.1 (a), details of inter-state supplies made to unregistered persons, composition taxable person and UIN holders".into(),
            columns: vec![
                "Supplies made to Unregistered Persons - Total Taxable value".into(),
                "Supplies made to Unregistered Persons - Amount of Integrated Tax".into(),
                "Supplies made to Composition Taxable Persons - Total Taxable value".into(),
                "Supplies made to Composition Taxable Persons - Amount of Integrated Tax".into(),
                "Supplies made to UIN holders - Total Taxable value".into(),
                "Supplies made to UIN holders - Amount of Integrated Tax".into(),
            ],
            rows: rows32,
        },
        Gstr3bTableDto {
            table: "4".into(),
            title: "4. Eligible ITC".into(),
            columns: cols4,
            rows: rows4,
        },
        Gstr3bTableDto {
            table: "5".into(),
            title: "5. Values of exempt, Nil-rated and non-GST inward supplies".into(),
            columns: cols5v2,
            rows: rows5,
        },
        Gstr3bTableDto {
            table: "5.1".into(),
            title: "5.1 Interest & late fee payable".into(),
            columns: vec![
                "Integrated Tax".into(),
                "Central Tax".into(),
                "State/UT Tax".into(),
                "Cess".into(),
            ],
            rows: rows51,
        },
        Gstr3bTableDto {
            table: "6".into(),
            title: "6. Payment of Tax".into(),
            columns: cols6,
            rows: rows6,
        },
    ];

    let notes = vec![
        "GSTR-3B values use the labels defined in the official GSTR-3B Excel Utility V5.8 worksheet (table 6 is the payment of tax table, form section 6.1).".into(),
        format!(
            "ITC source: {}.",
            if has_b12 {
                "GSTR-2B / IMS import (B12): 4(A)(5) is eligible 2B ITC less IMS-rejected ITC; 4(D)(2) is ineligible 2B ITC; RCM and blocked 17(5) come from posted purchase bills"
            } else {
                "books only (no GSTR-2B import for this period); import 2B in the GSTR-2B & IMS tab to use portal ITC"
            }
        ),
        "Table 3.1.1 (section 9(5) e-commerce supplies) is not modelled; zeros are shown.".into(),
        "Reverse-charge tax is shown as payable in cash. ITC utilisation order: IGST credit against IGST, then CGST, then SGST; CGST credit against CGST; SGST credit against SGST; Cess against Cess. Interest, late fee and TDS/TCS are not computed (zeros).".into(),
        "Direct portal JSON for GSTR-1 and GSTR-3B is blocked until a JSON generated by the official tool is supplied.".into(),
    ];

    Ok(Gstr3bTablesDto {
        period: input.period,
        gstin,
        legal_name,
        itc_source: summary.itc_source,
        tables,
        notes,
        direct_json_status: GSTR1_EXPORT_STATUS.to_owned(),
        direct_json_message:
            "Direct portal JSON for GSTR-1 and GSTR-3B is blocked until an official-tool-generated JSON is supplied. Use the CSV and printable working reports."
                .into(),
    })
}

fn money_vec(values: &[i64]) -> Vec<String> {
    values.iter().map(|v| money_string(*v)).collect()
}

fn csv_escape(field: &str) -> String {
    if field.contains(',') || field.contains('"') || field.contains('\n') || field.contains('\r') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

fn write_csv_file(
    path: &std::path::Path,
    headers: &[&str],
    rows: &[Vec<String>],
) -> Result<(), AppError> {
    use std::io::Write;
    let file = std::fs::File::create(path).map_err(|_| AppError::internal("gstr1_csv_create"))?;
    let mut writer = std::io::BufWriter::new(file);
    let write_line = |writer: &mut std::io::BufWriter<std::fs::File>,
                      cells: &[String]|
     -> Result<(), AppError> {
        let line = cells
            .iter()
            .map(|c| csv_escape(c))
            .collect::<Vec<_>>()
            .join(",");
        writer
            .write_all(line.as_bytes())
            .and_then(|_| writer.write_all(b"\r\n"))
            .map_err(|_| AppError::internal("gstr1_csv_write"))
    };
    let header_cells: Vec<String> = headers.iter().map(|h| (*h).to_owned()).collect();
    write_line(&mut writer, &header_cells)?;
    for row in rows {
        write_line(&mut writer, row)?;
    }
    writer
        .flush()
        .map_err(|_| AppError::internal("gstr1_csv_flush"))?;
    Ok(())
}

pub fn export_gstr3b_csv(
    db: &Database,
    data_dir: &std::path::Path,
    input: GstfilingInput,
) -> Result<String, AppError> {
    let period = input.period.trim().to_owned();
    let tables = get_gstr3b_tables(db, input)?;
    let dir = data_dir.join("exports");
    std::fs::create_dir_all(&dir).map_err(|_| AppError::internal("gstr3b_csv_dir"))?;
    let id = uuid::Uuid::now_v7().to_string();
    let path = dir.join(format!("gstr3b-{period}-{id}.csv"));
    {
        use std::io::Write;
        let file =
            std::fs::File::create(&path).map_err(|_| AppError::internal("gstr3b_csv_create"))?;
        let mut writer = std::io::BufWriter::new(file);
        let header = ["Table", "Row", "Column", "Value"];
        let header_line = header.map(csv_escape).join(",");
        writer
            .write_all(header_line.as_bytes())
            .and_then(|_| writer.write_all(b"\r\n"))
            .map_err(|_| AppError::internal("gstr3b_csv_write"))?;
        for table in &tables.tables {
            for row in &table.rows {
                if row.values.is_empty() {
                    continue;
                }
                for (index, column) in table.columns.iter().enumerate() {
                    let Some(value) = row.values.get(index) else {
                        continue;
                    };
                    let cells = [
                        csv_escape(&table.table),
                        csv_escape(&row.label),
                        csv_escape(column),
                        csv_escape(value),
                    ];
                    writer
                        .write_all(cells.join(",").as_bytes())
                        .and_then(|_| writer.write_all(b"\r\n"))
                        .map_err(|_| AppError::internal("gstr3b_csv_write"))?;
                }
            }
        }
        writer
            .flush()
            .map_err(|_| AppError::internal("gstr3b_csv_flush"))?;
    }
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let device: String = conn
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton = 1",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("device_identity"))?;
    crate::services::audit::record_audit(
        &conn,
        "report_export",
        &id,
        "create",
        Some(&device),
        None,
        Some(&serde_json::json!({"kind": "gstr3b_csv", "period": period}).to_string()),
        &device,
    )
    .map_err(|_| AppError::internal("gstr3b_csv_audit"))?;
    Ok(path.to_string_lossy().into_owned())
}

// --------------------------- GSTR-1 section CSV ----------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct Gstr1SectionFileDto {
    pub section: String,
    pub file_name: String,
    pub path: String,
    pub row_count: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Gstr1SectionExportDto {
    pub period: String,
    pub directory: String,
    pub files: Vec<Gstr1SectionFileDto>,
    pub message: String,
}

const GSTR1_CSV_SECTIONS: [(&str, &str, &[&str]); 12] = [
    (
        "b2b,sez,de",
        "b2b,sez,de.csv",
        &[
            "GSTIN/UIN of Recipient",
            "Receiver Name",
            "Invoice Number",
            "Invoice date",
            "Invoice Value",
            "Place Of Supply",
            "Reverse Charge",
            "Applicable % of Tax Rate",
            "Invoice Type",
            "E-Commerce GSTIN",
            "Rate",
            "Taxable Value",
            "Cess Amount",
        ],
    ),
    (
        "b2cl",
        "b2cl.csv",
        &[
            "Invoice Number",
            "Invoice date",
            "Invoice Value",
            "Place Of Supply",
            "Applicable % of Tax Rate",
            "Rate",
            "Taxable Value",
            "Cess Amount",
            "E-Commerce GSTIN",
        ],
    ),
    (
        "b2cs",
        "b2cs.csv",
        &[
            "Type",
            "Place Of Supply",
            "Rate",
            "Applicable % of Tax Rate",
            "Taxable Value",
            "Cess Amount",
            "E-Commerce GSTIN",
        ],
    ),
    (
        "cdnr",
        "cdnr.csv",
        &[
            "GSTIN/UIN of Recipient",
            "Receiver Name",
            "Note Number",
            "Note Date",
            "Note Type",
            "Place Of Supply",
            "Reverse Charge",
            "Note Supply Type",
            "Note Value",
            "Applicable % of Tax Rate",
            "Rate",
            "Taxable Value",
            "Cess Amount",
        ],
    ),
    (
        "cdnur",
        "cdnur.csv",
        &[
            "UR Type",
            "Note Number",
            "Note Date",
            "Note Type",
            "Place Of Supply",
            "Note Value",
            "Applicable % of Tax Rate",
            "Rate",
            "Taxable Value",
            "Cess Amount",
        ],
    ),
    (
        "exp",
        "exp.csv",
        &[
            "Export Type",
            "Invoice Number",
            "Invoice date",
            "Invoice Value",
            "Port Code",
            "Shipping Bill Number",
            "Shipping Bill Date",
            "Rate",
            "Taxable Value",
            "Cess Amount",
        ],
    ),
    (
        "exemp",
        "exemp.csv",
        &[
            "Description",
            "Nil Rated Supplies",
            "Exempted(other than nil rated/non GST supply)",
            "Non-GST Supplies",
        ],
    ),
    (
        "hsn(b2b)",
        "hsn(b2b).csv",
        &[
            "HSN",
            "Description",
            "UQC",
            "Total Quantity",
            "Total Value",
            "Taxable Value",
            "Integrated Tax Amount",
            "Central Tax Amount",
            "State/UT Tax Amount",
            "Cess Amount",
            "Rate",
        ],
    ),
    (
        "hsn(b2c)",
        "hsn(b2c).csv",
        &[
            "HSN",
            "Description",
            "UQC",
            "Total Quantity",
            "Total Value",
            "Taxable Value",
            "Integrated Tax Amount",
            "Central Tax Amount",
            "State/UT Tax Amount",
            "Cess Amount",
            "Rate",
        ],
    ),
    (
        "docs",
        "docs.csv",
        &[
            "Nature of Document",
            "Sr. No. From",
            "Sr. No. To",
            "Total Number",
            "Cancelled",
        ],
    ),
    (
        "at",
        "at.csv",
        &[
            "Place Of Supply",
            "Applicable % of Tax Rate",
            "Rate",
            "Gross Advance Received",
            "Cess Amount",
        ],
    ),
    (
        "atadj",
        "atadj.csv",
        &[
            "Place Of Supply",
            "Rate",
            "Applicable % of Tax Rate",
            "Gross Advance Adjusted",
            "Cess Amount",
        ],
    ),
];

struct Gstr1Line {
    invoice_id: String,
    doc_type: String,
    doc_number: String,
    doc_date: String,
    party_name: String,
    party_gstin: String,
    buyer_type: String,
    supply_type: String,
    supplier_state: String,
    pos: String,
    is_reverse_charge: bool,
    grand_total: i64,
    supplier_registration_type: String,
    hsn: String,
    unit_code: String,
    quantity_str: String,
    gst_rate_bps: i64,
    cess_bps: i64,
    treatment: String,
    taxable: i64,
    cgst: i64,
    sgst: i64,
    igst: i64,
    cess: i64,
    line_total: i64,
    eff_supplier_state: String,
    eff_pos: String,
    eff_grand_total: i64,
    eff_doc_date: String,
}

fn gstr1_invoice_type(l: &Gstr1Line) -> &'static str {
    if l.supply_type == "deemed_export" {
        return "Deemed Exp";
    }
    match l.buyer_type.as_str() {
        "sez_with_payment" => "SEZ supplies with payment",
        "sez_without_payment" => "SEZ supplies without payment",
        _ => "Regular B2B",
    }
}

fn load_gstr1_lines(
    conn: &Connection,
    business_id: &str,
    fy: &str,
    from: &str,
    to: &str,
) -> Result<Vec<Gstr1Line>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT i.id, i.doc_type, COALESCE(i.doc_number, ''), i.doc_date,
                    i.party_name_snapshot, COALESCE(i.party_gstin_snapshot, ''),
                    i.buyer_type, COALESCE(i.supply_type, ''),
                    i.supplier_state_code, i.place_of_supply_state_code,
                    i.is_reverse_charge, i.grand_total_paise,
                    i.supplier_registration_type,
                    l.hsn_sac_snapshot, l.item_name_snapshot, l.unit_code_snapshot,
                    l.quantity_str, l.gst_rate_bps, l.cess_bps, l.treatment,
                    l.taxable_value_paise, l.cgst_paise, l.sgst_paise,
                    l.igst_paise, l.cess_paise, l.line_total_paise,
                    COALESCE(o.supplier_state_code, i.supplier_state_code),
                    COALESCE(o.place_of_supply_state_code, i.place_of_supply_state_code),
                    COALESCE(o.grand_total_paise, i.grand_total_paise),
                    COALESCE(o.doc_date, i.doc_date),
                    COALESCE(o.buyer_type, i.buyer_type)
             FROM sales_invoice_lines l
             JOIN sales_invoices i ON i.id = l.invoice_id
             LEFT JOIN sales_invoices o ON o.id = i.linked_invoice_id
             WHERE i.business_id = ?1 AND i.financial_year_id = ?2
               AND i.status = 'issued'
               AND i.doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
               AND i.doc_date BETWEEN ?3 AND ?4 AND l.is_optional = 0
             ORDER BY i.doc_type, i.doc_date, COALESCE(i.doc_number, ''), i.id, l.line_no",
        )
        .map_err(|_| AppError::internal("gstr1_csv_lines_prepare"))?;
    let rows = stmt
        .query_map(params![business_id, fy, from, to], |r| {
            Ok(Gstr1Line {
                invoice_id: r.get(0)?,
                doc_type: r.get(1)?,
                doc_number: r.get(2)?,
                doc_date: r.get(3)?,
                party_name: r.get(4)?,
                party_gstin: r.get(5)?,
                buyer_type: r.get(6)?,
                supply_type: r.get(7)?,
                supplier_state: r.get(8)?,
                pos: r.get(9)?,
                is_reverse_charge: r.get::<_, i64>(10)? != 0,
                grand_total: r.get(11)?,
                supplier_registration_type: r.get(12)?,
                hsn: r.get(13)?,
                unit_code: r.get(15)?,
                quantity_str: r.get(16)?,
                gst_rate_bps: r.get(17)?,
                cess_bps: r.get(18)?,
                treatment: r.get(19)?,
                taxable: r.get(20)?,
                cgst: r.get(21)?,
                sgst: r.get(22)?,
                igst: r.get(23)?,
                cess: r.get(24)?,
                line_total: r.get(25)?,
                eff_supplier_state: r.get(26)?,
                eff_pos: r.get(27)?,
                eff_grand_total: r.get(28)?,
                eff_doc_date: r.get(29)?,
            })
        })
        .map_err(|_| AppError::internal("gstr1_csv_lines_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("gstr1_csv_lines_collect"))?;
    Ok(rows)
}

pub fn export_gstr1_section_csvs(
    db: &Database,
    data_dir: &std::path::Path,
    input: GstfilingInput,
) -> Result<Gstr1SectionExportDto, AppError> {
    let preflight = get_gstr1_preflight(db, input.clone())?;
    if preflight.blocking_error_count > 0 {
        return Err(AppError {
            code: "GSTR1_PREFLIGHT_BLOCKED".into(),
            message: format!(
                "GSTR-1 section CSV export is refused while {} blocking pre-filing error(s) exist.",
                preflight.blocking_error_count
            ),
            fields: None,
        });
    }
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (business_id, from, to, _) = check_scope(&conn, &input)?;
    let lines = load_gstr1_lines(&conn, &business_id, &input.financial_year_id, &from, &to)?;

    // Effective-dated B2CL threshold list.
    let mut thresholds: Vec<(String, i64)> = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT effective_from, amount_paise FROM gst_thresholds
                 WHERE threshold_key = 'b2cl_invoice_value' ORDER BY effective_from ASC",
            )
            .map_err(|_| AppError::internal("gstr1_csv_threshold"))?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .map_err(|_| AppError::internal("gstr1_csv_threshold_map"))?;
        for row in rows {
            thresholds.push(row.map_err(|_| AppError::internal("gstr1_csv_threshold_row"))?);
        }
    }
    let threshold_for = |date: &str| -> Option<i64> {
        thresholds
            .iter()
            .filter(|(effective, _)| effective.as_str() <= date)
            .max_by(|a, b| a.0.cmp(&b.0))
            .map(|(_, amount)| *amount)
    };
    let is_b2cl = |supplier_state: &str, pos: &str, grand_total: i64, date: &str| -> bool {
        supplier_state != pos && threshold_for(date).is_some_and(|limit| grand_total > limit)
    };
    let regular = |l: &Gstr1Line| l.supplier_registration_type == "regular";
    let is_sales = |l: &Gstr1Line| l.doc_type == "sales_invoice";
    let is_note = |l: &Gstr1Line| l.doc_type == "credit_note" || l.doc_type == "debit_note";
    let registered = |buyer: &str| {
        matches!(
            buyer,
            "registered" | "sez_with_payment" | "sez_without_payment"
        )
    };
    let taxable_or_zero = |t: &str| matches!(t, "taxable" | "zero_rated");

    // ---- b2b,sez,de -------------------------------------------------------
    let mut b2b_rows: Vec<Vec<String>> = Vec::new();
    {
        let mut map: std::collections::BTreeMap<(String, i64, i64), (usize, i64, i64)> =
            std::collections::BTreeMap::new();
        for (idx, l) in lines.iter().enumerate() {
            if !regular(l)
                || !is_sales(l)
                || !taxable_or_zero(&l.treatment)
                || !matches!(
                    l.buyer_type.as_str(),
                    "registered" | "sez_with_payment" | "sez_without_payment"
                )
            {
                continue;
            }
            let entry = map
                .entry((l.invoice_id.clone(), l.gst_rate_bps, l.cess_bps))
                .or_insert((idx, 0, 0));
            entry.1 += l.taxable;
            entry.2 += l.cess;
        }
        for (_, (idx, taxable, cess)) in map {
            let l = &lines[idx];
            b2b_rows.push(vec![
                l.party_gstin.clone(),
                l.party_name.clone(),
                l.doc_number.clone(),
                date_dmmyy(&l.doc_date),
                money_string(l.grand_total),
                pos_label(&l.pos),
                yn(l.is_reverse_charge),
                String::new(),
                gstr1_invoice_type(l).to_owned(),
                String::new(),
                rate_percent_string(l.gst_rate_bps),
                money_string(taxable),
                money_string(cess),
            ]);
        }
    }

    // ---- b2cl -------------------------------------------------------------
    let mut b2cl_rows: Vec<Vec<String>> = Vec::new();
    {
        let mut map: std::collections::BTreeMap<(String, i64, i64), (usize, i64, i64)> =
            std::collections::BTreeMap::new();
        for (idx, l) in lines.iter().enumerate() {
            if !regular(l)
                || !is_sales(l)
                || l.treatment != "taxable"
                || l.buyer_type != "unregistered"
                || !is_b2cl(&l.supplier_state, &l.pos, l.grand_total, &l.doc_date)
            {
                continue;
            }
            let entry = map
                .entry((l.invoice_id.clone(), l.gst_rate_bps, l.cess_bps))
                .or_insert((idx, 0, 0));
            entry.1 += l.taxable;
            entry.2 += l.cess;
        }
        for (_, (idx, taxable, cess)) in map {
            let l = &lines[idx];
            b2cl_rows.push(vec![
                l.doc_number.clone(),
                date_dmmyy(&l.doc_date),
                money_string(l.grand_total),
                pos_label(&l.pos),
                String::new(),
                rate_percent_string(l.gst_rate_bps),
                money_string(taxable),
                money_string(cess),
                String::new(),
            ]);
        }
    }

    // ---- b2cs (aggregated consumer supplies; includes non-B2CL consumer notes
    // as signed adjustments) -----------------------------------------------
    let mut b2cs_map: std::collections::BTreeMap<(String, i64), (i64, i64)> =
        std::collections::BTreeMap::new();
    for l in &lines {
        if !regular(l) {
            continue;
        }
        if is_sales(l)
            && l.treatment == "taxable"
            && l.buyer_type == "unregistered"
            && !is_b2cl(&l.supplier_state, &l.pos, l.grand_total, &l.doc_date)
        {
            let e = b2cs_map
                .entry((l.pos.clone(), l.gst_rate_bps))
                .or_insert((0, 0));
            e.0 += l.taxable;
            e.1 += l.cess;
        } else if is_note(l) && l.treatment == "taxable" && !registered(&l.buyer_type) {
            let export = matches!(
                l.buyer_type.as_str(),
                "export_with_payment" | "export_without_payment"
            );
            if export {
                continue;
            }
            let b2cl_note = is_b2cl(
                &l.eff_supplier_state,
                &l.eff_pos,
                l.eff_grand_total,
                &l.eff_doc_date,
            );
            if b2cl_note {
                continue;
            }
            let sign = if l.doc_type == "credit_note" { -1 } else { 1 };
            let e = b2cs_map
                .entry((l.pos.clone(), l.gst_rate_bps))
                .or_insert((0, 0));
            e.0 += sign * l.taxable;
            e.1 += sign * l.cess;
        }
    }
    let b2cs_rows: Vec<Vec<String>> = b2cs_map
        .into_iter()
        .filter(|(_, (taxable, cess))| *taxable != 0 || *cess != 0)
        .map(|((pos, rate), (taxable, cess))| {
            vec![
                "OE".to_owned(),
                pos_label(&pos),
                rate_percent_string(rate),
                String::new(),
                money_string(taxable),
                money_string(cess),
                String::new(),
            ]
        })
        .collect();

    // ---- cdnr -------------------------------------------------------------
    let mut cdnr_rows: Vec<Vec<String>> = Vec::new();
    {
        let mut map: std::collections::BTreeMap<(String, i64, i64), (usize, i64, i64)> =
            std::collections::BTreeMap::new();
        for (idx, l) in lines.iter().enumerate() {
            if !regular(l)
                || !is_note(l)
                || !taxable_or_zero(&l.treatment)
                || !registered(&l.buyer_type)
            {
                continue;
            }
            let entry = map
                .entry((l.invoice_id.clone(), l.gst_rate_bps, l.cess_bps))
                .or_insert((idx, 0, 0));
            entry.1 += l.taxable;
            entry.2 += l.cess;
        }
        for (_, (idx, taxable, cess)) in map {
            let l = &lines[idx];
            let note_type = if l.doc_type == "credit_note" {
                "C"
            } else {
                "D"
            };
            cdnr_rows.push(vec![
                l.party_gstin.clone(),
                l.party_name.clone(),
                l.doc_number.clone(),
                date_dmmyy(&l.doc_date),
                note_type.to_owned(),
                pos_label(&l.pos),
                yn(l.is_reverse_charge),
                gstr1_invoice_type(l).to_owned(),
                money_string(l.grand_total),
                String::new(),
                rate_percent_string(l.gst_rate_bps),
                money_string(taxable),
                money_string(cess),
            ]);
        }
    }

    // ---- cdnur ------------------------------------------------------------
    let mut cdnur_rows: Vec<Vec<String>> = Vec::new();
    {
        let mut map: std::collections::BTreeMap<(String, i64, i64), (usize, i64, i64)> =
            std::collections::BTreeMap::new();
        for (idx, l) in lines.iter().enumerate() {
            if !regular(l)
                || !is_note(l)
                || !taxable_or_zero(&l.treatment)
                || registered(&l.buyer_type)
            {
                continue;
            }
            let include = match l.buyer_type.as_str() {
                "export_with_payment" | "export_without_payment" => true,
                _ => is_b2cl(
                    &l.eff_supplier_state,
                    &l.eff_pos,
                    l.eff_grand_total,
                    &l.eff_doc_date,
                ),
            };
            if !include {
                continue;
            }
            let entry = map
                .entry((l.invoice_id.clone(), l.gst_rate_bps, l.cess_bps))
                .or_insert((idx, 0, 0));
            entry.1 += l.taxable;
            entry.2 += l.cess;
        }
        for (_, (idx, taxable, cess)) in map {
            let l = &lines[idx];
            let ur_type = match l.buyer_type.as_str() {
                "export_with_payment" => "EXPWP",
                "export_without_payment" => "EXPWOP",
                _ => "B2CL",
            };
            let note_type = if l.doc_type == "credit_note" {
                "C"
            } else {
                "D"
            };
            cdnur_rows.push(vec![
                ur_type.to_owned(),
                l.doc_number.clone(),
                date_dmmyy(&l.doc_date),
                note_type.to_owned(),
                pos_label(&l.pos),
                money_string(l.grand_total),
                String::new(),
                rate_percent_string(l.gst_rate_bps),
                money_string(taxable),
                money_string(cess),
            ]);
        }
    }

    // ---- exp --------------------------------------------------------------
    let mut exp_rows: Vec<Vec<String>> = Vec::new();
    {
        let mut map: std::collections::BTreeMap<(String, i64, i64), (usize, i64, i64)> =
            std::collections::BTreeMap::new();
        for (idx, l) in lines.iter().enumerate() {
            if !regular(l)
                || !is_sales(l)
                || !taxable_or_zero(&l.treatment)
                || !matches!(
                    l.buyer_type.as_str(),
                    "export_with_payment" | "export_without_payment"
                )
            {
                continue;
            }
            let entry = map
                .entry((l.invoice_id.clone(), l.gst_rate_bps, l.cess_bps))
                .or_insert((idx, 0, 0));
            entry.1 += l.taxable;
            entry.2 += l.cess;
        }
        for (_, (idx, taxable, cess)) in map {
            let l = &lines[idx];
            let export_type = if l.buyer_type == "export_with_payment" {
                "WPAY"
            } else {
                "WOPAY"
            };
            exp_rows.push(vec![
                export_type.to_owned(),
                l.doc_number.clone(),
                date_dmmyy(&l.doc_date),
                money_string(l.grand_total),
                String::new(),
                String::new(),
                String::new(),
                rate_percent_string(l.gst_rate_bps),
                money_string(taxable),
                money_string(cess),
            ]);
        }
    }

    // ---- exemp ------------------------------------------------------------
    let mut exemp_amounts = [[0i64; 3]; 4];
    for l in &lines {
        if !regular(l) || !matches!(l.treatment.as_str(), "nil_rated" | "exempt" | "non_gst") {
            continue;
        }
        let col = match l.treatment.as_str() {
            "nil_rated" => 0,
            "exempt" => 1,
            _ => 2,
        };
        let reg = registered(&l.buyer_type);
        let inter = l.supplier_state != l.pos;
        let row = match (reg, inter) {
            (true, true) => 0,
            (true, false) => 1,
            (false, true) => 2,
            (false, false) => 3,
        };
        let sign = if l.doc_type == "credit_note" { -1 } else { 1 };
        exemp_amounts[row][col] += sign * l.taxable;
    }
    let exemp_rows: Vec<Vec<String>> = [
        "Inter-State supplies to registered persons",
        "Intra-State supplies to registered persons",
        "Inter-State supplies to unregistered persons",
        "Intra-State supplies to unregistered persons",
    ]
    .iter()
    .enumerate()
    .map(|(row, desc)| {
        vec![
            (*desc).to_owned(),
            money_string(exemp_amounts[row][0].max(0)),
            money_string(exemp_amounts[row][1].max(0)),
            money_string(exemp_amounts[row][2].max(0)),
        ]
    })
    .collect();

    // ---- hsn(b2b) / hsn(b2c) ----------------------------------------------
    type HsnKey = (String, String, i64, i64);
    type HsnTotals = (i64, i64, i64, i64, i64, i64, i64);
    let hsn_buckets = |b2b: bool| -> Vec<Vec<String>> {
        let mut map: std::collections::BTreeMap<HsnKey, HsnTotals> =
            std::collections::BTreeMap::new();
        for l in &lines {
            if !regular(l)
                || !matches!(
                    l.treatment.as_str(),
                    "taxable" | "zero_rated" | "exempt" | "nil_rated"
                )
            {
                continue;
            }
            if l.hsn.trim().is_empty() {
                continue;
            }
            let line_is_b2b = registered(&l.buyer_type);
            if line_is_b2b != b2b {
                continue;
            }
            let sign = if l.doc_type == "credit_note" { -1 } else { 1 };
            let qty = billing_core::stock::parse_quantity_thousandths(&l.quantity_str).unwrap_or(0);
            let e = map
                .entry((
                    l.hsn.clone(),
                    l.unit_code.clone(),
                    l.gst_rate_bps,
                    l.cess_bps,
                ))
                .or_insert((0, 0, 0, 0, 0, 0, 0));
            e.0 += sign * qty;
            e.1 += sign * l.line_total;
            e.2 += sign * l.taxable;
            e.3 += sign * l.igst;
            e.4 += sign * l.cgst;
            e.5 += sign * l.sgst;
            e.6 += sign * l.cess;
        }
        map.into_iter()
            .map(
                |((hsn, unit, rate, _cess_bps), (qty, total, taxable, igst, cgst, sgst, cess))| {
                    vec![
                        hsn,
                        String::new(),
                        uqc_label(&unit),
                        quantity_2dp_from_thousandths(qty),
                        money_string(total),
                        money_string(taxable),
                        money_string(igst),
                        money_string(cgst),
                        money_string(sgst),
                        money_string(cess),
                        rate_percent_string(rate),
                    ]
                },
            )
            .collect()
    };
    let hsn_b2b_rows = hsn_buckets(true);
    let hsn_b2c_rows = hsn_buckets(false);

    // ---- docs (Table 13) ---------------------------------------------------
    let mut docs_rows: Vec<Vec<String>> = Vec::new();
    {
        let mut stmt = conn
            .prepare(
                "SELECT doc_type, COALESCE(doc_number, ''), status
                 FROM sales_invoices
                 WHERE business_id = ?1 AND financial_year_id = ?2
                   AND status IN ('issued', 'cancelled')
                   AND doc_type IN ('sales_invoice', 'credit_note', 'debit_note')
                   AND doc_number IS NOT NULL AND doc_number <> ''
                   AND doc_date BETWEEN ?3 AND ?4
                 ORDER BY doc_type, doc_number",
            )
            .map_err(|_| AppError::internal("gstr1_csv_docs_prepare"))?;
        let rows = stmt
            .query_map(
                params![business_id, input.financial_year_id, from, to],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .map_err(|_| AppError::internal("gstr1_csv_docs_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("gstr1_csv_docs_collect"))?;
        let mut groups: std::collections::BTreeMap<(String, String), (String, String, u32, u32)> =
            std::collections::BTreeMap::new();
        for (doc_type, number, status) in rows {
            let prefix: String = number
                .trim_end_matches(|c: char| c.is_ascii_digit())
                .to_owned();
            let entry =
                groups
                    .entry((doc_type, prefix))
                    .or_insert((number.clone(), number.clone(), 0, 0));
            if number < entry.0 {
                entry.0 = number.clone();
            }
            if number > entry.1 {
                entry.1 = number.clone();
            }
            entry.2 += 1;
            if status == "cancelled" {
                entry.3 += 1;
            }
        }
        for ((doc_type, _), (from_no, to_no, total, cancelled)) in groups {
            let nature = match doc_type.as_str() {
                "sales_invoice" => "Invoices for outward supply",
                "credit_note" => "Credit Note",
                _ => "Debit Note",
            };
            docs_rows.push(vec![
                nature.to_owned(),
                from_no,
                to_no,
                total.to_string(),
                cancelled.to_string(),
            ]);
        }
    }

    let section_rows: Vec<(&str, Vec<Vec<String>>)> = vec![
        ("b2b,sez,de", b2b_rows),
        ("b2cl", b2cl_rows),
        ("b2cs", b2cs_rows),
        ("cdnr", cdnr_rows),
        ("cdnur", cdnur_rows),
        ("exp", exp_rows),
        ("exemp", exemp_rows),
        ("hsn(b2b)", hsn_b2b_rows),
        ("hsn(b2c)", hsn_b2c_rows),
        ("docs", docs_rows),
        ("at", Vec::new()),
        ("atadj", Vec::new()),
    ];

    let dir_root = data_dir.join("exports");
    std::fs::create_dir_all(&dir_root).map_err(|_| AppError::internal("gstr1_csv_root"))?;
    let id = uuid::Uuid::now_v7().to_string();
    let out_dir = dir_root.join(format!("gstr1-{}-{id}", input.period.trim()));
    std::fs::create_dir_all(&out_dir).map_err(|_| AppError::internal("gstr1_csv_dir"))?;
    let mut files = Vec::new();
    for ((section, file_name, headers), (_, rows)) in GSTR1_CSV_SECTIONS.iter().zip(section_rows) {
        let path = out_dir.join(file_name);
        write_csv_file(&path, headers, &rows)?;
        files.push(Gstr1SectionFileDto {
            section: (*section).to_owned(),
            file_name: (*file_name).to_owned(),
            path: path.to_string_lossy().into_owned(),
            row_count: u32::try_from(rows.len()).unwrap_or(0),
        });
    }
    let device: String = conn
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton = 1",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("device_identity"))?;
    crate::services::audit::record_audit(
        &conn,
        "report_export",
        &id,
        "create",
        Some(&device),
        None,
        Some(
            &serde_json::json!({
                "kind": "gstr1_section_csvs",
                "period": input.period.trim(),
                "files": files.iter().map(|f| f.file_name.clone()).collect::<Vec<_>>(),
            })
            .to_string(),
        ),
        &device,
    )
    .map_err(|_| AppError::internal("gstr1_csv_audit"))?;
    Ok(Gstr1SectionExportDto {
        period: input.period,
        directory: out_dir.to_string_lossy().into_owned(),
        files,
        message: "GSTR-1 section CSV files follow the official V2.2 template CSV layout for import into the Returns Offline Tool. Advance files (at, atadj) are header-only because Billify has no advance-receipt ledger. Direct portal JSON remains blocked until an official-tool-generated JSON is supplied.".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_and_threshold_rules() {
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
        assert_eq!(GSTR1_EXPORT_STATUS, "unverified");
        // The B2CL threshold is effective-dated configuration seeded by
        // migration 0039, not a hard-coded constant.
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::open(&dir.path().join("billing.sqlite")).unwrap();
        let conn = db.0.lock().unwrap();
        assert_eq!(
            b2cl_threshold_for_date(&conn, "2024-07-31").unwrap(),
            Some(25_000_000)
        );
        assert_eq!(
            b2cl_threshold_for_date(&conn, "2024-08-01").unwrap(),
            Some(10_000_000)
        );
        assert_eq!(b2cl_threshold_for_date(&conn, "2015-01-01").unwrap(), None);
    }
}
