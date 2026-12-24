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
use std::borrow::Cow;

#[path = "tabular_xlsx.rs"]
mod xlsx;

pub(crate) const MAX_IMPORT_BYTES: usize = 10 * 1024 * 1024;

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
            message: format!(
                "{} file must be between 1 byte and {} MiB.",
                limits.label,
                limits.max_bytes / (1024 * 1024)
            ),
            fields: None,
        });
    }
    Ok(())
}

fn csv_text(bytes: &[u8]) -> Result<Cow<'_, str>, AppError> {
    if let [0xff, 0xfe, payload @ ..] | [0xfe, 0xff, payload @ ..] = bytes {
        let invalid = || AppError {
            code: "VALIDATION_ERROR".into(),
            message: "CSV file contains invalid UTF-16.".into(),
            fields: None,
        };
        let (pairs, remainder) = payload.as_chunks::<2>();
        if !remainder.is_empty() {
            return Err(invalid());
        }
        let decode = if bytes[0] == 0xff {
            u16::from_le_bytes
        } else {
            u16::from_be_bytes
        };
        return char::decode_utf16(pairs.iter().copied().map(decode))
            .collect::<Result<String, _>>()
            .map(Cow::Owned)
            .map_err(|_| invalid());
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok(Cow::Borrowed(text.trim_start_matches('\u{FEFF}')));
    }
    // Windows-1252 differs from Latin-1 only in the C1 range.
    const C1: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    Ok(Cow::Owned(
        bytes
            .iter()
            .map(|&byte| match byte {
                0x80..=0x9f => C1[usize::from(byte - 0x80)],
                _ => char::from(byte),
            })
            .collect(),
    ))
}

fn csv_delimiter(text: &str) -> char {
    let mut quoted = false;
    let mut counts = [0; 3];
    let separators = [',', ';', '\t'];
    for ch in text.trim_start_matches(['\r', '\n']).chars() {
        match ch {
            '"' => quoted = !quoted,
            '\r' | '\n' if !quoted => break,
            _ if !quoted => {
                if let Some(index) = separators.iter().position(|&separator| separator == ch) {
                    counts[index] += 1;
                }
            }
            _ => {}
        }
    }
    let index = (0..separators.len())
        .max_by_key(|&index| (counts[index], std::cmp::Reverse(index)))
        .unwrap_or(0);
    separators[index]
}

pub fn parse_csv(bytes: &[u8], limits: TabularLimits) -> Result<Vec<Vec<String>>, AppError> {
    check_size(bytes, limits)?;
    let text = csv_text(bytes)?;
    let delimiter = csv_delimiter(&text);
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
        } else if c == delimiter {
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
    if in_quotes {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "CSV file contains an unterminated quoted field.".into(),
            fields: None,
        });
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

fn excel_serial_to_iso(serial: f64, date_1904: bool) -> Option<String> {
    let minimum = if date_1904 { 0.0 } else { 1.0 };
    if !(minimum..=2_958_465.0).contains(&serial) {
        return None;
    }
    let days = serial.trunc() as i64;
    let base = if date_1904 {
        chrono::NaiveDate::from_ymd_opt(1904, 1, 1)?
    } else if days < 60 {
        chrono::NaiveDate::from_ymd_opt(1899, 12, 31)?
    } else if days == 60 {
        // Excel's fictitious 1900-02-29 is not a valid calendar date.
        return None;
    } else {
        chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?
    };
    let date = base.checked_add_signed(chrono::Duration::days(days))?;
    (date <= chrono::NaiveDate::from_ymd_opt(9999, 12, 31)?).then(|| date.to_string())
}

/// Reads worksheets in workbook order, including hidden sheets and explicit blank rows.
pub fn parse_xlsx(bytes: &[u8], limits: TabularLimits) -> Result<Vec<Vec<String>>, AppError> {
    xlsx::read_xlsx(bytes, limits, true)
}

pub(super) fn parse_xlsx_selected(
    bytes: &[u8],
    limits: TabularLimits,
) -> Result<Vec<Vec<String>>, AppError> {
    xlsx::read_xlsx(bytes, limits, false)
}

pub fn parse_tabular_rows(
    file_name: Option<&str>,
    bytes: &[u8],
    limits: TabularLimits,
) -> Result<(&'static str, Vec<Vec<String>>), AppError> {
    check_size(bytes, limits)?;
    let kind = detect_kind(file_name, bytes);
    let rows = if kind == "xlsx" {
        parse_xlsx_selected(bytes, limits)?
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
    for (separator, iso, long, short) in [
        ('-', "%Y-%m-%d", "%d-%m-%Y", "%d-%m-%y"),
        ('/', "%Y/%m/%d", "%d/%m/%Y", "%d/%m/%y"),
    ] {
        let Some((first, rest)) = v.split_once(separator) else {
            continue;
        };
        let Some((_, last)) = rest.split_once(separator) else {
            continue;
        };
        let fmt = if first.len() == 4 {
            iso
        } else if last.len() == 4 {
            long
        } else if last.len() == 2 {
            short
        } else {
            continue;
        };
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
        && let Some(iso) = excel_serial_to_iso(serial, false)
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
        if needles
            .iter()
            .any(|needle| norm == *needle || (needle.len() > 2 && norm.contains(needle)))
        {
            return u32::try_from(idx).ok();
        }
    }
    None
}
