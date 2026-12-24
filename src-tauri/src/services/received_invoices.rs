// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B12a: normalised received-invoice record (GSTR-2B-style), generic CSV/XLSX
//! import with a saved column mapping, matching against posted purchase bills,
//! IMS decision worksheet, ITC summary and supplier follow-up.
//!
//! No government portal format is parsed here. Files are untrusted input and
//! follow the same caps and preview-before-commit flow as bank statements.
//! Nothing in this module posts to journals, stock or purchase bills.

use crate::{
    db::Database,
    services::{
        AppError,
        audit::record_audit,
        banking::load_device_id,
        gstr2b_adapter::{
            GSTR2B_JSON_STATUS, IMS_FORMAT_STATUS, ImsDecisionExportRow, ParsedReceivedInvoice,
            SourceFormat, action_code, build_ims_upload_json, detect_source_format,
            parse_ims_download,
        },
        sharing,
        tabular_import::{
            TabularLimits, header_index, header_signature, normalize_header, parse_amount,
            parse_date, parse_tabular_rows,
        },
        xlsx_writer::{XlsxCell, XlsxSheet, write_xlsx},
    },
};
use billing_core::{gstin::validate_gstin, money_string};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const MAX_RECEIVED_INVOICE_BYTES: usize = super::tabular_import::MAX_IMPORT_BYTES;
const MAX_IMS_JSON_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_RECEIVED_INVOICE_ROWS: usize = 5000;

const LIMITS: TabularLimits = TabularLimits {
    label: "Received-invoice file",
    max_bytes: MAX_RECEIVED_INVOICE_BYTES,
    max_rows: MAX_RECEIVED_INVOICE_ROWS,
};

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = BTreeMap::new();
    fields.insert(field.to_owned(), message.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: "Some fields need attention.".into(),
        fields: Some(fields),
    }
}

fn validation_error(messages: Vec<String>) -> AppError {
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: messages.join(" "),
        fields: None,
    }
}

fn normalize_gstin(raw: &str) -> String {
    raw.trim().to_ascii_uppercase()
}

fn valid_gstin(raw: &str) -> bool {
    let g = normalize_gstin(raw);
    g.len() == 15 && validate_gstin(&g).is_ok()
}

/// Supplier GSTIN check for imported rows: 15 alphanumeric characters after
/// trimming and uppercasing. Checksum/PAN checks are reported by G01 offline
/// validation; a one-character typo must still import so the possible-match
/// suggestion can point it out.
fn importable_gstin(raw: &str) -> bool {
    let g = normalize_gstin(raw);
    g.len() == 15 && g.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Normalises an invoice number for matching: uppercase, remove whitespace and
/// separators (`/ \ - . _`), and strip leading zeros from every digit run.
/// `INV/001/26-27` and `inv-1-26-27` both become `INV12627`.
pub fn normalise_invoice_number(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '/' | '\\' | '-' | '.' | '_'))
        .collect::<String>()
        .to_ascii_uppercase();
    let mut out = String::with_capacity(cleaned.len());
    let mut digits = String::new();
    let flush = |digits: &mut String, out: &mut String| {
        if !digits.is_empty() {
            let trimmed = digits.trim_start_matches('0');
            out.push_str(if trimmed.is_empty() { "0" } else { trimmed });
            digits.clear();
        }
    };
    for ch in cleaned.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else {
            flush(&mut digits, &mut out);
            out.push(ch);
        }
    }
    flush(&mut digits, &mut out);
    out
}

/// Normalises a tax period to `YYYY-MM`. Accepts `YYYY-MM`, `YYYY/MM`,
/// `MM-YYYY`, `MM/YYYY`, or any date string beginning `YYYY-MM`.
pub fn normalise_tax_period(raw: &str) -> Option<String> {
    let v = raw.trim();
    if v.len() < 6 {
        return None;
    }
    let parts: Vec<&str> = v.split(['-', '/']).collect();
    let (year, month): (i32, u32) = if parts.len() >= 2 && parts[0].len() == 4 {
        (parts[0].parse().ok()?, parts[1].parse().ok()?)
    } else if parts.len() >= 2 && parts[1].len() == 4 {
        (parts[1].parse().ok()?, parts[0].parse().ok()?)
    } else {
        return None;
    };
    if !(1900..=2200).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    Some(format!("{year:04}-{month:02}"))
}

fn period_bounds(period: &str) -> Result<(String, String), AppError> {
    let Some(normalised) = normalise_tax_period(period) else {
        return Err(field_err(
            "tax_period",
            "Enter the return period as YYYY-MM.",
        ));
    };
    if normalised != period.trim() {
        return Err(field_err(
            "tax_period",
            "Enter the return period as YYYY-MM.",
        ));
    }
    let year: i32 = normalised[..4]
        .parse()
        .map_err(|_| AppError::internal("period_year"))?;
    let month: u32 = normalised[5..]
        .parse()
        .map_err(|_| AppError::internal("period_month"))?;
    let start = chrono::NaiveDate::from_ymd_opt(year, month, 1)
        .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?;
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let next_start = chrono::NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .ok_or_else(|| AppError::internal("period_next_month"))?;
    let end = next_start - chrono::Duration::days(1);
    Ok((start.to_string(), end.to_string()))
}

fn check_gstin_field(gstin: &str) -> Result<String, AppError> {
    let g = normalize_gstin(gstin);
    if !valid_gstin(&g) {
        return Err(field_err("gstin", "Enter a valid 15-character GSTIN."));
    }
    Ok(g)
}

fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

// ---------------------------------------------------------------------------
// Column mapping and preview
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Type, PartialEq, Eq)]
pub struct ReceivedInvoiceColumnMapping {
    pub gstin_col: Option<u32>,
    pub tax_period_col: Option<u32>,
    pub supplier_gstin_col: u32,
    pub supplier_name_col: Option<u32>,
    pub invoice_number_col: u32,
    pub invoice_date_col: u32,
    pub document_type_col: Option<u32>,
    pub taxable_col: u32,
    pub cgst_col: Option<u32>,
    pub sgst_col: Option<u32>,
    pub igst_col: Option<u32>,
    pub cess_col: Option<u32>,
    pub total_col: Option<u32>,
    pub itc_eligible_col: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SavedReceivedInvoiceMappingDto {
    pub id: String,
    pub name: String,
    pub header_signature: String,
    pub mapping: ReceivedInvoiceColumnMapping,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ReceivedInvoicePreviewRow {
    pub row_number: u32,
    pub supplier_gstin: String,
    pub supplier_name: Option<String>,
    pub invoice_number: String,
    pub invoice_number_normalised: String,
    pub invoice_date: String,
    pub document_type: String,
    pub taxable_value: String,
    pub cgst: String,
    pub sgst: String,
    pub igst: String,
    pub cess: String,
    pub total: String,
    pub itc_eligible: bool,
    pub valid: bool,
    pub duplicate: bool,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PreviewReceivedInvoiceInput {
    pub bytes: Vec<u8>,
    pub file_name: Option<String>,
    pub gstin: String,
    pub tax_period: Option<String>,
    pub mapping: Option<ReceivedInvoiceColumnMapping>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ReceivedInvoicePreviewResult {
    pub file_kind: String,
    pub preset: Option<String>,
    pub headers: Vec<String>,
    pub header_signature: String,
    pub mapping: Option<ReceivedInvoiceColumnMapping>,
    pub saved_mappings: Vec<SavedReceivedInvoiceMappingDto>,
    pub total_rows: u32,
    pub valid_rows: u32,
    pub duplicate_rows: u32,
    pub error_rows: u32,
    pub rows: Vec<ReceivedInvoicePreviewRow>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SaveReceivedInvoiceMappingInput {
    pub name: String,
    pub header_signature: String,
    pub mapping: ReceivedInvoiceColumnMapping,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CommitReceivedInvoiceInput {
    pub bytes: Vec<u8>,
    pub file_name: Option<String>,
    pub gstin: String,
    pub tax_period: Option<String>,
    pub mapping: ReceivedInvoiceColumnMapping,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct CommitReceivedInvoiceResult {
    pub import_id: String,
    pub row_count: u32,
    pub imported_count: u32,
    pub duplicate_count: u32,
    pub updated_count: u32,
}

/// Preset mapping for the official PurchaseRegister_Template_v2.4 layout:
/// supplier GSTIN, trade/legal name, type of inward supplies, document type,
/// document number, document date, taxable value, integrated tax, central tax,
/// state/UT tax, cess.
pub fn purchase_register_preset_mapping() -> ReceivedInvoiceColumnMapping {
    ReceivedInvoiceColumnMapping {
        gstin_col: None,
        tax_period_col: None,
        supplier_gstin_col: 0,
        supplier_name_col: Some(1),
        invoice_number_col: 4,
        invoice_date_col: 5,
        document_type_col: Some(3),
        taxable_col: 6,
        cgst_col: Some(8),
        sgst_col: Some(9),
        igst_col: Some(7),
        cess_col: Some(10),
        total_col: None,
        itc_eligible_col: None,
    }
}

/// Locates the Purchase Register v2.4 header row (row 5 in the official
/// template; meta rows 1–2 and blank rows may precede it). Returns the index
/// of the header row when the row matches the template's first header cell and
/// at least eleven columns.
fn locate_purchase_register_header(rows: &[Vec<String>]) -> Option<usize> {
    rows.iter().take(12).position(|row| {
        let Some(first) = row.first().map(|c| normalize_header(c)) else {
            return false;
        };
        let non_empty = row.iter().filter(|c| !c.trim().is_empty()).count();
        first.starts_with("gstin of supplier") && non_empty >= 11
    })
}

fn suggest_mapping(headers: &[String]) -> Option<ReceivedInvoiceColumnMapping> {
    let supplier_gstin_col = header_index(
        headers,
        &["supplier gstin", "gstin of supplier", "vendor gstin"],
    )
    .or_else(|| header_index(headers, &["supplier gstin"]))?;
    let invoice_number_col = header_index(
        headers,
        &["invoice number", "invoice no", "bill number", "bill no"],
    )
    .or_else(|| header_index(headers, &["invoice no"]))?;
    let invoice_date_col = header_index(headers, &["invoice date", "bill date", "document date"])
        .or_else(|| header_index(headers, &["invoice date"]))?;
    let taxable_col = header_index(headers, &["taxable", "taxable value"])?;
    let gstin_col = header_index(headers, &["recipient gstin", "buyer gstin", "your gstin"])
        .filter(|idx| *idx != supplier_gstin_col);
    Some(ReceivedInvoiceColumnMapping {
        gstin_col,
        tax_period_col: header_index(headers, &["tax period", "return period", "period"])
            .filter(|idx| Some(*idx) != gstin_col),
        supplier_gstin_col,
        supplier_name_col: header_index(headers, &["supplier name", "trade name", "vendor name"]),
        invoice_number_col,
        invoice_date_col,
        document_type_col: header_index(headers, &["document type", "note type", "doc type"]),
        taxable_col,
        cgst_col: header_index(headers, &["cgst", "central tax"]),
        sgst_col: header_index(headers, &["sgst", "utgst", "state tax"]),
        igst_col: header_index(headers, &["igst", "integrated tax"]),
        cess_col: header_index(headers, &["cess"]),
        total_col: header_index(
            headers,
            &[
                "invoice value",
                "invoice total",
                "total value",
                "grand total",
            ],
        )
        .filter(|idx| *idx != taxable_col),
        itc_eligible_col: header_index(headers, &["itc eligible", "eligible", "itc eligibility"]),
    })
}

fn validate_mapping(
    mapping: &ReceivedInvoiceColumnMapping,
    header_count: usize,
) -> Result<(), AppError> {
    let mut bad: Vec<String> = Vec::new();
    let check = |idx: u32, name: &str, bad: &mut Vec<String>| {
        if (idx as usize) >= header_count {
            bad.push(format!("{name} column is outside the header row."));
        }
    };
    check(mapping.supplier_gstin_col, "Supplier GSTIN", &mut bad);
    check(mapping.invoice_number_col, "Invoice number", &mut bad);
    check(mapping.invoice_date_col, "Invoice date", &mut bad);
    check(mapping.taxable_col, "Taxable value", &mut bad);
    for (opt, name) in [
        (mapping.gstin_col, "GSTIN"),
        (mapping.tax_period_col, "Tax period"),
        (mapping.supplier_name_col, "Supplier name"),
        (mapping.document_type_col, "Document type"),
        (mapping.cgst_col, "CGST"),
        (mapping.sgst_col, "SGST"),
        (mapping.igst_col, "IGST"),
        (mapping.cess_col, "Cess"),
        (mapping.total_col, "Total"),
        (mapping.itc_eligible_col, "ITC eligible"),
    ] {
        if let Some(idx) = opt {
            check(idx, name, &mut bad);
        }
    }
    if !bad.is_empty() {
        return Err(validation_error(bad));
    }
    Ok(())
}

fn cell(row: &[String], idx: Option<u32>) -> Option<&str> {
    idx.and_then(|i| row.get(i as usize)).map(|s| s.trim())
}

fn parse_document_type(raw: &str) -> Option<&'static str> {
    let norm: String = raw
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    match norm.as_str() {
        "" | "invoice" | "inv" | "taxinvoice" => Some("invoice"),
        "creditnote" | "credit" | "cn" => Some("credit_note"),
        "debitnote" | "debit" | "dn" => Some("debit_note"),
        _ => None,
    }
}

fn parse_eligible(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "yes" | "y" | "true" | "1" | "eligible" => Some(true),
        "no" | "n" | "false" | "0" | "ineligible" | "blocked" => Some(false),
        _ => None,
    }
}

#[derive(Debug, Clone)]
struct ParsedRow {
    row_number: u32,
    gstin: String,
    tax_period: String,
    document_type: String,
    supplier_gstin: String,
    supplier_name: Option<String>,
    invoice_number_raw: String,
    invoice_number_normalised: String,
    invoice_date: String,
    taxable_value_paise: i64,
    cgst_paise: i64,
    sgst_paise: i64,
    igst_paise: i64,
    cess_paise: i64,
    total_paise: i64,
    itc_eligible: bool,
    valid: bool,
    duplicate: bool,
    errors: Vec<String>,
}

impl ParsedRow {
    fn source_key(&self) -> String {
        sha256_hex(&format!(
            "{}|{}|{}|{}|{}|{}",
            self.gstin,
            self.tax_period,
            self.supplier_gstin,
            self.invoice_number_normalised,
            self.document_type,
            self.invoice_date
        ))
    }

    fn fingerprint(&self) -> String {
        sha256_hex(&format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            self.source_key(),
            self.taxable_value_paise,
            self.cgst_paise,
            self.sgst_paise,
            self.igst_paise,
            self.cess_paise,
            self.total_paise,
            i64::from(self.itc_eligible),
            self.supplier_name.as_deref().unwrap_or(""),
            self.invoice_number_raw
        ))
    }

    fn to_parsed(&self) -> ParsedReceivedInvoice {
        ParsedReceivedInvoice {
            gstin: self.gstin.clone(),
            tax_period: self.tax_period.clone(),
            document_type: self.document_type.clone(),
            supplier_gstin: self.supplier_gstin.clone(),
            supplier_name: self.supplier_name.clone(),
            invoice_number_raw: self.invoice_number_raw.clone(),
            invoice_date: self.invoice_date.clone(),
            taxable_value_paise: self.taxable_value_paise,
            cgst_paise: self.cgst_paise,
            sgst_paise: self.sgst_paise,
            igst_paise: self.igst_paise,
            cess_paise: self.cess_paise,
            total_paise: self.total_paise,
            itc_eligible: self.itc_eligible,
        }
    }
}

fn parse_rows(
    rows: &[Vec<String>],
    mapping: &ReceivedInvoiceColumnMapping,
    gstin: &str,
    default_period: Option<&str>,
    existing: &HashMap<String, String>,
) -> Vec<ParsedRow> {
    let mut out: Vec<ParsedRow> = Vec::new();
    for (idx, row) in rows.iter().enumerate().skip(1) {
        let row_number = u32::try_from(idx).unwrap_or(u32::MAX);
        let mut errors: Vec<String> = Vec::new();

        // GSTIN column: when mapped and non-empty it must match the selected GSTIN.
        if let Some(raw) = cell(row, mapping.gstin_col).filter(|s| !s.is_empty())
            && normalize_gstin(raw) != gstin
        {
            errors.push(format!(
                "Row {row_number}: GSTIN '{raw}' does not match the selected GSTIN."
            ));
        }
        // Tax period: mapped column wins; otherwise the import-level period.
        let period_raw = cell(row, mapping.tax_period_col).filter(|s| !s.is_empty());
        let period = match (period_raw, default_period) {
            (Some(raw), _) => match normalise_tax_period(raw) {
                Some(p) => p,
                None => {
                    errors.push(format!("Row {row_number}: invalid tax period '{raw}'."));
                    String::new()
                }
            },
            (None, Some(default)) => default.to_owned(),
            (None, None) => {
                errors.push(format!("Row {row_number}: tax period is required."));
                String::new()
            }
        };

        let supplier_gstin_raw = cell(row, Some(mapping.supplier_gstin_col)).unwrap_or("");
        let supplier_gstin = normalize_gstin(supplier_gstin_raw);
        if !importable_gstin(&supplier_gstin) {
            errors.push(format!(
                "Row {row_number}: invalid supplier GSTIN '{supplier_gstin_raw}'."
            ));
        }
        let supplier_name = cell(row, mapping.supplier_name_col)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let invoice_number_raw = cell(row, Some(mapping.invoice_number_col))
            .unwrap_or("")
            .to_owned();
        let invoice_number_normalised = normalise_invoice_number(&invoice_number_raw);
        if invoice_number_normalised.is_empty() {
            errors.push(format!("Row {row_number}: invoice number is required."));
        }
        let raw_date = cell(row, Some(mapping.invoice_date_col)).unwrap_or("");
        let invoice_date = match parse_date(raw_date) {
            Some(d) => d,
            None => {
                errors.push(format!(
                    "Row {row_number}: unrecognised invoice date '{raw_date}'."
                ));
                String::new()
            }
        };
        let document_type = match mapping.document_type_col {
            Some(col) => match parse_document_type(cell(row, Some(col)).unwrap_or("")) {
                Some(t) => t.to_owned(),
                None => {
                    errors.push(format!(
                        "Row {row_number}: unknown document type '{}'.",
                        cell(row, Some(col)).unwrap_or("")
                    ));
                    "invoice".to_owned()
                }
            },
            None => "invoice".to_owned(),
        };

        let amount =
            |col: Option<u32>, name: &str, required: bool, errors: &mut Vec<String>| -> i64 {
                let raw = cell(row, col).unwrap_or("");
                if raw.is_empty() {
                    if required {
                        errors.push(format!("Row {row_number}: {name} is required."));
                    }
                    return 0;
                }
                match parse_amount(raw) {
                    Some(v) if v >= 0 => v,
                    Some(_) => {
                        errors.push(format!("Row {row_number}: {name} cannot be negative."));
                        0
                    }
                    None => {
                        errors.push(format!("Row {row_number}: invalid {name} '{raw}'."));
                        0
                    }
                }
            };
        let taxable = amount(
            Some(mapping.taxable_col),
            "taxable value",
            true,
            &mut errors,
        );
        let cgst = amount(mapping.cgst_col, "CGST", false, &mut errors);
        let sgst = amount(mapping.sgst_col, "SGST", false, &mut errors);
        let igst = amount(mapping.igst_col, "IGST", false, &mut errors);
        let cess = amount(mapping.cess_col, "cess", false, &mut errors);
        let computed_total = taxable
            .saturating_add(cgst)
            .saturating_add(sgst)
            .saturating_add(igst)
            .saturating_add(cess);
        let total = match mapping.total_col {
            Some(_) => amount(mapping.total_col, "invoice total", false, &mut errors),
            None => computed_total,
        };
        let itc_eligible = match mapping.itc_eligible_col {
            Some(col) => match parse_eligible(cell(row, Some(col)).unwrap_or("")) {
                Some(v) => v,
                None => {
                    errors.push(format!(
                        "Row {row_number}: invalid ITC eligibility '{}'.",
                        cell(row, Some(col)).unwrap_or("")
                    ));
                    true
                }
            },
            None => true,
        };

        let mut parsed = ParsedRow {
            row_number,
            gstin: gstin.to_owned(),
            tax_period: period,
            document_type,
            supplier_gstin,
            supplier_name,
            invoice_number_raw,
            invoice_number_normalised,
            invoice_date,
            taxable_value_paise: taxable,
            cgst_paise: cgst,
            sgst_paise: sgst,
            igst_paise: igst,
            cess_paise: cess,
            total_paise: total,
            itc_eligible,
            valid: errors.is_empty(),
            duplicate: false,
            errors,
        };
        if parsed.valid
            && existing
                .get(&parsed.source_key())
                .is_some_and(|fp| *fp == parsed.fingerprint())
        {
            parsed.duplicate = true;
        }
        out.push(parsed);
    }
    out
}

fn saved_mappings(conn: &Connection) -> Result<Vec<SavedReceivedInvoiceMappingDto>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, header_signature, mapping_json
             FROM received_invoice_mappings ORDER BY updated_at DESC",
        )
        .map_err(|_| AppError::internal("ri_mapping_list_prepare"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })
        .map_err(|_| AppError::internal("ri_mapping_list"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("ri_mapping_list_collect"))?;
    let mut out = Vec::with_capacity(rows.len());
    for (id, name, signature, json) in rows {
        if let Ok(mapping) = serde_json::from_str::<ReceivedInvoiceColumnMapping>(&json) {
            out.push(SavedReceivedInvoiceMappingDto {
                id,
                name,
                header_signature: signature,
                mapping,
            });
        }
    }
    Ok(out)
}

fn existing_fingerprints(
    conn: &Connection,
    gstin: &str,
) -> Result<HashMap<String, String>, AppError> {
    let mut stmt = conn
        .prepare("SELECT source_key, fingerprint FROM received_invoices WHERE gstin = ?1")
        .map_err(|_| AppError::internal("ri_fp_prepare"))?;
    let rows = stmt
        .query_map([gstin], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|_| AppError::internal("ri_fp_map"))?
        .collect::<Result<HashMap<_, _>, _>>()
        .map_err(|_| AppError::internal("ri_fp_collect"))?;
    Ok(rows)
}

pub fn preview_received_invoice_import(
    db: &Database,
    input: PreviewReceivedInvoiceInput,
) -> Result<ReceivedInvoicePreviewResult, AppError> {
    let gstin = check_gstin_field(&input.gstin)?;
    let default_period = match input
        .tax_period
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => Some(
            normalise_tax_period(raw)
                .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?,
        ),
        None => None,
    };
    match detect_source_format(input.file_name.as_deref(), &input.bytes)? {
        SourceFormat::Tabular => {}
        SourceFormat::OfficialIms => {
            return Err(field_err(
                "bytes",
                "This is an IMS Offline Utility download JSON. Use the IMS JSON import instead.",
            ));
        }
        SourceFormat::OfficialGstr2b => {
            return Err(AppError {
                code: "GST_FORMAT_UNVERIFIED".into(),
                message: "No official GSTR-2B portal JSON format has been verified. Use the generic CSV/XLSX import or the IMS utility JSON import.".into(),
                fields: None,
            });
        }
    }
    let (kind, mut rows) = parse_tabular_rows(input.file_name.as_deref(), &input.bytes, LIMITS)?;
    let mut preset: Option<String> = None;
    if let Some(header_idx) = locate_purchase_register_header(&rows) {
        if header_idx > 0 {
            rows = rows.split_off(header_idx);
        }
        preset = Some("purchase_register_v2_4".into());
    }
    let headers: Vec<String> = rows[0].iter().map(|s| s.trim().to_owned()).collect();
    let signature = header_signature(&headers);
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mappings = saved_mappings(&conn)?;
    let mapping = match input.mapping {
        Some(m) => Some(m),
        None => mappings
            .iter()
            .find(|m| m.header_signature == signature)
            .map(|m| m.mapping.clone())
            .or_else(|| {
                if preset.is_some() {
                    Some(purchase_register_preset_mapping())
                } else {
                    suggest_mapping(&headers)
                }
            }),
    };
    let Some(mapping) = mapping else {
        return Ok(ReceivedInvoicePreviewResult {
            file_kind: kind.into(),
            preset,
            headers,
            header_signature: signature,
            mapping: None,
            saved_mappings: mappings,
            total_rows: 0,
            valid_rows: 0,
            duplicate_rows: 0,
            error_rows: 0,
            rows: vec![],
        });
    };
    validate_mapping(&mapping, headers.len())?;
    if default_period.is_none() && mapping.tax_period_col.is_none() {
        return Err(field_err(
            "tax_period",
            "Enter the return period as YYYY-MM or map a tax period column.",
        ));
    }
    let existing = existing_fingerprints(&conn, &gstin)?;
    let parsed = parse_rows(
        &rows,
        &mapping,
        &gstin,
        default_period.as_deref(),
        &existing,
    );
    let total_rows = u32::try_from(parsed.len()).unwrap_or(0);
    let valid_rows = u32::try_from(parsed.iter().filter(|r| r.valid).count()).unwrap_or(0);
    let duplicate_rows =
        u32::try_from(parsed.iter().filter(|r| r.valid && r.duplicate).count()).unwrap_or(0);
    let error_rows = total_rows.saturating_sub(valid_rows);
    let preview_rows = parsed
        .iter()
        .map(|r| ReceivedInvoicePreviewRow {
            row_number: r.row_number,
            supplier_gstin: r.supplier_gstin.clone(),
            supplier_name: r.supplier_name.clone(),
            invoice_number: r.invoice_number_raw.clone(),
            invoice_number_normalised: r.invoice_number_normalised.clone(),
            invoice_date: r.invoice_date.clone(),
            document_type: r.document_type.clone(),
            taxable_value: money_string(r.taxable_value_paise),
            cgst: money_string(r.cgst_paise),
            sgst: money_string(r.sgst_paise),
            igst: money_string(r.igst_paise),
            cess: money_string(r.cess_paise),
            total: money_string(r.total_paise),
            itc_eligible: r.itc_eligible,
            valid: r.valid,
            duplicate: r.duplicate,
            errors: r.errors.clone(),
        })
        .collect();
    Ok(ReceivedInvoicePreviewResult {
        file_kind: kind.into(),
        preset,
        headers,
        header_signature: signature,
        mapping: Some(mapping),
        saved_mappings: mappings,
        total_rows,
        valid_rows,
        duplicate_rows,
        error_rows,
        rows: preview_rows,
    })
}

pub fn save_received_invoice_mapping(
    db: &Database,
    input: SaveReceivedInvoiceMappingInput,
) -> Result<SavedReceivedInvoiceMappingDto, AppError> {
    let name = input.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(field_err(
            "name",
            "Enter a mapping name (1–120 characters).",
        ));
    }
    let mapping_json = serde_json::to_string(&input.mapping)
        .map_err(|_| AppError::internal("ri_mapping_serialize"))?;
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("ri_save_mapping_tx"))?;
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO received_invoice_mappings (
            id, name, header_signature, mapping_json, device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![
            id,
            name,
            input.header_signature.trim(),
            mapping_json,
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("ri_save_mapping_insert"))?;
    record_audit(
        &tx,
        "received_invoice_mappings",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({ "name": name, "header_signature": input.header_signature })
                .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("ri_save_mapping_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("ri_save_mapping_commit"))?;
    saved_mappings(&conn)?
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| AppError::internal("ri_save_mapping_load"))
}

/// Single write path for normalised received invoices. The generic CSV/XLSX
/// importer and any future official parser (B12b) both call this inside their
/// own transaction. Existing rows with the same source key are updated in
/// place, and IMS decisions are never touched.
pub struct ImportContext<'a> {
    pub gstin: &'a str,
    pub tax_period: &'a str,
    pub file_name: Option<&'a str>,
    pub file_kind: &'a str,
    pub mapping_json: &'a str,
    pub dev_id: &'a str,
    pub now: &'a str,
}

pub fn import_normalised_rows_tx(
    tx: &Connection,
    ctx: &ImportContext<'_>,
    rows: &[ParsedReceivedInvoice],
) -> Result<CommitReceivedInvoiceResult, AppError> {
    let ImportContext {
        gstin,
        tax_period,
        file_name,
        file_kind,
        mapping_json,
        dev_id,
        now,
    } = *ctx;
    let mut parsed: Vec<ParsedRow> = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        let norm_no = normalise_invoice_number(&row.invoice_number_raw);
        let total = row.total_paise;
        parsed.push(ParsedRow {
            row_number: u32::try_from(idx + 1).unwrap_or(u32::MAX),
            gstin: row.gstin.clone(),
            tax_period: row.tax_period.clone(),
            document_type: row.document_type.clone(),
            supplier_gstin: normalize_gstin(&row.supplier_gstin),
            supplier_name: row.supplier_name.clone(),
            invoice_number_raw: row.invoice_number_raw.trim().to_owned(),
            invoice_number_normalised: norm_no,
            invoice_date: row.invoice_date.clone(),
            taxable_value_paise: row.taxable_value_paise,
            cgst_paise: row.cgst_paise,
            sgst_paise: row.sgst_paise,
            igst_paise: row.igst_paise,
            cess_paise: row.cess_paise,
            total_paise: total,
            itc_eligible: row.itc_eligible,
            valid: true,
            duplicate: false,
            errors: vec![],
        });
    }

    let import_id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO received_invoice_imports (
            id, gstin, tax_period, file_name, file_kind, mapping_json,
            row_count, imported_count, duplicate_count, updated_count, device_id, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, 0, 0, ?8, ?9)",
        params![
            import_id,
            gstin,
            tax_period,
            file_name.map(str::trim).filter(|s| !s.is_empty()),
            file_kind,
            mapping_json,
            i64::try_from(parsed.len()).unwrap_or(0),
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("ri_import_insert"))?;

    let mut imported_count: u32 = 0;
    let mut duplicate_count: u32 = 0;
    let mut updated_count: u32 = 0;
    // Repeated source documents inside one portal file are kept as distinct
    // rows (`<source_key>#2`, ...) so the duplicate watch can flag them for
    // review; the first occurrence keeps the plain source key. Re-importing
    // the same file produces the same keys, so it stays idempotent.
    let mut occurrences: HashMap<String, u32> = HashMap::new();
    for row in &parsed {
        let base_key = row.source_key();
        let occurrence = occurrences.entry(base_key.clone()).or_insert(0);
        *occurrence += 1;
        let key = if *occurrence == 1 {
            base_key
        } else {
            format!("{base_key}#{occurrence}")
        };
        let fp = row.fingerprint();
        let existing: Option<(String, String)> = tx
            .query_row(
                "SELECT id, fingerprint FROM received_invoices WHERE gstin = ?1 AND source_key = ?2",
                params![row.gstin, key],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("ri_existing_lookup"))?;
        match existing {
            Some((_, existing_fp)) if existing_fp == fp => {
                duplicate_count += 1;
            }
            Some((existing_id, _)) => {
                tx.execute(
                    "UPDATE received_invoices SET
                        import_id = ?1, tax_period = ?2, document_type = ?3,
                        supplier_gstin = ?4, supplier_name = ?5,
                        invoice_number_raw = ?6, invoice_number_normalised = ?7,
                        invoice_date = ?8, taxable_value_paise = ?9, cgst_paise = ?10,
                        sgst_paise = ?11, igst_paise = ?12, cess_paise = ?13,
                        total_paise = ?14, itc_eligible = ?15, fingerprint = ?16, updated_at = ?17
                     WHERE id = ?18",
                    params![
                        import_id,
                        row.tax_period,
                        row.document_type,
                        row.supplier_gstin,
                        row.supplier_name,
                        row.invoice_number_raw,
                        row.invoice_number_normalised,
                        row.invoice_date,
                        row.taxable_value_paise,
                        row.cgst_paise,
                        row.sgst_paise,
                        row.igst_paise,
                        row.cess_paise,
                        row.total_paise,
                        i64::from(row.itc_eligible),
                        fp,
                        now,
                        existing_id,
                    ],
                )
                .map_err(|_| AppError::internal("ri_update"))?;
                updated_count += 1;
            }
            None => {
                let row_id = uuid::Uuid::now_v7().to_string();
                tx.execute(
                    "INSERT INTO received_invoices (
                        id, import_id, gstin, tax_period, document_type, supplier_gstin,
                        supplier_name, invoice_number_raw, invoice_number_normalised,
                        invoice_date, taxable_value_paise, cgst_paise, sgst_paise,
                        igst_paise, cess_paise, total_paise, itc_eligible,
                        source_key, fingerprint, device_id, created_at, updated_at
                     ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                        ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?21
                     )",
                    params![
                        row_id,
                        import_id,
                        row.gstin,
                        row.tax_period,
                        row.document_type,
                        row.supplier_gstin,
                        row.supplier_name,
                        row.invoice_number_raw,
                        row.invoice_number_normalised,
                        row.invoice_date,
                        row.taxable_value_paise,
                        row.cgst_paise,
                        row.sgst_paise,
                        row.igst_paise,
                        row.cess_paise,
                        row.total_paise,
                        i64::from(row.itc_eligible),
                        key,
                        fp,
                        dev_id,
                        now,
                    ],
                )
                .map_err(|_| AppError::internal("ri_insert"))?;
                imported_count += 1;
            }
        }
    }

    tx.execute(
        "UPDATE received_invoice_imports
         SET imported_count = ?1, duplicate_count = ?2, updated_count = ?3
         WHERE id = ?4",
        params![imported_count, duplicate_count, updated_count, import_id],
    )
    .map_err(|_| AppError::internal("ri_import_update_counts"))?;
    record_audit(
        tx,
        "received_invoice_imports",
        &import_id,
        "create",
        Some(dev_id),
        None,
        Some(
            &serde_json::json!({
                "gstin": gstin,
                "tax_period": tax_period,
                "row_count": parsed.len(),
                "imported_count": imported_count,
                "duplicate_count": duplicate_count,
                "updated_count": updated_count,
            })
            .to_string(),
        ),
        dev_id,
    )
    .map_err(|_| AppError::internal("ri_import_audit"))?;
    Ok(CommitReceivedInvoiceResult {
        import_id,
        row_count: u32::try_from(parsed.len()).unwrap_or(0),
        imported_count,
        duplicate_count,
        updated_count,
    })
}

pub fn commit_received_invoice_import(
    db: &Database,
    input: CommitReceivedInvoiceInput,
) -> Result<CommitReceivedInvoiceResult, AppError> {
    let gstin = check_gstin_field(&input.gstin)?;
    let default_period = match input
        .tax_period
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => Some(
            normalise_tax_period(raw)
                .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?,
        ),
        None => None,
    };
    match detect_source_format(input.file_name.as_deref(), &input.bytes)? {
        SourceFormat::Tabular => {}
        SourceFormat::OfficialIms => {
            return Err(field_err(
                "bytes",
                "This is an IMS Offline Utility download JSON. Use the IMS JSON import instead.",
            ));
        }
        SourceFormat::OfficialGstr2b => {
            return Err(AppError {
                code: "GST_FORMAT_UNVERIFIED".into(),
                message: "No official GSTR-2B portal JSON format has been verified. Use the generic CSV/XLSX import or the IMS utility JSON import.".into(),
                fields: None,
            });
        }
    }
    let (kind, mut rows) = parse_tabular_rows(input.file_name.as_deref(), &input.bytes, LIMITS)?;
    if let Some(header_idx) = locate_purchase_register_header(&rows)
        && header_idx > 0
    {
        rows = rows.split_off(header_idx);
    }
    let headers: Vec<String> = rows[0].iter().map(|s| s.trim().to_owned()).collect();
    validate_mapping(&input.mapping, headers.len())?;
    if default_period.is_none() && input.mapping.tax_period_col.is_none() {
        return Err(field_err(
            "tax_period",
            "Enter the return period as YYYY-MM or map a tax period column.",
        ));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("ri_commit_tx"))?;
    let existing = existing_fingerprints(&tx, &gstin)?;
    let parsed = parse_rows(
        &rows,
        &input.mapping,
        &gstin,
        default_period.as_deref(),
        &existing,
    );
    if let Some(bad) = parsed.iter().find(|r| !r.valid) {
        return Err(validation_error(bad.errors.clone()));
    }
    let effective_period = default_period
        .clone()
        .or_else(|| parsed.first().map(|r| r.tax_period.clone()))
        .unwrap_or_default();
    let parsed_rows: Vec<ParsedReceivedInvoice> = parsed.iter().map(ParsedRow::to_parsed).collect();
    let mapping_json =
        serde_json::to_string(&input.mapping).map_err(|_| AppError::internal("ri_mapping_json"))?;
    let result = import_normalised_rows_tx(
        &tx,
        &ImportContext {
            gstin: &gstin,
            tax_period: &effective_period,
            file_name: input.file_name.as_deref(),
            file_kind: kind,
            mapping_json: &mapping_json,
            dev_id: &dev_id,
            now: &now,
        },
        &parsed_rows,
    )?;
    tx.commit()
        .map_err(|_| AppError::internal("ri_commit_commit"))?;
    Ok(result)
}

// ---------------------------------------------------------------------------
// Reads, matching, IMS decisions, ITC summary, follow-ups
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct ReceivedInvoiceDto {
    pub id: String,
    pub import_id: String,
    pub gstin: String,
    pub tax_period: String,
    pub document_type: String,
    pub supplier_gstin: String,
    pub supplier_name: Option<String>,
    pub invoice_number: String,
    pub invoice_number_normalised: String,
    pub invoice_date: String,
    pub taxable_value: String,
    pub cgst: String,
    pub sgst: String,
    pub igst: String,
    pub cess: String,
    pub total: String,
    pub itc_eligible: bool,
    pub source_key: String,
    pub ims_status: Option<String>,
    pub ims_reason: Option<String>,
    pub ims_decided_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListReceivedInvoicesInput {
    pub gstin: String,
    pub tax_period: String,
    pub bucket: Option<String>,
}

fn load_received_invoices(
    conn: &Connection,
    gstin: &str,
    period: &str,
) -> Result<Vec<ReceivedInvoiceDto>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT r.id, r.import_id, r.gstin, r.tax_period, r.document_type,
                    r.supplier_gstin, r.supplier_name, r.invoice_number_raw,
                    r.invoice_number_normalised, r.invoice_date, r.taxable_value_paise,
                    r.cgst_paise, r.sgst_paise, r.igst_paise, r.cess_paise, r.total_paise,
                    r.itc_eligible, r.source_key, d.status, d.reason, d.decided_at
             FROM received_invoices r
             LEFT JOIN ims_decisions d
               ON d.gstin = r.gstin AND d.tax_period = r.tax_period AND d.source_key = r.source_key
             WHERE r.gstin = ?1 AND r.tax_period = ?2
             ORDER BY r.invoice_date ASC, r.supplier_gstin ASC, r.invoice_number_normalised ASC",
        )
        .map_err(|_| AppError::internal("ri_list_prepare"))?;
    let rows = stmt
        .query_map(params![gstin, period], |r| {
            Ok(ReceivedInvoiceDto {
                id: r.get(0)?,
                import_id: r.get(1)?,
                gstin: r.get(2)?,
                tax_period: r.get(3)?,
                document_type: r.get(4)?,
                supplier_gstin: r.get(5)?,
                supplier_name: r.get(6)?,
                invoice_number: r.get(7)?,
                invoice_number_normalised: r.get(8)?,
                invoice_date: r.get(9)?,
                taxable_value: money_string(r.get::<_, i64>(10)?),
                cgst: money_string(r.get::<_, i64>(11)?),
                sgst: money_string(r.get::<_, i64>(12)?),
                igst: money_string(r.get::<_, i64>(13)?),
                cess: money_string(r.get::<_, i64>(14)?),
                total: money_string(r.get::<_, i64>(15)?),
                itc_eligible: r.get::<_, i64>(16)? != 0,
                source_key: r.get(17)?,
                ims_status: r.get(18)?,
                ims_reason: r.get(19)?,
                ims_decided_at: r.get(20)?,
            })
        })
        .map_err(|_| AppError::internal("ri_list_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("ri_list_collect"))?;
    Ok(rows)
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct FieldDifferenceDto {
    pub field: String,
    pub in_2b: String,
    pub in_books: String,
    pub difference: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ReconciliationRowDto {
    /// `matched` | `mismatch` | `only_in_2b` | `only_in_books`
    pub bucket: String,
    pub supplier_gstin: String,
    pub supplier_name: String,
    pub invoice_number_2b: Option<String>,
    pub invoice_number_books: Option<String>,
    pub invoice_number_normalised: Option<String>,
    pub invoice_date_2b: Option<String>,
    pub invoice_date_books: Option<String>,
    pub received_invoice_id: Option<String>,
    pub purchase_bill_id: Option<String>,
    pub purchase_bill_number: Option<String>,
    pub taxable_2b: Option<String>,
    pub taxable_books: Option<String>,
    pub cgst_2b: Option<String>,
    pub cgst_books: Option<String>,
    pub sgst_2b: Option<String>,
    pub sgst_books: Option<String>,
    pub igst_2b: Option<String>,
    pub igst_books: Option<String>,
    pub cess_2b: Option<String>,
    pub cess_books: Option<String>,
    pub total_2b: Option<String>,
    pub total_books: Option<String>,
    pub differences: Vec<FieldDifferenceDto>,
    /// Differences that fall within the configured tolerance. The row stays
    /// in `matched` (or the appropriate bucket) but is flagged separately.
    pub minor_difference: bool,
    pub minor_differences: Vec<FieldDifferenceDto>,
    pub source_key: Option<String>,
    pub ims_status: Option<String>,
    pub ims_reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ReconciliationInput {
    pub gstin: String,
    pub tax_period: String,
    pub date_tolerance_days: Option<u32>,
    pub amount_tolerance_paise: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Gstr2bToleranceDto {
    pub amount_tolerance_paise: u32,
    pub date_tolerance_days: u32,
    pub updated_by: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetGstr2bToleranceInput {
    pub amount_tolerance_paise: u32,
    pub date_tolerance_days: u32,
}

fn load_tolerance(conn: &Connection) -> Result<Gstr2bToleranceDto, AppError> {
    conn.query_row(
        "SELECT amount_tolerance_paise, date_tolerance_days, updated_by, updated_at
         FROM gstr2b_tolerance_settings WHERE singleton = 1",
        [],
        |r| {
            Ok(Gstr2bToleranceDto {
                amount_tolerance_paise: u32::try_from(r.get::<_, i64>(0)?).unwrap_or(0),
                date_tolerance_days: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                updated_by: r.get(2)?,
                updated_at: r.get(3)?,
            })
        },
    )
    .map_err(|_| AppError::internal("ri_tolerance_load"))
}

pub fn get_gstr2b_tolerance_settings(db: &Database) -> Result<Gstr2bToleranceDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    load_tolerance(&conn)
}

pub fn set_gstr2b_tolerance_settings(
    db: &Database,
    input: SetGstr2bToleranceInput,
) -> Result<Gstr2bToleranceDto, AppError> {
    if input.amount_tolerance_paise > 100_000_000 {
        return Err(field_err(
            "amount_tolerance_paise",
            "Amount tolerance must be 10 lakh rupees or less.",
        ));
    }
    if input.date_tolerance_days > 366 {
        return Err(field_err(
            "date_tolerance_days",
            "Date tolerance must be 366 days or less.",
        ));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let actor = crate::services::auth::current_actor().unwrap_or_else(|| dev_id.clone());
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("ri_tolerance_tx"))?;
    let before = load_tolerance(&tx)?;
    tx.execute(
        "UPDATE gstr2b_tolerance_settings
         SET amount_tolerance_paise = ?1, date_tolerance_days = ?2,
             updated_by = ?3, updated_at = ?4
         WHERE singleton = 1",
        params![
            i64::from(input.amount_tolerance_paise),
            i64::from(input.date_tolerance_days),
            actor,
            now,
        ],
    )
    .map_err(|_| AppError::internal("ri_tolerance_update"))?;
    record_audit(
        &tx,
        "gstr2b_tolerance_settings",
        "1",
        "update",
        Some(&actor),
        Some(
            &serde_json::json!({
                "amount_tolerance_paise": before.amount_tolerance_paise,
                "date_tolerance_days": before.date_tolerance_days,
            })
            .to_string(),
        ),
        Some(
            &serde_json::json!({
                "amount_tolerance_paise": input.amount_tolerance_paise,
                "date_tolerance_days": input.date_tolerance_days,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("ri_tolerance_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("ri_tolerance_commit"))?;
    load_tolerance(&conn)
}

struct BookBill {
    id: String,
    doc_number: Option<String>,
    doc_type: String,
    vendor_gstin: String,
    vendor_name: String,
    invoice_number_raw: String,
    invoice_number_normalised: String,
    invoice_date: String,
    taxable: i64,
    cgst: i64,
    sgst: i64,
    igst: i64,
    cess: i64,
    total: i64,
}

fn load_book_bills(conn: &Connection, from: &str, to: &str) -> Result<Vec<BookBill>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, doc_number, doc_type, COALESCE(vendor_gstin_snapshot, ''),
                    vendor_name_snapshot, vendor_invoice_no, vendor_invoice_date,
                    total_taxable_paise, total_cgst_paise, total_sgst_paise,
                    total_igst_paise, total_cess_paise, grand_total_paise
             FROM purchase_bills
             WHERE status = 'posted' AND doc_type IN ('purchase_bill', 'purchase_return')
               AND vendor_invoice_date BETWEEN ?1 AND ?2
             ORDER BY vendor_invoice_date ASC, id ASC",
        )
        .map_err(|_| AppError::internal("ri_book_prepare"))?;
    let rows = stmt
        .query_map(params![from, to], |r| {
            let raw: String = r.get(5)?;
            Ok(BookBill {
                id: r.get(0)?,
                doc_number: r.get(1)?,
                doc_type: r.get(2)?,
                vendor_gstin: normalize_gstin(&r.get::<_, String>(3)?),
                vendor_name: r.get(4)?,
                invoice_number_normalised: normalise_invoice_number(&raw),
                invoice_number_raw: raw,
                invoice_date: r.get(6)?,
                taxable: r.get(7)?,
                cgst: r.get(8)?,
                sgst: r.get(9)?,
                igst: r.get(10)?,
                cess: r.get(11)?,
                total: r.get(12)?,
            })
        })
        .map_err(|_| AppError::internal("ri_book_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("ri_book_collect"))?;
    Ok(rows)
}

fn days_between(a: &str, b: &str) -> i64 {
    match (
        chrono::NaiveDate::parse_from_str(a, "%Y-%m-%d"),
        chrono::NaiveDate::parse_from_str(b, "%Y-%m-%d"),
    ) {
        (Ok(da), Ok(db)) => (da - db).num_days(),
        _ => i64::MAX,
    }
}

fn parse_money_value(s: &str) -> i64 {
    billing_core::parse_money(s).unwrap_or(0)
}

fn compare_amounts(
    field: &str,
    in_2b: i64,
    in_books: i64,
    tolerance: i64,
    diffs: &mut Vec<FieldDifferenceDto>,
    minor_diffs: &mut Vec<FieldDifferenceDto>,
) {
    let delta = in_2b - in_books;
    if delta == 0 {
        return;
    }
    let difference = FieldDifferenceDto {
        field: field.to_owned(),
        in_2b: money_string(in_2b),
        in_books: money_string(in_books),
        difference: money_string(delta),
    };
    if delta.abs() > tolerance {
        diffs.push(difference);
    } else {
        minor_diffs.push(difference);
    }
}

fn empty_row(bucket: &str, supplier_gstin: &str, supplier_name: &str) -> ReconciliationRowDto {
    ReconciliationRowDto {
        bucket: bucket.to_owned(),
        supplier_gstin: supplier_gstin.to_owned(),
        supplier_name: supplier_name.to_owned(),
        invoice_number_2b: None,
        invoice_number_books: None,
        invoice_number_normalised: None,
        invoice_date_2b: None,
        invoice_date_books: None,
        received_invoice_id: None,
        purchase_bill_id: None,
        purchase_bill_number: None,
        taxable_2b: None,
        taxable_books: None,
        cgst_2b: None,
        cgst_books: None,
        sgst_2b: None,
        sgst_books: None,
        igst_2b: None,
        igst_books: None,
        cess_2b: None,
        cess_books: None,
        total_2b: None,
        total_books: None,
        differences: vec![],
        minor_difference: false,
        minor_differences: vec![],
        source_key: None,
        ims_status: None,
        ims_reason: None,
    }
}

fn reconcile(
    conn: &Connection,
    gstin: &str,
    period: &str,
    date_tolerance_days: u32,
    amount_tolerance_paise: u32,
) -> Result<Vec<ReconciliationRowDto>, AppError> {
    let (from, to) = period_bounds(period)?;
    let received = load_received_invoices(conn, gstin, period)?;
    let bills = load_book_bills(conn, &from, &to)?;
    let date_tol = i64::from(date_tolerance_days);
    let amount_tol = i64::from(amount_tolerance_paise);

    let mut by_key: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (idx, bill) in bills.iter().enumerate() {
        by_key
            .entry((
                bill.vendor_gstin.clone(),
                bill.invoice_number_normalised.clone(),
            ))
            .or_default()
            .push(idx);
    }
    let mut used = vec![false; bills.len()];
    let mut rows: Vec<ReconciliationRowDto> = Vec::new();

    for inv in &received {
        let key = (
            inv.supplier_gstin.clone(),
            inv.invoice_number_normalised.clone(),
        );
        let candidates: Vec<usize> = by_key
            .get(&key)
            .map(|list| {
                list.iter()
                    .copied()
                    .filter(|idx| !used[*idx])
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let taxable_2b = parse_money_value(&inv.taxable_value);
        let cgst_2b = parse_money_value(&inv.cgst);
        let sgst_2b = parse_money_value(&inv.sgst);
        let igst_2b = parse_money_value(&inv.igst);
        let cess_2b = parse_money_value(&inv.cess);
        let total_2b = parse_money_value(&inv.total);

        if candidates.is_empty() {
            let mut row = empty_row(
                "only_in_2b",
                &inv.supplier_gstin,
                inv.supplier_name.as_deref().unwrap_or(""),
            );
            row.invoice_number_2b = Some(inv.invoice_number.clone());
            row.invoice_number_normalised = Some(inv.invoice_number_normalised.clone());
            row.invoice_date_2b = Some(inv.invoice_date.clone());
            row.received_invoice_id = Some(inv.id.clone());
            row.taxable_2b = Some(inv.taxable_value.clone());
            row.cgst_2b = Some(inv.cgst.clone());
            row.sgst_2b = Some(inv.sgst.clone());
            row.igst_2b = Some(inv.igst.clone());
            row.cess_2b = Some(inv.cess.clone());
            row.total_2b = Some(inv.total.clone());
            row.source_key = Some(inv.source_key.clone());
            row.ims_status = inv.ims_status.clone();
            row.ims_reason = inv.ims_reason.clone();
            rows.push(row);
            continue;
        }

        // Prefer the candidate whose amounts are within tolerance; then the
        // closest date; then the first in deterministic order.
        let score = |idx: usize| -> (bool, i64, i64) {
            let bill = &bills[idx];
            let amounts_ok = (taxable_2b - bill.taxable).abs() <= amount_tol
                && (cgst_2b - bill.cgst).abs() <= amount_tol
                && (sgst_2b - bill.sgst).abs() <= amount_tol
                && (igst_2b - bill.igst).abs() <= amount_tol
                && (cess_2b - bill.cess).abs() <= amount_tol
                && (total_2b - bill.total).abs() <= amount_tol;
            let date_diff = days_between(&inv.invoice_date, &bill.invoice_date).abs();
            let total_diff = (total_2b - bill.total).abs();
            (!amounts_ok, date_diff, total_diff)
        };
        let best = candidates
            .iter()
            .copied()
            .min_by_key(|idx| (score(*idx), *idx))
            .unwrap_or(candidates[0]);
        used[best] = true;
        let bill = &bills[best];
        let date_diff = days_between(&inv.invoice_date, &bill.invoice_date);
        let mut diffs: Vec<FieldDifferenceDto> = Vec::new();
        let mut minor_diffs: Vec<FieldDifferenceDto> = Vec::new();
        if date_diff.abs() > date_tol {
            diffs.push(FieldDifferenceDto {
                field: "invoice_date".into(),
                in_2b: inv.invoice_date.clone(),
                in_books: bill.invoice_date.clone(),
                difference: format!("{date_diff} days"),
            });
        } else if date_diff != 0 {
            minor_diffs.push(FieldDifferenceDto {
                field: "invoice_date".into(),
                in_2b: inv.invoice_date.clone(),
                in_books: bill.invoice_date.clone(),
                difference: format!("{date_diff} days"),
            });
        }
        compare_amounts(
            "taxable_value",
            taxable_2b,
            bill.taxable,
            amount_tol,
            &mut diffs,
            &mut minor_diffs,
        );
        compare_amounts(
            "cgst",
            cgst_2b,
            bill.cgst,
            amount_tol,
            &mut diffs,
            &mut minor_diffs,
        );
        compare_amounts(
            "sgst",
            sgst_2b,
            bill.sgst,
            amount_tol,
            &mut diffs,
            &mut minor_diffs,
        );
        compare_amounts(
            "igst",
            igst_2b,
            bill.igst,
            amount_tol,
            &mut diffs,
            &mut minor_diffs,
        );
        compare_amounts(
            "cess",
            cess_2b,
            bill.cess,
            amount_tol,
            &mut diffs,
            &mut minor_diffs,
        );
        compare_amounts(
            "total",
            total_2b,
            bill.total,
            amount_tol,
            &mut diffs,
            &mut minor_diffs,
        );
        // A credit note should not match a purchase bill (or vice versa) on
        // document type: same supplier and number with different type is a
        // mismatch even when amounts agree.
        let book_doc_type = if bill.doc_type == "purchase_return" {
            "credit_note"
        } else {
            "invoice"
        };
        if book_doc_type != inv.document_type {
            diffs.push(FieldDifferenceDto {
                field: "document_type".into(),
                in_2b: inv.document_type.clone(),
                in_books: bill.doc_type.clone(),
                difference: "type differs".into(),
            });
        }
        let bucket = if diffs.is_empty() {
            "matched"
        } else {
            "mismatch"
        };
        let mut row = empty_row(
            bucket,
            &inv.supplier_gstin,
            inv.supplier_name.as_deref().unwrap_or(&bill.vendor_name),
        );
        row.supplier_name = if inv.supplier_name.is_some() {
            inv.supplier_name.clone().unwrap_or_default()
        } else {
            bill.vendor_name.clone()
        };
        row.invoice_number_2b = Some(inv.invoice_number.clone());
        row.invoice_number_books = Some(bill.invoice_number_raw.clone());
        row.invoice_number_normalised = Some(inv.invoice_number_normalised.clone());
        row.invoice_date_2b = Some(inv.invoice_date.clone());
        row.invoice_date_books = Some(bill.invoice_date.clone());
        row.received_invoice_id = Some(inv.id.clone());
        row.purchase_bill_id = Some(bill.id.clone());
        row.purchase_bill_number = bill.doc_number.clone();
        row.taxable_2b = Some(inv.taxable_value.clone());
        row.taxable_books = Some(money_string(bill.taxable));
        row.cgst_2b = Some(inv.cgst.clone());
        row.cgst_books = Some(money_string(bill.cgst));
        row.sgst_2b = Some(inv.sgst.clone());
        row.sgst_books = Some(money_string(bill.sgst));
        row.igst_2b = Some(inv.igst.clone());
        row.igst_books = Some(money_string(bill.igst));
        row.cess_2b = Some(inv.cess.clone());
        row.cess_books = Some(money_string(bill.cess));
        row.total_2b = Some(inv.total.clone());
        row.total_books = Some(money_string(bill.total));
        row.differences = diffs;
        row.minor_difference = !minor_diffs.is_empty();
        row.minor_differences = minor_diffs;
        row.source_key = Some(inv.source_key.clone());
        row.ims_status = inv.ims_status.clone();
        row.ims_reason = inv.ims_reason.clone();
        rows.push(row);
    }

    for (idx, bill) in bills.iter().enumerate() {
        if used[idx] {
            continue;
        }
        let mut row = empty_row("only_in_books", &bill.vendor_gstin, &bill.vendor_name);
        row.invoice_number_books = Some(bill.invoice_number_raw.clone());
        row.invoice_number_normalised = Some(bill.invoice_number_normalised.clone());
        row.invoice_date_books = Some(bill.invoice_date.clone());
        row.purchase_bill_id = Some(bill.id.clone());
        row.purchase_bill_number = bill.doc_number.clone();
        row.taxable_books = Some(money_string(bill.taxable));
        row.cgst_books = Some(money_string(bill.cgst));
        row.sgst_books = Some(money_string(bill.sgst));
        row.igst_books = Some(money_string(bill.igst));
        row.cess_books = Some(money_string(bill.cess));
        row.total_books = Some(money_string(bill.total));
        rows.push(row);
    }

    let order = |bucket: &str| match bucket {
        "mismatch" => 0,
        "only_in_2b" => 1,
        "only_in_books" => 2,
        _ => 3,
    };
    rows.sort_by(|a, b| {
        order(&a.bucket)
            .cmp(&order(&b.bucket))
            .then_with(|| a.supplier_name.cmp(&b.supplier_name))
            .then_with(|| {
                a.invoice_number_normalised
                    .cmp(&b.invoice_number_normalised)
            })
    });
    Ok(rows)
}

pub fn get_gstr2b_reconciliation(
    db: &Database,
    input: ReconciliationInput,
) -> Result<Vec<ReconciliationRowDto>, AppError> {
    let gstin = check_gstin_field(&input.gstin)?;
    let period = normalise_tax_period(&input.tax_period)
        .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let stored = load_tolerance(&conn)?;
    let date_tol = input
        .date_tolerance_days
        .unwrap_or(stored.date_tolerance_days);
    let amount_tol = input
        .amount_tolerance_paise
        .unwrap_or(stored.amount_tolerance_paise);
    reconcile(&conn, &gstin, &period, date_tol, amount_tol)
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PossibleMatchDto {
    /// `gstin_one_char_difference` | `different_number_or_date`
    pub kind: String,
    pub supplier_gstin_2b: String,
    pub supplier_gstin_books: String,
    pub supplier_name: String,
    pub invoice_number_2b: String,
    pub invoice_number_books: String,
    pub invoice_date_2b: String,
    pub invoice_date_books: String,
    pub taxable_2b: String,
    pub taxable_books: String,
    pub total_2b: String,
    pub total_books: String,
    pub received_invoice_id: String,
    pub purchase_bill_id: String,
    pub purchase_bill_number: Option<String>,
    pub differences: Vec<FieldDifferenceDto>,
    pub confirmed: bool,
    pub confirmed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct DuplicateWatchDto {
    /// `books` | `portal`
    pub source: String,
    /// `same_gstin_and_invoice_number` | `same_gstin_amounts_and_date`
    pub reason: String,
    pub supplier_gstin: String,
    pub supplier_name: String,
    pub invoice_number: String,
    pub invoice_date: String,
    pub taxable_value: String,
    pub total: String,
    pub received_invoice_ids: Vec<String>,
    pub purchase_bill_ids: Vec<String>,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Gstr2bReportDto {
    pub gstin: String,
    pub tax_period: String,
    pub date_tolerance_days: u32,
    pub amount_tolerance_paise: u32,
    pub rows: Vec<ReconciliationRowDto>,
    pub possible_matches: Vec<PossibleMatchDto>,
    pub duplicates: Vec<DuplicateWatchDto>,
    pub matched_count: u32,
    pub mismatch_count: u32,
    pub only_in_2b_count: u32,
    pub only_in_books_count: u32,
    pub minor_difference_count: u32,
    pub possible_match_count: u32,
    pub duplicate_count: u32,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ConfirmPossibleMatchInput {
    pub gstin: String,
    pub tax_period: String,
    pub received_invoice_id: String,
    pub purchase_bill_id: String,
    pub confirmed: bool,
}

fn book_document_type(bill: &BookBill) -> &'static str {
    if bill.doc_type == "purchase_return" {
        "credit_note"
    } else {
        "invoice"
    }
}

fn gstin_char_diff(a: &str, b: &str) -> usize {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return usize::MAX;
    }
    ab.iter().zip(bb.iter()).filter(|(x, y)| x != y).count()
}

fn amounts_within_tolerance(inv: &ReceivedInvoiceDto, bill: &BookBill, tol: i64) -> bool {
    let close = |field_a: &str, field_b: i64| {
        let a = parse_money_value(field_a);
        (a - field_b).abs() <= tol
    };
    close(&inv.taxable_value, bill.taxable)
        && close(&inv.cgst, bill.cgst)
        && close(&inv.sgst, bill.sgst)
        && close(&inv.igst, bill.igst)
        && close(&inv.cess, bill.cess)
        && close(&inv.total, bill.total)
}

fn build_possible_matches(
    rows: &[ReconciliationRowDto],
    received: &[ReceivedInvoiceDto],
    bills: &[BookBill],
    date_tol: i64,
    amount_tol: i64,
    confirmations: &HashMap<(String, String), String>,
) -> Vec<PossibleMatchDto> {
    let received_by_id: HashMap<&str, &ReceivedInvoiceDto> =
        received.iter().map(|r| (r.id.as_str(), r)).collect();
    let bills_by_id: HashMap<&str, &BookBill> = bills.iter().map(|b| (b.id.as_str(), b)).collect();
    let portal_only: Vec<&ReceivedInvoiceDto> = rows
        .iter()
        .filter(|r| r.bucket == "only_in_2b")
        .filter_map(|r| r.received_invoice_id.as_deref())
        .filter_map(|id| received_by_id.get(id).copied())
        .collect();
    let books_only: Vec<&BookBill> = rows
        .iter()
        .filter(|r| r.bucket == "only_in_books")
        .filter_map(|r| r.purchase_bill_id.as_deref())
        .filter_map(|id| bills_by_id.get(id).copied())
        .collect();

    let mut candidates: Vec<(u8, i64, PossibleMatchDto)> = Vec::new();
    for inv in &portal_only {
        for bill in &books_only {
            if inv.document_type != book_document_type(bill) {
                continue;
            }
            if !amounts_within_tolerance(inv, bill, amount_tol) {
                continue;
            }
            let norm_equal = inv.invoice_number_normalised == bill.invoice_number_normalised;
            let date_diff = days_between(&inv.invoice_date, &bill.invoice_date).abs();
            let same_gstin = inv.supplier_gstin == bill.vendor_gstin;
            let one_char =
                !same_gstin && gstin_char_diff(&inv.supplier_gstin, &bill.vendor_gstin) == 1;
            let (kind, rank) = if same_gstin && (!norm_equal || date_diff > date_tol) {
                ("different_number_or_date", 1u8)
            } else if one_char && norm_equal && date_diff <= date_tol {
                ("gstin_one_char_difference", 0u8)
            } else {
                continue;
            };
            let mut differences: Vec<FieldDifferenceDto> = Vec::new();
            if kind == "gstin_one_char_difference" {
                differences.push(FieldDifferenceDto {
                    field: "supplier_gstin".into(),
                    in_2b: inv.supplier_gstin.clone(),
                    in_books: bill.vendor_gstin.clone(),
                    difference: "1 character differs".into(),
                });
            } else {
                if !norm_equal {
                    differences.push(FieldDifferenceDto {
                        field: "invoice_number".into(),
                        in_2b: inv.invoice_number.clone(),
                        in_books: bill.invoice_number_raw.clone(),
                        difference: "invoice number differs".into(),
                    });
                }
                if date_diff > date_tol {
                    differences.push(FieldDifferenceDto {
                        field: "invoice_date".into(),
                        in_2b: inv.invoice_date.clone(),
                        in_books: bill.invoice_date.clone(),
                        difference: format!(
                            "{} days",
                            days_between(&inv.invoice_date, &bill.invoice_date)
                        ),
                    });
                }
            }
            let confirmed_at = confirmations
                .get(&(inv.id.clone(), bill.id.clone()))
                .cloned();
            candidates.push((
                rank,
                date_diff,
                PossibleMatchDto {
                    kind: kind.to_owned(),
                    supplier_gstin_2b: inv.supplier_gstin.clone(),
                    supplier_gstin_books: bill.vendor_gstin.clone(),
                    supplier_name: inv
                        .supplier_name
                        .clone()
                        .unwrap_or_else(|| bill.vendor_name.clone()),
                    invoice_number_2b: inv.invoice_number.clone(),
                    invoice_number_books: bill.invoice_number_raw.clone(),
                    invoice_date_2b: inv.invoice_date.clone(),
                    invoice_date_books: bill.invoice_date.clone(),
                    taxable_2b: inv.taxable_value.clone(),
                    taxable_books: money_string(bill.taxable),
                    total_2b: inv.total.clone(),
                    total_books: money_string(bill.total),
                    received_invoice_id: inv.id.clone(),
                    purchase_bill_id: bill.id.clone(),
                    purchase_bill_number: bill.doc_number.clone(),
                    differences,
                    confirmed: confirmed_at.is_some(),
                    confirmed_at,
                },
            ));
        }
    }
    candidates.sort_by(|a, b| {
        (a.0, a.1, &a.2.received_invoice_id, &a.2.purchase_bill_id).cmp(&(
            b.0,
            b.1,
            &b.2.received_invoice_id,
            &b.2.purchase_bill_id,
        ))
    });
    // Greedy one-to-one suggestions: each unmatched document appears in at
    // most one suggestion. Nothing is matched automatically.
    let mut used_received: HashSet<String> = HashSet::new();
    let mut used_bills: HashSet<String> = HashSet::new();
    let mut out: Vec<PossibleMatchDto> = Vec::new();
    for (_, _, candidate) in candidates {
        if used_received.contains(&candidate.received_invoice_id)
            || used_bills.contains(&candidate.purchase_bill_id)
        {
            continue;
        }
        used_received.insert(candidate.received_invoice_id.clone());
        used_bills.insert(candidate.purchase_bill_id.clone());
        out.push(candidate);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn push_duplicate_group(
    out: &mut Vec<DuplicateWatchDto>,
    seen_signatures: &mut HashSet<Vec<String>>,
    source: &str,
    reason: &str,
    supplier_gstin: &str,
    supplier_name: &str,
    invoice_number: &str,
    invoice_date: &str,
    taxable: i64,
    total: i64,
    received_ids: Vec<String>,
    bill_ids: Vec<String>,
) {
    let mut signature = bill_ids.clone();
    signature.extend(received_ids.clone());
    signature.sort();
    if signature.len() < 2 || !seen_signatures.insert(signature) {
        return;
    }
    let count = u32::try_from(bill_ids.len() + received_ids.len()).unwrap_or(0);
    out.push(DuplicateWatchDto {
        source: source.to_owned(),
        reason: reason.to_owned(),
        supplier_gstin: supplier_gstin.to_owned(),
        supplier_name: supplier_name.to_owned(),
        invoice_number: invoice_number.to_owned(),
        invoice_date: invoice_date.to_owned(),
        taxable_value: money_string(taxable),
        total: money_string(total),
        received_invoice_ids: received_ids,
        purchase_bill_ids: bill_ids,
        count,
    });
}

fn build_duplicate_watch(
    received: &[ReceivedInvoiceDto],
    bills: &[BookBill],
) -> Vec<DuplicateWatchDto> {
    let mut out: Vec<DuplicateWatchDto> = Vec::new();
    let mut seen_signatures: HashSet<Vec<String>> = HashSet::new();

    // Books: same GSTIN + normalised supplier invoice number.
    type BookAmountKey = (String, i64, i64, i64, i64, i64, i64, String);
    let mut by_number: BTreeMap<(String, String), Vec<&BookBill>> = BTreeMap::new();
    let mut by_amounts: BTreeMap<BookAmountKey, Vec<&BookBill>> = BTreeMap::new();
    for bill in bills {
        by_number
            .entry((
                bill.vendor_gstin.clone(),
                bill.invoice_number_normalised.clone(),
            ))
            .or_default()
            .push(bill);
        by_amounts
            .entry((
                bill.vendor_gstin.clone(),
                bill.taxable,
                bill.cgst,
                bill.sgst,
                bill.igst,
                bill.cess,
                bill.total,
                bill.invoice_date.clone(),
            ))
            .or_default()
            .push(bill);
    }
    for ((gstin, _norm), group) in &by_number {
        if group.len() > 1 {
            push_duplicate_group(
                &mut out,
                &mut seen_signatures,
                "books",
                "same_gstin_and_invoice_number",
                gstin,
                &group[0].vendor_name,
                &group[0].invoice_number_raw,
                &group[0].invoice_date,
                group[0].taxable,
                group[0].total,
                vec![],
                group.iter().map(|b| b.id.clone()).collect(),
            );
        }
    }
    for ((gstin, _, _, _, _, _, _, date), group) in &by_amounts {
        if group.len() > 1 {
            push_duplicate_group(
                &mut out,
                &mut seen_signatures,
                "books",
                "same_gstin_amounts_and_date",
                gstin,
                &group[0].vendor_name,
                &group[0].invoice_number_raw,
                date,
                group[0].taxable,
                group[0].total,
                vec![],
                group.iter().map(|b| b.id.clone()).collect(),
            );
        }
    }

    // Portal: same supplier GSTIN + normalised invoice number (+ doc type),
    // or same supplier GSTIN + amounts + date (+ doc type).
    let mut p_number: BTreeMap<(String, String, String), Vec<&ReceivedInvoiceDto>> =
        BTreeMap::new();
    type PortalAmountKey = (String, String, i64, i64, i64, i64, i64, i64, String);
    let mut p_amounts: BTreeMap<PortalAmountKey, Vec<&ReceivedInvoiceDto>> = BTreeMap::new();
    for inv in received {
        p_number
            .entry((
                inv.supplier_gstin.clone(),
                inv.invoice_number_normalised.clone(),
                inv.document_type.clone(),
            ))
            .or_default()
            .push(inv);
        p_amounts
            .entry((
                inv.supplier_gstin.clone(),
                inv.document_type.clone(),
                parse_money_value(&inv.taxable_value),
                parse_money_value(&inv.cgst),
                parse_money_value(&inv.sgst),
                parse_money_value(&inv.igst),
                parse_money_value(&inv.cess),
                parse_money_value(&inv.total),
                inv.invoice_date.clone(),
            ))
            .or_default()
            .push(inv);
    }
    for ((gstin, _norm, _doc_type), group) in &p_number {
        if group.len() > 1 {
            push_duplicate_group(
                &mut out,
                &mut seen_signatures,
                "portal",
                "same_gstin_and_invoice_number",
                gstin,
                group[0].supplier_name.as_deref().unwrap_or(""),
                &group[0].invoice_number,
                &group[0].invoice_date,
                parse_money_value(&group[0].taxable_value),
                parse_money_value(&group[0].total),
                group.iter().map(|r| r.id.clone()).collect(),
                vec![],
            );
        }
    }
    for ((gstin, _doc_type, taxable, _cgst, _sgst, _igst, _cess, total, date), group) in &p_amounts
    {
        if group.len() > 1 {
            push_duplicate_group(
                &mut out,
                &mut seen_signatures,
                "portal",
                "same_gstin_amounts_and_date",
                gstin,
                group[0].supplier_name.as_deref().unwrap_or(""),
                &group[0].invoice_number,
                date,
                *taxable,
                *total,
                group.iter().map(|r| r.id.clone()).collect(),
                vec![],
            );
        }
    }
    out.sort_by(|a, b| {
        (
            &a.source,
            &a.supplier_gstin,
            &a.invoice_date,
            &a.invoice_number,
        )
            .cmp(&(
                &b.source,
                &b.supplier_gstin,
                &b.invoice_date,
                &b.invoice_number,
            ))
    });
    out
}

fn load_confirmations(
    conn: &Connection,
    gstin: &str,
    period: &str,
) -> Result<HashMap<(String, String), String>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT received_invoice_id, purchase_bill_id, confirmed_at
             FROM gstr2b_match_confirmations
             WHERE gstin = ?1 AND tax_period = ?2",
        )
        .map_err(|_| AppError::internal("gstr2b_conf_prepare"))?;
    let rows = stmt
        .query_map(params![gstin, period], |r| {
            Ok(((r.get::<_, String>(0)?, r.get::<_, String>(1)?), r.get(2)?))
        })
        .map_err(|_| AppError::internal("gstr2b_conf_map"))?
        .collect::<Result<HashMap<_, _>, _>>()
        .map_err(|_| AppError::internal("gstr2b_conf_collect"))?;
    Ok(rows)
}

fn build_gstr2b_report(
    conn: &Connection,
    gstin: &str,
    period: &str,
    date_tolerance_days: u32,
    amount_tolerance_paise: u32,
) -> Result<Gstr2bReportDto, AppError> {
    let (from, to) = period_bounds(period)?;
    let rows = reconcile(
        conn,
        gstin,
        period,
        date_tolerance_days,
        amount_tolerance_paise,
    )?;
    let received = load_received_invoices(conn, gstin, period)?;
    let bills = load_book_bills(conn, &from, &to)?;
    let confirmations = load_confirmations(conn, gstin, period)?;
    let possible_matches = build_possible_matches(
        &rows,
        &received,
        &bills,
        i64::from(date_tolerance_days),
        i64::from(amount_tolerance_paise),
        &confirmations,
    );
    let duplicates = build_duplicate_watch(&received, &bills);
    let count_bucket = |bucket: &str| -> u32 {
        u32::try_from(rows.iter().filter(|r| r.bucket == bucket).count()).unwrap_or(0)
    };
    Ok(Gstr2bReportDto {
        gstin: gstin.to_owned(),
        tax_period: period.to_owned(),
        date_tolerance_days,
        amount_tolerance_paise,
        matched_count: count_bucket("matched"),
        mismatch_count: count_bucket("mismatch"),
        only_in_2b_count: count_bucket("only_in_2b"),
        only_in_books_count: count_bucket("only_in_books"),
        minor_difference_count: u32::try_from(
            rows.iter()
                .filter(|r| r.bucket == "matched" && r.minor_difference)
                .count(),
        )
        .unwrap_or(0),
        possible_match_count: u32::try_from(possible_matches.len()).unwrap_or(0),
        duplicate_count: u32::try_from(duplicates.len()).unwrap_or(0),
        rows,
        possible_matches,
        duplicates,
    })
}

pub fn get_gstr2b_report(
    db: &Database,
    input: ReconciliationInput,
) -> Result<Gstr2bReportDto, AppError> {
    let gstin = check_gstin_field(&input.gstin)?;
    let period = normalise_tax_period(&input.tax_period)
        .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let stored = load_tolerance(&conn)?;
    let date_tol = input
        .date_tolerance_days
        .unwrap_or(stored.date_tolerance_days);
    let amount_tol = input
        .amount_tolerance_paise
        .unwrap_or(stored.amount_tolerance_paise);
    build_gstr2b_report(&conn, &gstin, &period, date_tol, amount_tol)
}

pub fn confirm_gstr2b_possible_match(
    db: &Database,
    input: ConfirmPossibleMatchInput,
) -> Result<Gstr2bReportDto, AppError> {
    let gstin = check_gstin_field(&input.gstin)?;
    let period = normalise_tax_period(&input.tax_period)
        .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?;
    let received_id = input.received_invoice_id.trim().to_owned();
    let bill_id = input.purchase_bill_id.trim().to_owned();
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let stored = load_tolerance(&conn)?;
    let dev_id = load_device_id(&conn)?;
    let actor = crate::services::auth::current_actor().unwrap_or_else(|| dev_id.clone());
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("gstr2b_conf_tx"))?;
    let received_ok: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM received_invoices
                           WHERE id = ?1 AND gstin = ?2 AND tax_period = ?3)",
            params![received_id, gstin, period],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("gstr2b_conf_received"))?;
    if !received_ok {
        return Err(field_err(
            "received_invoice_id",
            "The portal document was not found for this GSTIN and period.",
        ));
    }
    let bill_exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM purchase_bills
                           WHERE id = ?1 AND status = 'posted'
                             AND doc_type IN ('purchase_bill', 'purchase_return'))",
            [&bill_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("gstr2b_conf_bill"))?;
    if !bill_exists {
        return Err(field_err(
            "purchase_bill_id",
            "The book purchase bill was not found.",
        ));
    }
    let before: Option<String> = tx
        .query_row(
            "SELECT confirmed_at FROM gstr2b_match_confirmations
             WHERE gstin = ?1 AND tax_period = ?2 AND received_invoice_id = ?3
               AND purchase_bill_id = ?4",
            params![gstin, period, received_id, bill_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("gstr2b_conf_before"))?;
    if input.confirmed {
        tx.execute(
            "INSERT INTO gstr2b_match_confirmations (
                gstin, tax_period, received_invoice_id, purchase_bill_id, confirmed_by, confirmed_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(gstin, tax_period, received_invoice_id, purchase_bill_id) DO UPDATE SET
                confirmed_by = excluded.confirmed_by, confirmed_at = excluded.confirmed_at",
            params![gstin, period, received_id, bill_id, actor, now],
        )
        .map_err(|_| AppError::internal("gstr2b_conf_upsert"))?;
    } else {
        tx.execute(
            "DELETE FROM gstr2b_match_confirmations
             WHERE gstin = ?1 AND tax_period = ?2 AND received_invoice_id = ?3
               AND purchase_bill_id = ?4",
            params![gstin, period, received_id, bill_id],
        )
        .map_err(|_| AppError::internal("gstr2b_conf_delete"))?;
    }
    let action = if input.confirmed && before.is_none() {
        "create"
    } else if input.confirmed {
        "update"
    } else {
        "delete"
    };
    record_audit(
        &tx,
        "gstr2b_match_confirmations",
        &format!("{gstin}:{period}:{received_id}:{bill_id}"),
        action,
        Some(&actor),
        before
            .as_deref()
            .map(|v| serde_json::json!({"confirmed_at": v}).to_string())
            .as_deref(),
        Some(
            &serde_json::json!({
                "gstin": gstin, "tax_period": period,
                "received_invoice_id": received_id, "purchase_bill_id": bill_id,
                "confirmed": input.confirmed,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("gstr2b_conf_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("gstr2b_conf_commit"))?;
    build_gstr2b_report(
        &conn,
        &gstin,
        &period,
        stored.date_tolerance_days,
        stored.amount_tolerance_paise,
    )
}

pub fn list_received_invoices(
    db: &Database,
    input: ListReceivedInvoicesInput,
) -> Result<Vec<ReceivedInvoiceDto>, AppError> {
    let gstin = check_gstin_field(&input.gstin)?;
    let period = normalise_tax_period(&input.tax_period)
        .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let rows = load_received_invoices(&conn, &gstin, &period)?;
    match input.bucket.as_deref().map(str::trim) {
        None | Some("") | Some("all") => Ok(rows),
        Some(bucket) => {
            let bucket = bucket.to_owned();
            let reconciliation = reconcile(&conn, &gstin, &period, 0, 0)?;
            let matching: HashSet<String> = reconciliation
                .into_iter()
                .filter(|r| r.bucket == bucket)
                .filter_map(|r| r.received_invoice_id)
                .collect();
            Ok(rows
                .into_iter()
                .filter(|r| matching.contains(&r.id))
                .collect())
        }
    }
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetImsDecisionInput {
    pub gstin: String,
    pub tax_period: String,
    pub source_key: String,
    /// `accept` | `reject` | `pending`
    pub status: String,
    pub reason: Option<String>,
}

pub fn set_ims_decision(
    db: &Database,
    input: SetImsDecisionInput,
) -> Result<ReceivedInvoiceDto, AppError> {
    let gstin = check_gstin_field(&input.gstin)?;
    let period = normalise_tax_period(&input.tax_period)
        .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?;
    let status = input.status.trim().to_ascii_lowercase();
    if !matches!(status.as_str(), "accept" | "reject" | "pending") {
        return Err(field_err(
            "status",
            "Choose accept, reject or pending for the IMS decision.",
        ));
    }
    let reason = input
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if status != "accept" && reason.is_none() {
        return Err(field_err(
            "reason",
            "A reason is required when rejecting or keeping a document pending.",
        ));
    }
    if reason.as_ref().is_some_and(|r| r.chars().count() > 500) {
        return Err(field_err(
            "reason",
            "Reason must be 500 characters or fewer.",
        ));
    }
    let source_key = input.source_key.trim().to_owned();
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let actor = crate::services::auth::current_actor().unwrap_or_else(|| dev_id.clone());
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("ri_ims_tx"))?;
    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM received_invoices
                           WHERE gstin = ?1 AND tax_period = ?2 AND source_key = ?3)",
            params![gstin, period, source_key],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("ri_ims_exists"))?;
    if !exists {
        return Err(field_err(
            "source_key",
            "The received invoice was not found for this GSTIN and period.",
        ));
    }
    let before: Option<(String, Option<String>)> = tx
        .query_row(
            "SELECT status, reason FROM ims_decisions
             WHERE gstin = ?1 AND tax_period = ?2 AND source_key = ?3",
            params![gstin, period, source_key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("ri_ims_before"))?;
    tx.execute(
        "INSERT INTO ims_decisions (
            gstin, tax_period, source_key, status, reason, decided_by, decided_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
         ON CONFLICT(gstin, tax_period, source_key) DO UPDATE SET
            status = excluded.status,
            reason = excluded.reason,
            decided_by = excluded.decided_by,
            decided_at = excluded.decided_at,
            updated_at = excluded.updated_at",
        params![gstin, period, source_key, status, reason, actor, now],
    )
    .map_err(|_| AppError::internal("ri_ims_upsert"))?;
    let action = if before.is_some() { "update" } else { "create" };
    record_audit(
        &tx,
        "ims_decisions",
        &format!("{gstin}:{period}:{source_key}"),
        action,
        Some(&actor),
        before
            .as_ref()
            .map(|(s, r)| serde_json::json!({ "status": s, "reason": r }).to_string())
            .as_deref(),
        Some(
            &serde_json::json!({
                "gstin": gstin,
                "tax_period": period,
                "source_key": source_key,
                "status": status,
                "reason": reason,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("ri_ims_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("ri_ims_commit"))?;
    load_received_invoices(&conn, &gstin, &period)?
        .into_iter()
        .find(|r| r.source_key == source_key)
        .ok_or_else(|| AppError::internal("ri_ims_reload"))
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ItcBucketDto {
    pub bucket: String,
    pub row_count: u32,
    pub taxable_value: String,
    pub cgst: String,
    pub sgst: String,
    pub igst: String,
    pub cess: String,
    pub total_tax: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ItcSummaryDto {
    pub gstin: String,
    pub tax_period: String,
    pub available_2b_itc: String,
    pub ineligible_2b_itc: String,
    pub book_eligible_itc: String,
    pub book_ineligible_itc: String,
    pub book_blocked_17_5_itc: String,
    pub buckets: Vec<ItcBucketDto>,
    pub ims_accept_count: u32,
    pub ims_reject_count: u32,
    pub ims_pending_count: u32,
    pub ims_undecided_count: u32,
    pub ims_rejected_itc: String,
    pub ims_pending_itc: String,
    /// ITC at risk: tax on received invoices marked reject or pending in IMS.
    pub at_risk_itc: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PeriodInput {
    pub gstin: String,
    pub tax_period: String,
}

pub fn get_itc_summary(db: &Database, input: PeriodInput) -> Result<ItcSummaryDto, AppError> {
    let gstin = check_gstin_field(&input.gstin)?;
    let period = normalise_tax_period(&input.tax_period)
        .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (from, to) = period_bounds(&period)?;
    let received = load_received_invoices(&conn, &gstin, &period)?;
    let rows = reconcile(&conn, &gstin, &period, 0, 0)?;
    let mut bucket_map: BTreeMap<String, ItcBucketDto> = BTreeMap::new();
    let mut add = |bucket: &str, taxable: i64, cgst: i64, sgst: i64, igst: i64, cess: i64| {
        let entry = bucket_map
            .entry(bucket.to_owned())
            .or_insert_with(|| ItcBucketDto {
                bucket: bucket.to_owned(),
                row_count: 0,
                taxable_value: money_string(0),
                cgst: money_string(0),
                sgst: money_string(0),
                igst: money_string(0),
                cess: money_string(0),
                total_tax: money_string(0),
            });
        entry.row_count += 1;
        let t = parse_money_value(&entry.taxable_value) + taxable;
        let c = parse_money_value(&entry.cgst) + cgst;
        let s = parse_money_value(&entry.sgst) + sgst;
        let i = parse_money_value(&entry.igst) + igst;
        let ce = parse_money_value(&entry.cess) + cess;
        entry.taxable_value = money_string(t);
        entry.cgst = money_string(c);
        entry.sgst = money_string(s);
        entry.igst = money_string(i);
        entry.cess = money_string(ce);
        entry.total_tax = money_string(c + s + i + ce);
    };
    for row in &rows {
        let (taxable, cgst, sgst, igst, cess) = if let Some(id) = &row.received_invoice_id {
            received
                .iter()
                .find(|r| &r.id == id)
                .map(|r| {
                    (
                        parse_money_value(&r.taxable_value),
                        parse_money_value(&r.cgst),
                        parse_money_value(&r.sgst),
                        parse_money_value(&r.igst),
                        parse_money_value(&r.cess),
                    )
                })
                .unwrap_or((0, 0, 0, 0, 0))
        } else {
            (
                row.taxable_books
                    .as_deref()
                    .map(parse_money_value)
                    .unwrap_or(0),
                row.cgst_books
                    .as_deref()
                    .map(parse_money_value)
                    .unwrap_or(0),
                row.sgst_books
                    .as_deref()
                    .map(parse_money_value)
                    .unwrap_or(0),
                row.igst_books
                    .as_deref()
                    .map(parse_money_value)
                    .unwrap_or(0),
                row.cess_books
                    .as_deref()
                    .map(parse_money_value)
                    .unwrap_or(0),
            )
        };
        add(&row.bucket, taxable, cgst, sgst, igst, cess);
    }

    let mut available: i64 = 0;
    let mut ineligible: i64 = 0;
    let mut accept_count = 0u32;
    let mut reject_count = 0u32;
    let mut pending_count = 0u32;
    let mut undecided_count = 0u32;
    let mut rejected_itc: i64 = 0;
    let mut pending_itc: i64 = 0;
    for inv in &received {
        let tax = parse_money_value(&inv.cgst)
            + parse_money_value(&inv.sgst)
            + parse_money_value(&inv.igst)
            + parse_money_value(&inv.cess);
        if inv.itc_eligible {
            available += tax;
        } else {
            ineligible += tax;
        }
        match inv.ims_status.as_deref() {
            Some("accept") => accept_count += 1,
            Some("reject") => {
                reject_count += 1;
                rejected_itc += tax;
            }
            Some("pending") => {
                pending_count += 1;
                pending_itc += tax;
            }
            _ => undecided_count += 1,
        }
    }
    let (book_eligible, book_ineligible, book_blocked): (i64, i64, i64) = conn
        .query_row(
            "SELECT COALESCE(SUM(eligible_itc_paise), 0),
                    COALESCE(SUM(ineligible_itc_paise), 0),
                    COALESCE(SUM(blocked_itc_17_5_paise), 0)
             FROM purchase_bills
             WHERE status = 'posted' AND doc_type IN ('purchase_bill', 'purchase_return')
               AND vendor_invoice_date BETWEEN ?1 AND ?2",
            params![from, to],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(|_| AppError::internal("ri_itc_book"))?;
    Ok(ItcSummaryDto {
        gstin,
        tax_period: period,
        available_2b_itc: money_string(available),
        ineligible_2b_itc: money_string(ineligible),
        book_eligible_itc: money_string(book_eligible),
        book_ineligible_itc: money_string(book_ineligible),
        book_blocked_17_5_itc: money_string(book_blocked),
        buckets: bucket_map.into_values().collect(),
        ims_accept_count: accept_count,
        ims_reject_count: reject_count,
        ims_pending_count: pending_count,
        ims_undecided_count: undecided_count,
        ims_rejected_itc: money_string(rejected_itc),
        ims_pending_itc: money_string(pending_itc),
        at_risk_itc: money_string(rejected_itc + pending_itc),
    })
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SupplierFollowupDto {
    pub supplier_gstin: String,
    pub supplier_name: String,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub only_in_2b_count: u32,
    pub mismatch_count: u32,
    pub only_in_books_count: u32,
    pub itc_2b_total: String,
    pub itc_book_total: String,
    pub reasons: Vec<String>,
}

pub fn list_supplier_followups(
    db: &Database,
    input: PeriodInput,
) -> Result<Vec<SupplierFollowupDto>, AppError> {
    let gstin = check_gstin_field(&input.gstin)?;
    let period = normalise_tax_period(&input.tax_period)
        .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let rows = reconcile(&conn, &gstin, &period, 0, 0)?;
    let mut map: BTreeMap<String, SupplierFollowupDto> = BTreeMap::new();
    for row in &rows {
        if row.bucket == "matched" {
            continue;
        }
        let entry = map
            .entry(row.supplier_gstin.clone())
            .or_insert_with(|| SupplierFollowupDto {
                supplier_gstin: row.supplier_gstin.clone(),
                supplier_name: row.supplier_name.clone(),
                phone: None,
                email: None,
                only_in_2b_count: 0,
                mismatch_count: 0,
                only_in_books_count: 0,
                itc_2b_total: money_string(0),
                itc_book_total: money_string(0),
                reasons: vec![],
            });
        if entry.supplier_name.trim().is_empty() {
            entry.supplier_name = row.supplier_name.clone();
        }
        let tax_2b = row.cgst_2b.as_deref().map(parse_money_value).unwrap_or(0)
            + row.sgst_2b.as_deref().map(parse_money_value).unwrap_or(0)
            + row.igst_2b.as_deref().map(parse_money_value).unwrap_or(0)
            + row.cess_2b.as_deref().map(parse_money_value).unwrap_or(0);
        let tax_book = row
            .cgst_books
            .as_deref()
            .map(parse_money_value)
            .unwrap_or(0)
            + row
                .sgst_books
                .as_deref()
                .map(parse_money_value)
                .unwrap_or(0)
            + row
                .igst_books
                .as_deref()
                .map(parse_money_value)
                .unwrap_or(0)
            + row
                .cess_books
                .as_deref()
                .map(parse_money_value)
                .unwrap_or(0);
        entry.itc_2b_total = money_string(parse_money_value(&entry.itc_2b_total) + tax_2b);
        entry.itc_book_total = money_string(parse_money_value(&entry.itc_book_total) + tax_book);
        let reason = match row.bucket.as_str() {
            "only_in_2b" => {
                entry.only_in_2b_count += 1;
                "In GSTR-2B but not recorded in books"
            }
            "only_in_books" => {
                entry.only_in_books_count += 1;
                "In books but not in GSTR-2B"
            }
            _ => {
                entry.mismatch_count += 1;
                "Details differ between GSTR-2B and books"
            }
        };
        if !entry.reasons.iter().any(|r| r == reason) {
            entry.reasons.push(reason.to_owned());
        }
    }
    for entry in map.values_mut() {
        let party: Option<(Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT phone, email FROM parties WHERE gstin = ?1 AND is_active = 1 LIMIT 1",
                [&entry.supplier_gstin],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| AppError::internal("ri_followup_party"))?;
        if let Some((phone, email)) = party {
            entry.phone = phone;
            entry.email = email;
        }
    }
    Ok(map.into_values().collect())
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct FollowupMessageInput {
    pub gstin: String,
    pub tax_period: String,
    pub supplier_gstin: String,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct FollowupMessageDto {
    pub message: String,
    pub whatsapp_url: Option<String>,
    pub mailto_url: Option<String>,
}

/// Builds a plain-text supplier follow-up message from the reconciliation
/// figures. Links go through the existing offline sharing builders, so only
/// `https://wa.me/` and `mailto:` can ever be produced.
pub fn build_supplier_followup_message(
    db: &Database,
    input: FollowupMessageInput,
) -> Result<FollowupMessageDto, AppError> {
    let owner_gstin = normalize_gstin(&input.gstin);
    let followups = list_supplier_followups(
        db,
        PeriodInput {
            gstin: input.gstin,
            tax_period: input.tax_period.clone(),
        },
    )?;
    let supplier_gstin = normalize_gstin(&input.supplier_gstin);
    let entry = followups
        .into_iter()
        .find(|f| f.supplier_gstin == supplier_gstin)
        .ok_or_else(|| field_err("supplier_gstin", "Select a supplier with open differences."))?;
    let period = normalise_tax_period(&input.tax_period).unwrap_or(input.tax_period);
    let business =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?
            .query_row(
                "SELECT legal_name FROM business_profile WHERE is_active = 1 LIMIT 1",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(|_| AppError::internal("ri_followup_business"))?
            .unwrap_or_else(|| "Our business".to_owned());
    let name = if entry.supplier_name.trim().is_empty() {
        supplier_gstin.clone()
    } else {
        entry.supplier_name.clone()
    };
    let hi = input
        .language
        .as_deref()
        .map(|l| l.eq_ignore_ascii_case("hi"))
        .unwrap_or(false);
    let mut lines: Vec<String> = Vec::new();
    if hi {
        lines.push(format!("नमस्ते {},", name));
        lines.push(format!(
            "{business} द्वारा {} की GSTR-2B मिलान में आपके GSTIN {} के लिए निम्न अंतर मिले हैं:",
            period, supplier_gstin
        ));
        if entry.only_in_2b_count > 0 {
            lines.push(format!(
                "- {} चालान GSTR-2B में हैं लेकिन हमारी खरीद बही में दर्ज नहीं हैं।",
                entry.only_in_2b_count
            ));
        }
        if entry.mismatch_count > 0 {
            lines.push(format!(
                "- {} चालान की राशि या तिथि में अंतर है।",
                entry.mismatch_count
            ));
        }
        if entry.only_in_books_count > 0 {
            lines.push(format!(
                "- {} चालान हमारी खरीद बही में हैं लेकिन GSTR-2B में नहीं दिख रहे हैं।",
                entry.only_in_books_count
            ));
        }
        lines.push(format!(
            "GSTR-2B कर राशि: {} ; बही कर राशि: {}।",
            entry.itc_2b_total, entry.itc_book_total
        ));
        lines.push("कृपया जाँच कर पुष्टि करें। धन्यवाद।".into());
    } else {
        lines.push(format!("Hello {},", name));
        lines.push(format!(
            "While reconciling GSTR-2B for {} for GSTIN {}, {} found these differences for your GSTIN {}:",
            period, owner_gstin, business, supplier_gstin
        ));
        if entry.only_in_2b_count > 0 {
            lines.push(format!(
                "- {} invoice(s) appear in GSTR-2B but are not recorded in our purchase books.",
                entry.only_in_2b_count
            ));
        }
        if entry.mismatch_count > 0 {
            lines.push(format!(
                "- {} invoice(s) differ in value or date.",
                entry.mismatch_count
            ));
        }
        if entry.only_in_books_count > 0 {
            lines.push(format!(
                "- {} invoice(s) are in our purchase books but not in GSTR-2B.",
                entry.only_in_books_count
            ));
        }
        lines.push(format!(
            "GSTR-2B tax total: {}; book tax total: {}.",
            entry.itc_2b_total, entry.itc_book_total
        ));
        lines.push("Please check and confirm. Thank you.".into());
    }
    let message = lines.join("\n");
    let whatsapp_url = entry
        .phone
        .as_deref()
        .and_then(|p| sharing::build_whatsapp_url(p, &message).ok());
    let mailto_url = entry.email.as_deref().and_then(|e| {
        sharing::build_mailto_url(e, &format!("GSTR-2B difference for {period}"), &message).ok()
    });
    Ok(FollowupMessageDto {
        message,
        whatsapp_url,
        mailto_url,
    })
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ImsPreviewRowDto {
    pub row_number: u32,
    pub section: String,
    pub document_type: String,
    pub supplier_gstin: String,
    pub supplier_name: Option<String>,
    pub invoice_number: String,
    pub invoice_number_normalised: String,
    pub invoice_date: String,
    pub taxable_value: String,
    pub cgst: String,
    pub sgst: String,
    pub igst: String,
    pub cess: String,
    pub total: String,
    /// `accept` | `reject` | `pending` | None (No Action)
    pub action: Option<String>,
    pub remarks: Option<String>,
    pub duplicate: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ImsPreviewDto {
    pub gstin: String,
    pub tax_period: String,
    pub rtin: Option<String>,
    pub ignored_sections: Vec<String>,
    pub total_rows: u32,
    pub duplicate_rows: u32,
    pub rows: Vec<ImsPreviewRowDto>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PreviewImsJsonInput {
    pub bytes: Vec<u8>,
    pub file_name: Option<String>,
    pub gstin: String,
    pub tax_period: String,
}

fn check_ims_scope(gstin: &str, period: &str) -> Result<(String, String), AppError> {
    let gstin = check_gstin_field(gstin)?;
    let period_norm = normalise_tax_period(period)
        .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?;
    if period_norm != period.trim() {
        return Err(field_err(
            "tax_period",
            "Enter the return period as YYYY-MM.",
        ));
    }
    Ok((gstin, period_norm))
}

fn ims_source_key(
    gstin: &str,
    period: &str,
    supplier_gstin: &str,
    invoice_number: &str,
    doc_type: &str,
    invoice_date: &str,
) -> String {
    sha256_hex(&format!(
        "{gstin}|{period}|{supplier_gstin}|{}|{doc_type}|{invoice_date}",
        normalise_invoice_number(invoice_number)
    ))
}

pub fn preview_ims_json_import(
    db: &Database,
    input: PreviewImsJsonInput,
) -> Result<ImsPreviewDto, AppError> {
    let (gstin, period) = check_ims_scope(&input.gstin, &input.tax_period)?;
    let parsed = parse_ims_download(&input.bytes, MAX_IMS_JSON_BYTES)?;
    let rtin = parsed.rtin.trim();
    if !rtin.is_empty() && rtin != gstin {
        return Err(field_err(
            "gstin",
            format!("The IMS file belongs to GSTIN {rtin}, not the selected GSTIN."),
        ));
    }
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let existing = existing_fingerprints(&conn, &gstin)?;
    let mut rows: Vec<ImsPreviewRowDto> = Vec::with_capacity(parsed.rows.len());
    let mut duplicate_rows = 0u32;
    for (idx, row) in parsed.rows.iter().enumerate() {
        let key = ims_source_key(
            &gstin,
            &period,
            &row.supplier_gstin,
            &row.invoice_number,
            &row.document_type,
            &row.invoice_date,
        );
        let duplicate = existing
            .get(&key)
            .is_some_and(|fp| *fp == ims_row_fingerprint(row, &key));
        if duplicate {
            duplicate_rows += 1;
        }
        rows.push(ImsPreviewRowDto {
            row_number: u32::try_from(idx + 1).unwrap_or(u32::MAX),
            section: row.section.clone(),
            document_type: row.document_type.clone(),
            supplier_gstin: row.supplier_gstin.clone(),
            supplier_name: row.supplier_name.clone(),
            invoice_number: row.invoice_number.clone(),
            invoice_number_normalised: normalise_invoice_number(&row.invoice_number),
            invoice_date: row.invoice_date.clone(),
            taxable_value: money_string(row.taxable_value_paise),
            cgst: money_string(row.cgst_paise),
            sgst: money_string(row.sgst_paise),
            igst: money_string(row.igst_paise),
            cess: money_string(row.cess_paise),
            total: money_string(row.total_paise),
            action: row.action.clone(),
            remarks: row.remarks.clone(),
            duplicate,
        });
    }
    Ok(ImsPreviewDto {
        gstin,
        tax_period: period,
        rtin: (!parsed.rtin.is_empty()).then_some(parsed.rtin),
        ignored_sections: parsed.ignored_sections,
        total_rows: u32::try_from(rows.len()).unwrap_or(0),
        duplicate_rows,
        rows,
    })
}

fn ims_row_fingerprint(row: &crate::services::gstr2b_adapter::ImsDownloadRow, key: &str) -> String {
    sha256_hex(&format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        key,
        row.taxable_value_paise,
        row.cgst_paise,
        row.sgst_paise,
        row.igst_paise,
        row.cess_paise,
        row.total_paise,
        1,
        row.supplier_name.as_deref().unwrap_or(""),
        row.invoice_number
    ))
}

pub fn commit_ims_json_import(
    db: &Database,
    input: PreviewImsJsonInput,
) -> Result<CommitReceivedInvoiceResult, AppError> {
    let (gstin, period) = check_ims_scope(&input.gstin, &input.tax_period)?;
    let parsed = parse_ims_download(&input.bytes, MAX_IMS_JSON_BYTES)?;
    let rtin = parsed.rtin.trim();
    if !rtin.is_empty() && rtin != gstin {
        return Err(field_err(
            "gstin",
            format!("The IMS file belongs to GSTIN {rtin}, not the selected GSTIN."),
        ));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let actor = crate::services::auth::current_actor().unwrap_or_else(|| dev_id.clone());
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("ims_commit_tx"))?;
    let rows: Vec<ParsedReceivedInvoice> = parsed
        .rows
        .iter()
        .map(|row| ParsedReceivedInvoice {
            gstin: gstin.clone(),
            tax_period: period.clone(),
            document_type: row.document_type.clone(),
            supplier_gstin: row.supplier_gstin.clone(),
            supplier_name: row.supplier_name.clone(),
            invoice_number_raw: row.invoice_number.clone(),
            invoice_date: row.invoice_date.clone(),
            taxable_value_paise: row.taxable_value_paise,
            cgst_paise: row.cgst_paise,
            sgst_paise: row.sgst_paise,
            igst_paise: row.igst_paise,
            cess_paise: row.cess_paise,
            total_paise: row.total_paise,
            itc_eligible: true,
        })
        .collect();
    let file_name = input
        .file_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("ims-download.json");
    let result = import_normalised_rows_tx(
        &tx,
        &ImportContext {
            gstin: &gstin,
            tax_period: &period,
            file_name: Some(file_name),
            file_kind: "ims_json",
            mapping_json: "{}",
            dev_id: &dev_id,
            now: &now,
        },
        &rows,
    )?;
    // Store the raw IMS payload for each row (suffix keys mirror the import
    // loop for duplicates inside one file) and seed initial decisions without
    // touching existing user decisions.
    let mut occurrences: HashMap<String, u32> = HashMap::new();
    for row in &parsed.rows {
        let base_key = ims_source_key(
            &gstin,
            &period,
            &row.supplier_gstin,
            &row.invoice_number,
            &row.document_type,
            &row.invoice_date,
        );
        let occurrence = occurrences.entry(base_key.clone()).or_insert(0);
        *occurrence += 1;
        let key = if *occurrence == 1 {
            base_key
        } else {
            format!("{base_key}#{occurrence}")
        };
        tx.execute(
            "UPDATE received_invoices
             SET source_format = 'ims_json', ims_payload_json = ?1
             WHERE gstin = ?2 AND source_key = ?3",
            params![row.payload.to_string(), gstin, key],
        )
        .map_err(|_| AppError::internal("ims_payload_update"))?;
        if let Some(status) = row.action.as_deref()
            && matches!(status, "accept" | "reject" | "pending")
        {
            let reason = if status == "accept" {
                None
            } else {
                Some(
                    row.remarks
                        .as_deref()
                        .map(str::trim)
                        .filter(|r| !r.is_empty())
                        .unwrap_or("Imported from the IMS utility status.")
                        .to_owned(),
                )
            };
            tx.execute(
                "INSERT OR IGNORE INTO ims_decisions (
                    gstin, tax_period, source_key, status, reason, decided_by, decided_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![gstin, period, key, status, reason, actor, now],
            )
            .map_err(|_| AppError::internal("ims_initial_decision"))?;
        }
    }
    tx.commit()
        .map_err(|_| AppError::internal("ims_commit_commit"))?;
    Ok(result)
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ImsDecisionExportDto {
    pub json: String,
    pub record_count: u32,
    pub skipped_rows: u32,
}

/// Builds the IMS Offline Utility V2.0 upload JSON (`reqtyp: SAVE`) from the
/// recorded decisions. Only records imported from the IMS utility download
/// JSON have the utility's verified fields to echo; generic CSV/XLSX rows are
/// counted as skipped.
pub fn build_ims_decision_export(
    db: &Database,
    input: PeriodInput,
) -> Result<ImsDecisionExportDto, AppError> {
    let (gstin, period) = check_ims_scope(&input.gstin, &input.tax_period)?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut stmt = conn
        .prepare(
            "SELECT r.document_type, r.ims_payload_json, d.status, d.reason
             FROM received_invoices r
             LEFT JOIN ims_decisions d
               ON d.gstin = r.gstin AND d.tax_period = r.tax_period AND d.source_key = r.source_key
             WHERE r.gstin = ?1 AND r.tax_period = ?2
             ORDER BY r.invoice_date, r.supplier_gstin, r.invoice_number_normalised, r.id",
        )
        .map_err(|_| AppError::internal("ims_export_prepare"))?;
    let rows = stmt
        .query_map(params![gstin, period], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
            ))
        })
        .map_err(|_| AppError::internal("ims_export_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("ims_export_collect"))?;
    let mut export_rows: Vec<ImsDecisionExportRow> = Vec::new();
    let mut skipped_rows = 0u32;
    for (doc_type, payload, status, reason) in rows {
        let Some(payload) = payload else {
            skipped_rows += 1;
            continue;
        };
        let Ok(payload) = serde_json::from_str::<serde_json::Value>(&payload) else {
            skipped_rows += 1;
            continue;
        };
        let section = match doc_type.as_str() {
            "credit_note" => "b2bcn",
            "debit_note" => "b2bdn",
            _ => "b2b",
        };
        export_rows.push(ImsDecisionExportRow {
            section: section.to_owned(),
            payload,
            action: action_code(status.as_deref()),
            remarks: if status.as_deref() == Some("accept") {
                None
            } else {
                reason
            },
        });
    }
    if export_rows.is_empty() {
        return Err(field_err(
            "tax_period",
            "No IMS-imported records exist for this GSTIN and period. Import the IMS Offline Utility download JSON first.",
        ));
    }
    let json_value = build_ims_upload_json(&gstin, &export_rows);
    let json = serde_json::to_string_pretty(&json_value)
        .map_err(|_| AppError::internal("ims_export_serialize"))?;
    Ok(ImsDecisionExportDto {
        json,
        record_count: u32::try_from(export_rows.len()).unwrap_or(0),
        skipped_rows,
    })
}

pub fn export_ims_decisions(
    db: &Database,
    data_dir: &std::path::Path,
    input: PeriodInput,
) -> Result<String, AppError> {
    let export = build_ims_decision_export(db, input)?;
    let dir = data_dir.join("exports");
    std::fs::create_dir_all(&dir).map_err(|_| AppError::internal("ims_export_dir"))?;
    let id = uuid::Uuid::now_v7().to_string();
    let path = dir.join(format!("ims-decisions-{id}.json"));
    std::fs::write(&path, export.json.as_bytes())
        .map_err(|_| AppError::internal("ims_export_write"))?;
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
    record_audit(
        &conn,
        "report_export",
        &id,
        "create",
        Some(&device),
        None,
        Some(
            &serde_json::json!({
                "kind": "ims_decision_export",
                "record_count": export.record_count,
                "skipped_rows": export.skipped_rows,
            })
            .to_string(),
        ),
        &device,
    )
    .map_err(|_| AppError::internal("ims_export_audit"))?;
    Ok(path.to_string_lossy().into_owned())
}

fn opt_money(value: &Option<String>) -> String {
    value.clone().unwrap_or_default()
}

/// Exports the reconciliation report as an XLSX workbook with the sheets
/// Summary, Matched, Differences, Books only, Portal only, Possible matches
/// and Duplicates.
pub fn export_gstr2b_report(
    db: &Database,
    data_dir: &std::path::Path,
    input: ReconciliationInput,
) -> Result<String, AppError> {
    let gstin = check_gstin_field(&input.gstin)?;
    let period = normalise_tax_period(&input.tax_period)
        .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?;
    let report = get_gstr2b_report(
        db,
        ReconciliationInput {
            gstin: gstin.clone(),
            tax_period: period.clone(),
            date_tolerance_days: input.date_tolerance_days,
            amount_tolerance_paise: input.amount_tolerance_paise,
        },
    )?;
    let itc = get_itc_summary(
        db,
        PeriodInput {
            gstin: gstin.clone(),
            tax_period: period.clone(),
        },
    )?;
    let header = vec![
        "Supplier GSTIN".to_owned(),
        "Supplier".to_owned(),
        "2B Invoice No".to_owned(),
        "Books Invoice No".to_owned(),
        "2B Date".to_owned(),
        "Books Date".to_owned(),
        "Taxable 2B".to_owned(),
        "Taxable Books".to_owned(),
        "CGST 2B".to_owned(),
        "CGST Books".to_owned(),
        "SGST 2B".to_owned(),
        "SGST Books".to_owned(),
        "IGST 2B".to_owned(),
        "IGST Books".to_owned(),
        "Cess 2B".to_owned(),
        "Cess Books".to_owned(),
        "Total 2B".to_owned(),
        "Total Books".to_owned(),
        "Minor difference".to_owned(),
    ];
    let row_cells = |row: &ReconciliationRowDto| -> Vec<String> {
        vec![
            row.supplier_gstin.clone(),
            row.supplier_name.clone(),
            opt_money(&row.invoice_number_2b),
            opt_money(&row.invoice_number_books),
            opt_money(&row.invoice_date_2b),
            opt_money(&row.invoice_date_books),
            opt_money(&row.taxable_2b),
            opt_money(&row.taxable_books),
            opt_money(&row.cgst_2b),
            opt_money(&row.cgst_books),
            opt_money(&row.sgst_2b),
            opt_money(&row.sgst_books),
            opt_money(&row.igst_2b),
            opt_money(&row.igst_books),
            opt_money(&row.cess_2b),
            opt_money(&row.cess_books),
            opt_money(&row.total_2b),
            opt_money(&row.total_books),
            if row.minor_difference { "Yes" } else { "No" }.to_owned(),
        ]
    };
    let summary_rows: Vec<Vec<String>> = vec![
        vec!["Field".into(), "Value".into()],
        vec!["GSTIN".into(), report.gstin.clone()],
        vec!["Return period".into(), report.tax_period.clone()],
        vec![
            "Date tolerance (days)".into(),
            report.date_tolerance_days.to_string(),
        ],
        vec![
            "Amount tolerance (paise)".into(),
            report.amount_tolerance_paise.to_string(),
        ],
        vec!["Matched".into(), report.matched_count.to_string()],
        vec!["Differences".into(), report.mismatch_count.to_string()],
        vec!["Portal only".into(), report.only_in_2b_count.to_string()],
        vec!["Books only".into(), report.only_in_books_count.to_string()],
        vec![
            "Matched with minor difference".into(),
            report.minor_difference_count.to_string(),
        ],
        vec![
            "Possible matches (unconfirmed)".into(),
            report
                .possible_matches
                .iter()
                .filter(|m| !m.confirmed)
                .count()
                .to_string(),
        ],
        vec![
            "Possible matches (confirmed)".into(),
            report
                .possible_matches
                .iter()
                .filter(|m| m.confirmed)
                .count()
                .to_string(),
        ],
        vec![
            "Duplicate watch groups".into(),
            report.duplicate_count.to_string(),
        ],
        vec!["ITC available in 2B".into(), itc.available_2b_itc.clone()],
        vec!["ITC ineligible in 2B".into(), itc.ineligible_2b_itc.clone()],
        vec!["Book eligible ITC".into(), itc.book_eligible_itc.clone()],
        vec![
            "ITC at risk (rejected + pending)".into(),
            itc.at_risk_itc.clone(),
        ],
        vec!["IMS accepted".into(), itc.ims_accept_count.to_string()],
        vec!["IMS rejected".into(), itc.ims_reject_count.to_string()],
        vec!["IMS pending".into(), itc.ims_pending_count.to_string()],
        vec!["IMS undecided".into(), itc.ims_undecided_count.to_string()],
    ];

    let matched_rows: Vec<Vec<String>> = std::iter::once(header.clone())
        .chain(
            report
                .rows
                .iter()
                .filter(|r| r.bucket == "matched")
                .map(&row_cells),
        )
        .collect();
    let mut diff_header = header.clone();
    diff_header.push("Differences".into());
    let difference_rows: Vec<Vec<String>> = std::iter::once(diff_header)
        .chain(
            report
                .rows
                .iter()
                .filter(|r| r.bucket == "mismatch")
                .map(|r| {
                    let mut cells = row_cells(r);
                    cells.push(
                        r.differences
                            .iter()
                            .map(|d| {
                                format!(
                                    "{}: 2B={} books={} diff={}",
                                    d.field, d.in_2b, d.in_books, d.difference
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("; "),
                    );
                    cells
                }),
        )
        .collect();
    let books_only_rows: Vec<Vec<String>> = std::iter::once(header.clone())
        .chain(
            report
                .rows
                .iter()
                .filter(|r| r.bucket == "only_in_books")
                .map(&row_cells),
        )
        .collect();
    let portal_only_rows: Vec<Vec<String>> = std::iter::once(header)
        .chain(
            report
                .rows
                .iter()
                .filter(|r| r.bucket == "only_in_2b")
                .map(&row_cells),
        )
        .collect();
    let possible_rows: Vec<Vec<String>> = std::iter::once(vec![
        "Kind".to_owned(),
        "Supplier GSTIN 2B".to_owned(),
        "Supplier GSTIN Books".to_owned(),
        "Supplier".to_owned(),
        "2B Invoice No".to_owned(),
        "Books Invoice No".to_owned(),
        "2B Date".to_owned(),
        "Books Date".to_owned(),
        "Taxable 2B".to_owned(),
        "Taxable Books".to_owned(),
        "Total 2B".to_owned(),
        "Total Books".to_owned(),
        "Differences".to_owned(),
        "Confirmed".to_owned(),
        "Confirmed at".to_owned(),
    ])
    .chain(report.possible_matches.iter().map(|m| {
        vec![
            m.kind.clone(),
            m.supplier_gstin_2b.clone(),
            m.supplier_gstin_books.clone(),
            m.supplier_name.clone(),
            m.invoice_number_2b.clone(),
            m.invoice_number_books.clone(),
            m.invoice_date_2b.clone(),
            m.invoice_date_books.clone(),
            m.taxable_2b.clone(),
            m.taxable_books.clone(),
            m.total_2b.clone(),
            m.total_books.clone(),
            m.differences
                .iter()
                .map(|d| format!("{}: 2B={} books={}", d.field, d.in_2b, d.in_books))
                .collect::<Vec<_>>()
                .join("; "),
            if m.confirmed { "Yes" } else { "No" }.to_owned(),
            opt_money(&m.confirmed_at),
        ]
    }))
    .collect();
    let duplicate_rows: Vec<Vec<String>> = std::iter::once(vec![
        "Source".to_owned(),
        "Reason".to_owned(),
        "Supplier GSTIN".to_owned(),
        "Supplier".to_owned(),
        "Invoice number".to_owned(),
        "Invoice date".to_owned(),
        "Taxable value".to_owned(),
        "Total".to_owned(),
        "Count".to_owned(),
        "Portal row IDs".to_owned(),
        "Book bill IDs".to_owned(),
    ])
    .chain(report.duplicates.iter().map(|d| {
        vec![
            d.source.clone(),
            d.reason.clone(),
            d.supplier_gstin.clone(),
            d.supplier_name.clone(),
            d.invoice_number.clone(),
            d.invoice_date.clone(),
            d.taxable_value.clone(),
            d.total.clone(),
            d.count.to_string(),
            d.received_invoice_ids.join(", "),
            d.purchase_bill_ids.join(", "),
        ]
    }))
    .collect();

    let sheets = vec![
        XlsxSheet::with_rows("Summary", summary_rows),
        XlsxSheet::with_rows("Matched", matched_rows),
        XlsxSheet::with_rows("Differences", difference_rows),
        XlsxSheet::with_rows("Books only", books_only_rows),
        XlsxSheet::with_rows("Portal only", portal_only_rows),
        XlsxSheet::with_rows("Possible matches", possible_rows),
        XlsxSheet::with_rows("Duplicates", duplicate_rows),
    ];
    let dir = data_dir.join("exports");
    std::fs::create_dir_all(&dir).map_err(|_| AppError::internal("gstr2b_export_dir"))?;
    let id = uuid::Uuid::now_v7().to_string();
    let path = dir.join(format!("gstr2b-report-{id}.xlsx"));
    write_xlsx(&path, &sheets)?;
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
    record_audit(
        &conn,
        "report_export",
        &id,
        "create",
        Some(&device),
        None,
        Some(
            &serde_json::json!({
                "kind": "gstr2b_reconciliation",
                "gstin": gstin,
                "tax_period": period,
            })
            .to_string(),
        ),
        &device,
    )
    .map_err(|_| AppError::internal("gstr2b_export_audit"))?;
    Ok(path.to_string_lossy().into_owned())
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ExportPurchaseRegisterInput {
    pub gstin: String,
    pub financial_year_id: String,
    /// `YYYY-MM` return month.
    pub tax_period: String,
}

fn tax_period_month_name(period: &str) -> Result<String, AppError> {
    let month: u32 = period
        .get(5..7)
        .and_then(|m| m.parse().ok())
        .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?;
    let name = match month {
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        1 => "January",
        2 => "February",
        3 => "March",
        _ => {
            return Err(field_err(
                "tax_period",
                "Enter the return period as YYYY-MM.",
            ));
        }
    };
    Ok(name.to_owned())
}

pub const PURCHASE_REGISTER_V2_4_HEADERS: [&str; 11] = [
    "GSTIN of Supplier/ECO *",
    "Trade/Legal name",
    "Type of inward supplies *",
    "Document type *",
    "Document number *",
    "Document date *",
    "Taxable value (₹) *",
    "Integrated tax (₹) ",
    "Central tax (₹) ",
    "State/ UT tax (₹) ",
    "Cess (₹) ",
];

/// Exports Gintee's posted purchase register in the official
/// PurchaseRegister_Template_v2.4 layout (sheet `Purchase Register`, meta rows
/// 1–2, header row 5, data from row 6, DD/MM/YYYY dates, numeric amounts).
pub fn export_purchase_register_template(
    db: &Database,
    data_dir: &std::path::Path,
    input: ExportPurchaseRegisterInput,
) -> Result<String, AppError> {
    let gstin = check_gstin_field(&input.gstin)?;
    let period = normalise_tax_period(&input.tax_period)
        .ok_or_else(|| field_err("tax_period", "Enter the return period as YYYY-MM."))?;
    if period != input.tax_period.trim() {
        return Err(field_err(
            "tax_period",
            "Enter the return period as YYYY-MM.",
        ));
    }
    let month_name = tax_period_month_name(&period)?;
    let (from, to) = period_bounds(&period)?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let fy_label: Option<String> = conn
        .query_row(
            "SELECT label FROM financial_years WHERE id = ?1",
            [&input.financial_year_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("pr_export_fy"))?;
    let Some(fy_label) = fy_label else {
        return Err(field_err(
            "financial_year_id",
            "Choose an existing financial year.",
        ));
    };
    let business: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT legal_name, trade_name FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("pr_export_business"))?;
    let Some((legal_name, trade_name)) = business else {
        return Err(field_err(
            "gstin",
            "Complete business setup before exporting the purchase register.",
        ));
    };
    let display_name = trade_name
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(legal_name);
    let mut stmt = conn
        .prepare(
            "SELECT COALESCE(vendor_gstin_snapshot, ''), vendor_name_snapshot, doc_type,
                    vendor_invoice_no, vendor_invoice_date, total_taxable_paise,
                    total_igst_paise, total_cgst_paise, total_sgst_paise, total_cess_paise
             FROM purchase_bills
             WHERE status = 'posted' AND doc_type IN ('purchase_bill', 'purchase_return')
               AND financial_year_id = ?1 AND vendor_invoice_date BETWEEN ?2 AND ?3
             ORDER BY vendor_invoice_date, COALESCE(doc_number, ''), id",
        )
        .map_err(|_| AppError::internal("pr_export_prepare"))?;
    let bills = stmt
        .query_map(params![input.financial_year_id, from, to], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, i64>(8)?,
                r.get::<_, i64>(9)?,
            ))
        })
        .map_err(|_| AppError::internal("pr_export_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("pr_export_collect"))?;

    let format_ddmmyyyy = |date: &str| -> String {
        chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .map(|d| d.format("%d/%m/%Y").to_string())
            .unwrap_or_else(|_| date.to_owned())
    };
    let empty = || vec![XlsxCell::Text(String::new())];
    let mut sheet = XlsxSheet::new("Purchase Register");
    sheet.push_row(vec![
        XlsxCell::text(""),
        XlsxCell::text("GSTIN of recipient* : "),
        XlsxCell::text(gstin.clone()),
        XlsxCell::text("Financial year* : "),
        XlsxCell::text(fy_label.clone()),
    ]);
    sheet.push_row(vec![
        XlsxCell::text(""),
        XlsxCell::text("Trade/Legal name:"),
        XlsxCell::text(display_name.clone()),
        XlsxCell::text("Tax period* : "),
        XlsxCell::text(month_name.clone()),
    ]);
    sheet.push_row(empty());
    sheet.push_row(empty());
    sheet.push_row(
        PURCHASE_REGISTER_V2_4_HEADERS
            .iter()
            .map(|h| XlsxCell::text(*h))
            .collect(),
    );
    for (vendor_gstin, vendor_name, doc_type, number, date, taxable, igst, cgst, sgst, cess) in
        &bills
    {
        let document_type = if doc_type == "purchase_return" {
            "Debit Note"
        } else {
            "Invoice"
        };
        sheet.push_row(vec![
            XlsxCell::text(vendor_gstin.clone()),
            XlsxCell::text(vendor_name.clone()),
            XlsxCell::text("B2B"),
            XlsxCell::text(document_type),
            XlsxCell::text(number.clone()),
            XlsxCell::text(format_ddmmyyyy(date)),
            XlsxCell::number(money_string(*taxable)),
            XlsxCell::number(money_string(*igst)),
            XlsxCell::number(money_string(*cgst)),
            XlsxCell::number(money_string(*sgst)),
            XlsxCell::number(money_string(*cess)),
        ]);
    }
    let dir = data_dir.join("exports");
    std::fs::create_dir_all(&dir).map_err(|_| AppError::internal("pr_export_dir"))?;
    let id = uuid::Uuid::now_v7().to_string();
    let path = dir.join(format!("purchase-register-{period}-{id}.xlsx"));
    write_xlsx(&path, &[sheet])?;
    let device: String = conn
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton = 1",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("device_identity"))?;
    record_audit(
        &conn,
        "report_export",
        &id,
        "create",
        Some(&device),
        None,
        Some(
            &serde_json::json!({
                "kind": "purchase_register_v2_4",
                "gstin": gstin,
                "tax_period": period,
                "row_count": bills.len(),
            })
            .to_string(),
        ),
        &device,
    )
    .map_err(|_| AppError::internal("pr_export_audit"))?;
    Ok(path.to_string_lossy().into_owned())
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ImsExportStatusDto {
    pub upload_format_available: bool,
    pub official_format_status: String,
    pub message: String,
}

/// IMS Offline Utility V2.0 upload JSON is verified from the utility, so the
/// decision export is available for records imported from the utility's
/// download JSON. GSTR-2B portal JSON stays unverified/blocked.
pub fn get_ims_export_status() -> ImsExportStatusDto {
    ImsExportStatusDto {
        upload_format_available: true,
        official_format_status: IMS_FORMAT_STATUS.to_owned(),
        message: "IMS decisions can be exported in the IMS Offline Utility V2.0 upload JSON format (verified from the utility) for records imported from the utility's download JSON. Decisions are recorded locally and nothing is sent to the portal automatically. Official GSTR-2B portal JSON remains unverified; the generic CSV/XLSX import covers it meanwhile.".into(),
    }
}

/// Reports which source formats this build can read. Only generic tabular
/// CSV/XLSX is accepted; official portal formats are recognised but refused
/// until B12b verifies a sample.
pub fn describe_import_source(
    file_name: Option<&str>,
    bytes: &[u8],
) -> Result<SourceFormat, AppError> {
    detect_source_format(file_name, bytes)
}

/// Adapter status pair: official GSTR-2B JSON status and IMS format status.
pub fn adapter_status() -> (&'static str, &'static str) {
    (GSTR2B_JSON_STATUS, IMS_FORMAT_STATUS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invoice_number_normalisation_strips_separators_case_and_leading_zeros() {
        assert_eq!(normalise_invoice_number("INV/001/26-27"), "INV12627");
        assert_eq!(normalise_invoice_number(" inv-1-26-27 "), "INV12627");
        assert_eq!(normalise_invoice_number("INV.0001_26/27"), "INV12627");
        assert_eq!(normalise_invoice_number("000"), "0");
        assert_eq!(normalise_invoice_number("A 001 B 020"), "A1B20");
        assert_eq!(normalise_invoice_number(""), "");
    }

    #[test]
    fn tax_periods_normalise_and_reject_bad_values() {
        assert_eq!(normalise_tax_period("2026-05").as_deref(), Some("2026-05"));
        assert_eq!(
            normalise_tax_period("2026-05-14").as_deref(),
            Some("2026-05")
        );
        assert_eq!(normalise_tax_period("05-2026").as_deref(), Some("2026-05"));
        assert_eq!(normalise_tax_period("5/2026").as_deref(), Some("2026-05"));
        assert_eq!(normalise_tax_period("2026-13"), None);
        assert_eq!(normalise_tax_period("2026"), None);
        assert_eq!(normalise_tax_period("abc-def"), None);
        assert_eq!(
            period_bounds("2026-12").unwrap(),
            ("2026-12-01".into(), "2026-12-31".into())
        );
        assert_eq!(
            period_bounds("2026-02").unwrap(),
            ("2026-02-01".into(), "2026-02-28".into())
        );
        assert!(period_bounds("2026-13").is_err());
    }

    #[test]
    fn document_types_and_eligibility_parse() {
        assert_eq!(parse_document_type("Invoice"), Some("invoice"));
        assert_eq!(parse_document_type("Credit Note"), Some("credit_note"));
        assert_eq!(parse_document_type("debit_note"), Some("debit_note"));
        assert_eq!(parse_document_type("other"), None);
        assert_eq!(parse_eligible(""), Some(true));
        assert_eq!(parse_eligible("No"), Some(false));
        assert_eq!(parse_eligible("blocked"), Some(false));
        assert_eq!(parse_eligible("maybe"), None);
    }
}
