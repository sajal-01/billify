// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Shared CSV/XLSX tabular import primitives (B10, extracted for B12a).
//!
//! Statement and received-invoice imports are untrusted files: both enforce a
//! byte cap, a row cap and strict cell parsing. The parsers are identical;
//! only the labels and caps differ.

use crate::services::AppError;
use billing_core::parse_money;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read};

#[derive(Debug, Clone, Copy)]
pub struct TabularLimits {
    pub label: &'static str,
    pub max_bytes: usize,
    pub max_rows: usize,
}

// ---------------------------------------------------------------------------
// File format detection and parsing (CSV / minimal XLSX)
// ---------------------------------------------------------------------------

pub fn detect_kind(file_name: Option<&str>, bytes: &[u8]) -> &'static str {
    // XLSX is a ZIP archive starting with "PK".
    if bytes.starts_with(b"PK\x03\x04") {
        return "xlsx";
    }
    if let Some(name) = file_name {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".xlsx") && !lower.ends_with(".csv") {
            // Claimed xlsx but is not a ZIP: still try xlsx parse to report a clear error.
            return "xlsx";
        }
    }
    "csv"
}

pub fn check_size(bytes: &[u8], limits: TabularLimits) -> Result<(), AppError> {
    if bytes.is_empty() || bytes.len() > limits.max_bytes {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: format!("{} file must be between 1 byte and 5 MB.", limits.label),
            fields: None,
        });
    }
    Ok(())
}

pub fn parse_csv(bytes: &[u8], limits: TabularLimits) -> Result<Vec<Vec<String>>, AppError> {
    let text = std::str::from_utf8(bytes).map_err(|_| AppError {
        code: "VALIDATION_ERROR".into(),
        message: "CSV file must be valid UTF-8.".into(),
        fields: None,
    })?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut current_cell = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current_cell.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current_cell.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == ',' {
            current_row.push(std::mem::take(&mut current_cell));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            current_row.push(std::mem::take(&mut current_cell));
            if !current_row.iter().all(|cell| cell.trim().is_empty()) {
                rows.push(std::mem::take(&mut current_row));
            } else {
                current_row.clear();
            }
            if rows.len() > limits.max_rows + 1 {
                return Err(AppError {
                    code: "VALIDATION_ERROR".into(),
                    message: format!("{} has more than {} rows.", limits.label, limits.max_rows),
                    fields: None,
                });
            }
        } else {
            current_cell.push(c);
        }
    }
    if !current_cell.is_empty() || !current_row.is_empty() {
        current_row.push(current_cell);
        if !current_row.iter().all(|cell| cell.trim().is_empty()) {
            rows.push(current_row);
        }
    }
    if rows.len() > limits.max_rows + 1 {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: format!("{} has more than {} rows.", limits.label, limits.max_rows),
            fields: None,
        });
    }
    Ok(rows)
}

fn xml_unescape(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Extracts simple `<t>` / text runs from an XML fragment.
fn xml_text(fragment: &str) -> String {
    let Some(start) = fragment.find('>') else {
        return String::new();
    };
    let rest = &fragment[start + 1..];
    let end = rest.rfind('<').unwrap_or(rest.len());
    xml_unescape(&rest[..end])
}

fn excel_serial_to_iso(serial: f64) -> Option<String> {
    if !serial.is_finite() || serial < 1.0 || serial > 2_958_465.0 {
        return None;
    }
    // Excel 1900 date system: serial 1 = 1900-01-01, with the leap-year bug.
    let days = serial.trunc() as i64;
    let base = chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?;
    let date = base + chrono::Duration::days(days);
    Some(date.format("%Y-%m-%d").to_string())
}

/// Minimal XLSX reader: first worksheet, shared strings and inline strings.
/// Rejects password-protected or malformed workbooks. No macros are executed;
/// the file is only read as a ZIP of XML parts.
pub fn parse_xlsx(bytes: &[u8], limits: TabularLimits) -> Result<Vec<Vec<String>>, AppError> {
    let cursor = Cursor::new(bytes);
    let mut archive = zip::ZipArchive::new(cursor).map_err(|_| AppError {
        code: "VALIDATION_ERROR".into(),
        message: "Unable to read the XLSX workbook.".into(),
        fields: None,
    })?;

    let mut shared_strings: Vec<String> = Vec::new();
    if let Ok(mut file) = archive.by_name("xl/sharedStrings.xml") {
        let mut xml = String::new();
        file.read_to_string(&mut xml)
            .map_err(|_| AppError::internal("xlsx_shared_read"))?;
        let mut idx = 0usize;
        while let Some(pos) = xml[idx..].find("<si>") {
            let start = idx + pos + 4;
            let Some(end_rel) = xml[start..].find("</si>") else {
                break;
            };
            let fragment = &xml[start..start + end_rel];
            shared_strings.push(xml_text(fragment));
            idx = start + end_rel + 5;
        }
    }

    // Prefer a worksheet named "Purchase Register" (the official v2.4
    // template puts "Read Me" first); otherwise pick the first worksheet in
    // numeric suffix order.
    let mut preferred_sheet: Option<String> = None;
    let wb_xml = archive.by_name("xl/workbook.xml").ok().and_then(|mut f| {
        let mut s = String::new();
        f.read_to_string(&mut s).ok().map(|_| s)
    });
    let rels_xml = archive
        .by_name("xl/_rels/workbook.xml.rels")
        .ok()
        .and_then(|mut f| {
            let mut s = String::new();
            f.read_to_string(&mut s).ok().map(|_| s)
        });
    if let (Some(wb_xml), Some(rels_xml)) = (wb_xml, rels_xml) {
        {
            let mut targets: Vec<(String, String)> = Vec::new();
            let mut search = rels_xml.as_str();
            while let Some(pos) = search.find("<Relationship") {
                let rest = &search[pos..];
                let end = rest.find('>').map(|e| e + 1).unwrap_or(rest.len());
                let tag = &rest[..end];
                let attr = |name: &str| -> Option<String> {
                    let needle = format!("{name}=\"");
                    let start = tag.find(&needle)? + needle.len();
                    let tail = &tag[start..];
                    let stop = tail.find('"')?;
                    Some(tail[..stop].to_owned())
                };
                if let (Some(id), Some(target)) = (attr("Id"), attr("Target")) {
                    targets.push((id, target));
                }
                search = &rest[end..];
            }
            let mut search = wb_xml.as_str();
            while let Some(pos) = search.find("<sheet ") {
                let rest = &search[pos..];
                let end = rest.find('>').map(|e| e + 1).unwrap_or(rest.len());
                let tag = &rest[..end];
                let attr = |name: &str| -> Option<String> {
                    let needle = format!("{name}=\"");
                    let start = tag.find(&needle)? + needle.len();
                    let tail = &tag[start..];
                    let stop = tail.find('"')?;
                    Some(tail[..stop].to_owned())
                };
                let name = attr("name");
                let rid = attr("r:id");
                if let (Some(name), Some(rid)) = (name, rid)
                    && name.eq_ignore_ascii_case("Purchase Register")
                    && let Some((_, target)) = targets.iter().find(|(id, _)| *id == rid)
                {
                    let path = if target.starts_with("xl/") {
                        target.clone()
                    } else if let Some(stripped) = target.strip_prefix('/') {
                        stripped.to_owned()
                    } else {
                        format!("xl/{}", target.trim_start_matches("./"))
                    };
                    preferred_sheet = Some(path);
                    break;
                }
                search = &rest[end..];
            }
        }
    }
    let sheet_name = if let Some(path) = preferred_sheet {
        path
    } else {
        let mut sheet_names: Vec<(u32, String)> = (0..archive.len())
            .filter_map(|i| {
                let name = archive.by_index(i).ok()?.name().ok()?.into_owned();
                if name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml") {
                    let num: u32 = name
                        .trim_start_matches("xl/worksheets/sheet")
                        .trim_end_matches(".xml")
                        .parse()
                        .unwrap_or(u32::MAX);
                    Some((num, name))
                } else {
                    None
                }
            })
            .collect();
        sheet_names.sort_by_key(|(n, _)| *n);
        match sheet_names.into_iter().next() {
            Some((_, sheet_name)) => sheet_name,
            None => {
                return Err(AppError {
                    code: "VALIDATION_ERROR".into(),
                    message: "The XLSX workbook has no worksheet.".into(),
                    fields: None,
                });
            }
        }
    };
    let mut sheet_xml = String::new();
    archive
        .by_name(&sheet_name)
        .map_err(|_| AppError {
            code: "VALIDATION_ERROR".into(),
            message: "The XLSX worksheet could not be read.".into(),
            fields: None,
        })?
        .read_to_string(&mut sheet_xml)
        .map_err(|_| AppError {
            code: "VALIDATION_ERROR".into(),
            message: "The XLSX worksheet could not be read.".into(),
            fields: None,
        })?;

    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut pos = 0usize;
    while let Some(row_rel) = sheet_xml[pos..].find("<row") {
        let row_start = pos + row_rel;
        let Some(open_end_rel) = sheet_xml[row_start..].find('>') else {
            break;
        };
        let content_start = row_start + open_end_rel + 1;
        let Some(close_rel) = sheet_xml[content_start..].find("</row>") else {
            break;
        };
        let row_xml = &sheet_xml[content_start..content_start + close_rel];
        pos = content_start + close_rel + 6;

        let mut cells: Vec<String> = Vec::new();
        let mut cpos = 0usize;
        while let Some(c_rel) = row_xml[cpos..].find("<c") {
            let c_start = cpos + c_rel;
            let Some(attr_end_rel) = row_xml[c_start..].find('>') else {
                break;
            };
            let attrs = &row_xml[c_start..c_start + attr_end_rel];
            let self_closing = attrs.ends_with('/');
            let cell_end_rel = if self_closing {
                0
            } else {
                row_xml[c_start + attr_end_rel + 1..]
                    .find("</c>")
                    .unwrap_or(0)
            };
            let cell_inner = if self_closing {
                ""
            } else {
                &row_xml[c_start + attr_end_rel + 1..c_start + attr_end_rel + 1 + cell_end_rel]
            };
            cpos = if self_closing {
                c_start + attr_end_rel + 1
            } else {
                c_start + attr_end_rel + 1 + cell_end_rel + 4
            };

            // Column index from r="B3" (optional).
            let col_idx = attrs
                .split_whitespace()
                .find_map(|part| part.strip_prefix("r=\""))
                .and_then(|reference| {
                    let letters: String = reference
                        .trim_end_matches('"')
                        .chars()
                        .take_while(|c| c.is_ascii_alphabetic())
                        .collect();
                    if letters.is_empty() {
                        return None;
                    }
                    let mut n: u32 = 0;
                    for ch in letters.chars() {
                        n = n
                            .checked_mul(26)?
                            .checked_add((ch.to_ascii_uppercase() as u32).checked_sub(64)?)?;
                    }
                    n.checked_sub(1)
                });

            let cell_type = attrs
                .split_whitespace()
                .find_map(|part| part.strip_prefix("t=\""))
                .map(|t| t.trim_end_matches('"').to_owned());
            let value = match cell_type.as_deref() {
                Some("s") => {
                    let v = xml_text(cell_inner);
                    v.parse::<usize>()
                        .ok()
                        .and_then(|i| shared_strings.get(i).cloned())
                        .unwrap_or_default()
                }
                Some("inlineStr") => {
                    // First <t> inside <is>; take text up to its closing </t>.
                    if let Some(t_start) = cell_inner.find("<t")
                        && let Some(gt) = cell_inner[t_start..].find('>')
                    {
                        let body = &cell_inner[t_start + gt + 1..];
                        let end = body.find("</t>").unwrap_or(body.len());
                        xml_unescape(&body[..end])
                    } else {
                        String::new()
                    }
                }
                Some("str") | Some("b") | Some("e") => xml_text(cell_inner),
                _ => {
                    let raw = xml_text(cell_inner);
                    // A date cell stores a serial number with a date style; we
                    // only convert when the number is a plausible serial and
                    // looks like a date (whole number in Excel date range and
                    // column expects a date downstream). Keep raw here; the
                    // row mapper tries ISO/date formats and falls back to serial.
                    raw
                }
            };
            if let Some(idx) = col_idx {
                let idx = idx as usize;
                if idx < 4096 {
                    if cells.len() <= idx {
                        cells.resize(idx + 1, String::new());
                    }
                    cells[idx] = value;
                } else {
                    cells.push(value);
                }
            } else {
                cells.push(value);
            }
        }
        if !cells.iter().all(|cell| cell.trim().is_empty()) {
            rows.push(cells);
        }
        if rows.len() > limits.max_rows + 1 {
            return Err(AppError {
                code: "VALIDATION_ERROR".into(),
                message: format!("{} has more than {} rows.", limits.label, limits.max_rows),
                fields: None,
            });
        }
    }
    if rows.is_empty() {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "The XLSX worksheet has no rows.".into(),
            fields: None,
        });
    }
    Ok(rows)
}

pub fn parse_tabular_rows(
    file_name: Option<&str>,
    bytes: &[u8],
    limits: TabularLimits,
) -> Result<(&'static str, Vec<Vec<String>>), AppError> {
    check_size(bytes, limits)?;
    let kind = detect_kind(file_name, bytes);
    let rows = if kind == "xlsx" {
        parse_xlsx(bytes, limits)?
    } else {
        parse_csv(bytes, limits)?
    };
    if rows.len() < 2 {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: format!(
                "{} needs a header row and at least one data row.",
                limits.label
            ),
            fields: None,
        });
    }
    if rows.len() - 1 > limits.max_rows {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: format!("{} has more than {} rows.", limits.label, limits.max_rows),
            fields: None,
        });
    }
    Ok((kind, rows))
}

// ---------------------------------------------------------------------------
// Dates, money, mapping
// ---------------------------------------------------------------------------

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

/// Parses the common Indian bank statement date formats to `YYYY-MM-DD`:
/// `YYYY-MM-DD`, `DD/MM/YYYY`, `DD-MM-YYYY`, `YYYY/MM/DD`, `DD-MMM-YYYY`,
/// `DD MMM YYYY`, and Excel serial numbers.
pub fn parse_date(raw: &str) -> Option<String> {
    let v = raw.trim();
    if v.is_empty() {
        return None;
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(v, "%Y-%m-%d") {
        return Some(date.format("%Y-%m-%d").to_string());
    }
    for fmt in ["%d/%m/%Y", "%d-%m-%Y", "%Y/%m/%d", "%d/%m/%y", "%d-%m-%y"] {
        if let Ok(date) = chrono::NaiveDate::parse_from_str(v, fmt) {
            return Some(date.format("%Y-%m-%d").to_string());
        }
    }
    let lower = v.to_ascii_lowercase().replace(['-', '/', '.'], " ");
    let parts: Vec<&str> = lower.split_whitespace().collect();
    if parts.len() == 3 {
        // DD MMM YYYY or MMM DD YYYY
        if let Some(month) = MONTHS.iter().position(|m| *m == parts[1])
            && let (Ok(day), Ok(year)) = (parts[0].parse::<u32>(), parts[2].parse::<i32>())
            && let Some(date) = chrono::NaiveDate::from_ymd_opt(year, month as u32 + 1, day)
        {
            return Some(date.format("%Y-%m-%d").to_string());
        }
    }
    // Excel serial number (e.g. 46161 or 46161.5). Only when it has no date
    // punctuation and is in a plausible range (1990..2100).
    if let Ok(serial) = v.parse::<f64>()
        && (32874.0..=73415.0).contains(&serial)
        && let Some(iso) = excel_serial_to_iso(serial)
    {
        return Some(iso);
    }
    None
}

/// Parses a statement amount cell into integer paise. Accepts commas, a
/// leading currency marker (₹, INR, Rs.), a trailing Dr/Cr marker, and
/// parentheses for negatives. Never uses floats for the final paise value.
pub fn parse_amount(raw: &str) -> Option<i64> {
    let mut s = raw.trim().to_owned();
    if s.is_empty() {
        return None;
    }
    let mut negative = false;
    if s.starts_with('(') && s.ends_with(')') {
        negative = true;
        s = s[1..s.len() - 1].trim().to_owned();
    }
    let lower = s.to_ascii_lowercase();
    let has_dr = lower.ends_with("dr") || lower.ends_with("dr.");
    let has_cr = lower.ends_with("cr") || lower.ends_with("cr.");
    if has_dr || has_cr {
        s = s[..s.len() - if s.ends_with('.') { 3 } else { 2 }]
            .trim()
            .to_owned();
    }
    for prefix in ["₹", "inr", "rs.", "rs", "₹ "] {
        if s.to_ascii_lowercase().starts_with(prefix) {
            s = s[prefix.len()..].trim().to_owned();
            break;
        }
    }
    if s.starts_with('-') {
        negative = true;
        s = s[1..].trim().to_owned();
    }
    s = s.replace([',', ' '], "");
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let paise = parse_money(&s).ok()?;
    Some(if negative { -paise } else { paise })
}

pub fn normalize_header(h: &str) -> String {
    h.trim()
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn header_signature(headers: &[String]) -> String {
    let joined = headers
        .iter()
        .map(|h| normalize_header(h))
        .collect::<Vec<_>>()
        .join("|");
    let mut hasher = Sha256::new();
    hasher.update(joined.as_bytes());
    let digest = hasher.finalize();
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

pub fn header_index(headers: &[String], needles: &[&str]) -> Option<u32> {
    for (idx, header) in headers.iter().enumerate() {
        let norm = normalize_header(header);
        if needles.iter().any(|needle| norm.contains(needle)) {
            return u32::try_from(idx).ok();
        }
    }
    None
}
