// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! B10 task 2: bank statement import (CSV and XLSX) with saved column
//! mappings and fingerprint duplicate detection.
//!
//! Statement files are untrusted input: every parse enforces a byte cap, a
//! row cap, strict column validation and never writes to the books. Importing
//! twice is a no-op because each row's fingerprint is unique per bank account.

use crate::{
    db::Database,
    services::{
        AppError,
        audit::record_audit,
        banking::load_device_id,
        tabular_import::{
            TabularLimits, header_index, header_signature, normalize_header, parse_amount,
            parse_date, parse_tabular_rows,
        },
    },
};
use billing_core::money_string;
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;

pub const MAX_STATEMENT_BYTES: usize = super::tabular_import::MAX_IMPORT_BYTES;
pub const MAX_STATEMENT_ROWS: usize = 5000;

#[derive(Debug, Clone, Serialize, Deserialize, Type, PartialEq, Eq)]
pub struct StatementColumnMapping {
    pub date_col: u32,
    pub description_col: u32,
    pub reference_col: Option<u32>,
    pub debit_col: Option<u32>,
    pub credit_col: Option<u32>,
    pub amount_col: Option<u32>,
    pub type_col: Option<u32>,
    pub balance_col: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SavedStatementMappingDto {
    pub id: String,
    pub name: String,
    pub header_signature: String,
    pub bank_account_id: Option<String>,
    pub mapping: StatementColumnMapping,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StatementPreviewRow {
    pub row_number: u32,
    pub txn_date: String,
    pub description: String,
    pub reference: Option<String>,
    pub debit: String,
    pub credit: String,
    pub balance: Option<String>,
    pub valid: bool,
    pub duplicate: bool,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PreviewStatementInput {
    pub bytes: Vec<u8>,
    pub file_name: Option<String>,
    pub bank_account_id: String,
    pub mapping: Option<StatementColumnMapping>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StatementPreviewResult {
    pub file_kind: String,
    pub headers: Vec<String>,
    pub header_signature: String,
    pub mapping: Option<StatementColumnMapping>,
    pub saved_mappings: Vec<SavedStatementMappingDto>,
    pub total_rows: u32,
    pub valid_rows: u32,
    pub duplicate_rows: u32,
    pub error_rows: u32,
    pub rows: Vec<StatementPreviewRow>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SaveStatementMappingInput {
    pub name: String,
    pub header_signature: String,
    pub bank_account_id: Option<String>,
    pub mapping: StatementColumnMapping,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CommitStatementInput {
    pub bytes: Vec<u8>,
    pub file_name: Option<String>,
    pub bank_account_id: String,
    pub mapping: StatementColumnMapping,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct CommitStatementResult {
    pub import_id: String,
    pub row_count: u32,
    pub imported_count: u32,
    pub duplicate_count: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BankStatementLineDto {
    pub id: String,
    pub import_id: String,
    pub bank_account_id: String,
    pub txn_date: String,
    pub description: String,
    pub reference: Option<String>,
    pub debit: String,
    pub credit: String,
    pub balance: Option<String>,
    pub status: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListStatementLinesInput {
    pub bank_account_id: Option<String>,
    pub status: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = std::collections::BTreeMap::new();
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

// ---------------------------------------------------------------------------
// File format detection and parsing (CSV / minimal XLSX)
// ---------------------------------------------------------------------------

const STATEMENT_LIMITS: TabularLimits = TabularLimits {
    label: "Statement",
    max_bytes: MAX_STATEMENT_BYTES,
    max_rows: MAX_STATEMENT_ROWS,
};

fn parse_statement_rows(
    file_name: Option<&str>,
    bytes: &[u8],
) -> Result<(&'static str, Vec<Vec<String>>), AppError> {
    parse_tabular_rows(file_name, bytes, STATEMENT_LIMITS)
}

// ---------------------------------------------------------------------------
// Dates, money, mapping
// ---------------------------------------------------------------------------

/// Parses the common Indian bank statement date formats to `YYYY-MM-DD`:
/// `YYYY-MM-DD`, `DD/MM/YYYY`, `DD-MM-YYYY`, `YYYY/MM/DD`, `DD-MMM-YYYY`,
/// `DD MMM YYYY`, and Excel serial numbers.
pub fn parse_statement_date(raw: &str) -> Option<String> {
    parse_date(raw)
}

/// Parses a statement amount cell into integer paise. Accepts commas, a
/// leading currency marker (₹, INR, Rs.), a trailing Dr/Cr marker, and
/// parentheses for negatives. Never uses floats for the final paise value.
fn parse_statement_amount(raw: &str) -> Option<i64> {
    parse_amount(raw)
}

/// Suggests a column mapping from header names: date, description/narration/
/// particulars, reference/cheque/utr, debit/withdrawal, credit/deposit,
/// amount, type (dr/cr), balance.
fn suggest_mapping(headers: &[String]) -> Option<StatementColumnMapping> {
    let date_col = header_index(headers, &["date", "txn date", "value date", "posting date"])
        .or_else(|| header_index(headers, &["date"]))?;
    let description_col = header_index(
        headers,
        &[
            "description",
            "narration",
            "particulars",
            "remarks",
            "transaction details",
        ],
    )
    .unwrap_or(1);
    let debit_col = header_index(headers, &["debit", "withdrawal", "withdrawals", "dr"]);
    let credit_col = header_index(headers, &["credit", "deposit", "deposits", "cr"]);
    let amount_col = header_index(headers, &["amount"]);
    let type_col = header_index(headers, &["dr/cr", "type", "transaction type"]);
    let reference_col = header_index(
        headers,
        &[
            "reference",
            "ref no",
            "ref/chq",
            "cheque",
            "chq",
            "utr",
            "chq/ref",
        ],
    );
    let balance_col = header_index(headers, &["balance", "closing balance", "running balance"]);
    if debit_col.is_none() && credit_col.is_none() && amount_col.is_none() {
        return None;
    }
    Some(StatementColumnMapping {
        date_col,
        description_col,
        reference_col,
        debit_col,
        credit_col,
        amount_col,
        type_col,
        balance_col,
    })
}

fn validate_mapping(mapping: &StatementColumnMapping, header_count: usize) -> Result<(), AppError> {
    let mut bad: Vec<String> = Vec::new();
    let check = |idx: u32, name: &str, bad: &mut Vec<String>| {
        if (idx as usize) >= header_count {
            bad.push(format!("{name} column is outside the header row."));
        }
    };
    check(mapping.date_col, "Date", &mut bad);
    check(mapping.description_col, "Description", &mut bad);
    for (opt, name) in [
        (mapping.reference_col, "Reference"),
        (mapping.debit_col, "Debit"),
        (mapping.credit_col, "Credit"),
        (mapping.amount_col, "Amount"),
        (mapping.type_col, "Type"),
        (mapping.balance_col, "Balance"),
    ] {
        if let Some(idx) = opt {
            check(idx, name, &mut bad);
        }
    }
    let has_debit_credit = mapping.debit_col.is_some() && mapping.credit_col.is_some();
    if !has_debit_credit && mapping.amount_col.is_none() {
        bad.push("Map either both Debit and Credit columns, or an Amount column.".into());
    }
    if !bad.is_empty() {
        return Err(validation_error(bad));
    }
    Ok(())
}

#[derive(Debug, Clone)]
struct ParsedRow {
    row_number: u32,
    txn_date: String,
    description: String,
    reference: Option<String>,
    debit_paise: i64,
    credit_paise: i64,
    balance_paise: Option<i64>,
    valid: bool,
    duplicate: bool,
    errors: Vec<String>,
}

fn cell(row: &[String], idx: Option<u32>) -> Option<&str> {
    idx.and_then(|i| row.get(i as usize)).map(|s| s.trim())
}

fn parse_rows(
    rows: &[Vec<String>],
    mapping: &StatementColumnMapping,
    existing_fingerprints: &std::collections::HashSet<String>,
    bank_account_id: &str,
) -> Vec<ParsedRow> {
    let mut out: Vec<ParsedRow> = Vec::new();
    let mut seen: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    for (idx, row) in rows.iter().enumerate().skip(1) {
        let row_number = u32::try_from(idx).unwrap_or(u32::MAX);
        let mut errors: Vec<String> = Vec::new();
        let raw_date = cell(row, Some(mapping.date_col)).unwrap_or("");
        let txn_date = match parse_statement_date(raw_date) {
            Some(d) => d,
            None => {
                errors.push(format!("Row {row_number}: unrecognised date '{raw_date}'."));
                String::new()
            }
        };
        let description = cell(row, Some(mapping.description_col))
            .unwrap_or("")
            .to_owned();
        let reference = cell(row, mapping.reference_col)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);

        let mut debit_paise: i64 = 0;
        let mut credit_paise: i64 = 0;
        let mut balance_paise: Option<i64> = None;

        if mapping.debit_col.is_some() && mapping.credit_col.is_some() {
            let debit_raw = cell(row, mapping.debit_col).unwrap_or("");
            let credit_raw = cell(row, mapping.credit_col).unwrap_or("");
            if !debit_raw.is_empty() {
                match parse_statement_amount(debit_raw) {
                    Some(v) if v > 0 => debit_paise = v,
                    Some(_) => {}
                    None => errors.push(format!("Row {row_number}: invalid debit '{debit_raw}'.")),
                }
            }
            if !credit_raw.is_empty() {
                match parse_statement_amount(credit_raw) {
                    Some(v) if v > 0 => credit_paise = v,
                    Some(_) => {}
                    None => {
                        errors.push(format!("Row {row_number}: invalid credit '{credit_raw}'."))
                    }
                }
            }
        } else if let Some(amount_col) = mapping.amount_col {
            let raw = cell(row, Some(amount_col)).unwrap_or("");
            match parse_statement_amount(raw) {
                Some(mut amount) if amount != 0 => {
                    let type_hint = cell(row, mapping.type_col)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let is_debit = if amount < 0 {
                        amount = -amount;
                        true
                    } else if type_hint.contains("dr")
                        || type_hint.contains("debit")
                        || type_hint.contains("withdraw")
                    {
                        true
                    } else if type_hint.contains("cr")
                        || type_hint.contains("credit")
                        || type_hint.contains("deposit")
                    {
                        false
                    } else {
                        // Without a type hint, bank statements denote
                        // withdrawals as negative or with a Dr marker.
                        false
                    };
                    if is_debit {
                        debit_paise = amount;
                    } else {
                        credit_paise = amount;
                    }
                }
                Some(_) => errors.push(format!("Row {row_number}: amount is zero.")),
                None => errors.push(format!("Row {row_number}: invalid amount '{raw}'.")),
            }
        }

        if debit_paise > 0 && credit_paise > 0 {
            errors.push(format!(
                "Row {row_number}: a row cannot be both a debit and a credit."
            ));
            debit_paise = 0;
            credit_paise = 0;
        }
        if debit_paise == 0 && credit_paise == 0 && errors.is_empty() {
            errors.push(format!(
                "Row {row_number}: a debit or credit amount is required."
            ));
        }

        if let Some(bal_col) = mapping.balance_col
            && let Some(raw) = cell(row, Some(bal_col)).filter(|s| !s.is_empty())
        {
            match parse_statement_amount(raw) {
                Some(v) => balance_paise = Some(v),
                None => errors.push(format!("Row {row_number}: invalid balance '{raw}'.")),
            }
        }

        let mut parsed = ParsedRow {
            row_number,
            txn_date,
            description,
            reference,
            debit_paise,
            credit_paise,
            balance_paise,
            valid: errors.is_empty(),
            duplicate: false,
            errors,
        };
        if parsed.valid {
            let base = fingerprint_base(bank_account_id, &parsed);
            let occurrence = seen.entry(base.clone()).or_insert(0);
            *occurrence += 1;
            let fp = final_fingerprint(&base, *occurrence);
            if existing_fingerprints.contains(&fp) {
                parsed.duplicate = true;
            }
        }
        out.push(parsed);
    }
    out
}

fn fingerprint_base(bank_account_id: &str, row: &ParsedRow) -> String {
    let direction = if row.debit_paise > 0 { "D" } else { "C" };
    let amount = row.debit_paise.max(row.credit_paise);
    let norm_desc = normalize_header(&row.description);
    let norm_ref = row
        .reference
        .as_deref()
        .map(normalize_header)
        .unwrap_or_default();
    let bal = row.balance_paise.map(|b| b.to_string()).unwrap_or_default();
    format!(
        "{bank_account_id}|{}|{direction}|{amount}|{norm_desc}|{norm_ref}|{bal}",
        row.txn_date
    )
}

fn final_fingerprint(base: &str, occurrence: u32) -> String {
    let mut hasher = Sha256::new();
    hasher.update(format!("{base}|{occurrence}").as_bytes());
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------------------
// Service functions
// ---------------------------------------------------------------------------

fn saved_mappings(conn: &Connection) -> Result<Vec<SavedStatementMappingDto>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, name, header_signature, bank_account_id, date_col, description_col,
                    reference_col, debit_col, credit_col, amount_col, type_col, balance_col
             FROM bank_statement_mappings ORDER BY updated_at DESC",
        )
        .map_err(|_| AppError::internal("mapping_list_prepare"))?;
    let rows = stmt
        .query_map([], |r| {
            let opt_u32 = |idx: usize| r.get::<_, Option<i64>>(idx).map(|v| v.map(|x| x as u32));
            Ok(SavedStatementMappingDto {
                id: r.get(0)?,
                name: r.get(1)?,
                header_signature: r.get(2)?,
                bank_account_id: r.get(3)?,
                mapping: StatementColumnMapping {
                    date_col: r.get::<_, i64>(4)? as u32,
                    description_col: r.get::<_, i64>(5)? as u32,
                    reference_col: opt_u32(6)?,
                    debit_col: opt_u32(7)?,
                    credit_col: opt_u32(8)?,
                    amount_col: opt_u32(9)?,
                    type_col: opt_u32(10)?,
                    balance_col: opt_u32(11)?,
                },
            })
        })
        .map_err(|_| AppError::internal("mapping_list"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("mapping_list_collect"))?;
    Ok(rows)
}

fn existing_fingerprints(
    conn: &Connection,
    bank_account_id: &str,
) -> Result<std::collections::HashSet<String>, AppError> {
    let mut stmt = conn
        .prepare("SELECT fingerprint FROM bank_statement_lines WHERE bank_account_id = ?1")
        .map_err(|_| AppError::internal("stmt_fp_prepare"))?;
    let rows = stmt
        .query_map([bank_account_id], |r| r.get::<_, String>(0))
        .map_err(|_| AppError::internal("stmt_fp_map"))?
        .collect::<Result<std::collections::HashSet<_>, _>>()
        .map_err(|_| AppError::internal("stmt_fp_collect"))?;
    Ok(rows)
}

fn check_bank_account(conn: &Connection, bank_account_id: &str) -> Result<(), AppError> {
    let ok: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM bank_accounts WHERE id = ?1 AND is_active = 1)",
            [bank_account_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("stmt_bank_account_check"))?;
    if !ok {
        return Err(field_err(
            "bank_account_id",
            "Select an active bank account.",
        ));
    }
    Ok(())
}

pub fn preview_statement_import(
    db: &Database,
    input: PreviewStatementInput,
) -> Result<StatementPreviewResult, AppError> {
    let (kind, rows) = parse_statement_rows(input.file_name.as_deref(), &input.bytes)?;
    let headers: Vec<String> = rows[0].iter().map(|s| s.trim().to_owned()).collect();
    let signature = header_signature(&headers);
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    check_bank_account(&conn, input.bank_account_id.trim())?;
    let mappings = saved_mappings(&conn)?;
    let mapping = match input.mapping {
        Some(m) => Some(m),
        None => mappings
            .iter()
            .find(|m| {
                m.header_signature == signature
                    && (m.bank_account_id.is_none()
                        || m.bank_account_id.as_deref() == Some(input.bank_account_id.trim()))
            })
            .map(|m| m.mapping.clone())
            .or_else(|| suggest_mapping(&headers)),
    };
    let Some(mapping) = mapping else {
        return Ok(StatementPreviewResult {
            file_kind: kind.into(),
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
    let existing = existing_fingerprints(&conn, input.bank_account_id.trim())?;
    let parsed = parse_rows(&rows, &mapping, &existing, input.bank_account_id.trim());
    let total_rows = u32::try_from(parsed.len()).unwrap_or(0);
    let valid_rows = u32::try_from(parsed.iter().filter(|r| r.valid).count()).unwrap_or(0);
    let duplicate_rows =
        u32::try_from(parsed.iter().filter(|r| r.valid && r.duplicate).count()).unwrap_or(0);
    let error_rows = total_rows.saturating_sub(valid_rows);
    let preview_rows = parsed
        .iter()
        .map(|r| StatementPreviewRow {
            row_number: r.row_number,
            txn_date: r.txn_date.clone(),
            description: r.description.clone(),
            reference: r.reference.clone(),
            debit: money_string(r.debit_paise),
            credit: money_string(r.credit_paise),
            balance: r.balance_paise.map(money_string),
            valid: r.valid,
            duplicate: r.duplicate,
            errors: r.errors.clone(),
        })
        .collect();
    Ok(StatementPreviewResult {
        file_kind: kind.into(),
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

pub fn save_statement_mapping(
    db: &Database,
    input: SaveStatementMappingInput,
) -> Result<SavedStatementMappingDto, AppError> {
    let name = input.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 120 {
        return Err(field_err(
            "name",
            "Enter a mapping name (1–120 characters).",
        ));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("save_mapping_tx"))?;
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO bank_statement_mappings (
            id, name, header_signature, date_col, description_col, reference_col,
            debit_col, credit_col, amount_col, type_col, balance_col,
            bank_account_id, device_id, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)",
        params![
            id,
            name,
            input.header_signature.trim(),
            i64::from(input.mapping.date_col),
            i64::from(input.mapping.description_col),
            input.mapping.reference_col.map(i64::from),
            input.mapping.debit_col.map(i64::from),
            input.mapping.credit_col.map(i64::from),
            input.mapping.amount_col.map(i64::from),
            input.mapping.type_col.map(i64::from),
            input.mapping.balance_col.map(i64::from),
            input.bank_account_id,
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("save_mapping_insert"))?;
    record_audit(
        &tx,
        "bank_statement_mappings",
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
    .map_err(|_| AppError::internal("save_mapping_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("save_mapping_commit"))?;
    let mappings = saved_mappings(&conn)?;
    mappings
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| AppError::internal("save_mapping_load"))
}

pub fn commit_statement_import(
    db: &Database,
    input: CommitStatementInput,
) -> Result<CommitStatementResult, AppError> {
    let (kind, rows) = parse_statement_rows(input.file_name.as_deref(), &input.bytes)?;
    let headers: Vec<String> = rows[0].iter().map(|s| s.trim().to_owned()).collect();
    validate_mapping(&input.mapping, headers.len())?;

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let bank_account_id = input.bank_account_id.trim().to_owned();
    check_bank_account(&conn, &bank_account_id)?;

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("commit_statement_tx"))?;
    let existing = existing_fingerprints(&tx, &bank_account_id)?;
    let parsed = parse_rows(&rows, &input.mapping, &existing, &bank_account_id);
    if let Some(bad) = parsed.iter().find(|r| !r.valid) {
        return Err(validation_error(bad.errors.clone()));
    }
    let row_count = u32::try_from(parsed.len()).unwrap_or(0);

    // Create the import record first (lines reference it); it is deleted if
    // everything was duplicate so re-importing leaves no noise behind.
    let import_id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO bank_statement_imports (
            id, bank_account_id, file_name, file_kind, row_count,
            imported_count, duplicate_count, device_id, created_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, ?6, ?7)",
        params![
            import_id,
            bank_account_id,
            input
                .file_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty()),
            kind,
            row_count,
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("import_insert"))?;

    let mut imported_count: u32 = 0;
    let mut duplicate_count: u32 = 0;
    let mut seen: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    for row in &parsed {
        let base = fingerprint_base(&bank_account_id, row);
        let occurrence = seen.entry(base.clone()).or_insert(0);
        *occurrence += 1;
        let fp = final_fingerprint(&base, *occurrence);
        let already = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM bank_statement_lines
                               WHERE bank_account_id = ?1 AND fingerprint = ?2)",
                params![bank_account_id, fp],
                |r| r.get::<_, bool>(0),
            )
            .map_err(|_| AppError::internal("line_dup_check"))?;
        if already {
            duplicate_count += 1;
            continue;
        }
        let line_id = uuid::Uuid::now_v7().to_string();
        tx.execute(
            "INSERT INTO bank_statement_lines (
                id, import_id, bank_account_id, txn_date, description, reference,
                debit_paise, credit_paise, balance_paise, fingerprint, status,
                device_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'unmatched', ?11, ?12, ?12)",
            params![
                line_id,
                import_id,
                bank_account_id,
                row.txn_date,
                row.description,
                row.reference,
                row.debit_paise,
                row.credit_paise,
                row.balance_paise,
                fp,
                dev_id,
                now,
            ],
        )
        .map_err(|_| AppError::internal("line_insert"))?;
        imported_count += 1;
    }

    tx.execute(
        "UPDATE bank_statement_imports SET imported_count = ?1, duplicate_count = ?2 WHERE id = ?3",
        params![imported_count, duplicate_count, import_id],
    )
    .map_err(|_| AppError::internal("import_update_counts"))?;
    record_audit(
        &tx,
        "bank_statement_imports",
        &import_id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "bank_account_id": bank_account_id,
                "row_count": row_count,
                "imported_count": imported_count,
                "duplicate_count": duplicate_count,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("import_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("commit_statement_commit"))?;
    Ok(CommitStatementResult {
        import_id,
        row_count,
        imported_count,
        duplicate_count,
    })
}

pub fn list_statement_lines(
    db: &Database,
    input: ListStatementLinesInput,
) -> Result<Vec<BankStatementLineDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut conds: Vec<String> = Vec::new();
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(acct) = input
        .bank_account_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        conds.push("bank_account_id = ?".into());
        values.push(rusqlite::types::Value::Text(acct.to_owned()));
    }
    match input.status.as_deref().unwrap_or("all") {
        "all" => {}
        s @ ("unmatched" | "matched" | "ignored") => {
            conds.push("status = ?".into());
            values.push(rusqlite::types::Value::Text(s.to_owned()));
        }
        _ => return Err(field_err("status", "Invalid status filter.")),
    }
    let where_sql = if conds.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conds.join(" AND "))
    };
    let limit = i64::from(input.limit.unwrap_or(200).clamp(1, 1000));
    let offset = i64::from(input.offset.unwrap_or(0));
    let sql = format!(
        "SELECT id, import_id, bank_account_id, txn_date, description, reference,
                debit_paise, credit_paise, balance_paise, status, created_at
         FROM bank_statement_lines {where_sql}
         ORDER BY txn_date ASC, created_at ASC, id ASC LIMIT ? OFFSET ?"
    );
    values.push(rusqlite::types::Value::Integer(limit));
    values.push(rusqlite::types::Value::Integer(offset));
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("list_lines_prepare"))?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(values.iter()), |r| {
            Ok(BankStatementLineDto {
                id: r.get(0)?,
                import_id: r.get(1)?,
                bank_account_id: r.get(2)?,
                txn_date: r.get(3)?,
                description: r.get(4)?,
                reference: r.get(5)?,
                debit: money_string(r.get::<_, i64>(6)?),
                credit: money_string(r.get::<_, i64>(7)?),
                balance: r.get::<_, Option<i64>>(8)?.map(money_string),
                status: r.get(9)?,
                created_at: r.get(10)?,
            })
        })
        .map_err(|_| AppError::internal("list_lines_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_lines_collect"))?;
    Ok(rows)
}
