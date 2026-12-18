// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Minimal multi-sheet XLSX writer built on the existing `zip` dependency.
//!
//! Billify writes reconciliation reports, the Purchase Register v2.4 layout and
//! profitability exports as real `.xlsx` workbooks. Cells are either inline
//! text (XML-escaped) or raw numeric decimals; all money values are passed as
//! decimal strings produced by `money_string`, so no floating point is used to
//! compute or format amounts. The writer never parses or writes macros.

use crate::services::AppError;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XlsxCell {
    Text(String),
    /// A decimal numeric string such as `1234.50`; written verbatim as a number.
    Number(String),
}

impl XlsxCell {
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }

    pub fn number(value: impl Into<String>) -> Self {
        Self::Number(value.into())
    }
}

#[derive(Debug, Clone)]
pub struct XlsxSheet {
    pub name: String,
    pub rows: Vec<Vec<XlsxCell>>,
}

impl XlsxSheet {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            rows: Vec::new(),
        }
    }

    pub fn with_rows(name: impl Into<String>, rows: Vec<Vec<String>>) -> Self {
        Self {
            name: name.into(),
            rows: rows
                .into_iter()
                .map(|row| row.into_iter().map(XlsxCell::Text).collect())
                .collect(),
        }
    }

    pub fn push_row(&mut self, row: Vec<XlsxCell>) {
        self.rows.push(row);
    }
}

fn xml_escape(input: &str) -> String {
    // Strip control characters that are illegal in XML 1.0.
    input
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn column_letters(mut idx: usize) -> String {
    let mut out = Vec::new();
    idx += 1;
    while idx > 0 {
        let rem = (idx - 1) % 26;
        out.push((b'A' + rem as u8) as char);
        idx = (idx - 1) / 26;
    }
    out.into_iter().rev().collect()
}

fn sanitize_sheet_name(name: &str, fallback_index: usize) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '[' | ']' | ':' | '*' | '?' | '/' | '\\' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('\'').trim();
    let mut out: String = cleaned.chars().take(31).collect();
    if out.is_empty() {
        out = format!("Sheet{}", fallback_index + 1);
    }
    out
}

fn sheet_xml(rows: &[Vec<XlsxCell>]) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
    );
    for (r, row) in rows.iter().enumerate() {
        let row_num = r + 1;
        xml.push_str(&format!("<row r=\"{row_num}\">"));
        for (c, cell) in row.iter().enumerate() {
            let reference = format!("{}{}", column_letters(c), row_num);
            match cell {
                XlsxCell::Text(text) => {
                    if text.is_empty() {
                        continue;
                    }
                    xml.push_str(&format!(
                        "<c r=\"{reference}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                        xml_escape(text)
                    ));
                }
                XlsxCell::Number(number) => {
                    // Only well-formed decimal literals may be emitted as numbers.
                    let trimmed = number.trim();
                    let valid = !trimmed.is_empty()
                        && trimmed
                            .chars()
                            .all(|ch| ch.is_ascii_digit() || ch == '.' || ch == '-');
                    if valid {
                        xml.push_str(&format!("<c r=\"{reference}\"><v>{trimmed}</v></c>"));
                    } else {
                        xml.push_str(&format!(
                            "<c r=\"{reference}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
                            xml_escape(trimmed)
                        ));
                    }
                }
            }
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData></worksheet>");
    xml
}

/// Builds a `.xlsx` workbook bytes from the given sheets (at least one).
pub fn build_xlsx(sheets: &[XlsxSheet]) -> Result<Vec<u8>, AppError> {
    if sheets.is_empty() {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "A workbook needs at least one sheet.".into(),
            fields: None,
        });
    }
    let names: Vec<String> = sheets
        .iter()
        .enumerate()
        .map(|(i, s)| sanitize_sheet_name(&s.name, i))
        .collect();
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));

    // [Content_Types].xml
    let mut content_types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\
         <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>",
    );
    for i in 0..sheets.len() {
        content_types.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>",
            i + 1
        ));
    }
    content_types.push_str("</Types>");

    let mut workbook = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>",
    );
    let mut rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for (i, name) in names.iter().enumerate() {
        let sheet_id = i + 1;
        workbook.push_str(&format!(
            "<sheet name=\"{}\" sheetId=\"{sheet_id}\" r:id=\"rId{sheet_id}\"/>",
            xml_escape(name)
        ));
        rels.push_str(&format!(
            "<Relationship Id=\"rId{sheet_id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{sheet_id}.xml\"/>"
        ));
    }
    let style_rid = sheets.len() + 1;
    rels.push_str(&format!(
        "<Relationship Id=\"rId{style_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>"
    ));
    workbook.push_str("</sheets></workbook>");
    rels.push_str("</Relationships>");

    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\
        </Relationships>";

    let styles = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\
        <fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts>\
        <fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills>\
        <borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders>\
        <cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\
        <cellXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/></cellXfs>\
        </styleSheet>";

    let mut entries: Vec<(String, String)> = vec![
        ("[Content_Types].xml".into(), content_types),
        ("_rels/.rels".into(), root_rels.into()),
        ("xl/workbook.xml".into(), workbook),
        ("xl/_rels/workbook.xml.rels".into(), rels),
        ("xl/styles.xml".into(), styles.into()),
    ];
    for (i, sheet) in sheets.iter().enumerate() {
        entries.push((
            format!("xl/worksheets/sheet{}.xml", i + 1),
            sheet_xml(&sheet.rows),
        ));
    }
    for (path, body) in entries {
        zip.start_file(path, options)
            .map_err(|_| AppError::internal("xlsx_write"))?;
        zip.write_all(body.as_bytes())
            .map_err(|_| AppError::internal("xlsx_write"))?;
    }
    let cursor = zip.finish().map_err(|_| AppError::internal("xlsx_write"))?;
    Ok(cursor.into_inner())
}

/// Writes a workbook to disk. Creates parent directories if needed.
pub fn write_xlsx(path: &std::path::Path, sheets: &[XlsxSheet]) -> Result<(), AppError> {
    let bytes = build_xlsx(sheets)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|_| AppError::internal("xlsx_create_dir"))?;
    }
    std::fs::write(path, bytes).map_err(|_| AppError::internal("xlsx_write_file"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_letters_cover_multi_letter_columns() {
        assert_eq!(column_letters(0), "A");
        assert_eq!(column_letters(25), "Z");
        assert_eq!(column_letters(26), "AA");
        assert_eq!(column_letters(27), "AB");
    }

    #[test]
    fn builds_zip_workbook_with_escaped_inline_strings() {
        let sheet = XlsxSheet {
            name: "Summary".into(),
            rows: vec![
                vec![
                    XlsxCell::text("GSTIN & <period>"),
                    XlsxCell::text("2026-05"),
                ],
                vec![XlsxCell::text("Amount"), XlsxCell::number("1234.50")],
            ],
        };
        let bytes = build_xlsx(&[sheet]).unwrap();
        assert!(bytes.starts_with(b"PK"));
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut sheet_xml = String::new();
        std::io::Read::read_to_string(
            &mut archive.by_name("xl/worksheets/sheet1.xml").unwrap(),
            &mut sheet_xml,
        )
        .unwrap();
        assert!(sheet_xml.contains("GSTIN &amp; &lt;period&gt;"));
        assert!(sheet_xml.contains("<v>1234.50</v>"));
        let mut workbook = String::new();
        std::io::Read::read_to_string(
            &mut archive.by_name("xl/workbook.xml").unwrap(),
            &mut workbook,
        )
        .unwrap();
        assert!(workbook.contains("name=\"Summary\""));
    }

    #[test]
    fn sanitizes_long_or_invalid_sheet_names() {
        let sheet = XlsxSheet::new("A/very:long*sheet?name[that]exceeds:thirty-one-characters");
        let bytes = build_xlsx(&[sheet]).unwrap();
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut workbook = String::new();
        std::io::Read::read_to_string(
            &mut archive.by_name("xl/workbook.xml").unwrap(),
            &mut workbook,
        )
        .unwrap();
        // Check the sanitized sheet name attribute itself (the XML namespace
        // URIs legitimately contain slashes).
        let sheet_name = workbook
            .split("name=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .expect("sheet name attribute");
        assert!(!sheet_name.contains('/'), "sheet name: {sheet_name}");
        assert!(!sheet_name.contains('['), "sheet name: {sheet_name}");
        assert!(sheet_name.chars().count() <= 31, "sheet name: {sheet_name}");
    }
}
