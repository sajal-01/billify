// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use gintee_lib::{
    db,
    services::{
        banking_statement::MAX_STATEMENT_BYTES,
        catalog::preview_items_csv_import,
        parties::preview_parties_csv_import,
        received_invoices::MAX_RECEIVED_INVOICE_BYTES,
        tabular_import::{
            TabularLimits, header_index, parse_csv, parse_date, parse_tabular_rows, parse_xlsx,
        },
    },
};
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

const LIMITS: TabularLimits = TabularLimits {
    label: "Test import",
    max_bytes: 5 * 1024 * 1024,
    max_rows: 100,
};
const MAIN_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn workbook(sheet_data: &[&str], shared_strings: Option<&str>, epoch_1904: bool) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut part = |name: &str, xml: &str| {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(xml.as_bytes()).unwrap();
    };
    let mut types = String::from(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
    );
    let mut sheets = String::new();
    let mut rels = String::new();
    for (offset, data) in sheet_data.iter().enumerate() {
        let n = offset + 1;
        let state = if n == 1 { "visible" } else { "hidden" };
        sheets.push_str(&format!(
            r#"<sheet name="Data {n}" sheetId="{n}" state="{state}" r:id="rId{n}"/>"#
        ));
        rels.push_str(&format!(r#"<Relationship Id="rId{n}" Type="{REL_NS}/worksheet" Target="worksheets/sheet{n}.xml"/>"#));
        types.push_str(&format!(r#"<Override PartName="/xl/worksheets/sheet{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#));
        part(
            &format!("xl/worksheets/sheet{n}.xml"),
            &format!(r#"<worksheet xmlns="{MAIN_NS}"><sheetData>{data}</sheetData></worksheet>"#),
        );
    }
    rels.push_str(&format!(
        r#"<Relationship Id="styles" Type="{REL_NS}/styles" Target="styles.xml"/>"#
    ));
    part(
        "xl/styles.xml",
        &format!(
            r#"<styleSheet xmlns="{MAIN_NS}"><cellXfs count="2"><xf numFmtId="0"/><xf numFmtId="14"/></cellXfs></styleSheet>"#
        ),
    );
    if let Some(strings) = shared_strings {
        types.push_str(r#"<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>"#);
        rels.push_str(&format!(r#"<Relationship Id="strings" Type="{REL_NS}/sharedStrings" Target="sharedStrings.xml"/>"#));
        part(
            "xl/sharedStrings.xml",
            &format!(r#"<sst xmlns="{MAIN_NS}">{strings}</sst>"#),
        );
    }
    types.push_str("</Types>");
    part("[Content_Types].xml", &types);
    let package_ns = "http://schemas.openxmlformats.org/package/2006/relationships";
    part(
        "_rels/.rels",
        &format!(
            r#"<Relationships xmlns="{package_ns}"><Relationship Id="book" Type="{REL_NS}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
        ),
    );
    part(
        "xl/_rels/workbook.xml.rels",
        &format!(r#"<Relationships xmlns="{package_ns}">{rels}</Relationships>"#),
    );
    let epoch = u8::from(epoch_1904);
    part(
        "xl/workbook.xml",
        &format!(
            r#"<workbook xmlns="{MAIN_NS}" xmlns:r="{REL_NS}"><workbookPr date1904="{epoch}"/><sheets>{sheets}</sheets></workbook>"#
        ),
    );
    zip.finish().unwrap().into_inner()
}

#[test]
fn two_digit_indian_date_uses_modern_year() {
    assert_eq!(parse_date("05/04/26").as_deref(), Some("2026-04-05"));
}

#[test]
fn rich_shared_string_combines_only_text_runs() {
    let xlsx = workbook(
        &[r#"<row r="1"><c r="A1" t="s"><v>0</v></c></row>"#],
        Some("<si><r><t>Goods </t></r><r><t>received &amp; checked</t></r></si>"),
        false,
    );
    assert_eq!(
        parse_xlsx(&xlsx, LIMITS).unwrap()[0][0],
        "Goods received & checked"
    );
}

#[test]
fn empty_shared_string_does_not_shift_following_index() {
    let xlsx = workbook(
        &[r#"<row r="1"><c r="A1" t="s"><v>1</v></c><c r="B1"><v>7</v></c></row>"#],
        Some("<si/><si><t>second</t></si>"),
        false,
    );
    assert_eq!(parse_xlsx(&xlsx, LIMITS).unwrap()[0][0], "second");
}

#[test]
fn self_closing_row_does_not_renumber_next_data_row() {
    let xlsx = workbook(
        &[
            r#"<row r="1"><c r="A1"><v>11</v></c></row><row r="2"/><row r="3"><c r="A3"><v>33</v></c></row>"#,
        ],
        None,
        false,
    );
    // The legacy API has no source coordinate; its row index is the only
    // observable position. Port this to an explicit source-row assertion.
    let rows = parse_xlsx(&xlsx, LIMITS).unwrap();
    assert_eq!(rows.iter().position(|row| row[0] == "33"), Some(2));
}

#[test]
fn second_hidden_worksheet_data_is_discoverable() {
    let xlsx = workbook(
        &[
            r#"<row r="1"><c r="A1"><v>11</v></c></row>"#,
            r#"<row r="1"><c r="A1"><v>22</v></c></row>"#,
        ],
        None,
        false,
    );
    // The legacy API only exposes one flat range; port this to workbook
    // metadata and per-sheet queries when the inspection API lands.
    let rows = parse_xlsx(&xlsx, LIMITS).unwrap();
    assert!(
        rows.iter().flatten().any(|value| value == "22"),
        "hidden sheet missing: {rows:?}"
    );
}

#[test]
fn date_style_is_decoded_in_1900_workbook() {
    let xlsx = workbook(
        &[r#"<row r="1"><c r="A1" s="1"><v>2</v></c></row>"#],
        None,
        false,
    );
    assert_eq!(parse_xlsx(&xlsx, LIMITS).unwrap()[0][0], "1900-01-02");
}

#[test]
fn xlsx_date_uses_1904_workbook_epoch() {
    let data = &[r#"<row r="1"><c r="A1" s="1"><v>1</v></c></row>"#];
    let value = |epoch| parse_xlsx(&workbook(data, None, epoch), LIMITS).unwrap()[0][0].clone();
    assert_ne!(
        value(false),
        value(true),
        "both epochs returned the same cell value"
    );
    assert_eq!(value(true), "1904-01-02");
}

#[test]
fn short_credit_and_debit_aliases_do_not_match_inside_words() {
    let headers = ["Description", "Address", "Cr", "Dr"].map(String::from);
    assert_eq!(
        (
            header_index(&headers, &["cr"]),
            header_index(&headers, &["dr"])
        ),
        (Some(2), Some(3))
    );
}

#[test]
fn csv_reads_windows_1252() {
    let rows = parse_csv(b"name,city\nAndr\xe9,Pune\n", LIMITS).unwrap();
    assert_eq!(rows[1][0], "André");
}

#[test]
fn csv_reads_utf16_with_bom() {
    let bytes: Vec<_> = [0xff, 0xfe]
        .into_iter()
        .chain(
            "Name,City\nआर्या,Pune\n"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        )
        .collect();
    let result = parse_csv(&bytes, LIMITS);
    assert!(matches!(result, Ok(rows) if rows[1][0] == "आर्या"));
}

#[test]
fn csv_detects_semicolon_and_tab() {
    let parse = |data| parse_csv(data, LIMITS).unwrap().remove(1);
    assert_eq!(
        (
            parse(b"Name;City\nAsha;Pune\n"),
            parse(b"Name\tCity\nAsha\tPune\n")
        ),
        (
            ["Asha", "Pune"].map(String::from).to_vec(),
            ["Asha", "Pune"].map(String::from).to_vec()
        )
    );
}

#[test]
fn csv_rejects_unterminated_quotes() {
    assert!(parse_csv(b"name,city\n\"Acme,Pune\n", LIMITS).is_err());
}

#[test]
fn shared_parser_accepts_csv_just_over_five_mib() {
    let mut bytes = b"name,city\nAsha,Pune\n".to_vec();
    bytes.resize(5 * 1024 * 1024 + 1, b'\n');
    let run = |max_bytes| {
        parse_tabular_rows(
            Some("data.csv"),
            &bytes,
            TabularLimits {
                max_bytes,
                ..LIMITS
            },
        )
    };
    let (bank, gst) = (run(MAX_STATEMENT_BYTES), run(MAX_RECEIVED_INVOICE_BYTES));
    assert!(bank.is_ok() && gst.is_ok(), "bank: {bank:?}; GST: {gst:?}");
}

#[test]
fn master_previews_accept_csv_just_over_five_mib() {
    let dir = tempfile::tempdir().unwrap();
    let db = db::open(&dir.path().join("test.sqlite")).unwrap();
    let mut bytes = b"name\nAsha\n".to_vec();
    bytes.resize(5 * 1024 * 1024 + 1, b'\n');
    let parties = preview_parties_csv_import(&db, bytes.clone());
    let items = preview_items_csv_import(&db, bytes);
    assert!(
        parties.is_ok() && items.is_ok(),
        "parties: {parties:?}; items: {items:?}"
    );
}
