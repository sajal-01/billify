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

const MAX_CSV_BYTES: usize = 5 * 1024 * 1024;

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
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListItemsInput {
    pub search: Option<String>,
    /// `"all"` | `"goods"` | `"services"`
    pub item_type: Option<String>,
    /// `"active"` | `"inactive"` | `"all"`
    pub active_filter: Option<String>,
    pub low_stock_only: Option<bool>,
    /// `"name"` | `"sku"` | `"sale_price"` | `"purchase_price"` | `"created_at"`
    pub sort_by: Option<String>,
    /// `"asc"` | `"desc"`
    pub sort_dir: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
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
    if !(4..=8).contains(&code.len()) || !code.bytes().all(|b| b.is_ascii_digit()) {
        fields.insert("code".into(), "HSN/SAC code must be 4 to 8 digits.".into());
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
    })
}

const ITEM_SELECT_SQL: &str = "SELECT
    i.id, i.name, i.sku, i.hsn_sac_id, h.code,
    i.unit_code, u.description,
    i.tax_rate_id, t.rate_bps, t.cess_bps, t.description,
    i.sale_price_paise, i.purchase_price_paise,
    i.is_service, i.track_stock, i.reorder_level, i.tax_inclusive,
    i.is_active, i.deleted_at, i.created_at, i.updated_at
FROM items i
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
        is_active: r.get::<_, i64>(17)? != 0,
        deleted_at: r.get(18)?,
        created_at: r.get(19)?,
        updated_at: r.get(20)?,
    })
}

fn query_item_by_id(conn: &Connection, id: &str) -> Result<ItemDto, AppError> {
    let sql = format!("{ITEM_SELECT_SQL} WHERE i.id = ?1");
    conn.query_row(&sql, [id], map_item_row)
        .optional()
        .map_err(|_| AppError::internal("get_item"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Item not found.".into(),
            fields: None,
        })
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

fn insert_item_tx(
    tx: &Connection,
    v: &ValidatedItem,
    dev_id: &str,
    now: &str,
) -> Result<String, AppError> {
    check_duplicate_sku(tx, v.sku.as_deref(), None)?;
    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO items (
            id, name, sku, hsn_sac_id, unit_code, tax_rate_id,
            sale_price_paise, purchase_price_paise, is_service, track_stock,
            reorder_level, tax_inclusive, is_active, device_id, created_at, updated_at
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10,
            ?11, ?12, 1, ?13, ?14, ?14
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
        ],
    )
    .map_err(|_| AppError::internal("insert_item"))?;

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

    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE items SET
            name = ?1, sku = ?2, hsn_sac_id = ?3, unit_code = ?4, tax_rate_id = ?5,
            sale_price_paise = ?6, purchase_price_paise = ?7, is_service = ?8,
            track_stock = ?9, reorder_level = ?10, tax_inclusive = ?11, updated_at = ?12
         WHERE id = ?13",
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
            id,
        ],
    )
    .map_err(|_| AppError::internal("update_item_exec"))?;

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
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE items SET is_active = 0, deleted_at = ?1, updated_at = ?1 WHERE id = ?2",
        params![now, id],
    )
    .map_err(|_| AppError::internal("deactivate_item_exec"))?;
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
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE items SET is_active = 1, deleted_at = NULL, updated_at = ?1 WHERE id = ?2",
        params![now, id],
    )
    .map_err(|_| AppError::internal("restore_item_exec"))?;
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

    Ok(ListItemsResult {
        items,
        total: u32::try_from(total).unwrap_or(0),
    })
}

fn parse_csv(bytes: &[u8]) -> Result<Vec<Vec<String>>, AppError> {
    if bytes.is_empty() || bytes.len() > MAX_CSV_BYTES {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "CSV file must be between 1 byte and 5 MB.".into(),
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
        insert_item_tx(&tx, v, &dev_id, &now)?;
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
        "name,sku,hsn_sac,unit_code,tax_rate_bps,sale_price,purchase_price,is_service,track_stock,reorder_level,tax_inclusive,is_active\n",
    );
    for item in list.items {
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
}
