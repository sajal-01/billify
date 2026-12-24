// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Catalog management: items/services, HSN/SAC master, UQC units, tax rates,
//! CSV import/export, and audit logging.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};
use billing_core::{money_string, parse_money};
use rusqlite::{Connection, OptionalExtension, params, types::Value};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{BTreeMap, HashSet};

pub(crate) const MAX_CSV_BYTES: usize = super::tabular_import::MAX_IMPORT_BYTES;

#[derive(Debug, Clone, Serialize, Type)]
pub struct UnitDto {
    pub code: String,
    pub description: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CreateUnitInput {
    pub code: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct TaxRateDto {
    pub id: String,
    pub rate_bps: u32,
    pub cess_bps: u32,
    pub description: String,
    pub effective_from: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct HsnSacDto {
    pub id: String,
    pub code: String,
    pub description: String,
    pub item_type: String,
    pub default_rate_id: Option<String>,
    pub default_rate_bps: Option<u32>,
    pub default_cess_bps: Option<u32>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CreateHsnSacInput {
    pub code: String,
    pub description: String,
    pub item_type: String,
    pub default_rate_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ItemUnitDto {
    pub unit_code: String,
    pub unit_description: String,
    /// Base units contained in one alternate unit, × 1000 (1 CTN = 24 PCS → 24000).
    pub conversion_ratio_thousandths: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ItemBarcodeDto {
    pub id: String,
    pub barcode: String,
    pub label: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ItemUnitInput {
    pub unit_code: String,
    pub conversion_ratio_thousandths: u32,
}

/// One attribute of a variant child, e.g. Size = M or Colour = Blue.
#[derive(Debug, Clone, Serialize, Type)]
pub struct ItemVariantAttributeDto {
    pub attribute_name: String,
    pub attribute_value: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ItemVariantAttributeInput {
    pub attribute_name: String,
    pub attribute_value: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ItemDto {
    pub id: String,
    pub name: String,
    pub sku: Option<String>,
    pub hsn_sac_id: Option<String>,
    pub hsn_sac_code: Option<String>,
    pub unit_code: String,
    pub unit_description: String,
    pub tax_rate_id: Option<String>,
    pub tax_rate_bps: Option<u32>,
    pub cess_bps: Option<u32>,
    pub tax_rate_description: Option<String>,
    pub sale_price: String,
    pub purchase_price: String,
    pub is_service: bool,
    pub track_stock: bool,
    pub reorder_level: u32,
    pub tax_inclusive: bool,
    pub category: Option<String>,
    pub brand: Option<String>,
    pub mrp: String,
    pub mrp_inclusive: bool,
    pub alternate_units: Vec<ItemUnitDto>,
    pub barcodes: Vec<ItemBarcodeDto>,
    /// Batch / serial / expiry tracking flags. Only meaningful for stock-tracked goods.
    pub track_batch: bool,
    pub track_serial: bool,
    pub has_expiry: bool,
    /// Parent item when this row is a variant child; None for an ordinary item.
    pub parent_item_id: Option<String>,
    pub parent_item_name: Option<String>,
    /// Size / colour / custom axes of a variant child.
    pub variant_attributes: Vec<ItemVariantAttributeDto>,
    /// True when other items point at this row as their parent.
    pub is_variant_parent: bool,
    pub variant_count: u32,
    pub is_active: bool,
    pub deleted_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ItemInput {
    pub name: String,
    pub sku: Option<String>,
    pub hsn_sac_id: Option<String>,
    pub unit_code: String,
    pub tax_rate_id: Option<String>,
    pub sale_price: String,
    pub purchase_price: String,
    pub is_service: bool,
    pub track_stock: bool,
    pub reorder_level: u32,
    pub tax_inclusive: bool,
    pub category: Option<String>,
    pub brand: Option<String>,
    pub mrp: Option<String>,
    pub mrp_inclusive: Option<bool>,
    pub alternate_units: Option<Vec<ItemUnitInput>>,
    pub barcodes: Option<Vec<String>>,
    /// Set to make this row a variant of an existing parent item.
    #[serde(default)]
    pub parent_item_id: Option<String>,
    #[serde(default)]
    pub variant_attributes: Option<Vec<ItemVariantAttributeInput>>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListItemsInput {
    pub search: Option<String>,
    /// `"all"` | `"goods"` | `"services"`
    pub item_type: Option<String>,
    /// `"active"` | `"inactive"` | `"all"`
    pub active_filter: Option<String>,
    pub low_stock_only: Option<bool>,
    /// `"name"` | `"sku"` | `"sale_price"` | `"purchase_price"` | `"category"` | `"brand"` | `"created_at"`
    pub sort_by: Option<String>,
    /// `"asc"` | `"desc"`
    pub sort_dir: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct BulkUpdateItemsInput {
    pub item_ids: Vec<String>,
    pub sale_price: Option<String>,
    pub purchase_price: Option<String>,
    pub tax_rate_id: Option<String>,
    /// Empty string clears the category.
    pub category: Option<String>,
    /// Empty string clears the brand.
    pub brand: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BulkUpdateItemsResult {
    pub updated_count: u32,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetHsnRateInput {
    pub hsn_sac_id: String,
    pub tax_rate_id: String,
    /// `YYYY-MM-DD` date from which the rate applies.
    pub effective_from: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct HsnRateHistoryDto {
    pub id: String,
    pub tax_rate_id: String,
    pub rate_bps: u32,
    pub cess_bps: u32,
    pub effective_from: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ListItemsResult {
    pub items: Vec<ItemDto>,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ItemCsvPreviewRow {
    pub row_number: u32,
    pub name: String,
    pub sku: Option<String>,
    pub unit_code: String,
    pub valid: bool,
    pub warnings: Vec<String>,
    pub errors: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ItemCsvPreviewResult {
    pub total_rows: u32,
    pub valid_rows: u32,
    pub error_rows: u32,
    pub rows: Vec<ItemCsvPreviewRow>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ItemCsvCommitResult {
    pub imported_count: u32,
}

fn opt_trimmed(v: Option<String>) -> Option<String> {
    v.and_then(|s| {
        let t = s.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_owned())
        }
    })
}

fn validation_error(fields: BTreeMap<String, String>, message: &str) -> AppError {
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: message.into(),
        fields: Some(fields),
    }
}

fn device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub fn list_units(db: &Database, active_only: bool) -> Result<Vec<UnitDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let sql = if active_only {
        "SELECT code, description, is_active FROM units WHERE is_active = 1 ORDER BY code"
    } else {
        "SELECT code, description, is_active FROM units ORDER BY code"
    };
    let mut stmt = conn
        .prepare(sql)
        .map_err(|_| AppError::internal("list_units"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok(UnitDto {
                code: r.get(0)?,
                description: r.get(1)?,
                is_active: r.get::<_, i64>(2)? != 0,
            })
        })
        .map_err(|_| AppError::internal("list_units"))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|_| AppError::internal("list_units"))?);
    }
    Ok(out)
}

pub fn create_unit(db: &Database, input: CreateUnitInput) -> Result<UnitDto, AppError> {
    let mut fields = BTreeMap::new();
    let code = input.code.trim().to_uppercase();
    if code.len() < 2
        || code.len() > 8
        || !code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        fields.insert(
            "code".into(),
            "Unit code must be 2–8 uppercase alphanumeric characters.".into(),
        );
    }
    let description = input.description.trim().to_owned();
    if description.is_empty() {
        fields.insert("description".into(), "Unit description is required.".into());
    }
    if !fields.is_empty() {
        return Err(validation_error(fields, "Invalid unit input."));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("create_unit_tx"))?;

    let exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM units WHERE code = ?1)",
            [&code],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("create_unit_check"))?;
    if exists {
        let mut f = BTreeMap::new();
        f.insert("code".into(), "Unit code already exists.".into());
        return Err(validation_error(f, "Unit code already exists."));
    }

    tx.execute(
        "INSERT INTO units (code, description, is_active) VALUES (?1, ?2, 1)",
        params![code, description],
    )
    .map_err(|_| AppError::internal("create_unit_insert"))?;
    record_audit(
        &tx,
        "units",
        &code,
        "create",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "code": code, "description": description }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("create_unit_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("create_unit_commit"))?;

    Ok(UnitDto {
        code,
        description,
        is_active: true,
    })
}

pub fn toggle_unit_active(
    db: &Database,
    code: String,
    is_active: bool,
) -> Result<UnitDto, AppError> {
    let code = code.trim().to_uppercase();
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("toggle_unit_tx"))?;
    let changed = tx
        .execute(
            "UPDATE units SET is_active = ?1 WHERE code = ?2",
            params![i64::from(is_active), code],
        )
        .map_err(|_| AppError::internal("toggle_unit_update"))?;
    if changed == 0 {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Unit not found.".into(),
            fields: None,
        });
    }
    record_audit(
        &tx,
        "units",
        &code,
        if is_active { "restore" } else { "delete" },
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "is_active": is_active }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("toggle_unit_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("toggle_unit_commit"))?;

    let desc: String = conn
        .query_row(
            "SELECT description FROM units WHERE code = ?1",
            [&code],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("toggle_unit_fetch"))?;
    Ok(UnitDto {
        code,
        description: desc,
        is_active,
    })
}

pub fn list_tax_rates(db: &Database) -> Result<Vec<TaxRateDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut stmt = conn
        .prepare(
            "SELECT id, rate_bps, cess_bps, description, effective_from
             FROM tax_rates WHERE is_active = 1 ORDER BY rate_bps ASC, cess_bps ASC",
        )
        .map_err(|_| AppError::internal("list_tax_rates"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok(TaxRateDto {
                id: r.get(0)?,
                rate_bps: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                cess_bps: u32::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
                description: r.get(3)?,
                effective_from: r.get(4)?,
            })
        })
        .map_err(|_| AppError::internal("list_tax_rates"))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|_| AppError::internal("list_tax_rates"))?);
    }
    Ok(out)
}

pub fn search_hsn_sac(
    db: &Database,
    search: Option<String>,
    item_type: Option<String>,
) -> Result<Vec<HsnSacDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut where_clauses = vec!["h.is_active = 1"];
    let mut sql_params: Vec<Value> = Vec::new();
    let min_digits = hsn_min_digits(&conn)?;
    where_clauses.push("length(h.code) >= ?");
    sql_params.push(Value::Integer(min_digits));

    if let Some(t) = item_type.as_deref()
        && matches!(t, "goods" | "services")
    {
        where_clauses.push("h.type = ?");
        sql_params.push(Value::Text(t.to_owned()));
    }

    if let Some(q) = search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let pattern = format!("%{}%", escape_like(q));
        where_clauses.push("(h.code LIKE ? ESCAPE '\\' OR h.description LIKE ? ESCAPE '\\')");
        sql_params.push(Value::Text(pattern.clone()));
        sql_params.push(Value::Text(pattern));
    }

    let sql = format!(
        "SELECT h.id, h.code, h.description, h.type, h.default_rate_id,
                t.rate_bps, t.cess_bps, h.is_active
         FROM hsn_sac_master h
         LEFT JOIN tax_rates t ON t.id = h.default_rate_id
         WHERE {}
         ORDER BY h.code ASC
         LIMIT 100",
        where_clauses.join(" AND ")
    );
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|_| AppError::internal("search_hsn_sac"))?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(sql_params.iter()), |r| {
            let rate_bps: Option<i64> = r.get(5)?;
            let cess_bps: Option<i64> = r.get(6)?;
            Ok(HsnSacDto {
                id: r.get(0)?,
                code: r.get(1)?,
                description: r.get(2)?,
                item_type: r.get(3)?,
                default_rate_id: r.get(4)?,
                default_rate_bps: rate_bps.and_then(|v| u32::try_from(v).ok()),
                default_cess_bps: cess_bps.and_then(|v| u32::try_from(v).ok()),
                is_active: r.get::<_, i64>(7)? != 0,
            })
        })
        .map_err(|_| AppError::internal("search_hsn_sac"))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|_| AppError::internal("search_hsn_sac"))?);
    }
    Ok(out)
}

pub fn create_hsn_sac(db: &Database, input: CreateHsnSacInput) -> Result<HsnSacDto, AppError> {
    let mut fields = BTreeMap::new();
    let code = input.code.trim().to_owned();
    let min_digits = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        hsn_min_digits(&conn)?
    };
    if !(min_digits as usize..=8).contains(&code.len()) || !code.bytes().all(|b| b.is_ascii_digit())
    {
        fields.insert(
            "code".into(),
            format!("HSN/SAC code must be {min_digits} to 8 digits."),
        );
    }
    let description = input.description.trim().to_owned();
    if description.is_empty() {
        fields.insert("description".into(), "Description is required.".into());
    }
    let item_type = input.item_type.trim().to_owned();
    if !matches!(item_type.as_str(), "goods" | "services") {
        fields.insert("item_type".into(), "Type must be goods or services.".into());
    }
    if !fields.is_empty() {
        return Err(validation_error(fields, "Invalid HSN/SAC input."));
    }

    let default_rate_id = opt_trimmed(input.default_rate_id);

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("create_hsn_tx"))?;

    let dup: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM hsn_sac_master WHERE code = ?1)",
            [&code],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("create_hsn_check"))?;
    if dup {
        let mut f = BTreeMap::new();
        f.insert("code".into(), "This HSN/SAC code already exists.".into());
        return Err(AppError {
            code: "DUPLICATE_HSN".into(),
            message: "This HSN/SAC code already exists.".into(),
            fields: Some(f),
        });
    }

    if let Some(ref rate_id) = default_rate_id {
        let rate_exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM tax_rates WHERE id = ?1 AND is_active = 1)",
                [rate_id],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("create_hsn_rate_check"))?;
        if !rate_exists {
            let mut f = BTreeMap::new();
            f.insert(
                "default_rate_id".into(),
                "Selected tax rate does not exist.".into(),
            );
            return Err(validation_error(f, "Invalid tax rate."));
        }
    }

    let id = uuid::Uuid::now_v7().to_string();
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "INSERT INTO hsn_sac_master (id, code, description, type, default_rate_id, is_active, device_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7, ?7)",
        params![id, code, description, item_type, default_rate_id, dev_id, now],
    )
    .map_err(|_| AppError::internal("create_hsn_insert"))?;
    record_audit(
        &tx,
        "hsn_sac_master",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "id": id, "code": code, "type": item_type }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("create_hsn_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("create_hsn_commit"))?;

    let (default_rate_bps, default_cess_bps): (Option<u32>, Option<u32>) =
        if let Some(ref rid) = default_rate_id {
            conn.query_row(
                "SELECT rate_bps, cess_bps FROM tax_rates WHERE id = ?1",
                [rid],
                |r| {
                    Ok((
                        u32::try_from(r.get::<_, i64>(0)?).ok(),
                        u32::try_from(r.get::<_, i64>(1)?).ok(),
                    ))
                },
            )
            .unwrap_or((None, None))
        } else {
            (None, None)
        };

    Ok(HsnSacDto {
        id,
        code,
        description,
        item_type,
        default_rate_id,
        default_rate_bps,
        default_cess_bps,
        is_active: true,
    })
}

struct ValidatedItem {
    name: String,
    sku: Option<String>,
    hsn_sac_id: Option<String>,
    unit_code: String,
    tax_rate_id: Option<String>,
    sale_price_paise: i64,
    purchase_price_paise: i64,
    is_service: bool,
    track_stock: bool,
    reorder_level: i64,
    tax_inclusive: bool,
    category: Option<String>,
    brand: Option<String>,
    mrp_paise: i64,
    mrp_inclusive: bool,
    alternate_units: Vec<(String, i64)>,
    barcodes: Vec<String>,
    parent_item_id: Option<String>,
    variant_attributes: Vec<(String, String)>,
}

fn trimmed_max(v: Option<String>, max: usize) -> Option<String> {
    opt_trimmed(v).map(|s| s.chars().take(max).collect())
}

fn normalize_barcode(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn validate_item_input(
    conn: &Connection,
    input: ItemInput,
) -> Result<ValidatedItem, BTreeMap<String, String>> {
    let mut fields = BTreeMap::new();

    let name = input.name.trim().to_owned();
    if name.is_empty() {
        fields.insert("name".into(), "Item name is required.".into());
    }

    let sku = opt_trimmed(input.sku);
    let hsn_sac_id = opt_trimmed(input.hsn_sac_id);
    let unit_code = input.unit_code.trim().to_uppercase();
    let tax_rate_id = opt_trimmed(input.tax_rate_id);

    if unit_code.is_empty() {
        fields.insert("unit_code".into(), "Unit is required.".into());
    } else {
        let unit_ok: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM units WHERE code = ?1 AND is_active = 1)",
                [&unit_code],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !unit_ok {
            fields.insert("unit_code".into(), "Select an active unit.".into());
        }
    }

    let mut tax_rate_bps: i64 = 0;
    if let Some(ref rid) = tax_rate_id {
        let rate_row: Option<i64> = conn
            .query_row(
                "SELECT rate_bps FROM tax_rates WHERE id = ?1 AND is_active = 1",
                [rid],
                |r| r.get(0),
            )
            .optional()
            .unwrap_or(None);
        match rate_row {
            Some(bps) => tax_rate_bps = bps,
            None => {
                fields.insert("tax_rate_id".into(), "Select a valid tax rate.".into());
            }
        }
    }

    if let Some(ref hid) = hsn_sac_id {
        let hsn_ok: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM hsn_sac_master WHERE id = ?1 AND is_active = 1)",
                [hid],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !hsn_ok {
            fields.insert("hsn_sac_id".into(), "Select a valid HSN/SAC code.".into());
        }
    } else if tax_rate_bps > 0 {
        // Product policy per `implementation.md` Section 4: require HSN/SAC on taxable catalog records
        fields.insert(
            "hsn_sac_id".into(),
            "HSN/SAC code is required for taxable items.".into(),
        );
    }

    let sale_price_paise = match parse_money(input.sale_price.trim()) {
        Ok(v) if v >= 0 => v,
        Ok(_) => {
            fields.insert("sale_price".into(), "Sale price cannot be negative.".into());
            0
        }
        Err(_) => {
            fields.insert(
                "sale_price".into(),
                "Enter a valid decimal amount (e.g. 250.00).".into(),
            );
            0
        }
    };

    let purchase_price_paise = match parse_money(input.purchase_price.trim()) {
        Ok(v) if v >= 0 => v,
        Ok(_) => {
            fields.insert(
                "purchase_price".into(),
                "Purchase price cannot be negative.".into(),
            );
            0
        }
        Err(_) => {
            fields.insert(
                "purchase_price".into(),
                "Enter a valid decimal amount (e.g. 180.00).".into(),
            );
            0
        }
    };

    if input.is_service && input.track_stock {
        fields.insert(
            "track_stock".into(),
            "Services cannot track physical stock.".into(),
        );
    }

    let category = trimmed_max(input.category, 80);
    let brand = trimmed_max(input.brand, 80);

    let mrp_paise = match input.mrp.as_deref().map(str::trim).unwrap_or("") {
        "" => 0,
        raw => match parse_money(raw) {
            Ok(v) if v >= 0 => v,
            Ok(_) => {
                fields.insert("mrp".into(), "MRP cannot be negative.".into());
                0
            }
            Err(_) => {
                fields.insert(
                    "mrp".into(),
                    "Enter a valid decimal amount (e.g. 599.00).".into(),
                );
                0
            }
        },
    };

    let mut alternate_units: Vec<(String, i64)> = Vec::new();
    for (idx, alt) in input
        .alternate_units
        .unwrap_or_default()
        .into_iter()
        .enumerate()
    {
        let alt_code = alt.unit_code.trim().to_uppercase();
        if alt_code.is_empty() {
            continue;
        }
        if alternate_units.len() >= 2 {
            fields.insert(
                "alternate_units".into(),
                "An item supports at most two alternate units.".into(),
            );
            break;
        }
        if alt_code == unit_code {
            fields.insert(
                format!("alternate_units.{idx}"),
                "The base unit cannot also be an alternate unit.".into(),
            );
            continue;
        }
        if alternate_units.iter().any(|(code, _)| code == &alt_code) {
            fields.insert(
                format!("alternate_units.{idx}"),
                "Duplicate alternate unit.".into(),
            );
            continue;
        }
        if alt.conversion_ratio_thousandths == 0 {
            fields.insert(
                format!("alternate_units.{idx}"),
                "Conversion ratio must be greater than zero.".into(),
            );
            continue;
        }
        let unit_ok: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM units WHERE code = ?1 AND is_active = 1)",
                [&alt_code],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !unit_ok {
            fields.insert(
                format!("alternate_units.{idx}"),
                "Select an active alternate unit.".into(),
            );
            continue;
        }
        alternate_units.push((alt_code, i64::from(alt.conversion_ratio_thousandths)));
    }

    let mut barcodes: Vec<String> = Vec::new();
    for (idx, raw) in input.barcodes.unwrap_or_default().into_iter().enumerate() {
        match normalize_barcode(&raw) {
            Some(code) => {
                if barcodes.contains(&code) {
                    fields.insert(
                        format!("barcodes.{idx}"),
                        "Duplicate barcode in this item.".into(),
                    );
                } else {
                    barcodes.push(code);
                }
            }
            None => {
                fields.insert(
                    format!("barcodes.{idx}"),
                    "Barcode must be 1–64 characters.".into(),
                );
            }
        }
    }

    if !fields.is_empty() {
        return Err(fields);
    }

    // B06: a variant is an ordinary child item. One level only, shared unit,
    // one value per attribute axis.
    let parent_item_id = opt_trimmed(input.parent_item_id);
    if let Some(ref parent_id) = parent_item_id {
        let parent: Option<(String, i64, Option<String>)> = conn
            .query_row(
                "SELECT unit_code, is_service, parent_item_id FROM items
                 WHERE id = ?1 AND is_active = 1",
                [parent_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .unwrap_or(None);
        match parent {
            None => {
                fields.insert(
                    "parent_item_id".into(),
                    "Select an active parent item.".into(),
                );
            }
            Some((parent_unit, parent_service, grandparent)) => {
                if parent_unit != unit_code {
                    fields.insert(
                        "unit_code".into(),
                        "A variant must use the same unit as its parent.".into(),
                    );
                }
                if parent_service != 0 || input.is_service {
                    fields.insert(
                        "parent_item_id".into(),
                        "Services cannot have variants.".into(),
                    );
                }
                if grandparent.is_some() {
                    fields.insert(
                        "parent_item_id".into(),
                        "Variants are one level deep: this item is itself a variant.".into(),
                    );
                }
            }
        }
    }

    let mut variant_attributes: Vec<(String, String)> = Vec::new();
    for (idx, raw) in input
        .variant_attributes
        .unwrap_or_default()
        .into_iter()
        .enumerate()
    {
        let key = raw.attribute_name.trim().to_owned();
        let value = raw.attribute_value.trim().to_owned();
        if key.is_empty() {
            fields.insert(
                format!("variant_attributes.{idx}.attribute_name"),
                "Name the attribute (size, colour, and so on).".into(),
            );
            continue;
        }
        if key.chars().count() > 40 {
            fields.insert(
                format!("variant_attributes.{idx}.attribute_name"),
                "Attribute name must be 40 characters or fewer.".into(),
            );
            continue;
        }
        if value.is_empty() {
            fields.insert(
                format!("variant_attributes.{idx}.attribute_value"),
                "Enter the attribute value.".into(),
            );
            continue;
        }
        if value.chars().count() > 80 {
            fields.insert(
                format!("variant_attributes.{idx}.attribute_value"),
                "Attribute value must be 80 characters or fewer.".into(),
            );
            continue;
        }
        if variant_attributes
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case(&key))
        {
            fields.insert(
                format!("variant_attributes.{idx}.attribute_name"),
                "Each attribute appears once per variant.".into(),
            );
            continue;
        }
        variant_attributes.push((key, value));
    }
    if parent_item_id.is_none() && !variant_attributes.is_empty() {
        fields.insert(
            "parent_item_id".into(),
            "Choose a parent item before giving an item variant attributes.".into(),
        );
    }

    if !fields.is_empty() {
        return Err(fields);
    }

    Ok(ValidatedItem {
        name,
        sku,
        hsn_sac_id,
        unit_code,
        tax_rate_id,
        sale_price_paise,
        purchase_price_paise,
        is_service: input.is_service,
        track_stock: input.track_stock,
        reorder_level: i64::from(input.reorder_level),
        tax_inclusive: input.tax_inclusive,
        category,
        brand,
        mrp_paise,
        mrp_inclusive: input.mrp_inclusive.unwrap_or(false),
        alternate_units,
        barcodes,
        parent_item_id,
        variant_attributes,
    })
}

const ITEM_SELECT_SQL: &str = "SELECT
    i.id, i.name, i.sku, i.hsn_sac_id, h.code,
    i.unit_code, u.description,
    i.tax_rate_id, t.rate_bps, t.cess_bps, t.description,
    i.sale_price_paise, i.purchase_price_paise,
    i.is_service, i.track_stock, i.reorder_level, i.tax_inclusive,
    i.is_active, i.deleted_at, i.created_at, i.updated_at,
    i.category, i.brand, i.mrp_paise, i.mrp_inclusive,
    i.track_batch, i.track_serial, i.has_expiry,
    i.parent_item_id, p.name,
    (SELECT COUNT(*) FROM items c WHERE c.parent_item_id = i.id AND c.is_active = 1)
FROM items i
LEFT JOIN items p ON p.id = i.parent_item_id
LEFT JOIN hsn_sac_master h ON h.id = i.hsn_sac_id
INNER JOIN units u ON u.code = i.unit_code
LEFT JOIN tax_rates t ON t.id = i.tax_rate_id";

fn map_item_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ItemDto> {
    let rate_bps: Option<i64> = r.get(8)?;
    let cess_bps: Option<i64> = r.get(9)?;
    Ok(ItemDto {
        id: r.get(0)?,
        name: r.get(1)?,
        sku: r.get(2)?,
        hsn_sac_id: r.get(3)?,
        hsn_sac_code: r.get(4)?,
        unit_code: r.get(5)?,
        unit_description: r.get(6)?,
        tax_rate_id: r.get(7)?,
        tax_rate_bps: rate_bps.and_then(|v| u32::try_from(v).ok()),
        cess_bps: cess_bps.and_then(|v| u32::try_from(v).ok()),
        tax_rate_description: r.get(10)?,
        sale_price: money_string(r.get::<_, i64>(11)?),
        purchase_price: money_string(r.get::<_, i64>(12)?),
        is_service: r.get::<_, i64>(13)? != 0,
        track_stock: r.get::<_, i64>(14)? != 0,
        reorder_level: u32::try_from(r.get::<_, i64>(15)?).unwrap_or(0),
        tax_inclusive: r.get::<_, i64>(16)? != 0,
        category: r.get(21)?,
        brand: r.get(22)?,
        mrp: money_string(r.get::<_, i64>(23)?),
        mrp_inclusive: r.get::<_, i64>(24)? != 0,
        alternate_units: Vec::new(),
        barcodes: Vec::new(),
        track_batch: r.get::<_, i64>(25)? != 0,
        track_serial: r.get::<_, i64>(26)? != 0,
        has_expiry: r.get::<_, i64>(27)? != 0,
        parent_item_id: r.get(28)?,
        parent_item_name: r.get(29)?,
        variant_attributes: Vec::new(),
        is_variant_parent: r.get::<_, i64>(30)? > 0,
        variant_count: u32::try_from(r.get::<_, i64>(30)?).unwrap_or(0),
        is_active: r.get::<_, i64>(17)? != 0,
        deleted_at: r.get(18)?,
        created_at: r.get(19)?,
        updated_at: r.get(20)?,
    })
}

fn load_item_units(conn: &Connection, item_id: &str) -> Result<Vec<ItemUnitDto>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT iu.unit_code, u.description, iu.conversion_ratio_thousandths
             FROM item_units iu
             INNER JOIN units u ON u.code = iu.unit_code
             WHERE iu.item_id = ?1
             ORDER BY iu.conversion_ratio_thousandths ASC",
        )
        .map_err(|_| AppError::internal("item_units_load"))?;
    let rows = stmt
        .query_map([item_id], |r| {
            Ok(ItemUnitDto {
                unit_code: r.get(0)?,
                unit_description: r.get(1)?,
                conversion_ratio_thousandths: u32::try_from(r.get::<_, i64>(2)?).unwrap_or(1000),
            })
        })
        .map_err(|_| AppError::internal("item_units_load"))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|_| AppError::internal("item_units_load"))?);
    }
    Ok(out)
}

fn load_item_barcodes(conn: &Connection, item_id: &str) -> Result<Vec<ItemBarcodeDto>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, barcode, label, is_active FROM item_barcodes
             WHERE item_id = ?1 ORDER BY created_at ASC",
        )
        .map_err(|_| AppError::internal("item_barcodes_load"))?;
    let rows = stmt
        .query_map([item_id], |r| {
            Ok(ItemBarcodeDto {
                id: r.get(0)?,
                barcode: r.get(1)?,
                label: r.get(2)?,
                is_active: r.get::<_, i64>(3)? != 0,
            })
        })
        .map_err(|_| AppError::internal("item_barcodes_load"))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|_| AppError::internal("item_barcodes_load"))?);
    }
    Ok(out)
}

fn load_item_variant_attributes(
    conn: &Connection,
    item_id: &str,
) -> Result<Vec<ItemVariantAttributeDto>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT attribute_name, attribute_value FROM item_variant_attributes
             WHERE item_id = ?1 ORDER BY ordinal ASC, attribute_name ASC",
        )
        .map_err(|_| AppError::internal("item_variant_attributes_load"))?;
    let rows = stmt
        .query_map([item_id], |r| {
            Ok(ItemVariantAttributeDto {
                attribute_name: r.get(0)?,
                attribute_value: r.get(1)?,
            })
        })
        .map_err(|_| AppError::internal("item_variant_attributes_load"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("item_variant_attributes_load"))?;
    Ok(rows)
}

fn replace_item_variant_attributes(
    tx: &Connection,
    item_id: &str,
    attributes: &[(String, String)],
    dev_id: &str,
    now: &str,
) -> Result<(), AppError> {
    // Attribute rows cannot be deleted (trigger), so a removed axis is an
    // error the caller sees rather than a silent loss of provenance.
    let existing: Vec<String> = {
        let mut stmt = tx
            .prepare("SELECT attribute_name FROM item_variant_attributes WHERE item_id = ?1")
            .map_err(|_| AppError::internal("variant_attr_existing"))?;
        stmt.query_map([item_id], |r| r.get(0))
            .map_err(|_| AppError::internal("variant_attr_existing"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("variant_attr_existing"))?
    };
    for name in existing {
        if !attributes
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case(&name))
        {
            return Err(AppError {
                code: "VALIDATION_ERROR".into(),
                message:
                    "A variant attribute cannot be removed once saved; edit its value instead."
                        .into(),
                fields: None,
            });
        }
    }
    for (ordinal, (name, value)) in attributes.iter().enumerate() {
        tx.execute(
            "INSERT INTO item_variant_attributes (
                id, item_id, attribute_name, attribute_value, ordinal,
                device_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
             ON CONFLICT(item_id, attribute_name) DO UPDATE SET
                attribute_value = excluded.attribute_value,
                ordinal = excluded.ordinal,
                updated_at = excluded.updated_at",
            params![
                uuid::Uuid::now_v7().to_string(),
                item_id,
                name,
                value,
                i64::try_from(ordinal + 1).unwrap_or(1),
                dev_id,
                now,
            ],
        )
        .map_err(|_| AppError::internal("variant_attr_upsert"))?;
    }
    Ok(())
}

fn attach_item_relations(conn: &Connection, mut item: ItemDto) -> Result<ItemDto, AppError> {
    item.alternate_units = load_item_units(conn, &item.id)?;
    item.barcodes = load_item_barcodes(conn, &item.id)?;
    item.variant_attributes = load_item_variant_attributes(conn, &item.id)?;
    Ok(item)
}

/// Inserts one item inside the caller's transaction. Shared with the variant
/// matrix so a parent and all its children commit together.
pub(crate) fn create_item_tx(
    tx: &Connection,
    input: ItemInput,
    dev_id: &str,
    now: &str,
) -> Result<ItemDto, AppError> {
    let validated = validate_item_input(tx, input)
        .map_err(|f| validation_error(f, "Please fix the highlighted fields."))?;
    let id = insert_item_tx(tx, &validated, dev_id, now)?;
    query_item_by_id(tx, &id)
}

/// Reads one item by id inside an existing connection or transaction.
pub(crate) fn query_item_by_id_pub(conn: &Connection, id: &str) -> Result<ItemDto, AppError> {
    query_item_by_id(conn, id)
}

fn query_item_by_id(conn: &Connection, id: &str) -> Result<ItemDto, AppError> {
    let sql = format!("{ITEM_SELECT_SQL} WHERE i.id = ?1");
    let item = conn
        .query_row(&sql, [id], map_item_row)
        .optional()
        .map_err(|_| AppError::internal("get_item"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Item not found.".into(),
            fields: None,
        })?;
    attach_item_relations(conn, item)
}

/// Finds the active item that owns an exact active barcode. Used by the
/// keyboard-wedge scanner path; never matches inactive items or barcodes.
pub fn find_item_by_barcode(db: &Database, barcode: String) -> Result<Option<ItemDto>, AppError> {
    let code = normalize_barcode(&barcode)
        .ok_or_else(|| validation_error(BTreeMap::new(), "Enter a barcode to scan."))?;
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let item_id: Option<String> = conn
        .query_row(
            "SELECT b.item_id FROM item_barcodes b
             INNER JOIN items i ON i.id = b.item_id
             WHERE b.barcode = ?1 AND b.is_active = 1 AND i.is_active = 1
             LIMIT 1",
            [&code],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("find_barcode"))?;
    match item_id {
        Some(id) => query_item_by_id(&conn, &id).map(Some),
        None => Ok(None),
    }
}

fn check_duplicate_sku(
    conn: &Connection,
    sku: Option<&str>,
    exclude_id: Option<&str>,
) -> Result<(), AppError> {
    let Some(s) = sku else { return Ok(()) };
    let exclude = exclude_id.unwrap_or("");
    let dup: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM items WHERE sku = ?1 AND is_active = 1 AND id != ?2)",
            params![s, exclude],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("check_sku"))?;
    if dup {
        let mut f = BTreeMap::new();
        f.insert(
            "sku".into(),
            "An active item with this SKU already exists.".into(),
        );
        return Err(AppError {
            code: "DUPLICATE_SKU".into(),
            message: "An active item with this SKU already exists.".into(),
            fields: Some(f),
        });
    }
    Ok(())
}

fn check_duplicate_barcodes(
    conn: &Connection,
    item_id: Option<&str>,
    barcodes: &[String],
) -> Result<(), AppError> {
    let exclude = item_id.unwrap_or("");
    for code in barcodes {
        let dup: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM item_barcodes
                 WHERE barcode = ?1 AND is_active = 1
                   AND item_id != ?2)",
                params![code, exclude],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("check_barcode"))?;
        if dup {
            let mut f = BTreeMap::new();
            f.insert(
                "barcodes".into(),
                format!("Barcode {code} is already used by another active item."),
            );
            return Err(AppError {
                code: "DUPLICATE_BARCODE".into(),
                message: "Barcode already in use.".into(),
                fields: Some(f),
            });
        }
    }
    Ok(())
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1)",
        [name],
        |r| r.get::<_, i64>(0).map(|v| v != 0),
    )
    .unwrap_or(false)
}

fn replace_item_units(
    conn: &Connection,
    item_id: &str,
    units: &[(String, i64)],
    dev_id: &str,
    now: &str,
) -> Result<(), AppError> {
    // Pre-0027 upgrade tests create items against an older schema.
    if !table_exists(conn, "item_units") {
        return Ok(());
    }
    conn.execute("DELETE FROM item_units WHERE item_id = ?1", [item_id])
        .map_err(|_| AppError::internal("item_units_clear"))?;
    for (code, ratio) in units {
        conn.execute(
            "INSERT INTO item_units (
                id, item_id, unit_code, conversion_ratio_thousandths,
                device_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![
                uuid::Uuid::now_v7().to_string(),
                item_id,
                code,
                ratio,
                dev_id,
                now
            ],
        )
        .map_err(|_| AppError::internal("item_units_insert"))?;
    }
    Ok(())
}

fn replace_item_barcodes(
    conn: &Connection,
    item_id: &str,
    barcodes: &[String],
    dev_id: &str,
    now: &str,
) -> Result<(), AppError> {
    if !table_exists(conn, "item_barcodes") {
        return Ok(());
    }
    // Deactivate rows that are no longer listed, reactivate ones that return,
    // and insert brand-new codes.
    let existing: Vec<(String, String, bool)> = {
        let mut stmt = conn
            .prepare("SELECT id, barcode, is_active FROM item_barcodes WHERE item_id = ?1")
            .map_err(|_| AppError::internal("item_barcodes_existing"))?;
        let rows = stmt
            .query_map([item_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)? != 0,
                ))
            })
            .map_err(|_| AppError::internal("item_barcodes_existing"))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|_| AppError::internal("item_barcodes_existing"))?);
        }
        out
    };

    for (id, code, active) in &existing {
        let should_be_active = barcodes.iter().any(|c| c == code);
        if *active && !should_be_active {
            conn.execute(
                "UPDATE item_barcodes SET is_active = 0, updated_at = ?1 WHERE id = ?2",
                params![now, id],
            )
            .map_err(|_| AppError::internal("item_barcodes_deactivate"))?;
        } else if !*active && should_be_active {
            conn.execute(
                "UPDATE item_barcodes SET is_active = 1, updated_at = ?1 WHERE id = ?2",
                params![now, id],
            )
            .map_err(|_| AppError::internal("item_barcodes_reactivate"))?;
        }
    }

    for code in barcodes {
        if existing.iter().any(|(_, c, _)| c == code) {
            continue;
        }
        conn.execute(
            "INSERT INTO item_barcodes (
                id, item_id, barcode, label, is_active, device_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, NULL, 1, ?4, ?5, ?5)",
            params![uuid::Uuid::now_v7().to_string(), item_id, code, dev_id, now],
        )
        .map_err(|_| AppError::internal("item_barcodes_insert"))?;
    }
    Ok(())
}

fn insert_item_tx(
    tx: &Connection,
    v: &ValidatedItem,
    dev_id: &str,
    now: &str,
) -> Result<String, AppError> {
    check_duplicate_sku(tx, v.sku.as_deref(), None)?;
    check_duplicate_barcodes(tx, None, &v.barcodes)?;
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO items (
            id, name, sku, hsn_sac_id, unit_code, tax_rate_id,
            sale_price_paise, purchase_price_paise, is_service, track_stock,
            reorder_level, tax_inclusive, is_active, device_id, created_at, updated_at,
            category, brand, mrp_paise, mrp_inclusive, parent_item_id
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10,
            ?11, ?12, 1, ?13, ?14, ?14,
            ?15, ?16, ?17, ?18, ?19
        )",
        params![
            id,
            v.name,
            v.sku,
            v.hsn_sac_id,
            v.unit_code,
            v.tax_rate_id,
            v.sale_price_paise,
            v.purchase_price_paise,
            i64::from(v.is_service),
            i64::from(v.track_stock),
            v.reorder_level,
            i64::from(v.tax_inclusive),
            dev_id,
            now,
            v.category,
            v.brand,
            v.mrp_paise,
            i64::from(v.mrp_inclusive),
            v.parent_item_id,
        ],
    )
    .map_err(|_| AppError::internal("insert_item"))?;

    replace_item_units(tx, &id, &v.alternate_units, dev_id, now)?;
    replace_item_barcodes(tx, &id, &v.barcodes, dev_id, now)?;
    replace_item_variant_attributes(tx, &id, &v.variant_attributes, dev_id, now)?;

    let after_json = serde_json::json!({
        "id": id,
        "name": v.name,
        "sku": v.sku,
        "hsn_sac_id": v.hsn_sac_id,
        "tax_rate_id": v.tax_rate_id,
        "sale_price_paise": v.sale_price_paise,
        "purchase_price_paise": v.purchase_price_paise,
    })
    .to_string();
    record_audit(
        tx,
        "items",
        &id,
        "create",
        Some(dev_id),
        None,
        Some(&after_json),
        dev_id,
    )
    .map_err(|_| AppError::internal("audit_create_item"))?;

    Ok(id)
}

pub fn create_item(db: &Database, input: ItemInput) -> Result<ItemDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let validated = validate_item_input(&conn, input)
        .map_err(|f| validation_error(f, "Please fix the highlighted fields."))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("create_item_tx"))?;
    let now = chrono::Utc::now().to_rfc3339();
    let id = insert_item_tx(&tx, &validated, &dev_id, &now)?;
    tx.commit()
        .map_err(|_| AppError::internal("create_item_commit"))?;
    query_item_by_id(&conn, &id)
}

pub fn update_item(db: &Database, id: String, input: ItemInput) -> Result<ItemDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let validated = validate_item_input(&conn, input)
        .map_err(|f| validation_error(f, "Please fix the highlighted fields."))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("update_item_tx"))?;

    let before = query_item_by_id(&tx, &id)?;
    check_duplicate_sku(&tx, validated.sku.as_deref(), Some(&id))?;
    check_duplicate_barcodes(&tx, Some(&id), &validated.barcodes)?;

    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE items SET
            name = ?1, sku = ?2, hsn_sac_id = ?3, unit_code = ?4, tax_rate_id = ?5,
            sale_price_paise = ?6, purchase_price_paise = ?7, is_service = ?8,
            track_stock = ?9, reorder_level = ?10, tax_inclusive = ?11, updated_at = ?12,
            category = ?13, brand = ?14, mrp_paise = ?15, mrp_inclusive = ?16,
            version = version + 1
         WHERE id = ?17",
        params![
            validated.name,
            validated.sku,
            validated.hsn_sac_id,
            validated.unit_code,
            validated.tax_rate_id,
            validated.sale_price_paise,
            validated.purchase_price_paise,
            i64::from(validated.is_service),
            i64::from(validated.track_stock),
            validated.reorder_level,
            i64::from(validated.tax_inclusive),
            now,
            validated.category,
            validated.brand,
            validated.mrp_paise,
            i64::from(validated.mrp_inclusive),
            id,
        ],
    )
    .map_err(|_| AppError::internal("update_item_exec"))?;
    replace_item_units(&tx, &id, &validated.alternate_units, &dev_id, &now)?;
    replace_item_barcodes(&tx, &id, &validated.barcodes, &dev_id, &now)?;
    // The parent link itself is immutable once set (trigger), so only the
    // attribute values follow an item edit.
    replace_item_variant_attributes(&tx, &id, &validated.variant_attributes, &dev_id, &now)?;

    let before_json = serde_json::json!({
        "name": before.name,
        "hsn_sac_id": before.hsn_sac_id,
        "tax_rate_id": before.tax_rate_id,
        "sale_price": before.sale_price,
    })
    .to_string();
    let after_json = serde_json::json!({
        "name": validated.name,
        "hsn_sac_id": validated.hsn_sac_id,
        "tax_rate_id": validated.tax_rate_id,
        "sale_price_paise": validated.sale_price_paise,
    })
    .to_string();
    record_audit(
        &tx,
        "items",
        &id,
        "update",
        Some(&dev_id),
        Some(&before_json),
        Some(&after_json),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_update_item"))?;

    tx.commit()
        .map_err(|_| AppError::internal("update_item_commit"))?;
    query_item_by_id(&conn, &id)
}

pub fn deactivate_item(db: &Database, id: String) -> Result<ItemDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("deactivate_item_tx"))?;
    let existing = query_item_by_id(&tx, &id)?;
    if !existing.is_active {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Item is already inactive.".into(),
            fields: None,
        });
    }
    // B06: a parent with active children cannot be retired, or its variants
    // would point at a hidden row. Deactivate the children first.
    let active_children: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM items WHERE parent_item_id = ?1 AND is_active = 1",
            [&id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("deactivate_item_children"))?;
    if active_children > 0 {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Deactivate this item's variants before retiring the parent.".into(),
            fields: None,
        });
    }
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE items SET is_active = 0, deleted_at = ?1, updated_at = ?1, version = version + 1 WHERE id = ?2",
        params![now, id],
    )
    .map_err(|_| AppError::internal("deactivate_item_exec"))?;
    // Inactive items must not hold an active barcode; releasing the codes keeps
    // them reusable by another active item.
    tx.execute(
        "UPDATE item_barcodes SET is_active = 0, updated_at = ?1 WHERE item_id = ?2 AND is_active = 1",
        params![now, id],
    )
    .map_err(|_| AppError::internal("deactivate_item_barcodes"))?;
    record_audit(
        &tx,
        "items",
        &id,
        "delete",
        Some(&dev_id),
        Some(&serde_json::json!({ "is_active": true }).to_string()),
        Some(&serde_json::json!({ "is_active": false, "deleted_at": now }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_deactivate_item"))?;
    tx.commit()
        .map_err(|_| AppError::internal("deactivate_item_commit"))?;
    query_item_by_id(&conn, &id)
}

pub fn restore_item(db: &Database, id: String) -> Result<ItemDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("restore_item_tx"))?;
    let existing = query_item_by_id(&tx, &id)?;
    if existing.is_active {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Item is already active.".into(),
            fields: None,
        });
    }
    check_duplicate_sku(&tx, existing.sku.as_deref(), Some(&id))?;
    let existing_barcodes: Vec<String> = existing
        .barcodes
        .iter()
        .map(|b| b.barcode.clone())
        .collect();
    check_duplicate_barcodes(&tx, Some(&id), &existing_barcodes)?;
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE items SET is_active = 1, deleted_at = NULL, updated_at = ?1, version = version + 1 WHERE id = ?2",
        params![now, id],
    )
    .map_err(|_| AppError::internal("restore_item_exec"))?;
    for barcode in &existing_barcodes {
        tx.execute(
            "UPDATE item_barcodes SET is_active = 1, updated_at = ?1
             WHERE item_id = ?2 AND barcode = ?3",
            params![now, id, barcode],
        )
        .map_err(|_| AppError::internal("restore_item_barcodes"))?;
    }
    record_audit(
        &tx,
        "items",
        &id,
        "restore",
        Some(&dev_id),
        Some(&serde_json::json!({ "is_active": false }).to_string()),
        Some(&serde_json::json!({ "is_active": true }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_restore_item"))?;
    tx.commit()
        .map_err(|_| AppError::internal("restore_item_commit"))?;
    query_item_by_id(&conn, &id)
}

pub fn get_item(db: &Database, id: String) -> Result<ItemDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    query_item_by_id(&conn, &id)
}

pub fn list_items(db: &Database, input: ListItemsInput) -> Result<ListItemsResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut where_clauses: Vec<&str> = Vec::new();
    let mut sql_params: Vec<Value> = Vec::new();

    match input.active_filter.as_deref().unwrap_or("active") {
        "active" => where_clauses.push("i.is_active = 1"),
        "inactive" => where_clauses.push("i.is_active = 0"),
        "all" => {}
        _ => {
            return Err(AppError {
                code: "VALIDATION_ERROR".into(),
                message: "Invalid active filter.".into(),
                fields: None,
            });
        }
    }

    match input.item_type.as_deref().unwrap_or("all") {
        "all" => {}
        "goods" => where_clauses.push("i.is_service = 0"),
        "services" => where_clauses.push("i.is_service = 1"),
        _ => {
            return Err(AppError {
                code: "VALIDATION_ERROR".into(),
                message: "Invalid item type filter.".into(),
                fields: None,
            });
        }
    }

    if input.low_stock_only.unwrap_or(false) {
        where_clauses.push(
            "i.track_stock = 1 AND i.reorder_level > 0 AND COALESCE((SELECT SUM(CASE WHEN m.direction = 'in' THEN m.quantity_thousandths ELSE -m.quantity_thousandths END) FROM stock_movements m WHERE m.item_id = i.id), 0) <= (i.reorder_level * 1000)",
        );
    }

    if let Some(search) = input
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let pattern = format!("%{}%", escape_like(search));
        where_clauses.push(
            "(i.name LIKE ? ESCAPE '\\' OR COALESCE(i.sku, '') LIKE ? ESCAPE '\\' OR COALESCE(h.code, '') LIKE ? ESCAPE '\\')",
        );
        for _ in 0..3 {
            sql_params.push(Value::Text(pattern.clone()));
        }
    }

    let where_sql = if where_clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", where_clauses.join(" AND "))
    };

    let sort_col = match input.sort_by.as_deref().unwrap_or("name") {
        "name" => "i.name COLLATE NOCASE",
        "sku" => "COALESCE(i.sku, '')",
        "sale_price" => "i.sale_price_paise",
        "purchase_price" => "i.purchase_price_paise",
        "category" => "COALESCE(i.category, '')",
        "brand" => "COALESCE(i.brand, '')",
        "created_at" => "i.created_at",
        _ => "i.name COLLATE NOCASE",
    };
    let sort_dir = match input.sort_dir.as_deref().unwrap_or("asc") {
        "desc" => "DESC",
        _ => "ASC",
    };

    let count_sql = format!(
        "SELECT COUNT(*) FROM items i LEFT JOIN hsn_sac_master h ON h.id = i.hsn_sac_id {where_sql}"
    );
    let total: i64 = conn
        .query_row(
            &count_sql,
            rusqlite::params_from_iter(sql_params.iter()),
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("count_items"))?;

    let limit = i64::from(input.limit.unwrap_or(200).clamp(1, 500));
    let offset = i64::from(input.offset.unwrap_or(0));

    let list_sql = format!(
        "{ITEM_SELECT_SQL} {where_sql} ORDER BY {sort_col} {sort_dir}, i.id ASC LIMIT ? OFFSET ?"
    );
    let mut query_params = sql_params;
    query_params.push(Value::Integer(limit));
    query_params.push(Value::Integer(offset));

    let mut stmt = conn
        .prepare(&list_sql)
        .map_err(|_| AppError::internal("list_items_prepare"))?;
    let rows = stmt
        .query_map(
            rusqlite::params_from_iter(query_params.iter()),
            map_item_row,
        )
        .map_err(|_| AppError::internal("list_items_query"))?;
    let mut items = Vec::new();
    for r in rows {
        items.push(r.map_err(|_| AppError::internal("list_items_row"))?);
    }
    for item in &mut items {
        item.alternate_units = load_item_units(&conn, &item.id)?;
        item.barcodes = load_item_barcodes(&conn, &item.id)?;
    }

    Ok(ListItemsResult {
        items,
        total: u32::try_from(total).unwrap_or(0),
    })
}

/// Applies the same edit to many items in one transaction. Only supplied
/// fields change; an empty item list or an empty field set is rejected.
pub fn bulk_update_items(
    db: &Database,
    input: BulkUpdateItemsInput,
) -> Result<BulkUpdateItemsResult, AppError> {
    let ids: Vec<String> = input
        .item_ids
        .into_iter()
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    if ids.is_empty() {
        return Err(validation_error(
            BTreeMap::new(),
            "Select at least one item to update.",
        ));
    }

    let sale_price = match input.sale_price.as_deref().map(str::trim).unwrap_or("") {
        "" => None,
        raw => Some(parse_money(raw).map_err(|_| {
            let mut f = BTreeMap::new();
            f.insert(
                "sale_price".into(),
                "Enter a valid decimal amount (e.g. 250.00).".into(),
            );
            validation_error(f, "Invalid sale price.")
        })?),
    };
    let purchase_price = match input.purchase_price.as_deref().map(str::trim).unwrap_or("") {
        "" => None,
        raw => Some(parse_money(raw).map_err(|_| {
            let mut f = BTreeMap::new();
            f.insert(
                "purchase_price".into(),
                "Enter a valid decimal amount (e.g. 180.00).".into(),
            );
            validation_error(f, "Invalid purchase price.")
        })?),
    };
    let tax_rate_id = opt_trimmed(input.tax_rate_id);
    let category = input.category.map(|c| c.trim().to_owned());
    let brand = input.brand.map(|b| b.trim().to_owned());

    if sale_price.is_none()
        && purchase_price.is_none()
        && tax_rate_id.is_none()
        && category.is_none()
        && brand.is_none()
    {
        return Err(validation_error(
            BTreeMap::new(),
            "Choose at least one field to update.",
        ));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;

    if let Some(ref rid) = tax_rate_id {
        let ok: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM tax_rates WHERE id = ?1 AND is_active = 1)",
                [rid],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !ok {
            let mut f = BTreeMap::new();
            f.insert("tax_rate_id".into(), "Select a valid tax rate.".into());
            return Err(validation_error(f, "Invalid tax rate."));
        }
    }

    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("bulk_update_tx"))?;
    let now = chrono::Utc::now().to_rfc3339();
    let mut updated = 0u32;
    for id in &ids {
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM items WHERE id = ?1)",
                [id],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if !exists {
            continue;
        }
        if let Some(v) = sale_price {
            tx.execute(
                "UPDATE items SET sale_price_paise = ?1, updated_at = ?2 WHERE id = ?3",
                params![v, now, id],
            )
            .map_err(|_| AppError::internal("bulk_update_sale"))?;
        }
        if let Some(v) = purchase_price {
            tx.execute(
                "UPDATE items SET purchase_price_paise = ?1, updated_at = ?2 WHERE id = ?3",
                params![v, now, id],
            )
            .map_err(|_| AppError::internal("bulk_update_purchase"))?;
        }
        if let Some(ref rid) = tax_rate_id {
            tx.execute(
                "UPDATE items SET tax_rate_id = ?1, updated_at = ?2 WHERE id = ?3",
                params![rid, now, id],
            )
            .map_err(|_| AppError::internal("bulk_update_rate"))?;
        }
        if let Some(ref c) = category {
            tx.execute(
                "UPDATE items SET category = ?1, updated_at = ?2 WHERE id = ?3",
                params![opt_trimmed(Some(c.clone())), now, id],
            )
            .map_err(|_| AppError::internal("bulk_update_category"))?;
        }
        if let Some(ref b) = brand {
            tx.execute(
                "UPDATE items SET brand = ?1, updated_at = ?2 WHERE id = ?3",
                params![opt_trimmed(Some(b.clone())), now, id],
            )
            .map_err(|_| AppError::internal("bulk_update_brand"))?;
        }
        record_audit(
            &tx,
            "items",
            id,
            "update",
            Some(&dev_id),
            None,
            Some(&serde_json::json!({ "bulk_update": true }).to_string()),
            &dev_id,
        )
        .map_err(|_| AppError::internal("bulk_update_audit"))?;
        updated += 1;
    }
    tx.commit()
        .map_err(|_| AppError::internal("bulk_update_commit"))?;
    Ok(BulkUpdateItemsResult {
        updated_count: updated,
    })
}

pub(crate) fn hsn_min_digits(conn: &Connection) -> Result<i64, AppError> {
    // A pre-0027 database has no such column yet; default to 4 then.
    let digits: Option<i64> = conn
        .query_row(
            "SELECT hsn_min_digits FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None);
    Ok(digits.unwrap_or(4).clamp(4, 8))
}

pub fn list_hsn_rate_history(
    db: &Database,
    hsn_sac_id: String,
) -> Result<Vec<HsnRateHistoryDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut stmt = conn
        .prepare(
            "SELECT r.id, r.tax_rate_id, t.rate_bps, t.cess_bps, r.effective_from
             FROM hsn_rate_history r
             INNER JOIN tax_rates t ON t.id = r.tax_rate_id
             WHERE r.hsn_sac_id = ?1
             ORDER BY r.effective_from DESC",
        )
        .map_err(|_| AppError::internal("hsn_rate_history_list"))?;
    let rows = stmt
        .query_map([hsn_sac_id], |r| {
            Ok(HsnRateHistoryDto {
                id: r.get(0)?,
                tax_rate_id: r.get(1)?,
                rate_bps: u32::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
                cess_bps: u32::try_from(r.get::<_, i64>(3)?).unwrap_or(0),
                effective_from: r.get(4)?,
            })
        })
        .map_err(|_| AppError::internal("hsn_rate_history_list"))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|_| AppError::internal("hsn_rate_history_list"))?);
    }
    Ok(out)
}

pub fn set_hsn_rate(db: &Database, input: SetHsnRateInput) -> Result<HsnRateHistoryDto, AppError> {
    let mut fields = BTreeMap::new();
    if chrono::NaiveDate::parse_from_str(input.effective_from.trim(), "%Y-%m-%d").is_err() {
        fields.insert("effective_from".into(), "Use YYYY-MM-DD format.".into());
    }
    let rate: Option<(i64, i64)> = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        conn.query_row(
            "SELECT rate_bps, cess_bps FROM tax_rates WHERE id = ?1 AND is_active = 1",
            [&input.tax_rate_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("hsn_rate_lookup"))?
    };
    let Some((rate_bps, cess_bps)) = rate else {
        fields.insert("tax_rate_id".into(), "Select a valid tax rate.".into());
        return Err(validation_error(fields, "Invalid tax rate."));
    };
    if !fields.is_empty() {
        return Err(validation_error(fields, "Invalid effective date."));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("hsn_rate_tx"))?;
    let hsn_ok: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM hsn_sac_master WHERE id = ?1)",
            [&input.hsn_sac_id],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if !hsn_ok {
        let mut f = BTreeMap::new();
        f.insert("hsn_sac_id".into(), "HSN/SAC code not found.".into());
        return Err(validation_error(f, "Invalid HSN/SAC code."));
    }

    let now = chrono::Utc::now().to_rfc3339();
    let existing_id: Option<String> = tx
        .query_row(
            "SELECT id FROM hsn_rate_history WHERE hsn_sac_id = ?1 AND effective_from = ?2",
            params![input.hsn_sac_id, input.effective_from],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("hsn_rate_existing"))?;
    let id = match existing_id {
        Some(id) => {
            tx.execute(
                "UPDATE hsn_rate_history SET tax_rate_id = ?1, updated_at = ?2 WHERE id = ?3",
                params![input.tax_rate_id, now, id],
            )
            .map_err(|_| AppError::internal("hsn_rate_update"))?;
            id
        }
        None => {
            let id = uuid::Uuid::now_v7().to_string();
            tx.execute(
                "INSERT INTO hsn_rate_history (
                    id, hsn_sac_id, tax_rate_id, effective_from,
                    device_id, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![
                    id,
                    input.hsn_sac_id,
                    input.tax_rate_id,
                    input.effective_from,
                    dev_id,
                    now
                ],
            )
            .map_err(|_| AppError::internal("hsn_rate_insert"))?;
            id
        }
    };
    // Keep the HSN's "current" default aligned with the newest effective row so
    // the item form preview matches what new documents will use.
    tx.execute(
        "UPDATE hsn_sac_master SET default_rate_id = ?1, updated_at = ?2
         WHERE id = ?3
           AND (SELECT MAX(effective_from) FROM hsn_rate_history WHERE hsn_sac_id = ?3) = ?4",
        params![
            input.tax_rate_id,
            now,
            input.hsn_sac_id,
            input.effective_from
        ],
    )
    .map_err(|_| AppError::internal("hsn_rate_default"))?;
    record_audit(
        &tx,
        "hsn_rate_history",
        &id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "hsn_sac_id": input.hsn_sac_id,
                "tax_rate_id": input.tax_rate_id,
                "effective_from": input.effective_from,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("hsn_rate_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("hsn_rate_commit"))?;

    Ok(HsnRateHistoryDto {
        id,
        tax_rate_id: input.tax_rate_id,
        rate_bps: u32::try_from(rate_bps).unwrap_or(0),
        cess_bps: u32::try_from(cess_bps).unwrap_or(0),
        effective_from: input.effective_from,
    })
}

fn parse_csv(bytes: &[u8]) -> Result<Vec<Vec<String>>, AppError> {
    if bytes.is_empty() || bytes.len() > MAX_CSV_BYTES {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: format!(
                "CSV file must be between 1 byte and {} MiB.",
                MAX_CSV_BYTES / (1024 * 1024)
            ),
            fields: None,
        });
    }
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
        } else {
            match c {
                '"' => in_quotes = true,
                ',' => {
                    current_row.push(current_cell.trim().to_owned());
                    current_cell.clear();
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    current_row.push(current_cell.trim().to_owned());
                    current_cell.clear();
                    if current_row.iter().any(|s| !s.is_empty()) {
                        rows.push(std::mem::take(&mut current_row));
                    } else {
                        current_row.clear();
                    }
                }
                '\n' => {
                    current_row.push(current_cell.trim().to_owned());
                    current_cell.clear();
                    if current_row.iter().any(|s| !s.is_empty()) {
                        rows.push(std::mem::take(&mut current_row));
                    } else {
                        current_row.clear();
                    }
                }
                _ => current_cell.push(c),
            }
        }
    }

    if in_quotes {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Malformed CSV: unterminated quoted field.".into(),
            fields: None,
        });
    }

    if !current_cell.is_empty() || !current_row.is_empty() {
        current_row.push(current_cell.trim().to_owned());
        if current_row.iter().any(|s| !s.is_empty()) {
            rows.push(current_row);
        }
    }

    if rows.len() < 2 {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "CSV must include a header row and at least one data row.".into(),
            fields: None,
        });
    }

    Ok(rows)
}

fn parse_bool_cell(raw: Option<String>, default: bool) -> Result<bool, &'static str> {
    let Some(s) = raw
        .map(|v| v.trim().to_lowercase())
        .filter(|v| !v.is_empty())
    else {
        return Ok(default);
    };
    match s.as_str() {
        "true" | "1" | "yes" => Ok(true),
        "false" | "0" | "no" => Ok(false),
        _ => Err("Expected true/false or 1/0."),
    }
}

fn parse_csv_items(
    conn: &Connection,
    bytes: &[u8],
) -> Result<(Vec<ItemCsvPreviewRow>, Vec<ValidatedItem>), AppError> {
    let raw_rows = parse_csv(bytes)?;
    let headers: Vec<String> = raw_rows[0]
        .iter()
        .map(|h| h.trim().to_lowercase())
        .collect();
    let idx = |key: &str| headers.iter().position(|h| h == key);

    let Some(name_col) = idx("name") else {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "CSV header must contain a 'name' column.".into(),
            fields: None,
        });
    };
    let get = |row: &[String], col: Option<usize>| -> Option<String> {
        col.and_then(|i| row.get(i)).cloned()
    };

    let mut seen_skus: HashSet<String> = HashSet::new();
    let mut preview_rows = Vec::with_capacity(raw_rows.len() - 1);
    let mut validated_rows = Vec::new();

    for (offset, row) in raw_rows.iter().skip(1).enumerate() {
        let row_number = u32::try_from(offset + 2).unwrap_or(0);
        let name = row.get(name_col).cloned().unwrap_or_default();
        let sku = opt_trimmed(get(row, idx("sku")));
        let unit_code = get(row, idx("unit_code"))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "NOS".into())
            .trim()
            .to_uppercase();

        let mut early_errors = BTreeMap::new();

        let hsn_sac_id = match opt_trimmed(get(row, idx("hsn_sac"))) {
            Some(code) => {
                let id: Option<String> = conn
                    .query_row(
                        "SELECT id FROM hsn_sac_master WHERE code = ?1 AND is_active = 1",
                        [&code],
                        |r| r.get(0),
                    )
                    .optional()
                    .unwrap_or(None);
                if id.is_none() {
                    early_errors.insert(
                        "hsn_sac".into(),
                        format!("HSN/SAC '{code}' not found in master."),
                    );
                }
                id
            }
            None => None,
        };

        let tax_rate_id = match opt_trimmed(get(row, idx("tax_rate_bps"))) {
            Some(bps_str) => match bps_str.parse::<i64>() {
                Ok(bps) => {
                    let id: Option<String> = conn
                        .query_row(
                            "SELECT id FROM tax_rates WHERE rate_bps = ?1 AND cess_bps = 0 AND is_active = 1 LIMIT 1",
                            [bps],
                            |r| r.get(0),
                        )
                        .optional()
                        .unwrap_or(None);
                    if id.is_none() {
                        early_errors.insert(
                            "tax_rate_bps".into(),
                            format!("Tax rate {bps} bps not found."),
                        );
                    }
                    id
                }
                Err(_) => {
                    early_errors.insert(
                        "tax_rate_bps".into(),
                        "tax_rate_bps must be an integer (e.g. 1800 for 18%).".into(),
                    );
                    None
                }
            },
            None => None,
        };

        let is_service = match parse_bool_cell(get(row, idx("is_service")), false) {
            Ok(b) => b,
            Err(e) => {
                early_errors.insert("is_service".into(), e.into());
                false
            }
        };
        let track_stock = match parse_bool_cell(get(row, idx("track_stock")), !is_service) {
            Ok(b) => b,
            Err(e) => {
                early_errors.insert("track_stock".into(), e.into());
                false
            }
        };
        let tax_inclusive = match parse_bool_cell(get(row, idx("tax_inclusive")), false) {
            Ok(b) => b,
            Err(e) => {
                early_errors.insert("tax_inclusive".into(), e.into());
                false
            }
        };
        let reorder_level: u32 = match opt_trimmed(get(row, idx("reorder_level"))) {
            Some(s) => match s.parse() {
                Ok(n) => n,
                Err(_) => {
                    early_errors.insert(
                        "reorder_level".into(),
                        "reorder_level must be a non-negative integer.".into(),
                    );
                    0
                }
            },
            None => 0,
        };

        let alternate_units = match opt_trimmed(get(row, idx("alternate_units"))) {
            Some(raw) => {
                let mut units = Vec::new();
                for part in raw.split('|').filter(|p| !p.trim().is_empty()) {
                    let mut bits = part.splitn(2, ':');
                    let code = bits.next().unwrap_or("").trim().to_uppercase();
                    let ratio = bits
                        .next()
                        .and_then(|r| r.trim().parse::<u32>().ok())
                        .unwrap_or(0);
                    if code.is_empty() || ratio == 0 {
                        early_errors.insert(
                            "alternate_units".into(),
                            "Use UNIT:RATIO pairs, e.g. CTN:24000|BOX:12000.".into(),
                        );
                        continue;
                    }
                    units.push(ItemUnitInput {
                        unit_code: code,
                        conversion_ratio_thousandths: ratio,
                    });
                }
                units
            }
            None => Vec::new(),
        };
        let barcodes = opt_trimmed(get(row, idx("barcodes")))
            .map(|raw| {
                raw.split('|')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let mrp = opt_trimmed(get(row, idx("mrp")));
        let mrp_inclusive = match parse_bool_cell(get(row, idx("mrp_inclusive")), false) {
            Ok(b) => Some(b),
            Err(e) => {
                early_errors.insert("mrp_inclusive".into(), e.into());
                None
            }
        };

        let input = ItemInput {
            name: name.clone(),
            sku: sku.clone(),
            hsn_sac_id,
            unit_code: unit_code.clone(),
            tax_rate_id,
            sale_price: get(row, idx("sale_price")).unwrap_or_else(|| "0.00".into()),
            purchase_price: get(row, idx("purchase_price")).unwrap_or_else(|| "0.00".into()),
            is_service,
            track_stock,
            reorder_level,
            tax_inclusive,
            category: opt_trimmed(get(row, idx("category"))),
            brand: opt_trimmed(get(row, idx("brand"))),
            mrp,
            mrp_inclusive,
            alternate_units: Some(alternate_units),
            barcodes: Some(barcodes),
            parent_item_id: None,
            variant_attributes: None,
        };

        let mut errors = match validate_item_input(conn, input) {
            Ok(v) => {
                if early_errors.is_empty() {
                    if let Some(ref s) = v.sku {
                        let dup_db = check_duplicate_sku(conn, Some(s), None).is_err();
                        if dup_db || !seen_skus.insert(s.clone()) {
                            early_errors.insert(
                                "sku".into(),
                                "Duplicate SKU in database or earlier CSV row.".into(),
                            );
                        }
                    }
                    if early_errors.is_empty() {
                        validated_rows.push(v);
                    }
                }
                early_errors
            }
            Err(mut val_errs) => {
                val_errs.extend(early_errors);
                val_errs
            }
        };

        let valid = errors.is_empty();
        // Normalize errors map ownership
        let row_errors = std::mem::take(&mut errors);
        preview_rows.push(ItemCsvPreviewRow {
            row_number,
            name,
            sku,
            unit_code,
            valid,
            warnings: vec![],
            errors: row_errors,
        });
    }

    Ok((preview_rows, validated_rows))
}

pub fn preview_items_csv_import(
    db: &Database,
    bytes: Vec<u8>,
) -> Result<ItemCsvPreviewResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (rows, _) = parse_csv_items(&conn, &bytes)?;
    let total_rows = u32::try_from(rows.len()).unwrap_or(0);
    let valid_rows = u32::try_from(rows.iter().filter(|r| r.valid).count()).unwrap_or(0);
    let error_rows = total_rows.saturating_sub(valid_rows);
    Ok(ItemCsvPreviewResult {
        total_rows,
        valid_rows,
        error_rows,
        rows,
    })
}

pub fn commit_items_csv_import(
    db: &Database,
    bytes: Vec<u8>,
) -> Result<ItemCsvCommitResult, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let (preview_rows, validated_rows) = parse_csv_items(&conn, &bytes)?;
    if preview_rows.iter().any(|r| !r.valid) {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Fix CSV row errors before importing.".into(),
            fields: None,
        });
    }

    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("items_csv_tx"))?;
    let now = chrono::Utc::now().to_rfc3339();
    for v in &validated_rows {
        // insert_item_tx records the per-item audit entry inside this transaction.
        insert_item_tx(&tx, v, &dev_id, &now)?;
    }
    if !validated_rows.is_empty() {
        let import_id = uuid::Uuid::now_v7().to_string();
        let after_json = serde_json::json!({
            "imported_count": validated_rows.len(),
        })
        .to_string();
        record_audit(
            &tx,
            "csv_import",
            &import_id,
            "create",
            Some(&dev_id),
            None,
            Some(&after_json),
            &dev_id,
        )
        .map_err(|_| AppError::internal("items_csv_audit"))?;
    }
    tx.commit()
        .map_err(|_| AppError::internal("items_csv_commit"))?;

    Ok(ItemCsvCommitResult {
        imported_count: u32::try_from(validated_rows.len()).unwrap_or(0),
    })
}

fn csv_escape(cell: &str) -> String {
    if cell.contains(',') || cell.contains('"') || cell.contains('\n') || cell.contains('\r') {
        format!("\"{}\"", cell.replace('"', "\"\""))
    } else {
        cell.to_owned()
    }
}

pub fn export_items_csv(db: &Database, input: ListItemsInput) -> Result<String, AppError> {
    let mut export_input = input;
    export_input.limit = Some(500);
    export_input.offset = Some(0);
    let list = list_items(db, export_input)?;

    let mut out = String::from(
        "name,sku,hsn_sac,unit_code,tax_rate_bps,sale_price,purchase_price,is_service,track_stock,reorder_level,tax_inclusive,is_active,category,brand,mrp,mrp_inclusive,alternate_units,barcodes\n",
    );
    for item in list.items {
        let alternates = item
            .alternate_units
            .iter()
            .map(|u| format!("{}:{}", u.unit_code, u.conversion_ratio_thousandths))
            .collect::<Vec<_>>()
            .join("|");
        let barcodes = item
            .barcodes
            .iter()
            .filter(|b| b.is_active)
            .map(|b| b.barcode.clone())
            .collect::<Vec<_>>()
            .join("|");
        let cells = [
            item.name,
            item.sku.unwrap_or_default(),
            item.hsn_sac_code.unwrap_or_default(),
            item.unit_code,
            item.tax_rate_bps.map(|v| v.to_string()).unwrap_or_default(),
            item.sale_price,
            item.purchase_price,
            if item.is_service { "true" } else { "false" }.into(),
            if item.track_stock { "true" } else { "false" }.into(),
            item.reorder_level.to_string(),
            if item.tax_inclusive { "true" } else { "false" }.into(),
            if item.is_active { "true" } else { "false" }.into(),
            item.category.unwrap_or_default(),
            item.brand.unwrap_or_default(),
            item.mrp,
            if item.mrp_inclusive { "true" } else { "false" }.into(),
            alternates,
            barcodes,
        ];
        let line: Vec<String> = cells.iter().map(|c| csv_escape(c)).collect();
        out.push_str(&line.join(","));
        out.push('\n');
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> (tempfile::TempDir, Database) {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::open(&dir.path().join("billing.sqlite")).unwrap();
        (dir, db)
    }

    #[test]
    fn crud_hsn_units_tax_and_audit() {
        let (_dir, db) = test_db();
        let units = list_units(&db, true).unwrap();
        assert!(units.iter().any(|u| u.code == "NOS"));

        let custom_unit = create_unit(
            &db,
            CreateUnitInput {
                code: "BND".into(),
                description: "Bundles Custom".into(),
            },
        )
        .unwrap();
        assert_eq!(custom_unit.code, "BND");

        let rates = list_tax_rates(&db).unwrap();
        assert!(rates.iter().any(|r| r.id == "tr-18" && r.rate_bps == 1800));

        let hsn_list = search_hsn_sac(&db, Some("8471".into()), Some("goods".into())).unwrap();
        assert_eq!(hsn_list.len(), 1);
        let hsn_id = hsn_list[0].id.clone();

        let custom_hsn = create_hsn_sac(
            &db,
            CreateHsnSacInput {
                code: "7318".into(),
                description: "Screws, bolts, nuts".into(),
                item_type: "goods".into(),
                default_rate_id: Some("tr-18".into()),
            },
        )
        .unwrap();
        assert_eq!(custom_hsn.default_rate_bps, Some(1800));

        // Taxable item without HSN fails policy check
        let missing_hsn = create_item(
            &db,
            ItemInput {
                name: "Widget".into(),
                sku: Some("WDG-01".into()),
                hsn_sac_id: None,
                unit_code: "NOS".into(),
                tax_rate_id: Some("tr-18".into()),
                sale_price: "100.00".into(),
                purchase_price: "60.00".into(),
                is_service: false,
                track_stock: true,
                reorder_level: 10,
                tax_inclusive: false,
                category: None,
                brand: None,
                mrp: None,
                mrp_inclusive: None,
                alternate_units: None,
                barcodes: None,
                parent_item_id: None,
                variant_attributes: None,
            },
        )
        .unwrap_err();
        assert!(missing_hsn.fields.unwrap().contains_key("hsn_sac_id"));

        // Create item
        let item = create_item(
            &db,
            ItemInput {
                name: "Widget Pro".into(),
                sku: Some("WDG-01".into()),
                hsn_sac_id: Some(hsn_id),
                unit_code: "NOS".into(),
                tax_rate_id: Some("tr-18".into()),
                sale_price: "250.50".into(),
                purchase_price: "180.00".into(),
                is_service: false,
                track_stock: true,
                reorder_level: 5,
                tax_inclusive: true,
                category: None,
                brand: None,
                mrp: None,
                mrp_inclusive: None,
                alternate_units: None,
                barcodes: None,
                parent_item_id: None,
                variant_attributes: None,
            },
        )
        .unwrap();
        assert_eq!(item.sale_price, "250.50");
        assert_eq!(item.tax_rate_bps, Some(1800));

        // Update tax rate to 5%
        let updated = update_item(
            &db,
            item.id.clone(),
            ItemInput {
                name: "Widget Pro".into(),
                sku: Some("WDG-01".into()),
                hsn_sac_id: Some(custom_hsn.id),
                unit_code: "NOS".into(),
                tax_rate_id: Some("tr-5".into()),
                sale_price: "250.50".into(),
                purchase_price: "180.00".into(),
                is_service: false,
                track_stock: true,
                reorder_level: 5,
                tax_inclusive: true,
                category: None,
                brand: None,
                mrp: None,
                mrp_inclusive: None,
                alternate_units: None,
                barcodes: None,
                parent_item_id: None,
                variant_attributes: None,
            },
        )
        .unwrap();
        assert_eq!(updated.tax_rate_bps, Some(500));

        // Deactivate & restore
        let deact = deactivate_item(&db, item.id.clone()).unwrap();
        assert!(!deact.is_active);
        let rest = restore_item(&db, item.id.clone()).unwrap();
        assert!(rest.is_active);
    }

    #[test]
    fn items_csv_dry_run_commit_and_export() {
        let (_dir, db) = test_db();
        let bad_csv = "name,sku,hsn_sac,unit_code,tax_rate_bps,sale_price,purchase_price,is_service,track_stock\nBolt,BLT-1,9999,NOS,1800,10.00,5.00,false,true\n";
        let preview = preview_items_csv_import(&db, bad_csv.as_bytes().to_vec()).unwrap();
        assert_eq!(preview.error_rows, 1);
        assert!(preview.rows[0].errors.contains_key("hsn_sac"));

        let good_csv = "name,sku,hsn_sac,unit_code,tax_rate_bps,sale_price,purchase_price,is_service,track_stock,reorder_level,tax_inclusive\nLaptop,LTP-1,8471,NOS,1800,55000.00,45000.00,false,true,3,false\nConsulting,SVC-1,9983,NOS,1800,2000.00,0.00,true,false,0,false\n";
        let committed = commit_items_csv_import(&db, good_csv.as_bytes().to_vec()).unwrap();
        assert_eq!(committed.imported_count, 2);
        {
            let conn = db.0.lock().unwrap();
            // Each imported row gets its own items audit entry inside the
            // import transaction, plus one csv_import summary entry.
            let item_audit: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM audit_log WHERE entity = 'items' AND action = 'create'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(item_audit, 2);
            let (import_count, after_json): (i64, String) = conn
                .query_row(
                    "SELECT COUNT(*), MAX(after_json) FROM audit_log WHERE entity = 'csv_import' AND action = 'create'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(import_count, 1);
            let after: serde_json::Value = serde_json::from_str(&after_json).unwrap();
            assert_eq!(after["imported_count"], 2);
        }

        let exported = export_items_csv(
            &db,
            ListItemsInput {
                search: None,
                item_type: None,
                active_filter: Some("active".into()),
                low_stock_only: None,
                sort_by: None,
                sort_dir: None,
                limit: None,
                offset: None,
            },
        )
        .unwrap();
        assert!(exported.contains("Laptop,LTP-1,8471,NOS,1800,55000.00"));
        assert!(exported.contains("Consulting,SVC-1,9983,NOS,1800,2000.00"));
    }

    fn unit_item(db: &Database, name: &str) -> ItemInput {
        let hsn = search_hsn_sac(db, Some("8471".into()), None).unwrap()[0]
            .id
            .clone();
        ItemInput {
            name: name.into(),
            sku: None,
            hsn_sac_id: Some(hsn),
            unit_code: "PCS".into(),
            tax_rate_id: Some("tr-18".into()),
            sale_price: "10.00".into(),
            purchase_price: "8.00".into(),
            is_service: false,
            track_stock: true,
            reorder_level: 0,
            tax_inclusive: false,
            category: Some("Hardware".into()),
            brand: Some("Acme".into()),
            mrp: Some("15.00".into()),
            mrp_inclusive: Some(true),
            alternate_units: Some(vec![ItemUnitInput {
                unit_code: "CTN".into(),
                conversion_ratio_thousandths: 24_000,
            }]),
            barcodes: Some(vec!["8901234567890".into(), "ALT-1".into()]),
            parent_item_id: None,
            variant_attributes: None,
        }
    }

    #[test]
    fn item_master_depth_roundtrips_units_barcodes_and_attributes() {
        let (_dir, db) = test_db();
        let created = create_item(&db, unit_item(&db, "Carton item")).unwrap();
        assert_eq!(created.category.as_deref(), Some("Hardware"));
        assert_eq!(created.brand.as_deref(), Some("Acme"));
        assert_eq!(created.mrp, "15.00");
        assert!(created.mrp_inclusive);
        assert_eq!(created.alternate_units.len(), 1);
        assert_eq!(created.alternate_units[0].unit_code, "CTN");
        assert_eq!(
            created.alternate_units[0].conversion_ratio_thousandths,
            24_000
        );
        assert_eq!(created.barcodes.len(), 2);
        assert_eq!(created.barcodes[0].barcode, "8901234567890");

        // Barcode lookup finds the active item.
        let found = find_item_by_barcode(&db, "8901234567890".into())
            .unwrap()
            .unwrap();
        assert_eq!(found.id, created.id);
        assert!(
            find_item_by_barcode(&db, "unknown-code".into())
                .unwrap()
                .is_none()
        );

        // CSV round-trip keeps the new fields and remains importable.
        let exported = export_items_csv(
            &db,
            ListItemsInput {
                search: None,
                item_type: None,
                active_filter: Some("all".into()),
                low_stock_only: None,
                sort_by: None,
                sort_dir: None,
                limit: None,
                offset: None,
            },
        )
        .unwrap();
        assert!(exported.contains("Hardware,Acme,15.00,true,CTN:24000"));
        let preview = preview_items_csv_import(&db, exported.as_bytes().to_vec()).unwrap();
        // Re-importing the same SKUs is not the point; the header parses.
        assert!(preview.total_rows >= 1);
    }

    #[test]
    fn duplicate_active_barcode_is_rejected() {
        let (_dir, db) = test_db();
        let first = create_item(&db, unit_item(&db, "First")).unwrap();
        let mut second = unit_item(&db, "Second");
        second.barcodes = Some(vec!["8901234567890".into()]);
        let err = create_item(&db, second).unwrap_err();
        assert_eq!(err.code, "DUPLICATE_BARCODE");

        // Retiring the first item frees the code for another active item.
        deactivate_item(&db, first.id.clone()).unwrap();
        let mut third = unit_item(&db, "Third");
        third.barcodes = Some(vec!["8901234567890".into()]);
        assert!(create_item(&db, third).is_ok());
    }

    #[test]
    fn bulk_update_applies_only_supplied_fields() {
        let (_dir, db) = test_db();
        let item = create_item(&db, unit_item(&db, "Bulkly")).unwrap();
        let result = bulk_update_items(
            &db,
            BulkUpdateItemsInput {
                item_ids: vec![item.id.clone()],
                sale_price: Some("12.50".into()),
                purchase_price: None,
                tax_rate_id: None,
                category: Some("".into()),
                brand: None,
            },
        )
        .unwrap();
        assert_eq!(result.updated_count, 1);
        let reloaded = get_item(&db, item.id.clone()).unwrap();
        assert_eq!(reloaded.sale_price, "12.50");
        assert_eq!(reloaded.purchase_price, "8.00");
        assert!(reloaded.category.is_none(), "empty category clears it");

        let empty = bulk_update_items(
            &db,
            BulkUpdateItemsInput {
                item_ids: vec![item.id],
                sale_price: None,
                purchase_price: None,
                tax_rate_id: None,
                category: None,
                brand: None,
            },
        );
        assert!(empty.is_err(), "a no-op bulk edit must be rejected");
    }

    #[test]
    fn hsn_rate_history_resolves_by_effective_date() {
        let (_dir, db) = test_db();
        let hsn = search_hsn_sac(&db, Some("8471".into()), None).unwrap()[0]
            .id
            .clone();
        // A later rate change is recorded from 2026-01-01.
        set_hsn_rate(
            &db,
            SetHsnRateInput {
                hsn_sac_id: hsn.clone(),
                tax_rate_id: "tr-5".into(),
                effective_from: "2026-01-01".into(),
            },
        )
        .unwrap();
        let history = list_hsn_rate_history(&db, hsn.clone()).unwrap();
        assert!(
            history
                .iter()
                .any(|h| h.effective_from == "2026-01-01" && h.tax_rate_id == "tr-5")
        );
    }

    #[test]
    fn hsn_min_digits_gates_the_finder() {
        let (_dir, db) = test_db();
        {
            let conn = db.0.lock().unwrap();
            conn.execute(
                "INSERT INTO business_profile (
                    id, legal_name, registration_type, is_active, device_id, created_at, updated_at
                 ) VALUES ('biz-hsn', 'HSN Gate', 'regular', 1, 'dev',
                           '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z')",
                [],
            )
            .unwrap();
            conn.execute(
                "UPDATE business_profile SET hsn_min_digits = 6 WHERE id = 'biz-hsn'",
                [],
            )
            .unwrap();
        }
        let results = search_hsn_sac(&db, None, None).unwrap();
        assert!(
            results.iter().all(|h| h.code.len() >= 6),
            "codes shorter than the configured minimum must be filtered"
        );
        let err = create_hsn_sac(
            &db,
            CreateHsnSacInput {
                code: "8471".into(),
                description: "Too short".into(),
                item_type: "goods".into(),
                default_rate_id: None,
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR");
    }
}
