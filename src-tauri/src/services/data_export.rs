// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Export v1: `manifest.json` maps exact SQLite table names to numbered CSV and
//! JSON files. The export includes all non-`sqlite_` tables in `main`, including
//! virtual/shadow tables if present, and excludes views and other schemas.
//! Both formats use column order from SQLite and the same deterministic row order.
//! JSON preserves supported SQLite storage classes; use it for exact monetary
//! values. Spreadsheet software may coerce or round CSV values. An unexpected
//! SQLite REAL value aborts the export.
//! The source backup checksum identifies the verified snapshot (including its
//! SQLite payload); it is neither a database-only digest nor an export digest.
//! These files contain unencrypted business data, even for encrypted backups.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Seek, Write};
use std::path::Path;

use rusqlite::{Connection, types::ValueRef};
use serde::Serialize;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::{AppError, backup_bundle::SnapshotMetadata};

const CSV_ENCODING: &str = "UTF-8 without BOM; comma-delimited; CRLF records; all fields double-quoted and embedded quotes doubled; first record contains column names";
const CSV_CELLS: &str = "NULL is empty; INTEGER is decimal; BLOB is hex: followed by lowercase hex; TEXT is UTF-8 or text-hex: followed by lowercase hex for invalid UTF-8 or controls other than tab, CR and LF. Formula-like text and headers are prefixed with an apostrophe, including formula markers after leading space/control characters. CSV is for viewing and can be ambiguous or coerced by spreadsheets; use JSON for exact values.";
const JSON_ENCODING: &str = "UTF-8 without BOM; each file is an object with columns (ordered names) and rows (arrays in column order)";
const JSON_CELLS: &str = "NULL is JSON null; TEXT is a JSON string, or {\"text_hex\":\"...\"} for invalid UTF-8; INTEGER is {\"integer\":\"signed decimal\"} (exact, no unit conversion); BLOB is {\"blob_hex\":\"...\"}. Hex is lowercase with two digits per byte.";
const CHECKSUM_SCOPE: &str = "Source backup bundle v1 SHA-256 (lowercase hex) over magic, mode, lengths, metadata JSON and SQLite payload; does not verify the CSV, JSON or manifest files.";

#[derive(Serialize)]
struct Manifest<'a> {
    format_version: u32,
    source_snapshot: &'a SnapshotMetadata,
    source_checksum_scope: &'static str,
    formats: Formats,
    tables: Vec<TableExport>,
}

#[derive(Serialize)]
struct Formats {
    csv: Format,
    json: Format,
}

#[derive(Serialize)]
struct Format {
    encoding: &'static str,
    cells: &'static str,
}

#[derive(Serialize)]
struct TableExport {
    name: String,
    columns: Vec<String>,
    csv_file: String,
    json_file: String,
    row_count: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum TaggedValue {
    Integer(String),
    BlobHex(String),
    TextHex(String),
}

/// Read the caller's verified, fixed snapshot without changing the connection.
/// On any error, discard the entire private staging directory. Publish it only
/// after success; this function neither publishes nor audits the export.
pub(super) fn write_export(
    conn: &Connection,
    output_directory: &Path,
    metadata: &SnapshotMetadata,
) -> Result<(), AppError> {
    let mut discovery = conn
        .prepare(
            "SELECT name FROM main.sqlite_schema WHERE type = 'table' \
             AND substr(name, 1, 7) COLLATE NOCASE <> 'sqlite_' \
             ORDER BY name COLLATE BINARY",
        )
        .map_err(read_error)?;
    let names = discovery
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(read_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(read_error)?;

    let mut tables = Vec::with_capacity(names.len());
    for (index, name) in names.into_iter().enumerate() {
        // Never derive a filesystem path from a SQLite identifier.
        let stem = format!("table-{:06}", index + 1);
        tables.push(write_table(conn, output_directory, name, &stem)?);
    }

    let manifest = Manifest {
        format_version: 1,
        source_snapshot: metadata,
        source_checksum_scope: CHECKSUM_SCOPE,
        formats: Formats {
            csv: Format {
                encoding: CSV_ENCODING,
                cells: CSV_CELLS,
            },
            json: Format {
                encoding: JSON_ENCODING,
                cells: JSON_CELLS,
            },
        },
        tables,
    };
    let mut output = create_output(output_directory, "manifest.json").map_err(write_error)?;
    serde_json::to_writer_pretty(&mut output, &manifest).map_err(json_error)?;
    output.write_all(b"\n").map_err(write_error)?;
    output.flush().map_err(write_error)
}

/// Package only the generated export files, not the source database or backup.
pub(super) fn write_zip(staging: &Path, output: impl Write + Seek) -> Result<(), AppError> {
    let mut files = fs::read_dir(staging)
        .and_then(|entries| {
            entries
                .map(|entry| entry.map(|entry| entry.path()))
                .collect::<io::Result<Vec<_>>>()
        })
        .map_err(write_error)?;
    files.sort_unstable();
    let mut zip = ZipWriter::new(BufWriter::new(output));
    for path in files {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| AppError::internal("full_export_zip_entry"))?;
        let mut file = File::open(&path).map_err(write_error)?;
        let len = file.metadata().map_err(write_error)?.len();
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            // Allow ZIP64 for large entries, even if deflate expands the input.
            .large_file(len >= u64::from(u32::MAX) / 2);
        zip.start_file(name, options)
            .map_err(|_| AppError::internal("full_export_zip_entry"))?;
        io::copy(&mut file, &mut zip).map_err(write_error)?;
    }
    let mut output = zip
        .finish()
        .map_err(|_| AppError::internal("full_export_zip_finish"))?;
    output.flush().map_err(write_error)
}

fn write_table(
    conn: &Connection,
    directory: &Path,
    name: String,
    stem: &str,
) -> Result<TableExport, AppError> {
    let table = quote_identifier(&name);
    // Use direct PRAGMAs so same-named user tables cannot shadow their
    // table-valued forms. table_xinfo also includes generated/hidden columns.
    let mut info = conn
        .prepare(&format!("PRAGMA main.table_xinfo({table})"))
        .map_err(read_error)?;
    let mut columns = info
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(5)?,
            ))
        })
        .map_err(read_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(read_error)?;
    columns.sort_unstable_by_key(|column| column.0);

    let without_rowid: bool = conn
        .query_row(&format!("PRAGMA main.table_list({table})"), [], |row| {
            row.get(4)
        })
        .map_err(read_error)?;
    let projection = columns
        .iter()
        .map(|(_, column, _)| format!("src.{}", quote_identifier(column)))
        .collect::<Vec<_>>();
    let order = if without_rowid {
        let mut key = columns
            .iter()
            .zip(&projection)
            .filter_map(|((_, _, pk), column)| (*pk > 0).then_some((*pk, column.as_str())))
            .collect::<Vec<_>>();
        key.sort_unstable_by_key(|&(pk, _)| pk);
        key.into_iter()
            .map(|(_, column)| column)
            .collect::<Vec<_>>()
            .join(", ")
    } else if let Some(alias) = ["rowid", "_rowid_", "oid"].into_iter().find(|alias| {
        !columns
            .iter()
            .any(|(_, name, _)| name.eq_ignore_ascii_case(alias))
    }) {
        format!("src.{alias}")
    } else {
        // All rowid aliases are shadowed. Order by the exported values, with
        // storage class and binary text comparison breaking affinity ties.
        projection
            .iter()
            .map(|column| format!("{column} COLLATE BINARY, typeof({column})"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let columns = columns.into_iter().map(|(_, name, _)| name).collect();
    let mut exported = TableExport {
        name,
        columns,
        csv_file: format!("{stem}.csv"),
        json_file: format!("{stem}.json"),
        row_count: 0,
    };
    let mut query = conn
        .prepare(&format!(
            "SELECT {} FROM main.{table} AS src ORDER BY {order}",
            projection.join(", ")
        ))
        .map_err(read_error)?;
    let mut rows = query.query([]).map_err(read_error)?;
    let mut csv = create_output(directory, &exported.csv_file).map_err(write_error)?;
    let mut json = create_output(directory, &exported.json_file).map_err(write_error)?;
    write_headers(&mut csv, &mut json, &exported.columns)?;

    while let Some(row) = rows.next().map_err(read_error)? {
        if exported.row_count != 0 {
            json.write_all(b",").map_err(write_error)?;
        }
        json.write_all(b"\n[").map_err(write_error)?;
        for index in 0..exported.columns.len() {
            if index != 0 {
                csv.write_all(b",").map_err(write_error)?;
                json.write_all(b",").map_err(write_error)?;
            }
            write_cell(&mut csv, &mut json, row.get_ref(index).map_err(read_error)?)?;
        }
        csv.write_all(b"\r\n").map_err(write_error)?;
        json.write_all(b"]").map_err(write_error)?;
        exported.row_count += 1;
    }
    json.write_all(b"\n]}\n").map_err(write_error)?;
    csv.flush().map_err(write_error)?;
    json.flush().map_err(write_error)?;
    Ok(exported)
}

fn write_headers(
    mut csv: impl Write,
    mut json: impl Write,
    columns: &[String],
) -> Result<(), AppError> {
    for (index, column) in columns.iter().enumerate() {
        if index != 0 {
            csv.write_all(b",").map_err(write_error)?;
        }
        write_csv_text(&mut csv, column.as_bytes()).map_err(write_error)?;
    }
    csv.write_all(b"\r\n").map_err(write_error)?;
    json.write_all(b"{\"columns\":").map_err(write_error)?;
    serde_json::to_writer(&mut json, columns).map_err(json_error)?;
    json.write_all(b",\"rows\":[").map_err(write_error)
}

fn write_cell(
    mut csv: impl Write,
    mut json: impl Write,
    value: ValueRef<'_>,
) -> Result<(), AppError> {
    match value {
        ValueRef::Null => {
            write_csv_field(&mut csv, "", false).map_err(write_error)?;
            json.write_all(b"null").map_err(write_error)
        }
        ValueRef::Integer(value) => {
            let decimal = value.to_string();
            write_csv_field(&mut csv, &decimal, false).map_err(write_error)?;
            serde_json::to_writer(&mut json, &TaggedValue::Integer(decimal)).map_err(json_error)
        }
        ValueRef::Real(_) => Err(AppError::internal("unsupported_data_export_real")),
        ValueRef::Text(bytes) => {
            write_csv_text(&mut csv, bytes).map_err(write_error)?;
            match std::str::from_utf8(bytes) {
                Ok(text) => serde_json::to_writer(&mut json, text),
                Err(_) => serde_json::to_writer(&mut json, &TaggedValue::TextHex(hex(bytes))),
            }
            .map_err(json_error)
        }
        ValueRef::Blob(bytes) => {
            let encoded = hex(bytes);
            write_csv_field(&mut csv, &format!("hex:{encoded}"), false).map_err(write_error)?;
            serde_json::to_writer(&mut json, &TaggedValue::BlobHex(encoded)).map_err(json_error)
        }
    }
}

fn write_csv_text(csv: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return write_csv_field(csv, &format!("text-hex:{}", hex(bytes)), false);
    };
    if text
        .chars()
        .any(|c| c.is_control() && !matches!(c, '\t' | '\r' | '\n'))
    {
        return write_csv_field(csv, &format!("text-hex:{}", hex(bytes)), false);
    }
    let formula = text.starts_with(['\t', '\r', '\n'])
        || text
            .trim_start_matches(|c: char| {
                c.is_whitespace()
                    || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
            })
            .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠']);
    write_csv_field(csv, text, formula)
}

fn write_csv_field(csv: &mut impl Write, text: &str, protect_formula: bool) -> io::Result<()> {
    csv.write_all(if protect_formula { b"\"'" } else { b"\"" })?;
    for chunk in text.split_inclusive('"') {
        csv.write_all(chunk.as_bytes())?;
        if chunk.ends_with('"') {
            csv.write_all(b"\"")?;
        }
    }
    csv.write_all(b"\"")
}

fn quote_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(DIGITS[(byte >> 4) as usize].into());
        encoded.push(DIGITS[(byte & 0xf) as usize].into());
    }
    encoded
}

fn create_output(directory: &Path, filename: &str) -> io::Result<BufWriter<File>> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(directory.join(filename))
        .map(BufWriter::new)
}

fn read_error(_: rusqlite::Error) -> AppError {
    AppError::internal("read_data_export_snapshot")
}

fn write_error(_: io::Error) -> AppError {
    AppError::internal("write_data_export_file")
}

fn json_error(_: serde_json::Error) -> AppError {
    AppError::internal("write_data_export_json")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rusqlite::OpenFlags;
    use serde_json::{Value, json};

    use super::*;

    fn metadata() -> SnapshotMetadata {
        SnapshotMetadata {
            snapshot_id: "snapshot".into(),
            parent_snapshot_id: Some("parent".into()),
            device_id: "device".into(),
            schema_version: 12,
            app_version: "1.2.3".into(),
            checksum: "ab".repeat(32),
            created_at: "2026-12-01T00:00:00Z".into(),
        }
    }

    fn read_json(directory: &Path, filename: &str) -> Value {
        serde_json::from_slice(&fs::read(directory.join(filename)).unwrap()).unwrap()
    }

    #[test]
    fn exports_fixed_snapshot_with_lossless_types_and_safe_csv() {
        let workspace = tempfile::tempdir().unwrap();
        let database = workspace.path().join("snapshot.db");
        let writable = Connection::open(&database).unwrap();
        writable
            .execute_batch(
                r#"
                CREATE TABLE stock (id INTEGER PRIMARY KEY AUTOINCREMENT);
                CREATE TABLE "../accounting""ledger" (
                    id INTEGER PRIMARY KEY, "=header", note, bytes, raw, nullable,
                    doubled AS (id * 2) STORED
                );
                INSERT INTO stock DEFAULT VALUES;
                INSERT INTO "../accounting""ledger" VALUES
                    (9, 9223372036854775807, 'ordinary', x'', '', NULL),
                    (2, -9223372036854775808, '  =SUM(1,2)', x'00FF', CAST(x'fe' AS TEXT), NULL),
                    (5, 0, 'say "hi",' || char(13,10) || 'again', NULL, char(0), '');
                CREATE TABLE empty (item);
                CREATE VIEW ignored AS SELECT * FROM stock;
                "#,
            )
            .unwrap();
        drop(writable);
        let snapshot =
            Connection::open_with_flags(&database, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        snapshot
            .execute_batch("CREATE TEMP TABLE stock (wrong)")
            .unwrap();
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let metadata = metadata();
        write_export(&snapshot, first.path(), &metadata).unwrap();
        write_export(&snapshot, second.path(), &metadata).unwrap();

        let manifest = read_json(first.path(), "manifest.json");
        assert_eq!(manifest["source_snapshot"], json!(metadata));
        assert!(
            manifest["source_checksum_scope"]
                .as_str()
                .unwrap()
                .contains("does not verify")
        );
        let tables = manifest["tables"].as_array().unwrap();
        assert_eq!(tables.len(), 3);
        assert_eq!(tables[0]["name"], "../accounting\"ledger");
        assert_eq!(tables[0]["row_count"], 3);
        assert_eq!(tables[1]["name"], "empty");
        assert_eq!(tables[1]["row_count"], 0);
        assert_eq!(tables[2]["name"], "stock");
        assert_eq!(tables[2]["columns"], json!(["id"]));
        let accounting = read_json(first.path(), "table-000001.json");
        assert_eq!(accounting["columns"], tables[0]["columns"]);
        assert_eq!(
            accounting["rows"],
            json!([
                [{"integer":"2"}, {"integer":"-9223372036854775808"}, "  =SUM(1,2)",
                    {"blob_hex":"00ff"}, {"text_hex":"fe"}, null, {"integer":"4"}],
                [{"integer":"5"}, {"integer":"0"}, "say \"hi\",\r\nagain", null, "\0", "",
                    {"integer":"10"}],
                [{"integer":"9"}, {"integer":"9223372036854775807"}, "ordinary", {"blob_hex":""},
                    "", null, {"integer":"18"}]
            ])
        );
        assert_eq!(
            fs::read_to_string(first.path().join("table-000001.csv")).unwrap(),
            concat!(
                "\"id\",\"'=header\",\"note\",\"bytes\",\"raw\",\"nullable\",\"doubled\"\r\n",
                "\"2\",\"-9223372036854775808\",\"'  =SUM(1,2)\",\"hex:00ff\",\"text-hex:fe\",\"\",\"4\"\r\n",
                "\"5\",\"0\",\"say \"\"hi\"\",\r\nagain\",\"\",\"text-hex:00\",\"\",\"10\"\r\n",
                "\"9\",\"9223372036854775807\",\"ordinary\",\"hex:\",\"\",\"\",\"18\"\r\n"
            )
        );
        assert_eq!(
            read_json(first.path(), "table-000002.json"),
            json!({"columns":["item"], "rows":[]})
        );
        assert_eq!(
            fs::read(first.path().join("table-000002.csv")).unwrap(),
            b"\"item\"\r\n"
        );
        let mut file_count = 0;
        for entry in fs::read_dir(first.path()).unwrap() {
            let entry = entry.unwrap();
            assert_eq!(
                fs::read(entry.path()).unwrap(),
                fs::read(second.path().join(entry.file_name())).unwrap()
            );
            file_count += 1;
        }
        assert_eq!(file_count, 7);
    }

    #[test]
    fn orders_composite_keys_and_handles_shadowed_rowid_aliases() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE composite (a, b, PRIMARY KEY(b, a)) WITHOUT ROWID;
             INSERT INTO composite VALUES (2, 1), (1, 2), (1, 1);
             CREATE TABLE shadow_one (rowID, value);
             INSERT INTO shadow_one VALUES (2, 'first'), (1, 'second');
             CREATE TABLE shadow_all (rowid, _rowid_, oid);
             INSERT INTO shadow_all VALUES (2, '', ''), ('1', '', ''), (1, '', '');",
        )
        .unwrap();
        let output = tempfile::tempdir().unwrap();
        write_export(&conn, output.path(), &metadata()).unwrap();
        assert_eq!(
            read_json(output.path(), "table-000001.json")["rows"],
            json!([
                [{"integer":"1"}, {"integer":"1"}],
                [{"integer":"2"}, {"integer":"1"}],
                [{"integer":"1"}, {"integer":"2"}]
            ])
        );
        assert_eq!(
            read_json(output.path(), "table-000002.json")["rows"],
            json!([ [{"integer":"1"}, "", ""], [{"integer":"2"}, "", ""], ["1", "", ""] ])
        );
        assert_eq!(
            read_json(output.path(), "table-000003.json")["rows"],
            json!([ [{"integer":"2"}, "first"], [{"integer":"1"}, "second"] ])
        );
    }

    #[test]
    fn rejects_unexpected_real_values_without_writing_a_manifest() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE stock (value); INSERT INTO stock VALUES (1), (0.125);")
            .unwrap();
        let output = tempfile::tempdir().unwrap();
        let error = write_export(&conn, output.path(), &metadata()).unwrap_err();
        assert_eq!(error.code, "INTERNAL_ERROR");
        assert!(!error.message.contains("0.125"));
        assert!(error.fields.is_none());
        assert!(!output.path().join("manifest.json").exists());
    }

    #[test]
    fn does_not_overwrite_an_existing_export_file() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE stock (id)").unwrap();
        let output = tempfile::tempdir().unwrap();
        let csv = output.path().join("table-000001.csv");
        fs::write(&csv, "keep").unwrap();
        assert!(write_export(&conn, output.path(), &metadata()).is_err());
        assert_eq!(fs::read_to_string(csv).unwrap(), "keep");
        assert!(!output.path().join("manifest.json").exists());
    }
}
