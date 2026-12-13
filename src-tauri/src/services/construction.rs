// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Construction work billing (P06, CWI): projects, work orders, running-bill
//! quantities and the settlement deductions block.
//!
//! Money and quantity arithmetic is integer-only. Running-bill `previous_qty`
//! is derived from issued running bills on the same work order and BOQ line;
//! the RA number is assigned at issue time as "issued running bills + 1".
//!
//! Domain/verify: retention and labour-cess bases, TDS treatment and the
//! contract-value summary semantics are marked at the calculation site. They
//! must be confirmed by the owner's CA before being treated as legal rules.

use crate::{db::Database, services::AppError};
use billing_core::{amount_in_words_inr, money_string, parse_money};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

const BILL_TYPES: &[&str] = &[
    "running",
    "final",
    "advance",
    "material_supply",
    "variation",
];
const GROUP_KINDS: &[&str] = &[
    "material",
    "labour",
    "equipment",
    "subcontract",
    "extras",
    "custom",
];
const ROLE_PRESETS: &[&str] = &["contractor", "subcontractor", "material_supplier"];

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ProjectInput {
    pub name: String,
    pub party_id: String,
    pub site_address: Option<String>,
    pub default_sac: Option<String>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ProjectDto {
    pub id: String,
    pub name: String,
    pub party_id: String,
    pub party_name: String,
    pub site_address: Option<String>,
    pub default_sac: Option<String>,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct WorkOrderInput {
    pub project_id: String,
    pub wo_no: String,
    pub wo_date: String,
    /// Decimal rupee string.
    pub contract_value: Option<String>,
    /// Decimal rupee string; may be negative for dropped scope.
    pub approved_variations: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct WorkOrderDto {
    pub id: String,
    pub project_id: String,
    pub wo_no: String,
    pub wo_date: String,
    pub contract_value: String,
    pub approved_variations: String,
    pub notes: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ConstructionGroupInput {
    pub id: Option<String>,
    /// `"material"` | `"labour"` | `"equipment"` | `"subcontract"` | `"extras"` | `"custom"`
    pub group_kind: String,
    pub label: String,
    pub default_sac: Option<String>,
    pub default_rate: Option<String>,
    #[serde(default)]
    pub sort_order: u32,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ConstructionLineInput {
    /// 1-based position in `sales_invoice_lines`.
    pub line_no: u32,
    pub group_id: Option<String>,
    pub boq_item_no: Option<String>,
    pub contract_qty: Option<String>,
    pub this_bill_qty: Option<String>,
    #[serde(default)]
    pub is_variation: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ConstructionInvoiceInput {
    pub project_id: String,
    pub work_order_id: String,
    /// `"running"` | `"final"` | `"advance"` | `"material_supply"` | `"variation"`
    pub bill_type: String,
    pub bill_period_from: Option<String>,
    pub bill_period_to: Option<String>,
    /// `"contractor"` | `"subcontractor"` | `"material_supplier"`
    pub role_preset: Option<String>,
    pub retention_percent: Option<String>,
    pub advance_recovery_amount: Option<String>,
    pub other_deduction_amount: Option<String>,
    pub other_deduction_label: Option<String>,
    pub labour_cess_percent: Option<String>,
    pub tds_info_amount: Option<String>,
    #[serde(default)]
    pub groups: Vec<ConstructionGroupInput>,
    #[serde(default)]
    pub lines: Vec<ConstructionLineInput>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ConstructionGroupDto {
    pub id: String,
    pub group_kind: String,
    pub label: String,
    pub default_sac: Option<String>,
    pub default_rate: Option<String>,
    pub sort_order: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ConstructionLineDto {
    pub line_id: String,
    pub line_no: u32,
    pub group_id: Option<String>,
    pub row_type: String,
    pub boq_item_no: Option<String>,
    pub contract_qty: Option<String>,
    pub previous_qty: String,
    pub this_bill_qty: String,
    pub cumulative_qty: String,
    pub percent_complete: String,
    pub percent_complete_bps: u32,
    pub is_variation: bool,
    pub item_name: String,
    pub unit_code: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ConstructionDeductionsDto {
    pub retention_percent: String,
    pub retention_amount: String,
    pub advance_recovery_amount: String,
    pub other_deduction_amount: String,
    pub labour_cess_percent: String,
    pub labour_cess_amount: String,
    pub tds_info_amount: String,
    /// Retention + advance recovery + other deduction + labour cess.
    /// TDS is shown for information and is not subtracted here.
    pub total_deductions: String,
    pub net_payable: String,
    pub net_payable_in_words: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ConstructionInvoiceDto {
    pub invoice_id: String,
    pub project_id: String,
    pub project_name: String,
    pub work_order_id: String,
    pub work_order_no: String,
    pub bill_type: String,
    pub ra_no: Option<u32>,
    pub bill_period_from: Option<String>,
    pub bill_period_to: Option<String>,
    pub role_preset: Option<String>,
    pub contract_value: String,
    pub approved_variations: String,
    /// Issued non-advance bills on the same work order (including this one
    /// once issued).
    pub billed_to_date: String,
    pub balance_to_bill: String,
    pub groups: Vec<ConstructionGroupDto>,
    pub lines: Vec<ConstructionLineDto>,
    pub deductions: ConstructionDeductionsDto,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct RunningBillDto {
    pub invoice_id: String,
    pub doc_number: String,
    pub doc_date: String,
    pub bill_type: String,
    pub ra_no: Option<u32>,
    pub grand_total: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BoqPreviousQtyDto {
    pub boq_item_no: String,
    pub previous_qty: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ConstructionContextDto {
    pub work_order_id: String,
    pub contract_value: String,
    pub approved_variations: String,
    pub billed_to_date: String,
    pub balance_to_bill: String,
    pub next_ra_no: u32,
    pub issued_bills: Vec<RunningBillDto>,
    pub previous_by_boq: Vec<BoqPreviousQtyDto>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ConstructionDeductionsInput {
    pub total_taxable: Option<String>,
    pub grand_total: Option<String>,
    pub retention_percent: Option<String>,
    pub advance_recovery_amount: Option<String>,
    pub other_deduction_amount: Option<String>,
    pub labour_cess_percent: Option<String>,
    pub tds_info_amount: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListWorkOrdersInput {
    pub project_id: Option<String>,
}

fn opt_trimmed(value: Option<String>) -> Option<String> {
    value.and_then(|raw| {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_owned())
        }
    })
}

fn field_error(field: &str, message: &str) -> AppError {
    let mut fields = BTreeMap::new();
    fields.insert(field.to_owned(), message.to_owned());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: message.to_owned(),
        fields: Some(fields),
    }
}

fn internal(op: &'static str) -> AppError {
    AppError::internal(op)
}

fn device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| internal("construction_device_identity"))
}

fn parse_amount(raw: Option<String>, field: &str) -> Result<i64, AppError> {
    match opt_trimmed(raw) {
        None => Ok(0),
        Some(value) => parse_money(&value).map_err(|_| field_error(field, "Enter a valid amount.")),
    }
}

fn parse_signed_amount(raw: Option<String>, field: &str) -> Result<i64, AppError> {
    match opt_trimmed(raw) {
        None => Ok(0),
        Some(value) => {
            let negative = value.starts_with('-');
            let digits = value.trim_start_matches('-').trim();
            let paise =
                parse_money(digits).map_err(|_| field_error(field, "Enter a valid amount."))?;
            Ok(if negative { -paise } else { paise })
        }
    }
}

/// Convert a percentage decimal string ("12.5") to basis points without floats.
fn parse_percent_bps(raw: Option<String>, field: &str) -> Result<i64, AppError> {
    let Some(value) = opt_trimmed(raw) else {
        return Ok(0);
    };
    let (whole, frac) = value.split_once('.').unwrap_or((value.as_str(), ""));
    if whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || frac.len() > 2
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return Err(field_error(field, "Enter a percentage between 0 and 100."));
    }
    let whole: i64 = whole
        .parse()
        .map_err(|_| field_error(field, "Enter a percentage between 0 and 100."))?;
    let frac: i64 = if frac.is_empty() {
        0
    } else {
        format!("{frac:0<2}")
            .parse()
            .map_err(|_| field_error(field, "Enter a percentage between 0 and 100."))?
    };
    let bps = whole * 100 + frac;
    if !(0..=10_000).contains(&bps) {
        return Err(field_error(field, "Enter a percentage between 0 and 100."));
    }
    Ok(bps)
}

fn bps_to_percent_string(bps: i64) -> String {
    let whole = bps / 100;
    let frac = bps % 100;
    if frac == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{:02}", frac)
    }
}

/// Parse a quantity with up to three decimals into thousandths.
fn parse_qty_thousandths(raw: &str, field: &str) -> Result<i64, AppError> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok(0);
    }
    let (whole, frac) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || frac.len() > 3
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return Err(field_error(
            field,
            "Enter a quantity greater than or equal to 0 (max 3 decimals).",
        ));
    }
    let whole: i64 = whole
        .parse()
        .map_err(|_| field_error(field, "Enter a valid quantity."))?;
    let frac: i64 = if frac.is_empty() {
        0
    } else {
        format!("{frac:0<3}")
            .parse()
            .map_err(|_| field_error(field, "Enter a valid quantity."))?
    };
    Ok(whole * 1000 + frac)
}

fn format_qty(thousandths: i64) -> String {
    let whole = thousandths / 1000;
    let frac = thousandths % 1000;
    if frac == 0 {
        whole.to_string()
    } else {
        let text = format!("{frac:03}");
        format!("{whole}.{}", text.trim_end_matches('0'))
    }
}

fn percent_complete_bps(cumulative: i64, contract: i64) -> i64 {
    if contract <= 0 {
        return 0;
    }
    let value = (i128::from(cumulative) * 10_000i128) / i128::from(contract);
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn mul_bps(paise: i64, bps: i64) -> i64 {
    // Half-up rounding in integer paise.
    let value = (i128::from(paise) * i128::from(bps) + 5_000i128) / 10_000i128;
    i64::try_from(value).unwrap_or(i64::MAX)
}

struct DeductionTotals {
    retention_amount: i64,
    labour_cess_amount: i64,
    advance_recovery: i64,
    other_deduction: i64,
    tds_info: i64,
    total_deductions: i64,
    net_payable: i64,
}

fn deduction_totals(
    total_taxable_paise: i64,
    grand_total_paise: i64,
    retention_bps: i64,
    labour_cess_bps: i64,
    advance_recovery: i64,
    other_deduction: i64,
    tds_info: i64,
) -> DeductionTotals {
    // Domain/verify: retention and labour cess are applied to the taxable work
    // value. Confirm the base with the CA before treating it as a legal rule.
    let retention_amount = mul_bps(total_taxable_paise, retention_bps);
    let labour_cess_amount = mul_bps(total_taxable_paise, labour_cess_bps);
    let total_deductions =
        retention_amount + labour_cess_amount + advance_recovery + other_deduction;
    // TDS is information only in this prompt; it is not netted here.
    let net_payable = grand_total_paise - total_deductions;
    DeductionTotals {
        retention_amount,
        labour_cess_amount,
        advance_recovery,
        other_deduction,
        tds_info,
        total_deductions,
        net_payable,
    }
}

fn deductions_dto(
    totals: &DeductionTotals,
    retention_bps: i64,
    labour_cess_bps: i64,
) -> ConstructionDeductionsDto {
    ConstructionDeductionsDto {
        retention_percent: bps_to_percent_string(retention_bps),
        retention_amount: money_string(totals.retention_amount),
        advance_recovery_amount: money_string(totals.advance_recovery),
        other_deduction_amount: money_string(totals.other_deduction),
        labour_cess_percent: bps_to_percent_string(labour_cess_bps),
        labour_cess_amount: money_string(totals.labour_cess_amount),
        tds_info_amount: money_string(totals.tds_info),
        total_deductions: money_string(totals.total_deductions),
        net_payable: money_string(totals.net_payable),
        net_payable_in_words: amount_in_words_inr(totals.net_payable.max(0)),
    }
}

fn valid_date(value: &str) -> bool {
    chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_ok()
}

// ---------------------------------------------------------------------------
// Projects
// ---------------------------------------------------------------------------

fn project_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ProjectDto> {
    Ok(ProjectDto {
        id: row.get(0)?,
        name: row.get(1)?,
        party_id: row.get(2)?,
        party_name: row.get(3)?,
        site_address: row.get(4)?,
        default_sac: row.get(5)?,
        is_active: row.get::<_, i64>(6)? != 0,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

pub fn list_projects(db: &Database, party_id: Option<String>) -> Result<Vec<ProjectDto>, AppError> {
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let party_filter = opt_trimmed(party_id);
    let mut stmt = conn
        .prepare(
            "SELECT p.id, p.name, p.party_id, pt.name, p.site_address, p.default_sac,
                    p.is_active, p.created_at, p.updated_at
             FROM projects p
             JOIN parties pt ON pt.id = p.party_id
             WHERE p.is_active = 1 AND (?1 IS NULL OR p.party_id = ?1)
             ORDER BY p.name COLLATE NOCASE",
        )
        .map_err(|_| internal("list_projects_prepare"))?;
    let rows = stmt
        .query_map([party_filter], project_row)
        .map_err(|_| internal("list_projects_query"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("list_projects_collect"))
}

pub fn create_project(db: &Database, input: ProjectInput) -> Result<ProjectDto, AppError> {
    let name = input.name.trim().to_owned();
    if name.is_empty() {
        return Err(field_error("name", "Project name is required."));
    }
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let id = uuid::Uuid::now_v7().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO projects (id, name, party_id, site_address, default_sac, is_active,
                               device_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
        params![
            id,
            name,
            input.party_id,
            opt_trimmed(input.site_address),
            opt_trimmed(input.default_sac),
            i64::from(input.is_active.unwrap_or(true)),
            dev_id,
            now,
        ],
    )
    .map_err(|_| field_error("party_id", "Select a valid client party."))?;
    drop(conn);
    get_project(db, id)
}

pub fn update_project(
    db: &Database,
    id: String,
    input: ProjectInput,
) -> Result<ProjectDto, AppError> {
    let name = input.name.trim().to_owned();
    if name.is_empty() {
        return Err(field_error("name", "Project name is required."));
    }
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let now = chrono::Utc::now().to_rfc3339();
    let changed = conn
        .execute(
            "UPDATE projects
             SET name = ?1, party_id = ?2, site_address = ?3, default_sac = ?4,
                 is_active = ?5, updated_at = ?6
             WHERE id = ?7",
            params![
                name,
                input.party_id,
                opt_trimmed(input.site_address),
                opt_trimmed(input.default_sac),
                i64::from(input.is_active.unwrap_or(true)),
                now,
                id,
            ],
        )
        .map_err(|_| field_error("party_id", "Select a valid client party."))?;
    if changed == 0 {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Project not found.".into(),
            fields: None,
        });
    }
    drop(conn);
    get_project(db, id)
}

fn get_project(db: &Database, id: String) -> Result<ProjectDto, AppError> {
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    conn.query_row(
        "SELECT p.id, p.name, p.party_id, pt.name, p.site_address, p.default_sac,
                p.is_active, p.created_at, p.updated_at
         FROM projects p
         JOIN parties pt ON pt.id = p.party_id
         WHERE p.id = ?1",
        [id],
        project_row,
    )
    .optional()
    .map_err(|_| internal("get_project"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Project not found.".into(),
        fields: None,
    })
}

// ---------------------------------------------------------------------------
// Work orders
// ---------------------------------------------------------------------------

fn work_order_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<WorkOrderDto> {
    Ok(WorkOrderDto {
        id: row.get(0)?,
        project_id: row.get(1)?,
        wo_no: row.get(2)?,
        wo_date: row.get(3)?,
        contract_value: money_string(row.get::<_, i64>(4)?),
        approved_variations: money_string(row.get::<_, i64>(5)?),
        notes: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

pub fn list_work_orders(
    db: &Database,
    input: ListWorkOrdersInput,
) -> Result<Vec<WorkOrderDto>, AppError> {
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let project = opt_trimmed(input.project_id);
    let mut stmt = conn
        .prepare(
            "SELECT id, project_id, wo_no, wo_date, contract_value_paise,
                    approved_variations_paise, notes, created_at, updated_at
             FROM work_orders
             WHERE (?1 IS NULL OR project_id = ?1)
             ORDER BY wo_date DESC, wo_no ASC",
        )
        .map_err(|_| internal("list_work_orders_prepare"))?;
    let rows = stmt
        .query_map([project], work_order_row)
        .map_err(|_| internal("list_work_orders_query"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("list_work_orders_collect"))
}

pub fn create_work_order(db: &Database, input: WorkOrderInput) -> Result<WorkOrderDto, AppError> {
    let wo_no = input.wo_no.trim().to_owned();
    if wo_no.is_empty() {
        return Err(field_error("wo_no", "Work order number is required."));
    }
    let wo_date = input.wo_date.trim().to_owned();
    if !valid_date(&wo_date) {
        return Err(field_error("wo_date", "Use YYYY-MM-DD format."));
    }
    let contract = parse_amount(input.contract_value, "contract_value")?;
    let variations = parse_signed_amount(input.approved_variations, "approved_variations")?;
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let id = uuid::Uuid::now_v7().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO work_orders (id, project_id, wo_no, wo_date, contract_value_paise,
                                  approved_variations_paise, notes, device_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
        params![
            id,
            input.project_id,
            wo_no,
            wo_date,
            contract,
            variations,
            opt_trimmed(input.notes),
            dev_id,
            now,
        ],
    )
    .map_err(|_| {
        field_error(
            "wo_no",
            "A work order with this number already exists for the project.",
        )
    })?;
    drop(conn);
    get_work_order(db, id)
}

pub fn update_work_order(
    db: &Database,
    id: String,
    input: WorkOrderInput,
) -> Result<WorkOrderDto, AppError> {
    let wo_no = input.wo_no.trim().to_owned();
    if wo_no.is_empty() {
        return Err(field_error("wo_no", "Work order number is required."));
    }
    let wo_date = input.wo_date.trim().to_owned();
    if !valid_date(&wo_date) {
        return Err(field_error("wo_date", "Use YYYY-MM-DD format."));
    }
    let contract = parse_amount(input.contract_value, "contract_value")?;
    let variations = parse_signed_amount(input.approved_variations, "approved_variations")?;
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let now = chrono::Utc::now().to_rfc3339();
    let changed = conn
        .execute(
            "UPDATE work_orders
             SET project_id = ?1, wo_no = ?2, wo_date = ?3, contract_value_paise = ?4,
                 approved_variations_paise = ?5, notes = ?6, updated_at = ?7
             WHERE id = ?8",
            params![
                input.project_id,
                wo_no,
                wo_date,
                contract,
                variations,
                opt_trimmed(input.notes),
                now,
                id,
            ],
        )
        .map_err(|_| {
            field_error(
                "wo_no",
                "A work order with this number already exists for the project.",
            )
        })?;
    if changed == 0 {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Work order not found.".into(),
            fields: None,
        });
    }
    drop(conn);
    get_work_order(db, id)
}

fn get_work_order(db: &Database, id: String) -> Result<WorkOrderDto, AppError> {
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    conn.query_row(
        "SELECT id, project_id, wo_no, wo_date, contract_value_paise,
                approved_variations_paise, notes, created_at, updated_at
         FROM work_orders WHERE id = ?1",
        [id],
        work_order_row,
    )
    .optional()
    .map_err(|_| internal("get_work_order"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Work order not found.".into(),
        fields: None,
    })
}

// ---------------------------------------------------------------------------
// Running-bill derivation
// ---------------------------------------------------------------------------

fn previous_qty_thousandths(
    conn: &Connection,
    work_order_id: &str,
    boq_item_no: &str,
    exclude_invoice_id: &str,
) -> Result<i64, AppError> {
    if boq_item_no.trim().is_empty() {
        return Ok(0);
    }
    let mut stmt = conn
        .prepare(
            "SELECT d.this_bill_qty_str
             FROM construction_line_details d
             JOIN construction_invoice_details h ON h.invoice_id = d.invoice_id
             JOIN sales_invoices si ON si.id = d.invoice_id
             WHERE h.work_order_id = ?1
               AND h.bill_type = 'running'
               AND si.status = 'issued'
               AND d.boq_item_no = ?2
               AND d.invoice_id != ?3",
        )
        .map_err(|_| internal("previous_qty_prepare"))?;
    let rows = stmt
        .query_map(
            params![work_order_id, boq_item_no, exclude_invoice_id],
            |r| r.get::<_, String>(0),
        )
        .map_err(|_| internal("previous_qty_query"))?;
    let mut total = 0i64;
    for row in rows {
        let raw = row.map_err(|_| internal("previous_qty_row"))?;
        total += parse_qty_thousandths(&raw, "previous_qty")?;
    }
    Ok(total)
}

fn next_ra_no(conn: &Connection, work_order_id: &str) -> Result<u32, AppError> {
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*)
             FROM construction_invoice_details h
             JOIN sales_invoices si ON si.id = h.invoice_id
             WHERE h.work_order_id = ?1
               AND h.bill_type = 'running'
               AND si.status = 'issued'",
            [work_order_id],
            |r| r.get(0),
        )
        .map_err(|_| internal("next_ra_no"))?;
    Ok(u32::try_from(count + 1).unwrap_or(u32::MAX))
}

/// Issued construction invoices are those carrying construction details.
/// The layout fallback protects a construction-layout draft whose details were
/// not saved yet: it must still skip stock.
pub fn is_construction_invoice(conn: &Connection, invoice_id: &str) -> Result<bool, AppError> {
    let exists: i64 = conn
        .query_row(
            "SELECT
                (SELECT COUNT(*) FROM construction_invoice_details WHERE invoice_id = ?1) +
                (SELECT COUNT(*) FROM sales_invoices WHERE id = ?1 AND layout_id = 'LAY-CWI')",
            [invoice_id],
            |r| r.get(0),
        )
        .map_err(|_| internal("is_construction_invoice"))?;
    Ok(exists > 0)
}

fn validate_invoice_draft(conn: &Connection, invoice_id: &str) -> Result<(), AppError> {
    let status: Option<String> = conn
        .query_row(
            "SELECT status FROM sales_invoices WHERE id = ?1",
            [invoice_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| internal("construction_invoice_status"))?;
    match status.as_deref() {
        Some("draft") => Ok(()),
        Some(_) => Err(AppError {
            code: "IMMUTABLE_DOCUMENT".into(),
            message: "Construction details can only be edited on a draft invoice.".into(),
            fields: None,
        }),
        None => Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Sales invoice not found.".into(),
            fields: None,
        }),
    }
}

struct SalesLineRow {
    line_no: u32,
    line_id: String,
    quantity: String,
}

fn load_sales_lines(conn: &Connection, invoice_id: &str) -> Result<Vec<SalesLineRow>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT line_no, id, quantity_str
             FROM sales_invoice_lines WHERE invoice_id = ?1 ORDER BY line_no",
        )
        .map_err(|_| internal("construction_sales_lines_prepare"))?;
    let rows = stmt
        .query_map([invoice_id], |r| {
            Ok(SalesLineRow {
                line_no: u32::try_from(r.get::<_, i64>(0)?).unwrap_or(1),
                line_id: r.get(1)?,
                quantity: r.get(2)?,
            })
        })
        .map_err(|_| internal("construction_sales_lines_query"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("construction_sales_lines_collect"))
}

/// Validate and persist construction details for a draft invoice. Any previous
/// construction rows for the invoice are replaced inside the same transaction.
#[allow(clippy::too_many_arguments)]
pub fn save_construction_tx(
    tx: &Connection,
    invoice_id: &str,
    input: &ConstructionInvoiceInput,
    dev_id: &str,
    now: &str,
) -> Result<(), AppError> {
    validate_invoice_draft(tx, invoice_id)?;

    let project_id = input.project_id.trim();
    let work_order_id = input.work_order_id.trim();
    if project_id.is_empty() {
        return Err(field_error("project_id", "Select a project."));
    }
    if work_order_id.is_empty() {
        return Err(field_error("work_order_id", "Select a work order."));
    }
    let bill_type = input.bill_type.trim();
    if !BILL_TYPES.contains(&bill_type) {
        return Err(field_error("bill_type", "Select a valid bill type."));
    }
    if let Some(role) = opt_trimmed(input.role_preset.clone())
        && !ROLE_PRESETS.contains(&role.as_str())
    {
        return Err(field_error("role_preset", "Select a valid role preset."));
    }

    // Work order must belong to the selected project.
    let wo_project: Option<String> = tx
        .query_row(
            "SELECT project_id FROM work_orders WHERE id = ?1",
            [work_order_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| internal("construction_work_order_lookup"))?;
    match wo_project {
        Some(ref p) if p == project_id => {}
        Some(_) => {
            return Err(field_error(
                "work_order_id",
                "The work order does not belong to the selected project.",
            ));
        }
        None => return Err(field_error("work_order_id", "Select a valid work order.")),
    }
    let project_exists: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM projects WHERE id = ?1",
            [project_id],
            |r| r.get(0),
        )
        .map_err(|_| internal("construction_project_lookup"))?;
    if project_exists == 0 {
        return Err(field_error("project_id", "Select a valid project."));
    }

    let from = opt_trimmed(input.bill_period_from.clone());
    let to = opt_trimmed(input.bill_period_to.clone());
    for (field, value) in [("bill_period_from", &from), ("bill_period_to", &to)] {
        if let Some(date) = value
            && !valid_date(date)
        {
            return Err(field_error(field, "Use YYYY-MM-DD format."));
        }
    }
    if let (Some(start), Some(end)) = (from.as_deref(), to.as_deref())
        && end < start
    {
        return Err(field_error(
            "bill_period_to",
            "Bill period end cannot be earlier than the start.",
        ));
    }

    let retention_bps = parse_percent_bps(input.retention_percent.clone(), "retention_percent")?;
    let labour_cess_bps =
        parse_percent_bps(input.labour_cess_percent.clone(), "labour_cess_percent")?;
    let advance = parse_amount(
        input.advance_recovery_amount.clone(),
        "advance_recovery_amount",
    )?;
    let other = parse_amount(
        input.other_deduction_amount.clone(),
        "other_deduction_amount",
    )?;
    let tds = parse_amount(input.tds_info_amount.clone(), "tds_info_amount")?;

    // Replace prior draft rows (triggers allow this only while status = draft).
    tx.execute(
        "DELETE FROM construction_line_details WHERE invoice_id = ?1",
        [invoice_id],
    )
    .map_err(|_| internal("construction_delete_lines"))?;
    tx.execute(
        "DELETE FROM construction_invoice_groups WHERE invoice_id = ?1",
        [invoice_id],
    )
    .map_err(|_| internal("construction_delete_groups"))?;
    tx.execute(
        "DELETE FROM construction_invoice_details WHERE invoice_id = ?1",
        [invoice_id],
    )
    .map_err(|_| internal("construction_delete_header"))?;

    tx.execute(
        "INSERT INTO construction_invoice_details (
            invoice_id, project_id, work_order_id, bill_type, ra_no,
            bill_period_from, bill_period_to, role_preset,
            retention_percent_bps, advance_recovery_paise, other_deduction_paise,
            other_deduction_label, labour_cess_percent_bps, tds_info_paise,
            device_id, created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)",
        params![
            invoice_id,
            project_id,
            work_order_id,
            bill_type,
            from,
            to,
            opt_trimmed(input.role_preset.clone()),
            retention_bps,
            advance,
            other,
            opt_trimmed(input.other_deduction_label.clone()),
            labour_cess_bps,
            tds,
            dev_id,
            now,
        ],
    )
    .map_err(|_| internal("construction_insert_header"))?;

    // Groups: keep client-provided ids so line references stay stable.
    let mut group_ids = std::collections::BTreeSet::new();
    let mut ordered_groups: Vec<&ConstructionGroupInput> = input.groups.iter().collect();
    ordered_groups.sort_by_key(|g| g.sort_order);
    for (index, group) in ordered_groups.iter().enumerate() {
        let kind = group.group_kind.trim();
        if !GROUP_KINDS.contains(&kind) {
            return Err(field_error("groups", "Select a valid line group."));
        }
        let label = group.label.trim();
        if label.is_empty() {
            return Err(field_error("groups", "Every group needs a label."));
        }
        let id = opt_trimmed(group.id.clone()).unwrap_or_else(|| uuid::Uuid::now_v7().to_string());
        if !group_ids.insert(id.clone()) {
            return Err(field_error("groups", "Group identifiers must be unique."));
        }
        let default_rate = match opt_trimmed(group.default_rate.clone()) {
            None => None,
            Some(value) => Some(
                parse_money(&value)
                    .map_err(|_| field_error("groups", "Enter a valid group rate."))?,
            ),
        };
        tx.execute(
            "INSERT INTO construction_invoice_groups (
                id, invoice_id, group_kind, label, default_sac, default_rate_paise,
                sort_order, device_id, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9)",
            params![
                id,
                invoice_id,
                kind,
                label,
                opt_trimmed(group.default_sac.clone()),
                default_rate,
                i64::try_from(index).unwrap_or(0),
                dev_id,
                now,
            ],
        )
        .map_err(|_| internal("construction_insert_group"))?;
    }

    let sales_lines = load_sales_lines(tx, invoice_id)?;
    let mut details_by_line: BTreeMap<u32, &ConstructionLineInput> = BTreeMap::new();
    for line in &input.lines {
        if line.line_no == 0 {
            return Err(field_error("lines", "Line numbers must start at 1."));
        }
        details_by_line.insert(line.line_no, line);
    }

    for (index, sales_line) in sales_lines.iter().enumerate() {
        let detail = details_by_line.get(&sales_line.line_no);
        let group_id = detail.and_then(|d| opt_trimmed(d.group_id.clone()));
        if let Some(ref group) = group_id
            && !group_ids.contains(group)
        {
            return Err(field_error(
                "lines",
                "A line refers to a group that is not on this bill.",
            ));
        }
        let boq = detail
            .and_then(|d| opt_trimmed(d.boq_item_no.clone()))
            .unwrap_or_default();
        let contract = match detail.and_then(|d| opt_trimmed(d.contract_qty.clone())) {
            None => None,
            Some(value) => Some(parse_qty_thousandths(&value, "contract_qty")?),
        };
        let this_bill = match detail.and_then(|d| opt_trimmed(d.this_bill_qty.clone())) {
            Some(value) => parse_qty_thousandths(&value, "this_bill_qty")?,
            None => parse_qty_thousandths(&sales_line.quantity, "this_bill_qty")?,
        };
        let previous = previous_qty_thousandths(tx, work_order_id, &boq, invoice_id)?;
        let cumulative = previous + this_bill;
        let is_variation = detail.map(|d| d.is_variation).unwrap_or(false);
        if bill_type == "running"
            && !is_variation
            && let Some(limit) = contract
            && cumulative > limit
        {
            return Err(field_error(
                "lines",
                &format!(
                    "Cumulative quantity {} exceeds the contract quantity {} on line {}.",
                    format_qty(cumulative),
                    format_qty(limit),
                    sales_line.line_no
                ),
            ));
        }
        let percent = contract
            .map(|limit| percent_complete_bps(cumulative, limit))
            .unwrap_or(0);
        tx.execute(
            "INSERT INTO construction_line_details (
                line_id, invoice_id, group_id, row_type, boq_item_no,
                contract_qty_str, previous_qty_str, this_bill_qty_str,
                cumulative_qty_str, percent_complete_bps, is_variation,
                sort_order, device_id, created_at, updated_at
            ) VALUES (?1, ?2, ?3, 'item', ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
            params![
                sales_line.line_id,
                invoice_id,
                group_id,
                if boq.is_empty() { None } else { Some(boq) },
                contract.map(format_qty),
                format_qty(previous),
                format_qty(this_bill),
                format_qty(cumulative),
                percent,
                i64::from(is_variation),
                i64::try_from(index).unwrap_or(0),
                dev_id,
                now,
            ],
        )
        .map_err(|_| internal("construction_insert_line"))?;
    }

    Ok(())
}

pub fn save_construction_details(
    db: &Database,
    invoice_id: String,
    input: ConstructionInvoiceInput,
) -> Result<ConstructionInvoiceDto, AppError> {
    let mut conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| internal("construction_save_tx"))?;
    let now = chrono::Utc::now().to_rfc3339();
    save_construction_tx(&tx, &invoice_id, &input, &dev_id, &now)?;
    tx.commit()
        .map_err(|_| internal("construction_save_commit"))?;
    drop(conn);
    get_construction_details_required(db, invoice_id)
}

fn get_construction_details_required(
    db: &Database,
    invoice_id: String,
) -> Result<ConstructionInvoiceDto, AppError> {
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    load_construction_for_invoice(&conn, &invoice_id)?.ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Construction details not found.".into(),
        fields: None,
    })
}

pub fn get_construction_details(
    db: &Database,
    invoice_id: String,
) -> Result<Option<ConstructionInvoiceDto>, AppError> {
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    load_construction_for_invoice(&conn, &invoice_id)
}

/// Recompute previous/cumulative quantities and assign the RA number at issue
/// time. Returns `true` when the invoice is a construction document.
pub fn prepare_issue_tx(tx: &Connection, invoice_id: &str) -> Result<bool, AppError> {
    let header: Option<(String, String)> = tx
        .query_row(
            "SELECT work_order_id, bill_type FROM construction_invoice_details WHERE invoice_id = ?1",
            [invoice_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| internal("construction_issue_header"))?;
    let Some((work_order_id, bill_type)) = header else {
        return is_construction_invoice(tx, invoice_id);
    };

    let mut stmt = tx
        .prepare(
            "SELECT d.line_id, d.boq_item_no, d.contract_qty_str, d.is_variation,
                    l.quantity_str
             FROM construction_line_details d
             JOIN sales_invoice_lines l ON l.id = d.line_id
             WHERE d.invoice_id = ?1
             ORDER BY l.line_no",
        )
        .map_err(|_| internal("construction_issue_lines_prepare"))?;
    let rows = stmt
        .query_map([invoice_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, i64>(3)? != 0,
                r.get::<_, String>(4)?,
            ))
        })
        .map_err(|_| internal("construction_issue_lines_query"))?;
    let mut lines = Vec::new();
    for row in rows {
        lines.push(row.map_err(|_| internal("construction_issue_lines_row"))?);
    }
    drop(stmt);

    for (line_id, boq, contract_raw, is_variation, quantity) in lines {
        let boq = boq.unwrap_or_default();
        let contract = match contract_raw {
            None => None,
            Some(value) => Some(parse_qty_thousandths(&value, "contract_qty")?),
        };
        let previous = previous_qty_thousandths(tx, &work_order_id, &boq, invoice_id)?;
        let this_bill = parse_qty_thousandths(&quantity, "this_bill_qty")?;
        let cumulative = previous + this_bill;
        if bill_type == "running"
            && !is_variation
            && let Some(limit) = contract
            && cumulative > limit
        {
            return Err(field_error(
                "lines",
                "Cumulative quantity exceeds the contract quantity. Flag the line as a variation or correct the billed quantity.",
            ));
        }
        let percent = contract
            .map(|limit| percent_complete_bps(cumulative, limit))
            .unwrap_or(0);
        tx.execute(
            "UPDATE construction_line_details
             SET previous_qty_str = ?1, this_bill_qty_str = ?2,
                 cumulative_qty_str = ?3, percent_complete_bps = ?4
             WHERE line_id = ?5",
            params![
                format_qty(previous),
                format_qty(this_bill),
                format_qty(cumulative),
                percent,
                line_id,
            ],
        )
        .map_err(|_| internal("construction_issue_line_update"))?;
    }

    if bill_type == "running" {
        let ra_no = next_ra_no(tx, &work_order_id)?;
        tx.execute(
            "UPDATE construction_invoice_details SET ra_no = ?1 WHERE invoice_id = ?2",
            params![i64::from(ra_no), invoice_id],
        )
        .map_err(|_| internal("construction_issue_ra_update"))?;
    }

    Ok(true)
}

/// Remove construction rows from a draft (used before a full draft rewrite).
pub fn delete_construction_tx(tx: &Connection, invoice_id: &str) -> Result<(), AppError> {
    tx.execute(
        "DELETE FROM construction_line_details WHERE invoice_id = ?1",
        [invoice_id],
    )
    .map_err(|_| internal("construction_clear_lines"))?;
    tx.execute(
        "DELETE FROM construction_invoice_groups WHERE invoice_id = ?1",
        [invoice_id],
    )
    .map_err(|_| internal("construction_clear_groups"))?;
    tx.execute(
        "DELETE FROM construction_invoice_details WHERE invoice_id = ?1",
        [invoice_id],
    )
    .map_err(|_| internal("construction_clear_header"))?;
    Ok(())
}

#[allow(clippy::type_complexity)]
pub(crate) fn load_construction_for_invoice(
    conn: &Connection,
    invoice_id: &str,
) -> Result<Option<ConstructionInvoiceDto>, AppError> {
    let header: Option<(
        String,
        String,
        String,
        String,
        String,
        Option<i64>,
        Option<String>,
        Option<String>,
        Option<String>,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    )> = conn
        .query_row(
            "SELECT h.project_id, p.name, h.work_order_id, w.wo_no, h.bill_type, h.ra_no,
                    h.bill_period_from, h.bill_period_to, h.role_preset,
                    h.retention_percent_bps, h.advance_recovery_paise,
                    h.other_deduction_paise, h.labour_cess_percent_bps, h.tds_info_paise,
                    w.contract_value_paise, w.approved_variations_paise,
                    si.total_taxable_paise
             FROM construction_invoice_details h
             JOIN projects p ON p.id = h.project_id
             JOIN work_orders w ON w.id = h.work_order_id
             JOIN sales_invoices si ON si.id = h.invoice_id
             WHERE h.invoice_id = ?1",
            [invoice_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    r.get(11)?,
                    r.get(12)?,
                    r.get(13)?,
                    r.get(14)?,
                    r.get(15)?,
                    r.get(16)?,
                ))
            },
        )
        .optional()
        .map_err(|_| internal("construction_get_header"))?;

    let Some((
        project_id,
        project_name,
        work_order_id,
        work_order_no,
        bill_type,
        ra_no,
        bill_period_from,
        bill_period_to,
        role_preset,
        retention_bps,
        advance,
        other,
        labour_cess_bps,
        tds,
        contract_value,
        approved_variations,
        total_taxable,
    )) = header
    else {
        return Ok(None);
    };

    let grand_total: i64 = conn
        .query_row(
            "SELECT grand_total_paise FROM sales_invoices WHERE id = ?1",
            [invoice_id],
            |r| r.get(0),
        )
        .map_err(|_| internal("construction_get_grand_total"))?;

    // Domain/verify: billed-to-date excludes advance bills and counts issued
    // running/final/material/variation bills on the work order.
    let billed_to_date: i64 = conn
        .query_row(
            "SELECT COALESCE(SUM(si.grand_total_paise), 0)
             FROM construction_invoice_details h
             JOIN sales_invoices si ON si.id = h.invoice_id
             WHERE h.work_order_id = ?1
               AND h.bill_type != 'advance'
               AND si.status = 'issued'",
            [&work_order_id],
            |r| r.get(0),
        )
        .map_err(|_| internal("construction_get_billed_to_date"))?;
    let balance_to_bill = contract_value + approved_variations - billed_to_date;

    let mut group_stmt = conn
        .prepare(
            "SELECT id, group_kind, label, default_sac, default_rate_paise, sort_order
             FROM construction_invoice_groups WHERE invoice_id = ?1 ORDER BY sort_order, id",
        )
        .map_err(|_| internal("construction_get_groups_prepare"))?;
    let groups: Vec<ConstructionGroupDto> = group_stmt
        .query_map([invoice_id], |r| {
            Ok(ConstructionGroupDto {
                id: r.get(0)?,
                group_kind: r.get(1)?,
                label: r.get(2)?,
                default_sac: r.get(3)?,
                default_rate: r.get::<_, Option<i64>>(4)?.map(money_string),
                sort_order: u32::try_from(r.get::<_, i64>(5)?).unwrap_or(0),
            })
        })
        .map_err(|_| internal("construction_get_groups_query"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("construction_get_groups_collect"))?;
    drop(group_stmt);

    let mut line_stmt = conn
        .prepare(
            "SELECT d.line_id, l.line_no, d.group_id, d.row_type, d.boq_item_no,
                    d.contract_qty_str, d.previous_qty_str, d.this_bill_qty_str,
                    d.cumulative_qty_str, d.percent_complete_bps, d.is_variation,
                    l.item_name_snapshot, l.unit_code_snapshot
             FROM construction_line_details d
             JOIN sales_invoice_lines l ON l.id = d.line_id
             WHERE d.invoice_id = ?1
             ORDER BY l.line_no",
        )
        .map_err(|_| internal("construction_get_lines_prepare"))?;
    let lines: Vec<ConstructionLineDto> = line_stmt
        .query_map([invoice_id], |r| {
            let percent_bps = r.get::<_, i64>(9)?;
            Ok(ConstructionLineDto {
                line_id: r.get(0)?,
                line_no: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(1),
                group_id: r.get(2)?,
                row_type: r.get(3)?,
                boq_item_no: r.get(4)?,
                contract_qty: r.get(5)?,
                previous_qty: r.get(6)?,
                this_bill_qty: r.get(7)?,
                cumulative_qty: r.get(8)?,
                percent_complete: bps_to_percent_string(percent_bps),
                percent_complete_bps: u32::try_from(percent_bps).unwrap_or(0),
                is_variation: r.get::<_, i64>(10)? != 0,
                item_name: r.get(11)?,
                unit_code: r.get(12)?,
            })
        })
        .map_err(|_| internal("construction_get_lines_query"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("construction_get_lines_collect"))?;
    drop(line_stmt);

    let totals = deduction_totals(
        total_taxable,
        grand_total,
        retention_bps,
        labour_cess_bps,
        advance,
        other,
        tds,
    );

    Ok(Some(ConstructionInvoiceDto {
        invoice_id: invoice_id.to_owned(),
        project_id,
        project_name,
        work_order_id,
        work_order_no,
        bill_type,
        ra_no: ra_no.and_then(|v| u32::try_from(v).ok()),
        bill_period_from,
        bill_period_to,
        role_preset,
        contract_value: money_string(contract_value),
        approved_variations: money_string(approved_variations),
        billed_to_date: money_string(billed_to_date),
        balance_to_bill: money_string(balance_to_bill),
        groups,
        lines,
        deductions: deductions_dto(&totals, retention_bps, labour_cess_bps),
    }))
}

// ---------------------------------------------------------------------------
// Deduction preview and running-bill context
// ---------------------------------------------------------------------------

pub fn calc_construction_deductions(
    input: ConstructionDeductionsInput,
) -> Result<ConstructionDeductionsDto, AppError> {
    let total_taxable = parse_amount(input.total_taxable, "total_taxable")?;
    let grand_total = parse_amount(input.grand_total, "grand_total")?;
    let retention_bps = parse_percent_bps(input.retention_percent, "retention_percent")?;
    let labour_cess_bps = parse_percent_bps(input.labour_cess_percent, "labour_cess_percent")?;
    let advance = parse_amount(input.advance_recovery_amount, "advance_recovery_amount")?;
    let other = parse_amount(input.other_deduction_amount, "other_deduction_amount")?;
    let tds = parse_amount(input.tds_info_amount, "tds_info_amount")?;
    let totals = deduction_totals(
        total_taxable,
        grand_total,
        retention_bps,
        labour_cess_bps,
        advance,
        other,
        tds,
    );
    Ok(deductions_dto(&totals, retention_bps, labour_cess_bps))
}

pub fn get_construction_context(
    db: &Database,
    work_order_id: String,
    exclude_invoice_id: Option<String>,
) -> Result<ConstructionContextDto, AppError> {
    let conn = db.0.lock().map_err(|_| internal("database_lock"))?;
    let wo: Option<(i64, i64)> = conn
        .query_row(
            "SELECT contract_value_paise, approved_variations_paise
             FROM work_orders WHERE id = ?1",
            [&work_order_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| internal("construction_context_wo"))?;
    let Some((contract_value, approved_variations)) = wo else {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Work order not found.".into(),
            fields: None,
        });
    };

    let mut bill_stmt = conn
        .prepare(
            "SELECT si.id, COALESCE(si.doc_number, si.id), si.doc_date, h.bill_type,
                    h.ra_no, si.grand_total_paise
             FROM construction_invoice_details h
             JOIN sales_invoices si ON si.id = h.invoice_id
             WHERE h.work_order_id = ?1 AND si.status = 'issued'
             ORDER BY si.doc_date, si.created_at",
        )
        .map_err(|_| internal("construction_context_bills_prepare"))?;
    let bills: Vec<RunningBillDto> = bill_stmt
        .query_map([&work_order_id], |r| {
            Ok(RunningBillDto {
                invoice_id: r.get(0)?,
                doc_number: r.get(1)?,
                doc_date: r.get(2)?,
                bill_type: r.get(3)?,
                ra_no: r
                    .get::<_, Option<i64>>(4)?
                    .and_then(|v| u32::try_from(v).ok()),
                grand_total: money_string(r.get(5)?),
            })
        })
        .map_err(|_| internal("construction_context_bills_query"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| internal("construction_context_bills_collect"))?;
    drop(bill_stmt);

    // Domain/verify: "billed to date" counts issued running, final, material
    // supply and variation bills. Advance receipts are excluded because they
    // are not work done.
    let billed_to_date = bills
        .iter()
        .filter(|bill| bill.bill_type != "advance")
        .filter_map(|bill| parse_money(&bill.grand_total).ok())
        .sum::<i64>();
    let balance_to_bill = contract_value + approved_variations - billed_to_date;

    let exclude = opt_trimmed(exclude_invoice_id).unwrap_or_default();
    let mut prev_stmt = conn
        .prepare(
            "SELECT d.boq_item_no, d.this_bill_qty_str
             FROM construction_line_details d
             JOIN construction_invoice_details h ON h.invoice_id = d.invoice_id
             JOIN sales_invoices si ON si.id = d.invoice_id
             WHERE h.work_order_id = ?1
               AND h.bill_type = 'running'
               AND si.status = 'issued'
               AND d.boq_item_no IS NOT NULL
               AND d.invoice_id != ?2",
        )
        .map_err(|_| internal("construction_context_prev_prepare"))?;
    let rows = prev_stmt
        .query_map(params![work_order_id, exclude], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .map_err(|_| internal("construction_context_prev_query"))?;
    let mut by_boq: BTreeMap<String, i64> = BTreeMap::new();
    for row in rows {
        let (boq, qty) = row.map_err(|_| internal("construction_context_prev_row"))?;
        let parsed = parse_qty_thousandths(&qty, "previous_qty")?;
        *by_boq.entry(boq).or_insert(0) += parsed;
    }
    drop(prev_stmt);
    let previous_by_boq = by_boq
        .into_iter()
        .map(|(boq_item_no, previous)| BoqPreviousQtyDto {
            boq_item_no,
            previous_qty: format_qty(previous),
        })
        .collect();

    let next_ra = next_ra_no(&conn, &work_order_id)?;
    Ok(ConstructionContextDto {
        work_order_id,
        contract_value: money_string(contract_value),
        approved_variations: money_string(approved_variations),
        billed_to_date: money_string(billed_to_date),
        balance_to_bill: money_string(balance_to_bill),
        next_ra_no: next_ra,
        issued_bills: bills,
        previous_by_boq,
    })
}
