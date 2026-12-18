// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Adapter for official GST formats used by B12.
//!
//! - **GSTR-2B portal JSON**: stays **unverified/blocked**. No portal-downloaded
//!   GSTR-2B file is present in `reference/gst/` (the `saralkar-*` files are
//!   third-party output and never used as a specification). JSON uploads that
//!   are not an IMS download are refused with a clear message; the generic
//!   CSV/XLSX import covers GSTR-2B data meanwhile.
//! - **IMS Offline Utility V2.0**: the download (`{rtin, imsDetails:{...}}`)
//!   and upload (`{rtin, reqtyp:"SAVE", invdata:{...}}`) structures were
//!   verified by static inspection of the official utility's VBA
//!   (`xl/vbaProject.bin`; macros were never run) and recorded in
//!   `docs/GST-FORMATS.md`. This module parses the download structure
//!   tolerantly and builds the decision export in the verified upload shape.

use crate::services::AppError;
use billing_core::gstin::validate_gstin;
use serde_json::{Map, Value};

/// Official GSTR-2B portal JSON status surfaced to the UI. Remains
/// `unverified` until a portal-downloaded file is supplied.
pub const OFFICIAL_FORMAT_STATUS: &str = "unverified";
pub const GSTR2B_JSON_STATUS: &str = "unverified";
/// IMS format verification status: verified from the official utility's VBA.
pub const IMS_FORMAT_STATUS: &str = "verified_from_utility_v2_0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFormat {
    /// Generic CSV/XLSX normalised record (B12a / generic import).
    Tabular,
    /// Official GSTR-2B JSON/Excel download (blocked, not verified).
    OfficialGstr2b,
    /// Official IMS Offline Utility V2.0 download JSON (verified).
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
            "This looks like a {kind} file, but no official GSTR-2B portal format has been verified. \
             Import the IMS Offline Utility download JSON if it is an IMS file, or use the generic CSV/XLSX import."
        ),
        fields: None,
    }
}

/// Classifies an upload. JSON with an `imsDetails` object is an IMS Offline
/// Utility download (verified); other JSON is treated as an unverified
/// GSTR-2B portal file and refused; everything else is generic tabular.
pub fn detect_source_format(
    file_name: Option<&str>,
    bytes: &[u8],
) -> Result<SourceFormat, AppError> {
    if looks_like_json(bytes) {
        if let Ok(value) = serde_json::from_slice::<Value>(bytes)
            && value.get("imsDetails").is_some_and(Value::is_object)
        {
            return Ok(SourceFormat::OfficialIms);
        }
        let lower = file_name.unwrap_or("").to_ascii_lowercase();
        if lower.contains("ims") {
            return Err(AppError {
                code: "IMS_UNSUPPORTED_FORMAT".into(),
                message: "This IMS file does not contain the verified IMS Offline Utility V2.0 \
                          download structure (an imsDetails object). Export the download JSON from \
                          the IMS Offline Utility, or use the generic CSV/XLSX import."
                    .into(),
                fields: None,
            });
        }
        return Err(refused("GSTR-2B JSON"));
    }
    Ok(SourceFormat::Tabular)
}

// ---------------------------------------------------------------------------
// IMS Offline Utility V2.0 download JSON (verified structure)
// ---------------------------------------------------------------------------

fn text_value(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_owned())
        }
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn parse_paise(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Null => Some(0),
        Value::Number(n) => billing_core::parse_money(&n.to_string()).ok(),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                Some(0)
            } else {
                crate::services::tabular_import::parse_amount(t)
            }
        }
        _ => None,
    }
}

fn parse_ims_date(raw: &str) -> Option<String> {
    let v = raw.trim();
    for fmt in ["%d-%m-%Y", "%d/%m/%Y", "%Y-%m-%d", "%d-%m-%y", "%d/%m/%y"] {
        if let Ok(date) = chrono::NaiveDate::parse_from_str(v, fmt) {
            return Some(date.format("%Y-%m-%d").to_string());
        }
    }
    crate::services::tabular_import::parse_date(v)
}

fn ims_error(message: impl Into<String>) -> AppError {
    AppError {
        code: "IMS_FORMAT_ERROR".into(),
        message: message.into(),
        fields: None,
    }
}

fn unsupported(message: impl Into<String>) -> AppError {
    AppError {
        code: "IMS_UNSUPPORTED_FORMAT".into(),
        message: message.into(),
        fields: None,
    }
}

/// One parsed record from an IMS Offline Utility V2.0 download JSON.
#[derive(Debug, Clone)]
pub struct ImsDownloadRow {
    /// `b2b` | `b2bcn` | `b2bdn`
    pub section: String,
    /// `invoice` | `credit_note` | `debit_note`
    pub document_type: String,
    pub supplier_gstin: String,
    pub supplier_name: Option<String>,
    pub invoice_number: String,
    pub invoice_date: String,
    pub taxable_value_paise: i64,
    pub cgst_paise: i64,
    pub sgst_paise: i64,
    pub igst_paise: i64,
    pub cess_paise: i64,
    pub total_paise: i64,
    /// Initial action code from the utility (`A`/`R`/`P`/`N`) mapped to
    /// `accept` | `reject` | `pending`; `None` for No Action.
    pub action: Option<String>,
    pub remarks: Option<String>,
    pub payload: Value,
}

#[derive(Debug, Clone)]
pub struct ImsDownload {
    pub rtin: String,
    pub rows: Vec<ImsDownloadRow>,
    pub ignored_sections: Vec<String>,
}

const IMS_MAX_ROWS: usize = 20_000;

/// Parses the verified IMS Offline Utility V2.0 download JSON. Unknown
/// sections are ignored, missing sections are accepted; a structure without
/// an `imsDetails` object yields a clear unsupported-structure error.
pub fn parse_ims_download(bytes: &[u8], max_bytes: usize) -> Result<ImsDownload, AppError> {
    if bytes.is_empty() || bytes.len() > max_bytes {
        return Err(ims_error("The IMS file must be between 1 byte and 5 MB."));
    }
    let root: Value =
        serde_json::from_slice(bytes).map_err(|_| ims_error("The IMS file is not valid JSON."))?;
    let Some(root_obj) = root.as_object() else {
        return Err(unsupported(
            "The IMS file must be a JSON object with an imsDetails object.",
        ));
    };
    let Some(details) = root_obj.get("imsDetails").and_then(Value::as_object) else {
        return Err(unsupported(
            "This JSON does not use the verified IMS Offline Utility V2.0 download structure \
             (missing the imsDetails object). Export the download JSON from the IMS Offline Utility, \
             or use the generic CSV/XLSX import.",
        ));
    };
    let rtin = text_value(root_obj.get("rtin"))
        .map(|g| g.to_ascii_uppercase())
        .unwrap_or_default();
    if !rtin.is_empty() && (rtin.len() != 15 || validate_gstin(&rtin).is_err()) {
        return Err(ims_error(
            "The IMS file's rtin is not a valid 15-character GSTIN.",
        ));
    }

    let mut rows: Vec<ImsDownloadRow> = Vec::new();
    let mut ignored_sections: Vec<String> = Vec::new();
    for (section, value) in details {
        let target = match section.as_str() {
            "b2b" => Some(("b2b", "invoice")),
            "b2bcn" => Some(("b2bcn", "credit_note")),
            "b2bdn" => Some(("b2bdn", "debit_note")),
            _ => None,
        };
        let Some((section_key, doc_type)) = target else {
            ignored_sections.push(section.clone());
            continue;
        };
        let items = match value {
            Value::Null => continue,
            Value::Array(items) => items,
            _ => {
                return Err(unsupported(format!(
                    "The imsDetails.{section} section must be an array."
                )));
            }
        };
        for (idx, item) in items.iter().enumerate() {
            let Some(obj) = item.as_object() else {
                return Err(ims_error(format!(
                    "imsDetails.{section}[{idx}] is not an object."
                )));
            };
            let row_label = format!("imsDetails.{section}[{idx}]");
            let supplier_gstin = text_value(obj.get("stin"))
                .map(|s| s.to_ascii_uppercase())
                .ok_or_else(|| {
                    ims_error(format!("{row_label}: supplier GSTIN (stin) is missing."))
                })?;
            if supplier_gstin.len() != 15 || validate_gstin(&supplier_gstin).is_err() {
                return Err(ims_error(format!(
                    "{row_label}: supplier GSTIN '{supplier_gstin}' is not valid."
                )));
            }
            let invoice_number = text_value(obj.get("inum"))
                .or_else(|| text_value(obj.get("nt_num")))
                .ok_or_else(|| {
                    ims_error(format!("{row_label}: invoice/note number is missing."))
                })?;
            let date_raw = text_value(obj.get("idt"))
                .or_else(|| text_value(obj.get("nt_dt")))
                .ok_or_else(|| ims_error(format!("{row_label}: invoice/note date is missing.")))?;
            let invoice_date = parse_ims_date(&date_raw).ok_or_else(|| {
                ims_error(format!("{row_label}: unrecognised date '{date_raw}'."))
            })?;
            let amount = |key: &str| -> Result<i64, AppError> {
                // Omitted or null optional amount fields are treated as zero;
                // a present non-numeric value is still an error.
                if matches!(obj.get(key), None | Some(Value::Null)) {
                    return Ok(0);
                }
                let parsed = parse_paise(obj.get(key))
                    .ok_or_else(|| ims_error(format!("{row_label}: {key} is not a number.")))?;
                if parsed < 0 {
                    return Err(ims_error(format!("{row_label}: {key} cannot be negative.")));
                }
                Ok(parsed)
            };
            let taxable = amount("txval")?;
            let igst = amount("iamt")?;
            let cgst = amount("camt")?;
            let sgst = amount("samt")?;
            let cess = amount("cess")?;
            let total = match obj.get("val") {
                Some(v) if !v.is_null() => amount("val")?,
                _ => taxable + igst + cgst + sgst + cess,
            };
            let action = match text_value(obj.get("action")).as_deref() {
                Some("A") => Some("accept".to_owned()),
                Some("R") => Some("reject".to_owned()),
                Some("P") => Some("pending".to_owned()),
                _ => None,
            };
            let remarks = text_value(obj.get("remarks"));
            rows.push(ImsDownloadRow {
                section: section_key.to_owned(),
                document_type: doc_type.to_owned(),
                supplier_gstin,
                supplier_name: text_value(obj.get("tradenm")),
                invoice_number,
                invoice_date,
                taxable_value_paise: taxable,
                cgst_paise: cgst,
                sgst_paise: sgst,
                igst_paise: igst,
                cess_paise: cess,
                total_paise: total,
                action,
                remarks,
                payload: item.clone(),
            });
            if rows.len() > IMS_MAX_ROWS {
                return Err(ims_error(format!(
                    "The IMS file has more than {IMS_MAX_ROWS} records."
                )));
            }
        }
    }
    Ok(ImsDownload {
        rtin,
        rows,
        ignored_sections,
    })
}

/// One row of the verified IMS upload JSON (`invdata`).
#[derive(Debug, Clone)]
pub struct ImsDecisionExportRow {
    pub section: String,
    pub payload: Value,
    /// `A` | `R` | `P` | `N`
    pub action: &'static str,
    pub remarks: Option<String>,
}

/// Maps an internal IMS decision status to the utility's action code.
pub fn action_code(status: Option<&str>) -> &'static str {
    match status {
        Some("accept") => "A",
        Some("reject") => "R",
        Some("pending") => "P",
        _ => "N",
    }
}

/// Builds the verified IMS Offline Utility V2.0 upload/decision JSON:
/// `{rtin, reqtyp:"SAVE", invdata:{b2b:[...], b2bcn:[...], b2bdn:[...]}}`.
/// Each record echoes the original utility payload with `action` and an
/// optional `remarks` updated from the user's recorded decision.
pub fn build_ims_upload_json(rtin: &str, rows: &[ImsDecisionExportRow]) -> Value {
    let mut invdata: Map<String, Value> = Map::new();
    invdata.insert("b2b".into(), Value::Array(Vec::new()));
    invdata.insert("b2bdn".into(), Value::Array(Vec::new()));
    invdata.insert("b2bcn".into(), Value::Array(Vec::new()));
    for row in rows {
        let Some(section) = invdata.get_mut(&row.section).and_then(Value::as_array_mut) else {
            continue;
        };
        let mut obj = row.payload.as_object().cloned().unwrap_or_default();
        obj.insert("action".into(), Value::String(row.action.to_owned()));
        if let Some(remarks) = row
            .remarks
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
        {
            obj.insert("remarks".into(), Value::String(remarks.to_owned()));
        }
        section.push(Value::Object(obj));
    }
    let mut root = Map::new();
    root.insert("rtin".into(), Value::String(rtin.to_owned()));
    root.insert("reqtyp".into(), Value::String("SAVE".into()));
    root.insert("invdata".into(), Value::Object(invdata));
    Value::Object(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_uploads_are_classified_and_unverified_gstr2b_is_refused() {
        let json = br#"{"gstin":"27AAPFU0939F1ZV"}"#;
        let err = detect_source_format(Some("gstr2b.json"), json).unwrap_err();
        assert_eq!(err.code, "GST_FORMAT_UNVERIFIED");
        let err = detect_source_format(Some("ims.json"), json).unwrap_err();
        assert_eq!(err.code, "IMS_UNSUPPORTED_FORMAT");
        assert_eq!(
            detect_source_format(Some("data.csv"), b"Supplier GSTIN\n").unwrap(),
            SourceFormat::Tabular
        );
        let ims = br#"{"rtin":"27AAPFU0939F1ZV","imsDetails":{}}"#;
        assert_eq!(
            detect_source_format(Some("ims-download.json"), ims).unwrap(),
            SourceFormat::OfficialIms
        );
        assert_eq!(OFFICIAL_FORMAT_STATUS, "unverified");
        assert_eq!(IMS_FORMAT_STATUS, "verified_from_utility_v2_0");
    }

    #[test]
    fn parses_tolerant_ims_download_and_maps_actions() {
        let raw = br#"{
            "rtin":"27AAPFU0939F1ZV",
            "imsDetails":{
                "b2b":[{"stin":"29AASFK2271P1ZG","tradenm":"Synthetic Supplier","inum":"INV-1","inv_typ":"R","idt":"05-05-2026","val":118.00,"action":"A","pos":"27","txval":100.00,"iamt":0,"camt":9.00,"samt":9.00,"cess":0,"remarks":"ok"}],
                "b2bcn":[{"stin":"29AASFK2271P1ZG","tradenm":"Synthetic Supplier","nt_num":"CN-1","nt_dt":"06-05-2026","val":59.00,"action":"P","pos":"27","txval":50.00,"camt":4.50,"samt":4.50,"remarks":"check"}],
                "eco":[],
                "futureSection":[{"x":1}]
            }
        }"#;
        let parsed = parse_ims_download(raw, 1024 * 1024).unwrap();
        assert_eq!(parsed.rtin, "27AAPFU0939F1ZV");
        assert_eq!(parsed.rows.len(), 2);
        assert_eq!(parsed.rows[0].document_type, "invoice");
        assert_eq!(parsed.rows[0].action.as_deref(), Some("accept"));
        assert_eq!(parsed.rows[0].total_paise, 11800);
        assert_eq!(parsed.rows[1].document_type, "credit_note");
        assert_eq!(parsed.rows[1].invoice_number, "CN-1");
        assert!(parsed.ignored_sections.contains(&"eco".to_owned()));
        assert!(
            parsed
                .ignored_sections
                .contains(&"futureSection".to_owned())
        );
    }

    #[test]
    fn rejects_unsupported_ims_structure_clearly() {
        let err = parse_ims_download(br#"{"foo":1}"#, 1024).unwrap_err();
        assert_eq!(err.code, "IMS_UNSUPPORTED_FORMAT");
        let err = parse_ims_download(br#"{"imsDetails":[]}"#, 1024).unwrap_err();
        assert_eq!(err.code, "IMS_UNSUPPORTED_FORMAT");
        let err = parse_ims_download(b"not json", 1024).unwrap_err();
        assert_eq!(err.code, "IMS_FORMAT_ERROR");
    }

    #[test]
    fn builds_verified_upload_structure_from_payloads() {
        let payload = serde_json::json!({
            "stin":"29AASFK2271P1ZG","inum":"INV-1","inv_typ":"R","idt":"05-05-2026",
            "val":118.0,"action":"N","pos":"27","txval":100.0,"iamt":0,"camt":9.0,
            "samt":9.0,"cess":0,"srcform":"R1","rtnprd":"052026","srcfilstatus":"Y",
            "ispendactblocked":"N","isRemarksBlocked":"N","isEdit":"N"
        });
        let json = build_ims_upload_json(
            "27AAPFU0939F1ZV",
            &[ImsDecisionExportRow {
                section: "b2b".into(),
                payload,
                action: "R",
                remarks: Some("Rate mismatch".into()),
            }],
        );
        assert_eq!(json["rtin"], "27AAPFU0939F1ZV");
        assert_eq!(json["reqtyp"], "SAVE");
        assert_eq!(json["invdata"]["b2b"][0]["action"], "R");
        assert_eq!(json["invdata"]["b2b"][0]["remarks"], "Rate mismatch");
        assert_eq!(json["invdata"]["b2b"][0]["stin"], "29AASFK2271P1ZG");
        assert_eq!(json["invdata"]["b2bcn"].as_array().unwrap().len(), 0);
    }
}
