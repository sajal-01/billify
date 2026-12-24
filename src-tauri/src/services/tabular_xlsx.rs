// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use super::{TabularLimits, check_size, excel_serial_to_iso};
use crate::services::AppError;
use quick_xml::{
    Reader,
    escape::unescape,
    events::{BytesStart, Event},
    name::QName,
};
use std::{
    collections::{HashMap, HashSet},
    io::{Cursor, Read},
};

fn validation(message: impl Into<String>) -> AppError {
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: message.into(),
        fields: None,
    }
}

fn invalid_xml(_: impl std::fmt::Display) -> AppError {
    validation("The XLSX workbook contains malformed XML.")
}

fn attr(tag: &BytesStart<'_>, name: &str) -> Option<String> {
    let attribute = tag.try_get_attribute(name).ok()??;
    Some(unescape(&attribute.value).ok()?.into_owned())
}

fn read_part(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    path: &str,
    remaining: &mut u64,
) -> Result<Option<String>, AppError> {
    let file = match archive.by_name(path) {
        Ok(file) => file,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(_) => return Err(validation("Unable to open an XLSX workbook part.")),
    };
    let too_large = || validation("The expanded XLSX workbook is too large.");
    if file.size() > *remaining {
        return Err(too_large());
    }
    let mut xml = String::new();
    file.take(*remaining + 1)
        .read_to_string(&mut xml)
        .map_err(invalid_xml)?;
    *remaining = remaining
        .checked_sub(xml.len() as u64)
        .ok_or_else(too_large)?;
    Ok(Some(xml))
}

fn text(reader: &mut Reader<&[u8]>, end: QName<'_>) -> Result<String, AppError> {
    let raw = reader.read_text(end).map_err(invalid_xml)?;
    unescape(&raw).map(|s| s.into_owned()).map_err(invalid_xml)
}

fn runs(reader: &mut Reader<&[u8]>, end: QName<'_>) -> Result<String, AppError> {
    let mut result = String::new();
    loop {
        match reader.read_event().map_err(invalid_xml)? {
            Event::Start(tag) if tag.local_name().as_ref() == "t" => {
                result.push_str(&text(reader, tag.name())?)
            }
            Event::Start(tag) if tag.local_name().as_ref() == "rPh" => {
                reader.read_to_end(tag.name()).map_err(invalid_xml)?;
            }
            Event::End(tag) if tag.name() == end => return Ok(result),
            Event::Eof => return Err(validation("The XLSX workbook has an incomplete string.")),
            _ => {}
        }
    }
}

fn shared_strings(xml: &str) -> Result<Vec<String>, AppError> {
    let mut reader = Reader::from_str(xml);
    let mut strings = Vec::new();
    loop {
        match reader.read_event().map_err(invalid_xml)? {
            Event::Start(tag) if tag.local_name().as_ref() == "si" => {
                strings.push(runs(&mut reader, tag.name())?)
            }
            Event::Empty(tag) if tag.local_name().as_ref() == "si" => strings.push(String::new()),
            Event::Eof => return Ok(strings),
            _ => {}
        }
    }
}

fn date_format(code: &str) -> bool {
    let mut literal = false;
    let mut bracketed = false;
    let mut chars = code.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => literal = !literal,
            _ if literal => {}
            '\\' | '_' | '*' => {
                chars.next();
            }
            '[' => bracketed = true,
            ']' => bracketed = false,
            'y' | 'Y' | 'd' | 'D' if !bracketed => return true,
            _ => {}
        }
    }
    false
}

fn date_styles(xml: &str) -> Result<Vec<bool>, AppError> {
    let mut reader = Reader::from_str(xml);
    let mut custom = HashSet::new();
    let mut formats = Vec::new();
    let mut cell_xfs = false;
    loop {
        match reader.read_event().map_err(invalid_xml)? {
            Event::Start(tag) if tag.local_name().as_ref() == "cellXfs" => cell_xfs = true,
            Event::End(tag) if tag.local_name().as_ref() == "cellXfs" => cell_xfs = false,
            Event::Start(tag) | Event::Empty(tag) => {
                let id = || attr(&tag, "numFmtId").and_then(|v| v.parse::<u32>().ok());
                match tag.local_name().as_ref() {
                    "numFmt" => {
                        if let Some(id) = id()
                            && attr(&tag, "formatCode").is_some_and(|v| date_format(&v))
                        {
                            custom.insert(id);
                        }
                    }
                    "xf" if cell_xfs => formats.push(id().unwrap_or(0)),
                    _ => {}
                }
            }
            Event::Eof => {
                return Ok(formats
                    .into_iter()
                    .map(|id| {
                        matches!(id, 14..=17 | 22 | 27..=31 | 34..=36 | 50..=58)
                            || custom.contains(&id)
                    })
                    .collect());
            }
            _ => {}
        }
    }
}

struct Sheet {
    name: String,
    path: String,
}

fn workbook_sheets(workbook: &str, relationships: &str) -> Result<(bool, Vec<Sheet>), AppError> {
    let mut targets = HashMap::new();
    let mut reader = Reader::from_str(relationships);
    loop {
        match reader.read_event().map_err(invalid_xml)? {
            Event::Start(tag) | Event::Empty(tag)
                if tag.local_name().as_ref() == "Relationship" =>
            {
                if attr(&tag, "TargetMode").as_deref() != Some("External")
                    && let (Some(id), Some(target)) = (attr(&tag, "Id"), attr(&tag, "Target"))
                {
                    let path = match target.strip_prefix('/') {
                        Some(path) => path.to_owned(),
                        None if target.starts_with("xl/") => target,
                        None => format!("xl/{}", target.trim_start_matches("./")),
                    };
                    targets.insert(id, path);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut date_1904 = false;
    let mut sheets = Vec::new();
    let mut reader = Reader::from_str(workbook);
    loop {
        match reader.read_event().map_err(invalid_xml)? {
            Event::Start(tag) | Event::Empty(tag) => match tag.local_name().as_ref() {
                "workbookPr" => {
                    date_1904 = matches!(attr(&tag, "date1904").as_deref(), Some("1" | "true"))
                }
                "sheet" => {
                    if let Some(name) = attr(&tag, "name")
                        && let Some(id) = attr(&tag, "r:id")
                        && let Some(path) = targets.get(&id)
                    {
                        sheets.push(Sheet {
                            name,
                            path: path.clone(),
                        });
                    }
                }
                _ => {}
            },
            Event::Eof => return Ok((date_1904, sheets)),
            _ => {}
        }
    }
}

fn cell_column(tag: &BytesStart<'_>) -> Option<usize> {
    let coordinate = attr(tag, "r")?;
    coordinate
        .bytes()
        .take_while(u8::is_ascii_alphabetic)
        .try_fold(0usize, |index, ch| {
            index
                .checked_mul(26)?
                .checked_add(usize::from(ch.to_ascii_uppercase() - b'A' + 1))
        })?
        .checked_sub(1)
}

struct CellFormats<'a> {
    strings: &'a [String],
    date_styles: &'a [bool],
    date_1904: bool,
}

impl CellFormats<'_> {
    fn value(
        &self,
        reader: &mut Reader<&[u8]>,
        tag: &BytesStart<'_>,
        remaining: &mut usize,
    ) -> Result<String, AppError> {
        let mut value = String::new();
        loop {
            match reader.read_event().map_err(invalid_xml)? {
                Event::Start(child) if child.local_name().as_ref() == "v" => {
                    value = text(reader, child.name())?
                }
                Event::Start(child) if child.local_name().as_ref() == "is" => {
                    value = runs(reader, child.name())?
                }
                Event::Start(child) if child.local_name().as_ref() == "f" => {
                    reader.read_to_end(child.name()).map_err(invalid_xml)?;
                }
                Event::End(end) if end.name() == tag.name() => break,
                Event::Eof => return Err(validation("The XLSX workbook has an incomplete cell.")),
                _ => {}
            }
        }
        if attr(tag, "t").as_deref() == Some("s") {
            let shared = value
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|i| self.strings.get(i))
                .map_or("", String::as_str);
            spend(remaining, shared.len())?;
            return Ok(shared.to_owned());
        }
        if matches!(attr(tag, "t").as_deref(), None | Some("n"))
            && attr(tag, "s")
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|i| self.date_styles.get(i))
                == Some(&true)
            && let Some(date) = value
                .trim()
                .parse::<f64>()
                .ok()
                .and_then(|n| excel_serial_to_iso(n, self.date_1904))
        {
            value = date;
        }
        spend(remaining, value.len())?;
        Ok(value)
    }
}

fn spend(remaining: &mut usize, amount: usize) -> Result<(), AppError> {
    *remaining = remaining
        .checked_sub(amount)
        .ok_or_else(|| validation("The XLSX workbook contains too much cell data."))?;
    Ok(())
}

fn sheet_rows(
    xml: &str,
    formats: &CellFormats<'_>,
    max_rows: usize,
    keep_blanks: bool,
    remaining: &mut usize,
) -> Result<Vec<Vec<String>>, AppError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().expand_empty_elements = true;
    let mut row: Option<Vec<String>> = None;
    let mut rows = Vec::new();
    loop {
        match reader.read_event().map_err(invalid_xml)? {
            Event::Start(tag) if tag.local_name().as_ref() == "row" => row = Some(Vec::new()),
            Event::Start(tag) if tag.local_name().as_ref() == "c" => {
                if let Some(cells) = &mut row {
                    let col = cell_column(&tag).unwrap_or(cells.len());
                    if col >= 4096 {
                        return Err(validation("The XLSX worksheet has too many columns."));
                    }
                    let needed = (col + 1).saturating_sub(cells.len());
                    spend(remaining, needed * size_of::<String>())?;
                    let value = formats.value(&mut reader, &tag, remaining)?;
                    cells.resize(cells.len() + needed, String::new());
                    cells[col] = value;
                }
            }
            Event::End(tag) if tag.local_name().as_ref() == "row" => {
                if let Some(mut cells) = row.take()
                    && (keep_blanks || cells.iter().any(|cell| !cell.trim().is_empty()))
                {
                    if rows.len() >= max_rows {
                        return Err(validation("The XLSX workbook has too many rows."));
                    }
                    if cells.is_empty() {
                        cells.push(String::new());
                    }
                    rows.push(cells);
                }
            }
            Event::Eof => return Ok(rows),
            _ => {}
        }
    }
}

pub(super) fn read_xlsx(
    bytes: &[u8],
    limits: TabularLimits,
    all_sheets: bool,
) -> Result<Vec<Vec<String>>, AppError> {
    check_size(bytes, limits)?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| validation("Unable to read the XLSX workbook."))?;
    if archive.len() > 4096 {
        return Err(validation("The XLSX workbook has too many parts."));
    }
    let budget = limits.max_bytes.saturating_mul(4).min(64 * 1024 * 1024);
    let mut remaining = budget as u64;
    let strings = shared_strings(
        &read_part(&mut archive, "xl/sharedStrings.xml", &mut remaining)?.unwrap_or_default(),
    )?;
    let styles = date_styles(
        &read_part(&mut archive, "xl/styles.xml", &mut remaining)?.unwrap_or_default(),
    )?;
    let workbook = read_part(&mut archive, "xl/workbook.xml", &mut remaining)?.unwrap_or_default();
    let relationships =
        read_part(&mut archive, "xl/_rels/workbook.xml.rels", &mut remaining)?.unwrap_or_default();
    let (date_1904, mut sheets) = workbook_sheets(&workbook, &relationships)?;
    if sheets.is_empty() {
        let mut fallback = (0..archive.len())
            .filter_map(|i| {
                let path = archive.by_index(i).ok()?.name().ok()?.into_owned();
                let number = path
                    .strip_prefix("xl/worksheets/sheet")?
                    .strip_suffix(".xml")?
                    .parse::<u32>()
                    .ok()?;
                Some((
                    number,
                    Sheet {
                        name: String::new(),
                        path,
                    },
                ))
            })
            .collect::<Vec<_>>();
        fallback.sort_by_key(|(number, _)| *number);
        sheets = fallback.into_iter().map(|(_, sheet)| sheet).collect();
    }
    if sheets.is_empty() {
        return Err(validation("The XLSX workbook has no worksheet."));
    }
    if !all_sheets {
        // Keep the official GST template's data-sheet preference for existing importers.
        let index = sheets
            .iter()
            .position(|sheet| sheet.name.eq_ignore_ascii_case("Purchase Register"))
            .unwrap_or(0);
        sheets = vec![sheets.swap_remove(index)];
    }
    let formats = CellFormats {
        strings: &strings,
        date_styles: &styles,
        date_1904,
    };
    let mut rows = Vec::new();
    let mut cell_budget = budget;
    for sheet in sheets {
        let xml = read_part(&mut archive, &sheet.path, &mut remaining)?
            .ok_or_else(|| validation("The XLSX worksheet could not be read."))?;
        let max_rows = limits.max_rows.saturating_add(1).saturating_sub(rows.len());
        rows.extend(sheet_rows(
            &xml,
            &formats,
            max_rows,
            all_sheets,
            &mut cell_budget,
        )?);
    }
    if rows.is_empty() {
        return Err(validation("The XLSX worksheet has no rows."));
    }
    Ok(rows)
}
