// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Dynamic invoice template settings, accent color, default signature/branding
//! metadata, saved template presets, and per-document template/media overrides.

use crate::{
    db::Database,
    services::{
        AppError,
        audit::record_audit,
        setup::{embedded_signature, is_valid_image_data_url, is_valid_template_id},
    },
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::BTreeMap;

const ACCENT_COLOR_KEY: &str = "sales.invoice_accent_color";
const DEFAULT_TEMPLATE_KEY: &str = "sales.invoice_template";
const EXTRA_PROFILE_KEY: &str = "business.extra_profile_json";
const SAVED_PRESETS_KEY: &str = "sales.saved_template_presets";
const MAX_META_JSON_BYTES: usize = 256 * 1024;
const DEFAULT_ACCENT_COLOR: &str = "#1D4ED8";
const DEFAULT_DECLARATION: &str = "We declare that this invoice shows the actual price of the goods described and that all particulars are true and correct.";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ExtraProfileMeta {
    website: Option<String>,
    bank_account_holder: Option<String>,
    bank_account_type: Option<String>,
    country_of_supply: Option<String>,
    default_declaration: Option<String>,
    default_jurisdiction_text: Option<String>,
    default_cheque_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct TemplateDesignSettingsDto {
    pub default_sales_template: String,
    pub accent_color: String,
    pub signature_data_url: Option<String>,
    pub website: Option<String>,
    pub bank_account_holder: Option<String>,
    pub bank_account_type: Option<String>,
    pub country_of_supply: String,
    pub default_declaration: String,
    pub default_jurisdiction_text: String,
    pub default_cheque_note: String,
    pub saved_presets_json: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SaveTemplateDesignSettingsInput {
    pub default_sales_template: String,
    pub accent_color: String,
    pub website: Option<String>,
    pub bank_account_holder: Option<String>,
    pub bank_account_type: Option<String>,
    pub country_of_supply: Option<String>,
    pub default_declaration: Option<String>,
    pub default_jurisdiction_text: Option<String>,
    pub default_cheque_note: Option<String>,
    pub saved_presets_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct DocumentTemplateConfigDto {
    pub id: String,
    pub doc_scope: String,
    pub doc_id: String,
    pub template_id: String,
    pub accent_color: Option<String>,
    pub document_title: Option<String>,
    pub meta_json: String,
    pub logo_mode: String,
    pub logo_data_url: Option<String>,
    pub signature_mode: String,
    pub signature_data_url: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SaveDocumentTemplateConfigInput {
    /// `"sales"` | `"purchase"`
    pub doc_scope: String,
    pub doc_id: String,
    pub template_id: String,
    pub accent_color: Option<String>,
    pub document_title: Option<String>,
    pub meta_json: String,
    /// `"default"` | `"custom"` | `"hidden"`
    pub logo_mode: String,
    pub logo_data_url: Option<String>,
    /// `"default"` | `"custom"` | `"hidden"`
    pub signature_mode: String,
    pub signature_data_url: Option<String>,
}

macro_rules! layout_ids {
    ($($variant:ident => $id:literal),+ $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
        pub enum LayoutId { $(#[serde(rename = $id)] $variant),+ }

        impl LayoutId {
            fn as_str(self) -> &'static str { match self { $(Self::$variant => $id),+ } }
        }
        impl rusqlite::types::FromSql for LayoutId {
            fn column_result(value: rusqlite::types::ValueRef<'_>) -> rusqlite::types::FromSqlResult<Self> {
                match value.as_str()? { $($id => Ok(Self::$variant),)+ _ => Err(rusqlite::types::FromSqlError::InvalidType) }
            }
        }
    };
}
layout_ids! {
    TaxGstBill => "LAY-TGB", TaxInvoiceFormat => "LAY-TIF", Classic => "LAY-CLS",
    ModernBlue => "LAY-MBL", ConstructionWork => "LAY-CWI", Proforma => "LAY-PRF",
    Quotation => "LAY-QTN", DeliveryChallan => "LAY-DLC", PurchaseOrder => "LAY-PUR",
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LayoutDefaultOwner {
    Business(String),
    Party(String),
}

impl LayoutDefaultOwner {
    fn target(&self) -> (&'static str, &str) {
        match self {
            Self::Business(id) => ("business_profile", id),
            Self::Party(id) => ("parties", id),
        }
    }
}
fn owner_not_found() -> AppError {
    AppError {
        code: "NOT_FOUND".into(),
        message: "Business or party not found.".into(),
        fields: None,
    }
}
pub fn get_layout_default(
    db: &Database,
    owner: LayoutDefaultOwner,
) -> Result<Option<LayoutId>, AppError> {
    let (table, id) = owner.target();
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    conn.query_row(
        &format!("SELECT default_layout_id FROM {table} WHERE id=?1"),
        [id],
        |r| r.get(0),
    )
    .optional()
    .map_err(|_| AppError::internal("layout_default_read"))?
    .ok_or_else(owner_not_found)
}
pub fn set_layout_default(
    db: &Database,
    owner: LayoutDefaultOwner,
    layout_id: Option<LayoutId>,
) -> Result<(), AppError> {
    let (table, id) = owner.target();
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("layout_default_tx"))?;
    let previous: Option<Option<String>> = tx
        .query_row(
            &format!("SELECT default_layout_id FROM {table} WHERE id=?1"),
            [id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("layout_default_read"))?;
    let Some(previous) = previous else {
        return Err(owner_not_found());
    };
    let count = tx
        .execute(
            &format!("UPDATE {table} SET default_layout_id=?1 WHERE id=?2"),
            params![layout_id.map(LayoutId::as_str), id],
        )
        .map_err(|_| AppError::internal("layout_default_write"))?;
    if count == 0 {
        return Err(owner_not_found());
    }
    let before_json = serde_json::json!({ "default_layout_id": previous }).to_string();
    let after_json =
        serde_json::json!({ "default_layout_id": layout_id.map(LayoutId::as_str) }).to_string();
    record_audit(
        &tx,
        table,
        id,
        "update",
        Some(&dev_id),
        Some(&before_json),
        Some(&after_json),
        &dev_id,
    )
    .map_err(|_| AppError::internal("layout_default_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("layout_default_commit"))?;
    Ok(())
}

#[derive(Debug, Clone, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum LayoutDocument {
    Sales(String),
    Purchase(String),
}

/// The document snapshot, not a resolved preference or a later print override.
pub fn get_document_layout(
    db: &Database,
    document: LayoutDocument,
) -> Result<Option<LayoutId>, AppError> {
    let (table, id) = match document {
        LayoutDocument::Sales(id) => ("sales_invoices", id),
        LayoutDocument::Purchase(id) => ("purchase_bills", id),
    };
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    conn.query_row(
        &format!("SELECT layout_id FROM {table} WHERE id=?1"),
        [id],
        |r| r.get(0),
    )
    .optional()
    .map_err(|_| AppError::internal("document_layout_read"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Document not found.".into(),
        fields: None,
    })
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

fn is_valid_hex_color(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
}

fn device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

fn read_meta_string(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT value FROM app_meta WHERE key = ?1", [key], |r| {
        r.get::<_, String>(0)
    })
    .optional()
}

fn upsert_meta_string(tx: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn validate_json_object(raw: &str, field: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok("{}".to_owned());
    }
    if trimmed.len() > MAX_META_JSON_BYTES {
        let mut fields = BTreeMap::new();
        fields.insert(
            field.into(),
            "Template configuration exceeds size limit.".into(),
        );
        return Err(validation_error(
            fields,
            "Template configuration exceeds size limit.",
        ));
    }
    let parsed: serde_json::Value = serde_json::from_str(trimmed).map_err(|_| {
        let mut fields = BTreeMap::new();
        fields.insert(
            field.into(),
            "Template configuration must be valid JSON.".into(),
        );
        validation_error(fields, "Invalid template configuration JSON.")
    })?;
    if !parsed.is_object() {
        let mut fields = BTreeMap::new();
        fields.insert(
            field.into(),
            "Template configuration must be a JSON object.".into(),
        );
        return Err(validation_error(
            fields,
            "Invalid template configuration JSON.",
        ));
    }
    Ok(trimmed.to_owned())
}

pub fn get_template_design_settings(db: &Database) -> Result<TemplateDesignSettingsDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let default_sales_template = read_meta_string(&conn, DEFAULT_TEMPLATE_KEY)
        .map_err(|_| AppError::internal("tpl_settings_read"))?
        .filter(|id| is_valid_template_id(id))
        .unwrap_or_else(|| "classic".to_owned());
    let accent_color = read_meta_string(&conn, ACCENT_COLOR_KEY)
        .map_err(|_| AppError::internal("tpl_color_read"))?
        .filter(|c| is_valid_hex_color(c))
        .unwrap_or_else(|| DEFAULT_ACCENT_COLOR.to_owned());
    let signature_data_url =
        embedded_signature(&conn).map_err(|_| AppError::internal("tpl_sig_read"))?;
    let extra_raw = read_meta_string(&conn, EXTRA_PROFILE_KEY)
        .map_err(|_| AppError::internal("tpl_extra_read"))?;
    let extra: ExtraProfileMeta = extra_raw
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let saved_presets_json = read_meta_string(&conn, SAVED_PRESETS_KEY)
        .map_err(|_| AppError::internal("tpl_presets_read"))?
        .filter(|s| serde_json::from_str::<serde_json::Value>(s).is_ok_and(|v| v.is_object()))
        .unwrap_or_else(|| "{}".to_owned());

    Ok(TemplateDesignSettingsDto {
        default_sales_template,
        accent_color,
        signature_data_url,
        website: extra.website,
        bank_account_holder: extra.bank_account_holder,
        bank_account_type: extra.bank_account_type,
        country_of_supply: extra
            .country_of_supply
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "India".to_owned()),
        default_declaration: extra
            .default_declaration
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_DECLARATION.to_owned()),
        default_jurisdiction_text: extra.default_jurisdiction_text.unwrap_or_default(),
        default_cheque_note: extra.default_cheque_note.unwrap_or_default(),
        saved_presets_json,
    })
}

pub fn save_template_design_settings(
    db: &Database,
    input: SaveTemplateDesignSettingsInput,
) -> Result<TemplateDesignSettingsDto, AppError> {
    let mut fields = BTreeMap::new();
    let template_id = input.default_sales_template.trim().to_owned();
    if !is_valid_template_id(&template_id) {
        fields.insert(
            "default_sales_template".into(),
            "Select a supported invoice template.".into(),
        );
    }
    let accent = input.accent_color.trim().to_uppercase();
    if !is_valid_hex_color(&accent) {
        fields.insert(
            "accent_color".into(),
            "Enter a valid hex accent color (e.g. #1D4ED8).".into(),
        );
    }
    let presets = validate_json_object(
        input.saved_presets_json.as_deref().unwrap_or("{}"),
        "saved_presets_json",
    )?;
    if !fields.is_empty() {
        return Err(validation_error(
            fields,
            "Please fix invalid template design settings.",
        ));
    }

    let extra = ExtraProfileMeta {
        website: opt_trimmed(input.website),
        bank_account_holder: opt_trimmed(input.bank_account_holder),
        bank_account_type: opt_trimmed(input.bank_account_type),
        country_of_supply: opt_trimmed(input.country_of_supply).or_else(|| Some("India".into())),
        default_declaration: opt_trimmed(input.default_declaration),
        default_jurisdiction_text: opt_trimmed(input.default_jurisdiction_text),
        default_cheque_note: opt_trimmed(input.default_cheque_note),
    };
    let extra_json =
        serde_json::to_string(&extra).map_err(|_| AppError::internal("tpl_extra_serialize"))?;

    {
        let mut conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        let dev_id = device_id(&conn)?;
        let tx = conn
            .transaction()
            .map_err(|_| AppError::internal("tpl_settings_tx"))?;

        upsert_meta_string(&tx, DEFAULT_TEMPLATE_KEY, &template_id)
            .map_err(|_| AppError::internal("tpl_settings_write"))?;
        upsert_meta_string(&tx, ACCENT_COLOR_KEY, &accent)
            .map_err(|_| AppError::internal("tpl_color_write"))?;
        upsert_meta_string(&tx, EXTRA_PROFILE_KEY, &extra_json)
            .map_err(|_| AppError::internal("tpl_extra_write"))?;
        upsert_meta_string(&tx, SAVED_PRESETS_KEY, &presets)
            .map_err(|_| AppError::internal("tpl_presets_write"))?;

        record_audit(
            &tx,
            "app_meta",
            SAVED_PRESETS_KEY,
            "update",
            Some(&dev_id),
            None,
            Some(
                &serde_json::json!({
                    "default_sales_template": template_id,
                    "accent_color": accent,
                })
                .to_string(),
            ),
            &dev_id,
        )
        .map_err(|_| AppError::internal("tpl_settings_audit"))?;

        tx.commit()
            .map_err(|_| AppError::internal("tpl_settings_commit"))?;
    }

    get_template_design_settings(db)
}

pub fn get_document_template_config(
    db: &Database,
    doc_scope: String,
    doc_id: String,
) -> Result<Option<DocumentTemplateConfigDto>, AppError> {
    let scope = doc_scope.trim();
    if !matches!(scope, "sales" | "purchase") {
        let mut fields = BTreeMap::new();
        fields.insert(
            "doc_scope".into(),
            "doc_scope must be 'sales' or 'purchase'.".into(),
        );
        return Err(validation_error(fields, "Invalid document scope."));
    }
    let clean_id = doc_id.trim();
    if clean_id.is_empty() {
        return Ok(None);
    }

    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    conn.query_row(
        "SELECT id, doc_scope, doc_id, template_id, accent_color, document_title,
                meta_json, logo_mode, logo_data_url, signature_mode, signature_data_url, updated_at
         FROM document_template_configs
         WHERE doc_scope = ?1 AND doc_id = ?2",
        params![scope, clean_id],
        |r| {
            Ok(DocumentTemplateConfigDto {
                id: r.get(0)?,
                doc_scope: r.get(1)?,
                doc_id: r.get(2)?,
                template_id: r.get(3)?,
                accent_color: r.get(4)?,
                document_title: r.get(5)?,
                meta_json: r.get(6)?,
                logo_mode: r.get(7)?,
                logo_data_url: r.get(8)?,
                signature_mode: r.get(9)?,
                signature_data_url: r.get(10)?,
                updated_at: r.get(11)?,
            })
        },
    )
    .optional()
    .map_err(|_| AppError::internal("doc_tpl_read"))
}

pub fn save_document_template_config(
    db: &Database,
    input: SaveDocumentTemplateConfigInput,
) -> Result<DocumentTemplateConfigDto, AppError> {
    let mut fields = BTreeMap::new();
    let scope = input.doc_scope.trim().to_owned();
    if !matches!(scope.as_str(), "sales" | "purchase") {
        fields.insert(
            "doc_scope".into(),
            "doc_scope must be 'sales' or 'purchase'.".into(),
        );
    }
    let doc_id = input.doc_id.trim().to_owned();
    if doc_id.is_empty() {
        fields.insert("doc_id".into(), "Document ID is required.".into());
    }
    let template_id = input.template_id.trim().to_owned();
    if !is_valid_template_id(&template_id) {
        fields.insert(
            "template_id".into(),
            "Unsupported template selection.".into(),
        );
    }
    let accent_color = opt_trimmed(input.accent_color).map(|c| c.to_uppercase());
    if let Some(ref c) = accent_color
        && !is_valid_hex_color(c)
    {
        fields.insert(
            "accent_color".into(),
            "Accent color must be #RRGGBB.".into(),
        );
    }
    let logo_mode = input.logo_mode.trim().to_owned();
    if !matches!(logo_mode.as_str(), "default" | "custom" | "hidden") {
        fields.insert("logo_mode".into(), "Invalid logo mode.".into());
    }
    let signature_mode = input.signature_mode.trim().to_owned();
    if !matches!(signature_mode.as_str(), "default" | "custom" | "hidden") {
        fields.insert("signature_mode".into(), "Invalid signature mode.".into());
    }

    let logo_data_url = opt_trimmed(input.logo_data_url);
    if logo_mode == "custom" {
        match logo_data_url.as_deref() {
            Some(url) if is_valid_image_data_url(url) => {}
            _ => {
                fields.insert(
                    "logo_data_url".into(),
                    "Custom logo must be a valid PNG, JPEG, or WebP image (max 2 MB).".into(),
                );
            }
        }
    }
    let signature_data_url = opt_trimmed(input.signature_data_url);
    if signature_mode == "custom" {
        match signature_data_url.as_deref() {
            Some(url) if is_valid_image_data_url(url) => {}
            _ => {
                fields.insert(
                    "signature_data_url".into(),
                    "Custom signature must be a valid PNG, JPEG, or WebP image (max 2 MB).".into(),
                );
            }
        }
    }

    let meta_json = validate_json_object(&input.meta_json, "meta_json")?;
    let document_title = opt_trimmed(input.document_title);

    if !fields.is_empty() {
        return Err(validation_error(
            fields,
            "Invalid document template customization.",
        ));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let table_name = if scope == "sales" {
        "sales_invoices"
    } else {
        "purchase_bills"
    };
    let doc_exists: bool = conn
        .query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM {table_name} WHERE id = ?1)"),
            [&doc_id],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("doc_tpl_doc_exists"))?;
    if !doc_exists {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Target document was not found.".into(),
            fields: None,
        });
    }

    let dev_id = device_id(&conn)?;
    let now = chrono::Utc::now().to_rfc3339();
    let new_id = uuid::Uuid::now_v7().to_string();

    let clean_logo = if logo_mode == "custom" {
        logo_data_url
    } else {
        None
    };
    let clean_sig = if signature_mode == "custom" {
        signature_data_url
    } else {
        None
    };

    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("doc_tpl_tx"))?;
    tx.execute(
        "INSERT INTO document_template_configs (
            id, doc_scope, doc_id, template_id, accent_color, document_title,
            meta_json, logo_mode, logo_data_url, signature_mode, signature_data_url,
            device_id, created_at, updated_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)
        ON CONFLICT(doc_scope, doc_id) DO UPDATE SET
            template_id = excluded.template_id,
            accent_color = excluded.accent_color,
            document_title = excluded.document_title,
            meta_json = excluded.meta_json,
            logo_mode = excluded.logo_mode,
            logo_data_url = excluded.logo_data_url,
            signature_mode = excluded.signature_mode,
            signature_data_url = excluded.signature_data_url,
            updated_at = excluded.updated_at",
        params![
            new_id,
            scope,
            doc_id,
            template_id,
            accent_color,
            document_title,
            meta_json,
            logo_mode,
            clean_logo,
            signature_mode,
            clean_sig,
            dev_id,
            now
        ],
    )
    .map_err(|_| AppError::internal("doc_tpl_upsert"))?;

    // A locked document keeps its snapshot; its legacy print override remains editable.
    let table = if scope == "sales" {
        "sales_invoices"
    } else {
        "purchase_bills"
    };
    tx.execute(&format!("UPDATE {table} SET layout_id = (SELECT layout_id FROM print_layouts WHERE template_id=?1) WHERE id=?2 AND status='draft'"), params![template_id,doc_id]).map_err(|_| AppError::internal("doc_layout_update"))?;

    record_audit(
        &tx,
        "document_template_configs",
        &doc_id,
        "update",
        Some(&dev_id),
        None,
        Some(
            &serde_json::json!({
                "doc_scope": scope,
                "template_id": template_id,
                "logo_mode": logo_mode,
                "signature_mode": signature_mode,
            })
            .to_string(),
        ),
        &dev_id,
    )
    .map_err(|_| AppError::internal("doc_tpl_audit"))?;

    tx.commit()
        .map_err(|_| AppError::internal("doc_tpl_commit"))?;
    drop(conn);

    get_document_template_config(db, scope, doc_id)?
        .ok_or_else(|| AppError::internal("doc_tpl_reload"))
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
    fn template_design_settings_validate_and_persist() {
        let (_dir, db) = test_db();
        let initial = get_template_design_settings(&db).unwrap();
        assert_eq!(initial.default_sales_template, "classic");
        assert_eq!(initial.accent_color, "#1D4ED8");

        let bad_color = save_template_design_settings(
            &db,
            SaveTemplateDesignSettingsInput {
                default_sales_template: "tax_gst_bill".into(),
                accent_color: "not-a-color".into(),
                website: None,
                bank_account_holder: None,
                bank_account_type: None,
                country_of_supply: None,
                default_declaration: None,
                default_jurisdiction_text: None,
                default_cheque_note: None,
                saved_presets_json: None,
            },
        );
        assert!(bad_color.is_err());

        let saved = save_template_design_settings(
            &db,
            SaveTemplateDesignSettingsInput {
                default_sales_template: "tax_invoice_format".into(),
                accent_color: "#7c3aed".into(),
                website: Some("https://billify.in".into()),
                bank_account_holder: Some("Tectune Pvt Ltd".into()),
                bank_account_type: Some("Current".into()),
                country_of_supply: Some("India".into()),
                default_declaration: Some("Custom declaration".into()),
                default_jurisdiction_text: Some("Subject to Pune jurisdiction".into()),
                default_cheque_note: Some("Favor Tectune".into()),
                saved_presets_json: Some(r#"{"quotation":{"title":"Estimate Quote"}}"#.into()),
            },
        )
        .unwrap();
        assert_eq!(saved.default_sales_template, "tax_invoice_format");
        assert_eq!(saved.accent_color, "#7C3AED");
        assert_eq!(saved.website.as_deref(), Some("https://billify.in"));
        assert!(saved.saved_presets_json.contains("Estimate Quote"));
    }

    #[test]
    fn document_template_config_upserts_and_blocks_hard_delete() {
        let (_dir, db) = test_db();
        // Seed a minimal party, business, fy, series, and draft sales doc
        let conn = db.0.lock().unwrap();
        let dev_id: String = conn
            .query_row(
                "SELECT device_id FROM device_info WHERE singleton=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO business_profile (id, legal_name, registration_type, state_code, is_active, device_id, created_at, updated_at)
             VALUES ('b1', 'Test Co', 'regular', '27', 1, ?1, '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [&dev_id],
        ).unwrap();
        conn.execute(
            "INSERT INTO financial_years (id, label, start_date, end_date, is_active, is_locked, device_id, created_at, updated_at)
             VALUES ('fy1', '2026-27', '2026-04-01', '2027-03-31', 1, 0, ?1, '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [&dev_id],
        ).unwrap();
        conn.execute(
            "INSERT INTO document_series (id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at)
             VALUES ('ser1', 'quotation', 'QT', 1, 'fy1', ?1, '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [&dev_id],
        ).unwrap();
        conn.execute(
            "INSERT INTO parties (id, name, party_type, device_id, created_at, updated_at)
             VALUES ('p1', 'Buyer', 'customer', ?1, '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [&dev_id],
        ).unwrap();
        conn.execute(
            "INSERT INTO sales_invoices (id, doc_type, series_id, doc_date, financial_year_id, business_id, party_id, supplier_state_code, supplier_registration_type, party_name_snapshot, place_of_supply_state_code, document_kind, tax_regime, device_id, created_at, updated_at)
             VALUES ('inv1', 'quotation', 'ser1', '2026-05-01', 'fy1', 'b1', 'p1', '27', 'regular', 'Buyer', '27', 'tax_invoice', 'intra_state_sgst', ?1, '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [&dev_id],
        ).unwrap();
        drop(conn);

        let input = SaveDocumentTemplateConfigInput {
            doc_scope: "sales".into(),
            doc_id: "inv1".into(),
            template_id: "quotation".into(),
            accent_color: Some("#7C3AED".into()),
            document_title: Some("Quotation".into()),
            meta_json: r#"{"destination":"Pune","vehicle_no":"MH12AB1234"}"#.into(),
            logo_mode: "hidden".into(),
            logo_data_url: None,
            signature_mode: "default".into(),
            signature_data_url: None,
        };
        let saved = save_document_template_config(&db, input.clone()).unwrap();
        assert_eq!(saved.template_id, "quotation");
        assert_eq!(saved.logo_mode, "hidden");

        let document = LayoutDocument::Sales("inv1".into());
        assert_eq!(
            get_document_layout(&db, document.clone()).unwrap(),
            Some(LayoutId::Quotation)
        );
        db.0.lock()
            .unwrap()
            .execute(
                "UPDATE sales_invoices SET status='issued' WHERE id='inv1'",
                [],
            )
            .unwrap();
        let mut changed = input;
        changed.template_id = "classic".into();
        assert_eq!(
            save_document_template_config(&db, changed)
                .unwrap()
                .template_id,
            "classic"
        );
        assert_eq!(
            get_document_layout(&db, document).unwrap(),
            Some(LayoutId::Quotation)
        );

        let conn = db.0.lock().unwrap();
        let del = conn.execute(
            "DELETE FROM document_template_configs WHERE doc_id = 'inv1'",
            [],
        );
        assert!(del.is_err());
    }

    #[test]
    fn set_layout_default_records_audit_for_business_and_party() {
        let (_dir, db) = test_db();
        let conn = db.0.lock().unwrap();
        let dev_id: String = conn
            .query_row(
                "SELECT device_id FROM device_info WHERE singleton=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute(
            "INSERT INTO business_profile (id, legal_name, registration_type, state_code, is_active, device_id, created_at, updated_at)
             VALUES ('b1', 'Test Co', 'regular', '27', 1, ?1, '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [&dev_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO parties (id, name, party_type, device_id, created_at, updated_at)
             VALUES ('p1', 'Buyer', 'customer', ?1, '2026-04-01T00:00:00Z', '2026-04-01T00:00:00Z')",
            [&dev_id],
        )
        .unwrap();
        drop(conn);

        set_layout_default(
            &db,
            LayoutDefaultOwner::Business("b1".into()),
            Some(LayoutId::ModernBlue),
        )
        .unwrap();
        set_layout_default(
            &db,
            LayoutDefaultOwner::Party("p1".into()),
            Some(LayoutId::Quotation),
        )
        .unwrap();

        let conn = db.0.lock().unwrap();
        let (entity, entity_id, action, before, after): (
            String,
            String,
            String,
            Option<String>,
            Option<String>,
        ) = conn
            .query_row(
                "SELECT entity, entity_id, action, before_json, after_json FROM audit_log
                 WHERE entity = 'business_profile' AND entity_id = 'b1' ORDER BY at DESC, id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(entity, "business_profile");
        assert_eq!(entity_id, "b1");
        assert_eq!(action, "update");
        let before: serde_json::Value = serde_json::from_str(&before.unwrap()).unwrap();
        let after: serde_json::Value = serde_json::from_str(&after.unwrap()).unwrap();
        assert!(before["default_layout_id"].is_null());
        assert_eq!(after["default_layout_id"], "LAY-MBL");

        let (entity, entity_id, action): (String, String, String) = conn
            .query_row(
                "SELECT entity, entity_id, action FROM audit_log
                 WHERE entity = 'parties' AND entity_id = 'p1' ORDER BY at DESC, id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(entity, "parties");
        assert_eq!(entity_id, "p1");
        assert_eq!(action, "update");

        // Clearing a default is also audited with the prior value as before.
        drop(conn);
        set_layout_default(&db, LayoutDefaultOwner::Business("b1".into()), None).unwrap();
        let conn = db.0.lock().unwrap();
        let (before, after): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT before_json, after_json FROM audit_log
                 WHERE entity = 'business_profile' AND entity_id = 'b1' ORDER BY at DESC, id DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let before: serde_json::Value = serde_json::from_str(&before.unwrap()).unwrap();
        let after: serde_json::Value = serde_json::from_str(&after.unwrap()).unwrap();
        assert_eq!(before["default_layout_id"], "LAY-MBL");
        assert!(after["default_layout_id"].is_null());
        drop(conn);

        // Unknown owner is rejected and writes no extra audit row.
        assert!(
            set_layout_default(
                &db,
                LayoutDefaultOwner::Business("missing".into()),
                Some(LayoutId::Classic),
            )
            .is_err()
        );
        let conn = db.0.lock().unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM audit_log WHERE entity_id = 'missing'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
    }
}
