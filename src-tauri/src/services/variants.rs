// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Item variants (B06).
//!
//! A variant is an ordinary child item: it has its own SKU, barcode, price, tax
//! and stock movements. The parent is a catalogue row that groups children and
//! carries no stock of its own. That keeps every existing document, stock hook,
//! GST view and report working, and matches "variants are child items of a
//! parent, so existing stock, tax and reports keep working".
//!
//! One level only: a child cannot itself be a parent. The migration's triggers
//! enforce that independently of this service.

use crate::{
    db::Database,
    services::{
        AppError,
        audit::record_audit,
        catalog::{self, ItemInput, ItemVariantAttributeInput},
    },
};
use billing_core::{money_string, stock::quantity_string};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize, Type)]
pub struct VariantAxisInput {
    pub name: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct CreateVariantMatrixInput {
    pub parent_name: String,
    pub sku_prefix: String,
    pub hsn_sac_id: Option<String>,
    pub unit_code: String,
    pub tax_rate_id: Option<String>,
    pub sale_price: String,
    pub purchase_price: String,
    pub reorder_level: u32,
    pub tax_inclusive: bool,
    pub axes: Vec<VariantAxisInput>,
    /// Set a per-variant sale price override keyed by the generated SKU.
    #[serde(default)]
    pub price_overrides: Option<BTreeMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct VariantGridRow {
    pub item: catalog::ItemDto,
    pub on_hand: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct VariantGridDto {
    pub parent: catalog::ItemDto,
    pub variants: Vec<VariantGridRow>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListItemVariantsInput {
    pub parent_item_id: String,
    pub warehouse_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetItemVariantParentInput {
    pub item_id: String,
    pub parent_item_id: Option<String>,
}

fn field_err(field: &str, msg: &str) -> AppError {
    let mut fields = BTreeMap::new();
    fields.insert(field.into(), msg.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: msg.into(),
        fields: Some(fields),
    }
}

fn load_device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

/// Cartesian product of the axes, preserving the order the user entered.
fn combinations(axes: &[VariantAxisInput]) -> Vec<Vec<(String, String)>> {
    let mut out: Vec<Vec<(String, String)>> = vec![Vec::new()];
    for axis in axes {
        let mut next = Vec::with_capacity(out.len() * axis.values.len());
        for prefix in &out {
            for value in &axis.values {
                let mut row = prefix.clone();
                row.push((axis.name.clone(), value.clone()));
                next.push(row);
            }
        }
        out = next;
    }
    out
}

/// A stable SKU suffix such as `-M-BLUE` from the attribute values.
fn sku_suffix(values: &[String]) -> String {
    values
        .iter()
        .map(|v| {
            v.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
                .to_uppercase()
        })
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

pub fn create_variant_matrix(
    db: &Database,
    input: CreateVariantMatrixInput,
) -> Result<VariantGridDto, AppError> {
    let parent_name = input.parent_name.trim().to_owned();
    if parent_name.is_empty() {
        return Err(field_err("parent_name", "Enter the parent item name."));
    }
    let sku_prefix = input
        .sku_prefix
        .trim()
        .to_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>();
    if sku_prefix.is_empty() {
        return Err(field_err(
            "sku_prefix",
            "Enter a SKU prefix for the generated variants.",
        ));
    }
    if input.axes.is_empty() {
        return Err(field_err(
            "axes",
            "Add at least one attribute (size, colour, and so on).",
        ));
    }

    // Normalise and validate the axes before writing anything.
    let mut axes: Vec<VariantAxisInput> = Vec::new();
    for (idx, axis) in input.axes.iter().enumerate() {
        let name = axis.name.trim().to_owned();
        if name.is_empty() {
            return Err(field_err(
                &format!("axes.{idx}.name"),
                "Name each attribute.",
            ));
        }
        if axes.iter().any(|a| a.name.eq_ignore_ascii_case(&name)) {
            return Err(field_err(
                &format!("axes.{idx}.name"),
                "Each attribute appears once.",
            ));
        }
        let mut values: Vec<String> = Vec::new();
        for raw in &axis.values {
            let value = raw.trim().to_owned();
            if value.is_empty() {
                continue;
            }
            if values.iter().any(|v| v.eq_ignore_ascii_case(&value)) {
                return Err(field_err(
                    &format!("axes.{idx}.values"),
                    "Duplicate attribute value.",
                ));
            }
            values.push(value);
        }
        if values.is_empty() {
            return Err(field_err(
                &format!("axes.{idx}.values"),
                "Give each attribute at least one value.",
            ));
        }
        axes.push(VariantAxisInput { name, values });
    }

    let combos = combinations(&axes);
    if combos.is_empty() || combos.len() > 200 {
        return Err(field_err(
            "axes",
            "A variant matrix must have between 1 and 200 combinations.",
        ));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("variant_matrix_tx"))?;

    let parent_input = ItemInput {
        name: parent_name.clone(),
        sku: Some(sku_prefix.clone()),
        hsn_sac_id: input.hsn_sac_id.clone(),
        unit_code: input.unit_code.clone(),
        tax_rate_id: input.tax_rate_id.clone(),
        sale_price: input.sale_price.clone(),
        purchase_price: input.purchase_price.clone(),
        is_service: false,
        track_stock: true,
        reorder_level: 0,
        tax_inclusive: input.tax_inclusive,
        category: None,
        brand: None,
        mrp: None,
        mrp_inclusive: None,
        alternate_units: None,
        barcodes: None,
        parent_item_id: None,
        variant_attributes: None,
    };
    let parent = catalog::create_item_tx(&tx, parent_input, &dev_id, &now)?;

    let mut created = Vec::with_capacity(combos.len());
    for combo in &combos {
        let values: Vec<String> = combo.iter().map(|(_, v)| v.clone()).collect();
        let suffix = sku_suffix(&values);
        let sku = if suffix.is_empty() {
            format!("{sku_prefix}-{}", created.len() + 1)
        } else {
            format!("{sku_prefix}-{suffix}")
        };
        let sale_price = input
            .price_overrides
            .as_ref()
            .and_then(|map| map.get(&sku).cloned())
            .unwrap_or_else(|| input.sale_price.clone());
        let variant_input = ItemInput {
            name: format!("{parent_name} {}", values.join(" / ")),
            sku: Some(sku),
            hsn_sac_id: input.hsn_sac_id.clone(),
            unit_code: input.unit_code.clone(),
            tax_rate_id: input.tax_rate_id.clone(),
            sale_price,
            purchase_price: input.purchase_price.clone(),
            is_service: false,
            track_stock: true,
            reorder_level: input.reorder_level,
            tax_inclusive: input.tax_inclusive,
            category: None,
            brand: None,
            mrp: None,
            mrp_inclusive: None,
            alternate_units: None,
            barcodes: None,
            parent_item_id: Some(parent.id.clone()),
            variant_attributes: Some(
                combo
                    .iter()
                    .map(|(k, v)| ItemVariantAttributeInput {
                        attribute_name: k.clone(),
                        attribute_value: v.clone(),
                    })
                    .collect(),
            ),
        };
        created.push(catalog::create_item_tx(&tx, variant_input, &dev_id, &now)?);
    }

    record_audit(
        &tx,
        "items",
        &parent.id,
        "create",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "variant_matrix": true,
                "variant_count": created.len(),
                "axes": axes.iter().map(|a| a.name.clone()).collect::<Vec<_>>(),
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_variant_matrix"))?;

    tx.commit()
        .map_err(|_| AppError::internal("variant_matrix_commit"))?;

    let variants = created
        .iter()
        .map(|v| {
            Ok(VariantGridRow {
                item: catalog::query_item_by_id_pub(&conn, &v.id)?,
                on_hand: quantity_string(0),
            })
        })
        .collect::<Result<Vec<_>, AppError>>()?;
    Ok(VariantGridDto {
        parent: catalog::query_item_by_id_pub(&conn, &parent.id)?,
        variants,
    })
}

/// Lists a parent and its children with the derived on-hand per variant.
pub fn list_item_variants(
    db: &Database,
    input: ListItemVariantsInput,
) -> Result<VariantGridDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (warehouse_id, _) =
        crate::services::inventory::resolve_warehouse_pub(&conn, input.warehouse_id.as_deref())?;
    let parent = catalog::query_item_by_id_pub(&conn, input.parent_item_id.trim())?;

    let mut stmt = conn
        .prepare(
            "SELECT id FROM items
             WHERE parent_item_id = ?1 AND is_active = 1
             ORDER BY name COLLATE NOCASE",
        )
        .map_err(|_| AppError::internal("list_variants_prepare"))?;
    let ids: Vec<String> = stmt
        .query_map([&parent.id], |r| r.get(0))
        .map_err(|_| AppError::internal("list_variants_map"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::internal("list_variants_collect"))?;
    drop(stmt);

    let mut variants = Vec::with_capacity(ids.len());
    for id in ids {
        let item = catalog::query_item_by_id_pub(&conn, &id)?;
        let on_hand: i64 = conn
            .query_row(
                "SELECT COALESCE(SUM(
                    CASE WHEN direction = 'in' THEN quantity_thousandths
                         ELSE -quantity_thousandths END
                 ), 0)
                 FROM stock_movements WHERE item_id = ?1 AND warehouse_id = ?2",
                params![id, warehouse_id],
                |r| r.get(0),
            )
            .map_err(|_| AppError::internal("variant_on_hand"))?;
        variants.push(VariantGridRow {
            item,
            on_hand: quantity_string(on_hand),
        });
    }
    Ok(VariantGridDto { parent, variants })
}

/// Links an existing item to a parent, or clears the link only while the item
/// has no history. The trigger blocks re-parenting, so clearing is refused.
pub fn set_item_variant_parent(
    db: &Database,
    input: SetItemVariantParentInput,
) -> Result<catalog::ItemDto, AppError> {
    let item_id = input.item_id.trim().to_owned();
    let parent_id = input
        .parent_item_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = load_device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("variant_parent_tx"))?;

    let current: Option<(Option<String>, String)> = tx
        .query_row(
            "SELECT parent_item_id, unit_code FROM items WHERE id = ?1 AND is_active = 1",
            [&item_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("variant_parent_lookup"))?;
    let (existing_parent, unit_code) =
        current.ok_or_else(|| field_err("item_id", "Active item not found."))?;

    match (existing_parent.as_deref(), parent_id.as_deref()) {
        (Some(current), Some(next)) if current == next => {}
        (Some(_), _) => {
            return Err(field_err(
                "parent_item_id",
                "A variant's parent is fixed once saved; create a new item to change it.",
            ));
        }
        (None, Some(parent)) => {
            if parent == item_id {
                return Err(field_err(
                    "parent_item_id",
                    "An item cannot be its own parent.",
                ));
            }
            let parent_meta: Option<(String, Option<String>)> = tx
                .query_row(
                    "SELECT unit_code, parent_item_id FROM items WHERE id = ?1 AND is_active = 1",
                    [parent],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|_| AppError::internal("variant_parent_meta"))?;
            let (parent_unit, grandparent) = parent_meta
                .ok_or_else(|| field_err("parent_item_id", "Select an active parent item."))?;
            if grandparent.is_some() {
                return Err(field_err("parent_item_id", "Variants are one level deep."));
            }
            if parent_unit != unit_code {
                return Err(field_err(
                    "unit_code",
                    "A variant must use the same unit as its parent.",
                ));
            }
            tx.execute(
                "UPDATE items SET parent_item_id = ?1, updated_at = ?2 WHERE id = ?3",
                params![parent, now, item_id],
            )
            .map_err(|_| AppError::internal("variant_parent_update"))?;
        }
        (None, None) => {
            return Err(field_err(
                "parent_item_id",
                "Choose the parent item for this variant.",
            ));
        }
    }

    record_audit(
        &tx,
        "items",
        &item_id,
        "update",
        Some(&dev_id),
        Some(&serde_json::json!({ "parent_item_id": existing_parent }).to_string()),
        Some(&serde_json::json!({ "parent_item_id": parent_id }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_variant_parent"))?;

    tx.commit()
        .map_err(|_| AppError::internal("variant_parent_commit"))?;
    catalog::query_item_by_id_pub(&conn, &item_id)
}

/// Parent + children roll-up used by the stock summary: the summed on-hand and
/// analysis value of every active variant, for one godown. Derived from the
/// children's movements; the parent itself never holds stock.
#[derive(Debug, Clone, Serialize, Type)]
pub struct VariantRollupDto {
    pub parent_item_id: String,
    pub parent_item_name: String,
    pub child_count: u32,
    pub on_hand: String,
    pub stock_value: String,
}

pub fn get_variant_rollup(
    db: &Database,
    warehouse_id: Option<String>,
) -> Result<Vec<VariantRollupDto>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    rollup_with_conn(&conn, warehouse_id.as_deref())
}

/// Roll-up for an already-locked connection, shared with the stock summary.
pub(crate) fn rollup_with_conn(
    conn: &Connection,
    warehouse_id: Option<&str>,
) -> Result<Vec<VariantRollupDto>, AppError> {
    use billing_core::stock::{quantity_string, stock_valuation_paise};

    let (wh_id, _) = crate::services::inventory::resolve_warehouse_pub(conn, warehouse_id)?;
    let parents: Vec<(String, String)> = {
        let mut stmt = conn
            .prepare(
                "SELECT p.id, p.name FROM items p
                 WHERE p.is_active = 1
                   AND EXISTS (SELECT 1 FROM items c
                               WHERE c.parent_item_id = p.id AND c.is_active = 1)
                 ORDER BY p.name COLLATE NOCASE",
            )
            .map_err(|_| AppError::internal("variant_rollup_prepare"))?;
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| AppError::internal("variant_rollup_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("variant_rollup_collect"))?
    };

    let mut out = Vec::with_capacity(parents.len());
    for (parent_id, parent_name) in parents {
        let (mut on_hand, mut value) = (0i64, 0i64);
        let mut child_count = 0u32;
        let mut stmt = conn
            .prepare("SELECT id FROM items WHERE parent_item_id = ?1 AND is_active = 1")
            .map_err(|_| AppError::internal("variant_children_prepare"))?;
        let child_ids: Vec<String> = stmt
            .query_map([&parent_id], |r| r.get(0))
            .map_err(|_| AppError::internal("variant_children_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("variant_children_collect"))?;
        drop(stmt);
        for child_id in child_ids {
            child_count += 1;
            let (qty, wac) = (
                crate::services::inventory::get_stock_on_hand_in(conn, &child_id, Some(&wh_id))?
                    .max(0),
                crate::services::inventory::get_current_wac_in(conn, &child_id, Some(&wh_id))?,
            );
            on_hand += qty;
            value += stock_valuation_paise(qty, wac);
        }
        out.push(VariantRollupDto {
            parent_item_id: parent_id,
            parent_item_name: parent_name,
            child_count,
            on_hand: quantity_string(on_hand),
            stock_value: money_string(value),
        });
    }
    Ok(out)
}
