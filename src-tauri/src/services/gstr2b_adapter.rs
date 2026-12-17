// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Adapter boundary for B12b: future official GSTR-2B JSON and IMS importers.
//!
//! B12a ships only the generic CSV/XLSX import of a normalised received-invoice
//! record. No official portal file format has been verified, so this module
//! defines the normalised shape and format detection and refuses official
//! formats with a clear message instead of guessing a schema. When anonymised
//! official samples are supplied, a parser module is added here and feeds
//! [`ParsedReceivedInvoice`] rows through the same
//! `received_invoices::import_normalised_rows_tx` write path.

use crate::services::AppError;

/// Official format verification status surfaced to the UI. B12b flips this
/// only after a real sample file is parsed and tested.
pub const OFFICIAL_FORMAT_STATUS: &str = "unverified";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFormat {
    /// Generic CSV/XLSX normalised record (B12a).
    Tabular,
    /// Official GSTR-2B JSON/Excel download (B12b; not yet verified).
    OfficialGstr2b,
    /// Official IMS download/offline-utility workbook (B12b; not yet verified).
    OfficialIms,
}

/// The normalised received-invoice record written by every importer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedReceivedInvoice {
    pub gstin: String,
    pub tax_period: String,
    /// `invoice` | `credit_note` | `debit_note`
    pub document_type: String,
    pub supplier_gstin: String,
    pub supplier_name: Option<String>,
    pub invoice_number_raw: String,
    pub invoice_date: String,
    pub taxable_value_paise: i64,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub cess_paise: i64,
    pub total_paise: i64,
    pub itc_eligible: bool,
}

/// One normalised IMS worksheet row as a future official IMS parser would emit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedImsRow {
    pub gstin: String,
    pub tax_period: String,
    pub source_key: String,
    /// `accept` | `reject` | `pending`
    pub status: String,
    pub reason: Option<String>,
}

fn looks_like_json(bytes: &[u8]) -> bool {
    let trimmed = bytes
        .iter()
        .copied()
        .skip_while(|b| b.is_ascii_whitespace())
        .take(1)
        .collect::<Vec<u8>>();
    trimmed == b"{" || trimmed == b"["
}

fn refused(kind: &str) -> AppError {
    AppError {
        code: "GST_FORMAT_UNVERIFIED".into(),
        message: format!(
            "This looks like a {kind} file, but no official format has been verified for it yet. \
             Use the generic CSV/XLSX received-invoice import with a column mapping instead."
        ),
        fields: None,
    }
}

/// Classifies an upload. JSON is treated as a candidate official portal file
/// and refused until B12b verifies its schema; everything else goes to the
/// generic tabular parser.
pub fn detect_source_format(
    file_name: Option<&str>,
    bytes: &[u8],
) -> Result<SourceFormat, AppError> {
    if looks_like_json(bytes) {
        let lower = file_name.unwrap_or("").to_ascii_lowercase();
        if lower.contains("ims") {
            return Err(refused("IMS"));
        }
        return Err(refused("GSTR-2B JSON"));
    }
    Ok(SourceFormat::Tabular)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_uploads_are_refused_as_unverified() {
        let json = br#"{"gstin":"27AAPFU0939F1ZV"}"#;
        let err = detect_source_format(Some("gstr2b.json"), json).unwrap_err();
        assert_eq!(err.code, "GST_FORMAT_UNVERIFIED");
        let err = detect_source_format(Some("ims.json"), json).unwrap_err();
        assert_eq!(err.code, "GST_FORMAT_UNVERIFIED");
        assert_eq!(
            detect_source_format(Some("data.csv"), b"Supplier GSTIN\n").unwrap(),
            SourceFormat::Tabular
        );
        assert_eq!(OFFICIAL_FORMAT_STATUS, "unverified");
    }
}
