// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Local, best-effort extraction. Only reviewable field candidates leave this module.

use super::{AppError, tabular_import as tabular};
use quick_xml::{NsReader, events::Event, name::ResolveResult};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::io::{Cursor, Read};
use std::path::Path;

#[cfg(windows)]
#[path = "wally_ocr.rs"]
mod ocr;

const TABULAR_LIMITS: tabular::TabularLimits = tabular::TabularLimits {
    label: "Supplier invoice",
    max_bytes: 5 * 1024 * 1024,
    max_rows: 500,
};
const MAX_ROWS: usize = TABULAR_LIMITS.max_rows + 1;
const MAX_CELLS: usize = 12_000;
const MAX_ARCHIVE_ENTRIES: usize = 128;
const MAX_ARCHIVE_OUTPUT: usize = 8 * 1024 * 1024;
const MAX_XML: usize = 2 * 1024 * 1024;
const MAX_PDF_PAGES: usize = 20;
const MAX_PDF_STREAM: usize = 512 * 1024;
const MAX_TEXT: usize = 256 * 1024;
const MAX_FIELD: usize = 512;

#[derive(Debug, Default, Serialize, Deserialize, Type)]
pub struct ExtractedInvoice {
    pub supplier_name: Option<String>,
    pub supplier_gstin: Option<String>,
    pub invoice_number: Option<String>,
    pub invoice_date: Option<String>,
    pub lines: Vec<ExtractedLine>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct ExtractedLine {
    pub item_name: String,
    pub quantity: String,
    pub unit_price: Option<String>,
}

pub(super) fn extract(file_name: &str, bytes: &[u8]) -> Result<ExtractedInvoice, AppError> {
    tabular::check_size(bytes, TABULAR_LIMITS)?;
    let extension = Path::new(file_name)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    // The app bridges the log facade into tracing. PDF diagnostics can include
    // document data, so suppress parser logging on this thread, not app-wide.
    tracing::subscriber::with_default(tracing::subscriber::NoSubscriber::default(), || {
        let rows = match extension.as_str() {
            "csv" if !bytes.contains(&0) && !is_zip(bytes) && !bytes.starts_with(b"%PDF-") => {
                if bytes
                    .iter()
                    .filter(|&&b| b == b',')
                    .take(MAX_CELLS + 1)
                    .count()
                    > MAX_CELLS
                {
                    return Err(limit_error());
                }
                tabular::parse_csv(bytes, TABULAR_LIMITS)?
            }
            "xlsx" if is_zip(bytes) => {
                check_xlsx(bytes)?;
                tabular::parse_xlsx_selected(bytes, TABULAR_LIMITS)?
            }
            "docx" if is_zip(bytes) => docx_rows(bytes)?,
            "pdf" if bytes.starts_with(b"%PDF-") => pdf_rows(bytes)?,
            "png" | "jpg" | "jpeg" => return image_invoice(&extension, bytes),
            "tif" | "tiff" | "bmp" | "webp" | "heic" => {
                return Err(error(
                    "UNSUPPORTED_FORMAT",
                    "Use a PNG or JPEG for Windows image OCR.",
                ));
            }
            "csv" | "xlsx" | "docx" | "pdf" => {
                return Err(invalid("The attachment does not match its file type."));
            }
            _ => {
                return Err(error(
                    "UNSUPPORTED_FORMAT",
                    "Use a CSV, XLSX, DOCX, PDF with selectable text, or PNG/JPEG on Windows.",
                ));
            }
        };
        interpret(&rows)
    })
}

fn error(code: &str, message: &str) -> AppError {
    AppError {
        code: code.into(),
        message: message.into(),
        fields: None,
    }
}

fn invalid(message: &str) -> AppError {
    error("VALIDATION_ERROR", message)
}

fn limit_error() -> AppError {
    invalid("The attachment exceeds the limits for local invoice extraction.")
}

fn image_invoice(extension: &str, bytes: &[u8]) -> Result<ExtractedInvoice, AppError> {
    let png = extension == "png";
    let signature: &[u8] = if png {
        b"\x89PNG\r\n\x1a\n"
    } else {
        b"\xff\xd8\xff"
    };
    if !bytes.starts_with(signature) {
        return Err(invalid("The attachment does not match its file type."));
    }
    #[cfg(windows)]
    {
        let mut rows = Vec::new();
        for line in ocr::recognize(bytes, png)? {
            add_text_row(&mut rows, &line)?;
        }
        if rows.is_empty() {
            return Err(invalid(
                "No text could be read in the image. Try a clearer scan.",
            ));
        }
        let mut invoice = interpret(&rows)?;
        invoice.warnings.push(
            "Windows OCR may misread text or skip columns; check the image before saving.".into(),
        );
        Ok(invoice)
    }
    #[cfg(not(windows))]
    {
        Err(error(
            "UNSUPPORTED_FORMAT",
            "Local PNG/JPEG OCR is only available on Windows.",
        ))
    }
}

fn is_zip(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
}

fn zip_archive(bytes: &[u8]) -> Result<zip::ZipArchive<Cursor<&[u8]>>, AppError> {
    let archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| invalid("The attachment archive could not be read."))?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err(limit_error());
    }
    Ok(archive)
}

fn read_member(mut file: impl Read, limit: usize) -> Result<Vec<u8>, AppError> {
    let mut output = Vec::new();
    file.by_ref()
        .take(limit as u64 + 1)
        .read_to_end(&mut output)
        .map_err(|_| invalid("An attachment archive entry could not be read."))?;
    if output.len() > limit {
        return Err(limit_error());
    }
    Ok(output)
}

fn check_xlsx(bytes: &[u8]) -> Result<(), AppError> {
    let mut archive = zip_archive(bytes)?;
    let mut remaining = MAX_ARCHIVE_OUTPUT;
    let mut cells = 0;
    // The shared importer can follow a workbook relationship to any member;
    // bound actual decompression, not just the sizes in the ZIP directory.
    for index in 0..archive.len() {
        let file = archive
            .by_index(index)
            .map_err(|_| invalid("An XLSX archive entry could not be read."))?;
        let shared = file
            .name()
            .ok()
            .is_some_and(|name| name == "xl/sharedStrings.xml");
        let limit = remaining.min(MAX_XML);
        if file.size() > limit as u64 {
            return Err(limit_error());
        }
        let data = read_member(file, limit)?;
        remaining -= data.len();
        if let Ok(xml) = std::str::from_utf8(&data) {
            if shared {
                // A single shared string can be cloned into every cell.
                let mut tail = xml;
                while let Some((_, entry)) = tail.split_once("<si>") {
                    let Some((fragment, next)) = entry.split_once("</si>") else {
                        break;
                    };
                    if fragment.len() > 2 * MAX_FIELD {
                        return Err(limit_error());
                    }
                    tail = next;
                }
            }
            // Check the literal boundaries consumed by the shared XLSX parser.
            // It assumes each non-self-closing cell has a closing tag in its row.
            let mut tail = xml;
            while let Some((_, row)) = tail.split_once("<row") {
                let Some((_, body)) = row.split_once('>') else {
                    break;
                };
                let Some((mut body, next)) = body.split_once("</row>") else {
                    break;
                };
                tail = next;
                while let Some((_, cell)) = body.split_once("<c") {
                    cells += 1;
                    if cells > MAX_CELLS {
                        return Err(limit_error());
                    }
                    let Some((tag, rest)) = cell.split_once('>') else {
                        break;
                    };
                    body = if tag.ends_with('/') {
                        rest
                    } else {
                        rest.split_once("</c>")
                            .ok_or_else(|| {
                                invalid("The XLSX worksheet contains an incomplete cell.")
                            })?
                            .1
                    };
                }
            }
        }
    }
    Ok(())
}

fn pdf_rows(bytes: &[u8]) -> Result<Vec<Vec<String>>, AppError> {
    use lopdf::{DecompressError, Document, Error, LoadOptions};
    fn pdf_error(err: Error) -> AppError {
        match err {
            Error::Decompress(DecompressError::MemoryLimitExceeded { .. }) => limit_error(),
            _ => invalid(
                "The PDF could not be read. Use an unprotected PDF or export it as CSV or XLSX.",
            ),
        }
    }
    let doc = Document::load_mem_with_options(
        bytes,
        LoadOptions {
            strict: true,
            max_decompressed_size: Some(MAX_PDF_STREAM),
            ..Default::default()
        },
    )
    .map_err(pdf_error)?;
    if doc.was_encrypted() || doc.is_encrypted() {
        return Err(error(
            "UNSUPPORTED_FORMAT",
            "Password-protected PDFs are not supported.",
        ));
    }
    let pages = doc.page_iter().take(MAX_PDF_PAGES + 1).count();
    if pages > MAX_PDF_PAGES {
        return Err(limit_error());
    }
    let mut rows = Vec::new();
    let mut text_bytes = 0;
    for page in 1..=pages as u32 {
        let text = doc
            .extract_text_with_limit(&[page], MAX_PDF_STREAM)
            .map_err(pdf_error)?;
        text_bytes += text.len();
        if text_bytes > MAX_TEXT {
            return Err(limit_error());
        }
        for line in text.lines() {
            add_text_row(&mut rows, line)?;
        }
    }
    if rows.is_empty() {
        return Err(error(
            "UNSUPPORTED_FORMAT",
            "This PDF has no selectable text. Attach a PNG or JPEG scan on Windows, or use a text export.",
        ));
    }
    Ok(rows)
}

fn add_text_row(rows: &mut Vec<Vec<String>>, line: &str) -> Result<(), AppError> {
    let line = line.trim();
    let cells = if line.contains('|') {
        line.split('|').map(|s| s.trim().to_owned()).collect()
    } else {
        line.replace('\t', "  ")
            .split("  ")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    };
    add_row(rows, cells)
}

fn add_row(rows: &mut Vec<Vec<String>>, cells: Vec<String>) -> Result<(), AppError> {
    if cells.iter().any(|s| !s.trim().is_empty()) {
        if rows.len() >= MAX_ROWS || cells.len() > 128 {
            return Err(limit_error());
        }
        rows.push(cells);
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WordTag {
    Document,
    Body,
    Row,
    Cell,
    Paragraph,
    Text,
    Tab,
    Break,
    Other,
}

fn word_tag(namespace: ResolveResult<'_>, local: &str) -> WordTag {
    match namespace {
        ResolveResult::Bound(ns)
            if matches!(
                ns.0,
                "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
                    | "http://purl.oclc.org/ooxml/wordprocessingml/main"
            ) => {}
        _ => return WordTag::Other,
    }
    match local {
        "document" => WordTag::Document,
        "body" => WordTag::Body,
        "tr" => WordTag::Row,
        "tc" => WordTag::Cell,
        "p" => WordTag::Paragraph,
        "t" => WordTag::Text,
        "tab" => WordTag::Tab,
        "br" | "cr" => WordTag::Break,
        _ => WordTag::Other,
    }
}

fn docx_rows(bytes: &[u8]) -> Result<Vec<Vec<String>>, AppError> {
    use WordTag::*;
    let bad_docx = || invalid("The DOCX document body could not be read.");
    let mut archive = zip_archive(bytes)?;
    let file = archive
        .by_name("word/document.xml")
        .map_err(|_| bad_docx())?;
    if file.size() > MAX_XML as u64 {
        return Err(limit_error());
    }
    let xml = read_member(file, MAX_XML)?;
    let mut reader = NsReader::from_reader(xml.as_slice());
    let mut stack = Vec::new();
    let mut seen_root = false;
    let mut seen_body = false;
    let mut paragraph = String::new();
    let mut cell = String::new();
    let mut row = Vec::new();
    let mut rows = Vec::new();
    let mut text_bytes = 0;
    loop {
        let (ns, event) = reader.read_resolved_event().map_err(|_| bad_docx())?;
        match event {
            Event::Start(tag) => {
                let tag = word_tag(ns, tag.local_name().as_ref());
                if stack.is_empty() {
                    if tag != Document || seen_root {
                        return Err(bad_docx());
                    }
                    seen_root = true;
                }
                if tag == Body && stack.as_slice() == [Document] {
                    if seen_body {
                        return Err(bad_docx());
                    }
                    seen_body = true;
                }
                if tag == Row && stack.contains(&Row) {
                    return Err(error(
                        "UNSUPPORTED_FORMAT",
                        "Nested DOCX tables are not supported.",
                    ));
                }
                stack.push(tag);
                if stack.len() > 64 {
                    return Err(limit_error());
                }
            }
            Event::End(_) => {
                let tag = stack.pop().ok_or_else(bad_docx)?;
                if stack.get(1) != Some(&Body) {
                    continue;
                }
                match tag {
                    Paragraph if stack.contains(&Cell) => {
                        if !cell.is_empty() && !paragraph.is_empty() {
                            cell.push(' ');
                        }
                        cell.push_str(&paragraph);
                        paragraph.clear();
                    }
                    Paragraph => {
                        add_row(
                            &mut rows,
                            paragraph.split('\t').map(str::to_owned).collect(),
                        )?;
                        paragraph.clear();
                    }
                    Cell if stack.contains(&Row) => {
                        if row.len() >= 128 {
                            return Err(limit_error());
                        }
                        row.push(std::mem::take(&mut cell));
                    }
                    Row => add_row(&mut rows, std::mem::take(&mut row))?,
                    _ => {}
                }
            }
            Event::Empty(tag) if stack.get(1) == Some(&Body) => {
                match word_tag(ns, tag.local_name().as_ref()) {
                    Tab | Break if stack.contains(&Paragraph) => {
                        paragraph.push(if stack.contains(&Cell) { ' ' } else { '\t' });
                        text_bytes += 1;
                    }
                    Cell if stack.contains(&Row) => {
                        if row.len() >= 128 {
                            return Err(limit_error());
                        }
                        row.push(String::new());
                    }
                    _ => {}
                }
            }
            Event::Text(text) if word_text(&stack) => {
                paragraph.push_str(&text);
                text_bytes += text.len();
            }
            Event::CData(text) if word_text(&stack) => {
                paragraph.push_str(&text);
                text_bytes += text.len();
            }
            Event::GeneralRef(reference) if word_text(&stack) => {
                let ch = match &*reference {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    _ => reference
                        .resolve_char_ref()
                        .map_err(|_| bad_docx())?
                        .ok_or_else(bad_docx)?,
                };
                paragraph.push(ch);
                text_bytes += ch.len_utf8();
            }
            Event::DocType(_) => return Err(bad_docx()),
            Event::Eof => break,
            _ => {}
        }
        if text_bytes > MAX_TEXT {
            return Err(limit_error());
        }
    }
    if !stack.is_empty() || !seen_body {
        return Err(bad_docx());
    }
    Ok(rows)
}

fn word_text(stack: &[WordTag]) -> bool {
    stack.get(1) == Some(&WordTag::Body)
        && stack.last() == Some(&WordTag::Text)
        && stack.contains(&WordTag::Paragraph)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    Supplier,
    Gstin,
    Number,
    Date,
    Item,
    Quantity,
    Price,
}

fn column(label: &str) -> Option<Column> {
    use Column::*;
    if label.len() > 80 {
        return None;
    }
    let key: String = label
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    Some(match key.as_str() {
        "supplier" | "suppliername" | "vendor" | "vendorname" | "seller" | "sellername" => Supplier,
        "suppliergstin" | "vendorgstin" | "sellergstin" => Gstin,
        "invoice" | "invoiceno" | "invoicenumber" | "invoiceref" | "billno" | "billnumber" => {
            Number
        }
        "invoicedate" | "billdate" => Date,
        "item" | "itemname" | "itemdescription" | "description" | "product" | "productname"
        | "particulars" => Item,
        "qty" | "quantity" | "billedqty" | "billedquantity" => Quantity,
        "unitprice" | "unitrate" | "rate" | "priceperunit" => Price,
        _ => return None,
    })
}

fn field_text(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() || value.len() > MAX_FIELD || value.contains('\u{fffd}') {
        return None;
    }
    let clean = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().any(char::is_control) {
        return None;
    }
    Some(clean)
}

#[derive(Default)]
struct Candidate {
    value: Option<String>,
    invalid: bool,
    conflicting: bool,
}

impl Candidate {
    fn add(&mut self, candidate: Option<String>) {
        match candidate {
            None => self.invalid = true,
            Some(value) => match &self.value {
                None => self.value = Some(value),
                Some(existing) if existing == &value => {}
                Some(_) => self.conflicting = true,
            },
        }
    }

    fn finish(self, label: &str, warnings: &mut Vec<String>) -> Option<String> {
        if self.conflicting {
            warnings.push(format!(
                "Multiple {label} values were found; review the attachment."
            ));
            return None;
        }
        if self.invalid {
            warnings.push(format!(
                "A {label} value could not be read; review the attachment."
            ));
        }
        self.value
    }
}

#[derive(Default)]
struct Metadata {
    supplier: Candidate,
    gstin: Candidate,
    number: Candidate,
    date: Candidate,
}

impl Metadata {
    fn add(&mut self, field: Column, value: &str) {
        if value.trim().is_empty() {
            return;
        }
        let text = field_text(value);
        match field {
            Column::Supplier => self.supplier.add(text),
            Column::Number => self.number.add(text),
            Column::Date => self.date.add(text.as_deref().and_then(tabular::parse_date)),
            Column::Gstin => self.gstin.add(
                text.map(|s| s.to_ascii_uppercase())
                    .filter(|s| billing_core::gstin::validate_gstin(s).is_ok()),
            ),
            _ => {}
        }
    }
}

fn interpret(rows: &[Vec<String>]) -> Result<ExtractedInvoice, AppError> {
    let mut invoice = ExtractedInvoice::default();
    let mut metadata = Metadata::default();
    let mut header: Option<Vec<Option<Column>>> = None;
    let mut missing_lines = false;
    let mut bad_prices = false;
    for row in rows {
        let mut fields = row.iter().map(|s| column(s)).collect::<Vec<_>>();
        // Accept only unique, explicitly labelled line columns. Never infer a
        // unit rate from totals or an unlabeled GSTIN from buyer/seller text.
        if unique(&fields, Column::Item).is_some() && unique(&fields, Column::Quantity).is_some() {
            for kind in [
                Column::Supplier,
                Column::Gstin,
                Column::Number,
                Column::Date,
                Column::Price,
            ] {
                if unique(&fields, kind).is_none() {
                    for field in &mut fields {
                        if *field == Some(kind) {
                            *field = None;
                        }
                    }
                }
            }
            header = Some(fields);
            continue;
        }
        // Key/value rows and standalone labels commonly precede a line table.
        if header.is_none() {
            let mut cells = row.iter().peekable();
            while let Some(cell) = cells.next() {
                if let Some((key, value)) = cell.split_once(':')
                    && let Some(kind) = column(key)
                {
                    if value.trim().is_empty()
                        && let Some(next) = cells.next()
                    {
                        metadata.add(kind, next);
                    } else {
                        metadata.add(kind, value);
                    }
                } else if let Some(kind) = column(cell)
                    && let Some(value) = cells.next()
                {
                    metadata.add(kind, value);
                }
            }
            continue;
        }
        let Some(fields) = &header else { continue };
        let get = |kind| {
            fields
                .iter()
                .position(|field| *field == Some(kind))
                .and_then(|i| row.get(i))
                .map_or("", String::as_str)
        };
        let name = get(Column::Item);
        if matches!(
            tabular::normalize_header(name).as_str(),
            "total" | "subtotal" | "sub total" | "grand total" | "net total"
        ) {
            header = None;
            continue;
        }
        let quantity = billing_core::stock::parse_quantity_thousandths(get(Column::Quantity))
            .ok()
            .filter(|&quantity| quantity > 0);
        let (Some(item_name), Some(quantity)) = (field_text(name), quantity) else {
            missing_lines = true;
            continue;
        };
        let price = get(Column::Price).trim();
        let unit_price = (price.len() <= MAX_FIELD)
            .then(|| tabular::parse_amount(price))
            .flatten()
            .filter(|&v| v >= 0)
            .map(billing_core::money_string);
        bad_prices |= !price.is_empty() && unit_price.is_none();
        for kind in [
            Column::Supplier,
            Column::Gstin,
            Column::Number,
            Column::Date,
        ] {
            metadata.add(kind, get(kind));
        }
        invoice.lines.push(ExtractedLine {
            item_name,
            quantity: billing_core::stock::quantity_string(quantity),
            unit_price,
        });
    }
    let warnings = &mut invoice.warnings;
    invoice.supplier_name = metadata.supplier.finish("supplier name", warnings);
    invoice.supplier_gstin = metadata.gstin.finish("supplier GSTIN", warnings);
    invoice.invoice_number = metadata.number.finish("invoice number", warnings);
    invoice.invoice_date = metadata.date.finish("invoice date", warnings);
    if invoice.lines.is_empty()
        && invoice.supplier_name.is_none()
        && invoice.supplier_gstin.is_none()
        && invoice.invoice_number.is_none()
        && invoice.invoice_date.is_none()
    {
        return Err(invalid(
            "No recognisable invoice fields were found. Use labelled invoice fields or an item and quantity table.",
        ));
    }
    if missing_lines {
        warnings.push(
            "Some rows were skipped because the item or quantity was missing or invalid.".into(),
        );
    }
    if bad_prices {
        warnings.push("Some unit prices could not be read.".into());
    }
    if invoice.lines.is_empty() {
        warnings.push("No item lines could be read. Enter them during review.".into());
    }
    warnings.push("Check the extracted values against the original invoice before saving.".into());
    Ok(invoice)
}

fn unique(fields: &[Option<Column>], kind: Column) -> Option<usize> {
    let mut indices = fields
        .iter()
        .enumerate()
        .filter_map(|(i, &field)| (field == Some(kind)).then_some(i));
    let first = indices.next()?;
    indices.next().is_none().then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn archive(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for &(path, content) in entries {
            zip.start_file(path, options).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn csv_uses_explicit_columns_and_ignores_buyer_gstin_and_totals() {
        let prefix = "27ABCDE1234F1Z";
        let checksum = billing_core::gstin::compute_gstin_checksum(prefix).unwrap();
        let gstin = format!("{prefix}{checksum}");
        let csv = format!(
            "\u{feff}Supplier Name,Buyer GSTIN,Supplier GSTIN,Invoice No,Invoice Date,Item Name,Qty,Unit Price,Amount\r\nNorth Supply,not-the-supplier,{gstin},0009/A,30/11/2026,\"Nuts, steel\",2.500,\"₹1,234.50\",3000\r\nNorth Supply,,,,,Washers,3,,200\r\n,,,,,Total,5.5,,3200\r\n"
        );
        let invoice = extract("local.CSV", csv.as_bytes()).unwrap();
        assert_eq!(invoice.supplier_name.as_deref(), Some("North Supply"));
        assert_eq!(invoice.supplier_gstin.as_deref(), Some(gstin.as_str()));
        assert_eq!(invoice.invoice_number.as_deref(), Some("0009/A"));
        assert_eq!(invoice.invoice_date.as_deref(), Some("2026-11-30"));
        assert_eq!(invoice.lines.len(), 2);
        assert_eq!(invoice.lines[0].item_name, "Nuts, steel");
        assert_eq!(invoice.lines[0].quantity, "2.5");
        assert_eq!(invoice.lines[0].unit_price.as_deref(), Some("1234.50"));
        assert_eq!(invoice.lines[1].unit_price, None);
        assert!(serde_json::to_value(invoice).unwrap().get("text").is_none());
    }

    #[test]
    fn conflicting_metadata_and_bad_lines_are_not_fabricated() {
        let invoice = extract("invoice.csv", b"Supplier,Invoice No,Item,Quantity,Rate\nOne,I-1,Item A,2,invalid\nTwo,I-2,Item B,1,12\nTwo,I-2,Item C,0,4\n").unwrap();
        assert_eq!(invoice.supplier_name, None);
        assert_eq!(invoice.invoice_number, None);
        assert_eq!(invoice.lines.len(), 2);
        assert_eq!(invoice.lines[0].unit_price, None);
        assert!(
            invoice
                .warnings
                .iter()
                .any(|w| w.contains("rows were skipped"))
        );
        assert!(
            invoice
                .warnings
                .iter()
                .any(|w| w.contains("Multiple invoice number"))
        );
    }

    #[test]
    fn xlsx_reuses_the_shared_importer() {
        let sheet = r#"<worksheet><sheetData>
          <row><c r="A1" t="s"><v>0</v></c><c r="B1" t="inlineStr"><is><t>Quantity</t></is></c></row>
          <row><c r="A2" t="s"><v>1</v></c><c r="B2"><v>2.25</v></c></row>
        </sheetData></worksheet>"#;
        let bytes = archive(&[
            (
                "xl/sharedStrings.xml",
                "<sst><si><t>Item</t></si><si><t>Gasket</t></si></sst>",
            ),
            ("xl/worksheets/sheet1.xml", sheet),
        ]);
        let invoice = extract("invoice.xlsx", &bytes).unwrap();
        assert_eq!(invoice.lines[0].item_name, "Gasket");
        assert_eq!(invoice.lines[0].quantity, "2.25");
    }

    #[test]
    fn docx_preserves_label_runs_and_table_cells() {
        let xml = r#"<d:document xmlns:d="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><d:body>
            <d:p><d:r><d:t>Supplier: A &amp; B</d:t></d:r><d:r><d:t> Supplies</d:t></d:r></d:p>
            <d:p><d:r><d:t>Invoice No: A&#45;7</d:t></d:r></d:p>
            <d:tbl><d:tr><d:tc><d:p><d:r><d:t>Item</d:t></d:r></d:p></d:tc>
            <d:tc><d:p><d:r><d:t>Qty</d:t></d:r></d:p></d:tc><d:tc><d:p><d:r><d:t>Rate</d:t></d:r></d:p></d:tc></d:tr>
            <d:tr><d:tc><d:p><d:r><d:t>Widget</d:t></d:r></d:p></d:tc>
            <d:tc><d:p><d:r><d:t>5</d:t></d:r></d:p></d:tc><d:tc><d:p><d:r><d:t>14.25</d:t></d:r></d:p></d:tc></d:tr></d:tbl>
            </d:body></d:document>"#;
        let invoice = extract("invoice.docx", &archive(&[("word/document.xml", xml)])).unwrap();
        assert_eq!(invoice.supplier_name.as_deref(), Some("A & B Supplies"));
        assert_eq!(invoice.invoice_number.as_deref(), Some("A-7"));
        assert_eq!(invoice.lines[0].item_name, "Widget");
        assert_eq!(invoice.lines[0].unit_price.as_deref(), Some("14.25"));
    }

    fn pdf(content: &[u8]) -> Vec<u8> {
        use lopdf::{Document, Object, Stream, dictionary};
        let mut doc = Document::with_version("1.4");
        let pages = doc.new_object_id();
        let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
        let contents = doc.add_object(Stream::new(dictionary! {}, content.to_vec()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages, "Contents" => contents,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        doc.objects.insert(
            pages,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1,
            }),
        );
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", root);
        doc.compress();
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn pdf_extracts_selectable_text_and_rejects_empty_text() {
        let data = pdf(b"BT /F1 12 Tf 16 TL 60 700 Td (Supplier: ABC Traders) Tj T* (Invoice No: P-1) Tj T* (Item | Qty | Rate) Tj T* (Washer | 2 | 9.50) Tj ET");
        let invoice = extract("invoice.pdf", &data).unwrap();
        assert_eq!(invoice.supplier_name.as_deref(), Some("ABC Traders"));
        assert_eq!(invoice.invoice_number.as_deref(), Some("P-1"));
        assert_eq!(invoice.lines[0].unit_price.as_deref(), Some("9.50"));
        assert_eq!(
            extract("scan.pdf", &pdf(b"0 0 10 10 re f"))
                .unwrap_err()
                .code,
            "UNSUPPORTED_FORMAT"
        );
    }

    #[test]
    fn rejects_limits_mismatched_formats_and_external_xml_entities() {
        assert!(extract("invoice.csv", &vec![0; TABULAR_LIMITS.max_bytes + 1]).is_err());
        assert!(extract("invoice.pdf", b"not a PDF").is_err());
        assert!(extract("invoice.csv", b"nothing to extract").is_err());
        assert_eq!(
            extract("scan.jpg", b"image").unwrap_err().code,
            "VALIDATION_ERROR"
        );
        let large = " ".repeat(MAX_XML + 1);
        assert!(
            extract(
                "invoice.xlsx",
                &archive(&[("xl/worksheets/sheet1.xml", &large)])
            )
            .is_err()
        );
        assert!(extract("invoice.docx", &archive(&[("word/document.xml", &large)])).is_err());
        let malformed_sheet = "<row><c></row>";
        assert!(
            extract(
                "invoice.xlsx",
                &archive(&[("xl/worksheets/sheet1.xml", malformed_sheet)])
            )
            .is_err()
        );
        let doc = "<!DOCTYPE document SYSTEM 'file:///blocked'><document/>";
        assert!(extract("invoice.docx", &archive(&[("word/document.xml", doc)])).is_err());
        assert!(extract("invoice.pdf", &pdf(&vec![b' '; MAX_PDF_STREAM + 1])).is_err());
    }
}
