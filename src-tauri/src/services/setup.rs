// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! First-run setup and business profile management services.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};
use billing_core::gstin::{is_valid_gst_state_code, validate_gstin, validate_pan};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{collections::BTreeMap, path::Path};

const MAX_LOGO_BYTES: usize = 2 * 1024 * 1024; // 2 MiB
const EMBEDDED_SIGNATURE_KEY: &str = "business.signature_data_url";

pub(crate) fn is_valid_template_id(id: &str) -> bool {
    matches!(
        id,
        "tax_gst_bill"
            | "tax_invoice_format"
            | "construction_work"
            | "proforma_invoice"
            | "quotation"
            | "delivery_challan"
            | "purchase_order"
            | "classic"
            | "modern_blue"
    )
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct SetupStatus {
    pub is_complete: bool,
    pub business_id: Option<String>,
    pub financial_year_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct StateOption {
    pub code: String,
    pub name: String,
    pub is_ut: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct DocumentSeriesDto {
    pub id: String,
    pub doc_type: String,
    pub prefix: String,
    pub next_number: u32,
    pub financial_year_id: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct FinancialYearDto {
    pub id: String,
    pub label: String,
    pub start_date: String,
    pub end_date: String,
    pub is_active: bool,
    pub is_locked: bool,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BusinessProfileDto {
    pub id: String,
    pub legal_name: String,
    pub trade_name: Option<String>,
    pub gstin: Option<String>,
    pub pan: Option<String>,
    pub registration_type: String,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state_code: Option<String>,
    pub pincode: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub logo_data_url: Option<String>,
    pub bank_name: Option<String>,
    pub bank_account_no: Option<String>,
    pub bank_ifsc: Option<String>,
    pub bank_branch: Option<String>,
    pub bank_upi_id: Option<String>,
    pub invoice_terms: Option<String>,
    pub invoice_footer: Option<String>,
    pub einvoice_applicable: bool,
    pub turnover_10cr_or_more: bool,
    pub hsn_min_digits: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct BusinessSettingsDto {
    pub profile: BusinessProfileDto,
    pub active_financial_year: Option<FinancialYearDto>,
    pub document_series: Vec<DocumentSeriesDto>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct InvoiceTemplatePreferenceDto {
    pub template_id: String,
}

#[derive(Debug, Deserialize, Type)]
pub struct CompleteSetupInput {
    pub legal_name: String,
    pub trade_name: Option<String>,
    pub registration_type: String,
    pub gstin: Option<String>,
    pub pan: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state_code: String,
    pub pincode: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub bank_name: Option<String>,
    pub bank_account_no: Option<String>,
    pub bank_ifsc: Option<String>,
    pub bank_branch: Option<String>,
    pub bank_upi_id: Option<String>,
    pub invoice_terms: Option<String>,
    pub invoice_footer: Option<String>,
    pub fy_label: String,
    pub fy_start_date: String,
    pub fy_end_date: String,
    pub sales_invoice_prefix: String,
    pub credit_note_prefix: String,
    pub debit_note_prefix: String,
    pub quotation_prefix: String,
    pub purchase_invoice_prefix: String,
    pub receipt_prefix: String,
    pub payment_prefix: String,
}

#[derive(Debug, Deserialize, Type)]
pub struct UpdateBusinessProfileInput {
    pub id: String,
    pub legal_name: String,
    pub trade_name: Option<String>,
    pub registration_type: String,
    pub gstin: Option<String>,
    pub pan: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state_code: String,
    pub pincode: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub bank_name: Option<String>,
    pub bank_account_no: Option<String>,
    pub bank_ifsc: Option<String>,
    pub bank_branch: Option<String>,
    pub bank_upi_id: Option<String>,
    pub invoice_terms: Option<String>,
    pub invoice_footer: Option<String>,
    pub einvoice_applicable: Option<bool>,
    pub turnover_10cr_or_more: Option<bool>,
    pub hsn_min_digits: Option<u32>,
}

#[derive(Debug, Deserialize, Type)]
pub struct UpdateSeriesPrefixInput {
    pub id: String,
    pub prefix: String,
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

fn validation_fields_error(fields: BTreeMap<String, String>, message: &str) -> AppError {
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: message.into(),
        fields: Some(fields),
    }
}

fn is_valid_calendar_date(s: &str) -> bool {
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}

struct ValidatedBusinessFields {
    legal_name: String,
    trade_name: Option<String>,
    registration_type: String,
    gstin: Option<String>,
    pan: Option<String>,
    address_line1: Option<String>,
    address_line2: Option<String>,
    city: Option<String>,
    state_code: String,
    pincode: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    bank_name: Option<String>,
    bank_account_no: Option<String>,
    bank_ifsc: Option<String>,
    bank_branch: Option<String>,
    bank_upi_id: Option<String>,
    invoice_terms: Option<String>,
    invoice_footer: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn validate_business_fields(
    legal_name: String,
    trade_name: Option<String>,
    registration_type: String,
    gstin: Option<String>,
    pan: Option<String>,
    address_line1: Option<String>,
    address_line2: Option<String>,
    city: Option<String>,
    state_code: String,
    pincode: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    bank_name: Option<String>,
    bank_account_no: Option<String>,
    bank_ifsc: Option<String>,
    bank_branch: Option<String>,
    bank_upi_id: Option<String>,
    invoice_terms: Option<String>,
    invoice_footer: Option<String>,
    fields: &mut BTreeMap<String, String>,
) -> ValidatedBusinessFields {
    let legal_name = legal_name.trim().to_owned();
    if legal_name.is_empty() {
        fields.insert("legal_name".into(), "Legal name is required.".into());
    }

    let reg = registration_type.trim().to_owned();
    if !matches!(reg.as_str(), "regular" | "composition" | "unregistered") {
        fields.insert(
            "registration_type".into(),
            "Registration type must be regular, composition, or unregistered.".into(),
        );
    }

    let state = state_code.trim().to_owned();
    if !is_valid_gst_state_code(&state) {
        fields.insert("state_code".into(), "Select a valid GST state.".into());
    }

    let gstin_opt = opt_trimmed(gstin).map(|s| s.to_uppercase());
    if matches!(reg.as_str(), "regular" | "composition") && gstin_opt.is_none() {
        fields.insert(
            "gstin".into(),
            "GSTIN is required for regular and composition registrations.".into(),
        );
    }
    if reg == "unregistered" && gstin_opt.is_some() {
        fields.insert(
            "gstin".into(),
            "Unregistered businesses cannot have a GSTIN.".into(),
        );
    }

    let mut validated_gstin_pan: Option<String> = None;
    if let Some(ref g) = gstin_opt {
        match validate_gstin(g) {
            Ok(parsed) => {
                if !state.is_empty()
                    && is_valid_gst_state_code(&state)
                    && parsed.state_code() != state
                {
                    fields.insert(
                        "gstin".into(),
                        "GSTIN state code does not match selected state.".into(),
                    );
                }
                validated_gstin_pan = Some(parsed.pan().to_owned());
            }
            Err(err) => {
                fields.insert("gstin".into(), err.to_string());
            }
        }
    }

    let pan_opt = opt_trimmed(pan).map(|s| s.to_uppercase());
    if let Some(ref p) = pan_opt {
        if let Err(err) = validate_pan(p) {
            fields.insert("pan".into(), err.to_string());
        } else if let Some(ref g_pan) = validated_gstin_pan
            && g_pan != p
        {
            fields.insert(
                "pan".into(),
                "PAN does not match the PAN embedded in GSTIN.".into(),
            );
        }
    }

    let pincode_opt = opt_trimmed(pincode);
    if let Some(ref pin) = pincode_opt
        && (pin.len() != 6 || !pin.bytes().all(|b| b.is_ascii_digit()))
    {
        fields.insert("pincode".into(), "Pincode must be 6 digits.".into());
    }

    let email_opt = opt_trimmed(email);
    if let Some(ref em) = email_opt
        && (em.contains(char::is_whitespace) || !em.contains('@') || !em.contains('.'))
    {
        fields.insert("email".into(), "Enter a valid email address.".into());
    }

    let ifsc_opt = opt_trimmed(bank_ifsc).map(|s| s.to_uppercase());
    if let Some(ref ifsc) = ifsc_opt {
        let valid_ifsc = ifsc.len() == 11
            && ifsc.as_bytes()[0..4].iter().all(u8::is_ascii_uppercase)
            && ifsc.as_bytes()[4] == b'0'
            && ifsc.as_bytes()[5..11]
                .iter()
                .all(|b| b.is_ascii_alphanumeric());
        if !valid_ifsc {
            fields.insert(
                "bank_ifsc".into(),
                "Enter a valid 11-character IFSC.".into(),
            );
        }
    }

    ValidatedBusinessFields {
        legal_name,
        trade_name: opt_trimmed(trade_name),
        registration_type: reg,
        gstin: gstin_opt,
        pan: pan_opt,
        address_line1: opt_trimmed(address_line1),
        address_line2: opt_trimmed(address_line2),
        city: opt_trimmed(city),
        state_code: state,
        pincode: pincode_opt,
        phone: opt_trimmed(phone),
        email: email_opt,
        bank_name: opt_trimmed(bank_name),
        bank_account_no: opt_trimmed(bank_account_no),
        bank_ifsc: ifsc_opt,
        bank_branch: opt_trimmed(bank_branch),
        bank_upi_id: opt_trimmed(bank_upi_id),
        invoice_terms: opt_trimmed(invoice_terms),
        invoice_footer: opt_trimmed(invoice_footer),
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

fn ensure_default_units_and_tax_rates(
    tx: &Connection,
    dev_id: &str,
    now: &str,
) -> rusqlite::Result<()> {
    // Idempotent safety net: 0002/0003 seed these, and INSERT OR IGNORE guarantees presence.
    for (code, desc) in [
        ("NOS", "Numbers"),
        ("KGS", "Kilograms"),
        ("MTR", "Metres"),
        ("BOX", "Box"),
        ("PCS", "Pieces"),
        ("LTR", "Litres"),
    ] {
        tx.execute(
            "INSERT OR IGNORE INTO units (code, description, is_active) VALUES (?1, ?2, 1)",
            params![code, desc],
        )?;
    }

    for (id, rate_bps, cess_bps, desc, eff) in [
        ("tr-nil", 0, 0, "Nil / Exempt (0%)", "2017-07-01"),
        (
            "tr-0.25",
            25,
            0,
            "Rough diamonds / precious stones (0.25%)",
            "2017-07-01",
        ),
        (
            "tr-3",
            300,
            0,
            "Gold / silver / jewellery (3%)",
            "2017-07-01",
        ),
        ("tr-5", 500, 0, "Merit rate (5%)", "2025-09-22"),
        ("tr-18", 1800, 0, "Standard rate (18%)", "2025-09-22"),
        (
            "tr-40",
            4000,
            0,
            "Demerit / luxury rate (40%)",
            "2025-09-22",
        ),
    ] {
        tx.execute(
            "INSERT OR IGNORE INTO tax_rates (id, rate_bps, cess_bps, description, is_active, effective_from, device_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?7)",
            params![id, rate_bps, cess_bps, desc, eff, dev_id, now],
        )?;
    }
    Ok(())
}

pub fn get_setup_status(db: &Database) -> Result<SetupStatus, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let business_id: Option<String> = conn
        .query_row(
            "SELECT id FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("setup_status_business"))?;
    let financial_year_id: Option<String> = conn
        .query_row(
            "SELECT id FROM financial_years WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("setup_status_fy"))?;

    Ok(SetupStatus {
        is_complete: business_id.is_some() && financial_year_id.is_some(),
        business_id,
        financial_year_id,
    })
}

pub fn list_states(db: &Database) -> Result<Vec<StateOption>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut stmt = conn
        .prepare("SELECT code, name, is_ut FROM states WHERE is_active = 1 ORDER BY code")
        .map_err(|_| AppError::internal("list_states"))?;
    let rows = stmt
        .query_map([], |r| {
            Ok(StateOption {
                code: r.get(0)?,
                name: r.get(1)?,
                is_ut: r.get::<_, i64>(2)? != 0,
            })
        })
        .map_err(|_| AppError::internal("list_states"))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|_| AppError::internal("list_states"))?);
    }
    Ok(out)
}

pub fn complete_setup(db: &Database, input: CompleteSetupInput) -> Result<SetupStatus, AppError> {
    let mut fields = BTreeMap::new();
    let biz = validate_business_fields(
        input.legal_name,
        input.trade_name,
        input.registration_type,
        input.gstin,
        input.pan,
        input.address_line1,
        input.address_line2,
        input.city,
        input.state_code,
        input.pincode,
        input.phone,
        input.email,
        input.bank_name,
        input.bank_account_no,
        input.bank_ifsc,
        input.bank_branch,
        input.bank_upi_id,
        input.invoice_terms,
        input.invoice_footer,
        &mut fields,
    );

    let fy_label = input.fy_label.trim().to_owned();
    if fy_label.len() < 7 {
        fields.insert(
            "fy_label".into(),
            "Financial year label must be at least 7 characters (e.g. 2026-27).".into(),
        );
    }
    let fy_start = input.fy_start_date.trim().to_owned();
    let fy_end = input.fy_end_date.trim().to_owned();
    if !is_valid_calendar_date(&fy_start) {
        fields.insert("fy_start_date".into(), "Use YYYY-MM-DD format.".into());
    }
    if !is_valid_calendar_date(&fy_end) {
        fields.insert("fy_end_date".into(), "Use YYYY-MM-DD format.".into());
    }
    if is_valid_calendar_date(&fy_start) && is_valid_calendar_date(&fy_end) && fy_start >= fy_end {
        fields.insert(
            "fy_end_date".into(),
            "End date must be after start date.".into(),
        );
    }

    let series_specs = [
        (
            "sales_invoice",
            "sales_invoice_prefix",
            input.sales_invoice_prefix,
        ),
        (
            "credit_note",
            "credit_note_prefix",
            input.credit_note_prefix,
        ),
        ("debit_note", "debit_note_prefix", input.debit_note_prefix),
        ("quotation", "quotation_prefix", input.quotation_prefix),
        (
            "purchase_invoice",
            "purchase_invoice_prefix",
            input.purchase_invoice_prefix,
        ),
        ("receipt", "receipt_prefix", input.receipt_prefix),
        ("payment", "payment_prefix", input.payment_prefix),
    ];
    let mut validated_series: Vec<(&'static str, String)> = Vec::new();
    for (doc_type, field_name, raw_prefix) in series_specs {
        let p = raw_prefix.trim().to_owned();
        if p.is_empty() || p.len() > 16 {
            fields.insert(
                field_name.into(),
                "Prefix must be between 1 and 16 characters.".into(),
            );
        } else {
            validated_series.push((doc_type, p));
        }
    }

    if !fields.is_empty() {
        return Err(validation_fields_error(
            fields,
            "Please fix the highlighted fields.",
        ));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("setup_transaction"))?;

    let already_exists: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM business_profile WHERE is_active = 1)",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("setup_check"))?;
    if already_exists {
        return Err(AppError {
            code: "SETUP_ALREADY_COMPLETE".into(),
            message: "Business setup has already been completed.".into(),
            fields: None,
        });
    }

    let now = chrono::Utc::now().to_rfc3339();
    ensure_default_units_and_tax_rates(&tx, &dev_id, &now)
        .map_err(|_| AppError::internal("setup_seed"))?;

    let business_id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO business_profile (
            id, legal_name, trade_name, gstin, pan, registration_type,
            address_line1, address_line2, city, state_code, pincode, phone, email,
            bank_name, bank_account_no, bank_ifsc, bank_branch, bank_upi_id,
            invoice_terms, invoice_footer, is_active, device_id, created_at, updated_at
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6,
            ?7, ?8, ?9, ?10, ?11, ?12, ?13,
            ?14, ?15, ?16, ?17, ?18,
            ?19, ?20, 1, ?21, ?22, ?22
        )",
        params![
            business_id,
            biz.legal_name,
            biz.trade_name,
            biz.gstin,
            biz.pan,
            biz.registration_type,
            biz.address_line1,
            biz.address_line2,
            biz.city,
            biz.state_code,
            biz.pincode,
            biz.phone,
            biz.email,
            biz.bank_name,
            biz.bank_account_no,
            biz.bank_ifsc,
            biz.bank_branch,
            biz.bank_upi_id,
            biz.invoice_terms,
            biz.invoice_footer,
            dev_id,
            now,
        ],
    )
    .map_err(|_| AppError::internal("setup_insert_business"))?;

    let fy_id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO financial_years (id, label, start_date, end_date, is_active, is_locked, device_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 1, 0, ?5, ?6, ?6)",
        params![fy_id, fy_label, fy_start, fy_end, dev_id, now],
    )
    .map_err(|_| AppError::internal("setup_insert_fy"))?;

    // Seed configured series plus remaining document types with defaults
    for (doc_type, prefix) in validated_series {
        tx.execute(
            "INSERT INTO document_series (id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, ?6)",
            params![uuid::Uuid::now_v7().to_string(), doc_type, prefix, fy_id, dev_id, now],
        )
        .map_err(|_| AppError::internal("setup_insert_series"))?;
    }
    let user_version: u32 = tx
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap_or(0);
    for (doc_type, prefix) in [
        ("proforma_invoice", "PI"),
        ("sales_order", "SO"),
        ("purchase_order", "PO"),
        ("delivery_challan", "DC"),
        ("journal", "JV"),
        ("production", "PROD"),
        ("rcm_self_invoice", "RCM"),
        ("expense_voucher", "EXP"),
    ] {
        if doc_type == "proforma_invoice" && user_version < 11 {
            continue;
        }
        if doc_type == "rcm_self_invoice" && user_version < 25 {
            continue;
        }
        if doc_type == "expense_voucher" && user_version < 37 {
            continue;
        }
        tx.execute(
            "INSERT INTO document_series (id, doc_type, prefix, next_number, financial_year_id, device_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, ?6)",
            params![uuid::Uuid::now_v7().to_string(), doc_type, prefix, fy_id, dev_id, now],
        )
        .map_err(|_| AppError::internal("setup_insert_default_series"))?;
    }

    let after_biz = serde_json::json!({
        "id": business_id,
        "legal_name": biz.legal_name,
        "registration_type": biz.registration_type,
        "state_code": biz.state_code,
    })
    .to_string();
    record_audit(
        &tx,
        "business_profile",
        &business_id,
        "create",
        Some(&dev_id),
        None,
        Some(&after_biz),
        &dev_id,
    )
    .map_err(|_| AppError::internal("setup_audit_business"))?;

    let after_fy = serde_json::json!({
        "id": fy_id,
        "label": fy_label,
        "start_date": fy_start,
        "end_date": fy_end,
    })
    .to_string();
    record_audit(
        &tx,
        "financial_years",
        &fy_id,
        "create",
        Some(&dev_id),
        None,
        Some(&after_fy),
        &dev_id,
    )
    .map_err(|_| AppError::internal("setup_audit_fy"))?;

    tx.commit()
        .map_err(|_| AppError::internal("setup_commit"))?;

    Ok(SetupStatus {
        is_complete: true,
        business_id: Some(business_id),
        financial_year_id: Some(fy_id),
    })
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(char::from(TABLE[((n >> 18) & 63) as usize]));
        out.push(char::from(TABLE[((n >> 12) & 63) as usize]));
        out.push(if chunk.len() > 1 {
            char::from(TABLE[((n >> 6) & 63) as usize])
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            char::from(TABLE[(n & 63) as usize])
        } else {
            '='
        });
    }
    out
}

const EMBEDDED_LOGO_KEY: &str = "business.logo_data_url";

fn logo_url(ext: &str, bytes: &[u8]) -> String {
    let mime = if ext == "jpg" { "jpeg" } else { ext };
    format!("data:image/{mime};base64,{}", encode_base64(bytes))
}

fn load_logo_data_url(data_dir: &Path, logo_rel: Option<&str>) -> Option<String> {
    use std::io::Read as _;
    let (ext, filename) = match logo_rel? {
        "logos/business-logo.png" => ("png", "business-logo.png"),
        "logos/business-logo.jpg" => ("jpg", "business-logo.jpg"),
        "logos/business-logo.webp" => ("webp", "business-logo.webp"),
        _ => return None,
    };
    let mut bytes = Vec::new();
    std::fs::File::open(data_dir.join("logos").join(filename))
        .ok()?
        .take(MAX_LOGO_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() <= MAX_LOGO_BYTES && detect_image_ext(&bytes) == Some(ext))
        .then(|| logo_url(ext, &bytes))
}

pub(crate) fn is_valid_image_data_url(value: &str) -> bool {
    if value.len() > MAX_LOGO_BYTES.div_ceil(3) * 4 + 32 {
        return false;
    }
    value.split_once(',').is_some_and(|(prefix, data)| {
        matches!(
            prefix,
            "data:image/png;base64" | "data:image/jpeg;base64" | "data:image/webp;base64"
        ) && !data.is_empty()
            && data
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
    })
}

fn read_meta_image(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT value FROM app_meta WHERE key = ?1 AND length(value) <= ?2",
        params![key, (MAX_LOGO_BYTES.div_ceil(3) * 4 + 32) as i64],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .map(|img| img.filter(|value| is_valid_image_data_url(value)))
}

fn embedded_logo(conn: &Connection) -> rusqlite::Result<Option<String>> {
    read_meta_image(conn, EMBEDDED_LOGO_KEY)
}

pub(crate) fn embedded_signature(conn: &Connection) -> rusqlite::Result<Option<String>> {
    read_meta_image(conn, EMBEDDED_SIGNATURE_KEY)
}

fn save_embedded_logo(conn: &Connection, logo: &str) -> rusqlite::Result<()> {
    conn.execute("INSERT INTO app_meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![EMBEDDED_LOGO_KEY, logo])?;
    Ok(())
}

// Legacy versions stored logos beside the database. Capture that file in the
// private SQLite snapshot so applying a restore needs only one atomic swap.
pub(super) fn capture_legacy_logo(conn: &Connection, data_dir: &Path) -> Result<(), AppError> {
    let has_embedded = embedded_logo(conn)
        .map_err(|_| AppError::internal("logo_snapshot_lookup"))?
        .is_some();
    let restored = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM app_meta WHERE key = 'backup.applied_restore_operation')",
            [],
            |r| r.get::<_, bool>(0),
        )
        .map_err(|_| AppError::internal("logo_snapshot_lookup"))?;
    if !has_embedded && !restored {
        let relative = conn
            .query_row(
                "SELECT logo_path FROM business_profile WHERE is_active=1 LIMIT 1",
                [],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .map_err(|_| AppError::internal("logo_snapshot_lookup"))?
            .flatten();
        if let Some(logo) = load_logo_data_url(data_dir, relative.as_deref()) {
            save_embedded_logo(conn, &logo)
                .map_err(|_| AppError::internal("logo_snapshot_write"))?;
        }
    }
    Ok(())
}

pub fn get_business_settings(
    db: &Database,
    data_dir: &Path,
) -> Result<BusinessSettingsDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (profile, logo_path) = conn
        .query_row(
            "SELECT id, legal_name, trade_name, gstin, pan, registration_type,
                    address_line1, address_line2, city, state_code, pincode, phone, email,
                    logo_path, bank_name, bank_account_no, bank_ifsc, bank_branch, bank_upi_id,
                    invoice_terms, invoice_footer, einvoice_applicable, turnover_10cr_or_more,
                    hsn_min_digits
             FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| {
                let logo_path: Option<String> = r.get(13)?;
                Ok((
                    BusinessProfileDto {
                        id: r.get(0)?,
                        legal_name: r.get(1)?,
                        trade_name: r.get(2)?,
                        gstin: r.get(3)?,
                        pan: r.get(4)?,
                        registration_type: r.get(5)?,
                        address_line1: r.get(6)?,
                        address_line2: r.get(7)?,
                        city: r.get(8)?,
                        state_code: r.get(9)?,
                        pincode: r.get(10)?,
                        phone: r.get(11)?,
                        email: r.get(12)?,
                        logo_data_url: None,
                        bank_name: r.get(14)?,
                        bank_account_no: r.get(15)?,
                        bank_ifsc: r.get(16)?,
                        bank_branch: r.get(17)?,
                        bank_upi_id: r.get(18)?,
                        invoice_terms: r.get(19)?,
                        invoice_footer: r.get(20)?,
                        einvoice_applicable: r.get::<_, i64>(21)? != 0,
                        turnover_10cr_or_more: r.get::<_, i64>(22)? != 0,
                        hsn_min_digits: u32::try_from(r.get::<_, i64>(23)?).unwrap_or(4),
                    },
                    logo_path,
                ))
            },
        )
        .optional()
        .map_err(|_| AppError::internal("get_business_profile"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Business profile is not configured yet.".into(),
            fields: None,
        })?;

    let mut profile = profile;
    profile.logo_data_url = embedded_logo(&conn).map_err(|_| AppError::internal("logo_read"))?;
    if profile.logo_data_url.is_none() {
        let restored = conn.query_row("SELECT EXISTS(SELECT 1 FROM app_meta WHERE key = 'backup.applied_restore_operation')", [], |r| r.get::<_, bool>(0))
            .map_err(|_| AppError::internal("logo_read"))?;
        if !restored {
            profile.logo_data_url = load_logo_data_url(data_dir, logo_path.as_deref());
        }
    }

    let active_fy = conn
        .query_row(
            "SELECT id, label, start_date, end_date, is_active, is_locked
             FROM financial_years WHERE is_active = 1 LIMIT 1",
            [],
            |r| {
                Ok(FinancialYearDto {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    start_date: r.get(2)?,
                    end_date: r.get(3)?,
                    is_active: r.get::<_, i64>(4)? != 0,
                    is_locked: r.get::<_, i64>(5)? != 0,
                })
            },
        )
        .optional()
        .map_err(|_| AppError::internal("get_active_fy"))?;

    let mut document_series = Vec::new();
    if let Some(ref fy) = active_fy {
        let mut stmt = conn
            .prepare(
                "SELECT id, doc_type, prefix, next_number, financial_year_id
                 FROM document_series WHERE financial_year_id = ?1 ORDER BY doc_type",
            )
            .map_err(|_| AppError::internal("list_document_series"))?;
        let rows = stmt
            .query_map([&fy.id], |r| {
                Ok(DocumentSeriesDto {
                    id: r.get(0)?,
                    doc_type: r.get(1)?,
                    prefix: r.get(2)?,
                    next_number: u32::try_from(r.get::<_, i64>(3)?).unwrap_or(1),
                    financial_year_id: r.get(4)?,
                })
            })
            .map_err(|_| AppError::internal("list_document_series"))?;
        for row in rows {
            document_series.push(row.map_err(|_| AppError::internal("list_document_series"))?);
        }
    }

    Ok(BusinessSettingsDto {
        profile,
        active_financial_year: active_fy,
        document_series,
    })
}

pub fn update_business_profile(
    db: &Database,
    data_dir: &Path,
    input: UpdateBusinessProfileInput,
) -> Result<BusinessSettingsDto, AppError> {
    let mut fields = BTreeMap::new();
    let biz = validate_business_fields(
        input.legal_name,
        input.trade_name,
        input.registration_type,
        input.gstin,
        input.pan,
        input.address_line1,
        input.address_line2,
        input.city,
        input.state_code,
        input.pincode,
        input.phone,
        input.email,
        input.bank_name,
        input.bank_account_no,
        input.bank_ifsc,
        input.bank_branch,
        input.bank_upi_id,
        input.invoice_terms,
        input.invoice_footer,
        &mut fields,
    );

    if !fields.is_empty() {
        return Err(validation_fields_error(
            fields,
            "Please fix the highlighted fields.",
        ));
    }

    {
        let mut conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        let dev_id = device_id(&conn)?;
        let tx = conn
            .transaction()
            .map_err(|_| AppError::internal("update_business_tx"))?;

        let before_name: Option<String> = tx
            .query_row(
                "SELECT legal_name FROM business_profile WHERE id = ?1 AND is_active = 1",
                [&input.id],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| AppError::internal("update_business_lookup"))?;
        let Some(prev_name) = before_name else {
            return Err(AppError {
                code: "NOT_FOUND".into(),
                message: "Business profile not found.".into(),
                fields: None,
            });
        };

        let now = chrono::Utc::now().to_rfc3339();
        tx.execute(
            "UPDATE business_profile SET
                legal_name = ?1, trade_name = ?2, gstin = ?3, pan = ?4, registration_type = ?5,
                address_line1 = ?6, address_line2 = ?7, city = ?8, state_code = ?9, pincode = ?10,
                phone = ?11, email = ?12, bank_name = ?13, bank_account_no = ?14, bank_ifsc = ?15,
                bank_branch = ?16, bank_upi_id = ?17, invoice_terms = ?18, invoice_footer = ?19,
                einvoice_applicable = ?20, turnover_10cr_or_more = ?21,
                hsn_min_digits = ?22, updated_at = ?23
             WHERE id = ?24 AND is_active = 1",
            params![
                biz.legal_name,
                biz.trade_name,
                biz.gstin,
                biz.pan,
                biz.registration_type,
                biz.address_line1,
                biz.address_line2,
                biz.city,
                biz.state_code,
                biz.pincode,
                biz.phone,
                biz.email,
                biz.bank_name,
                biz.bank_account_no,
                biz.bank_ifsc,
                biz.bank_branch,
                biz.bank_upi_id,
                biz.invoice_terms,
                biz.invoice_footer,
                input.einvoice_applicable.unwrap_or(false),
                input.turnover_10cr_or_more.unwrap_or(false),
                i64::from(input.hsn_min_digits.unwrap_or(4).clamp(4, 8)),
                now,
                input.id,
            ],
        )
        .map_err(|_| AppError::internal("update_business_exec"))?;

        let before_json = serde_json::json!({ "legal_name": prev_name }).to_string();
        let after_json = serde_json::json!({
            "legal_name": biz.legal_name,
            "registration_type": biz.registration_type,
            "state_code": biz.state_code,
        })
        .to_string();
        record_audit(
            &tx,
            "business_profile",
            &input.id,
            "update",
            Some(&dev_id),
            Some(&before_json),
            Some(&after_json),
            &dev_id,
        )
        .map_err(|_| AppError::internal("update_business_audit"))?;

        tx.commit()
            .map_err(|_| AppError::internal("update_business_commit"))?;
    }

    get_business_settings(db, data_dir)
}

fn detect_image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

pub(crate) fn encode_validated_image(bytes: &[u8]) -> Result<String, AppError> {
    if bytes.is_empty() || bytes.len() > MAX_LOGO_BYTES {
        let mut fields = BTreeMap::new();
        fields.insert(
            "image".into(),
            "Image must be between 1 byte and 2 MB.".into(),
        );
        return Err(validation_fields_error(
            fields,
            "Image must be between 1 byte and 2 MB.",
        ));
    }

    let ext = detect_image_ext(bytes).ok_or_else(|| {
        let mut fields = BTreeMap::new();
        fields.insert(
            "image".into(),
            "Only PNG, JPEG, or WebP images are supported.".into(),
        );
        validation_fields_error(fields, "Only PNG, JPEG, or WebP images are supported.")
    })?;

    Ok(logo_url(ext, bytes))
}

pub fn upload_business_logo(
    db: &Database,
    _data_dir: &Path,
    bytes: &[u8],
) -> Result<String, AppError> {
    let logo = encode_validated_image(bytes)?;
    let rel_path = "embedded";

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("logo_tx"))?;
    let biz_id: Option<String> = tx
        .query_row(
            "SELECT id FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("logo_lookup"))?;
    let Some(biz_id) = biz_id else {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Business profile not found.".into(),
            fields: None,
        });
    };
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE business_profile SET logo_path = ?1, updated_at = ?2 WHERE id = ?3",
        params![rel_path, now, biz_id],
    )
    .map_err(|_| AppError::internal("logo_update"))?;
    save_embedded_logo(&tx, &logo).map_err(|_| AppError::internal("logo_write"))?;
    record_audit(
        &tx,
        "business_profile",
        &biz_id,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "logo_path": rel_path }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("logo_audit"))?;
    tx.commit().map_err(|_| AppError::internal("logo_commit"))?;

    Ok(logo)
}

pub fn remove_business_logo(db: &Database) -> Result<(), AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("logo_remove_tx"))?;
    let biz_id: Option<String> = tx
        .query_row(
            "SELECT id FROM business_profile WHERE is_active = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("logo_remove_lookup"))?;
    let Some(biz_id) = biz_id else {
        return Err(AppError {
            code: "NOT_FOUND".into(),
            message: "Business profile not found.".into(),
            fields: None,
        });
    };
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE business_profile SET logo_path = NULL, updated_at = ?1 WHERE id = ?2",
        params![now, biz_id],
    )
    .map_err(|_| AppError::internal("logo_remove_update"))?;
    tx.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, '')
         ON CONFLICT(key) DO UPDATE SET value = ''",
        [EMBEDDED_LOGO_KEY],
    )
    .map_err(|_| AppError::internal("logo_remove_meta"))?;
    record_audit(
        &tx,
        "business_profile",
        &biz_id,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "logo_removed": true }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("logo_remove_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("logo_remove_commit"))?;
    Ok(())
}

pub fn upload_business_signature(db: &Database, bytes: &[u8]) -> Result<String, AppError> {
    let sig = encode_validated_image(bytes)?;
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("sig_tx"))?;
    tx.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![EMBEDDED_SIGNATURE_KEY, sig],
    )
    .map_err(|_| AppError::internal("sig_write"))?;
    record_audit(
        &tx,
        "app_meta",
        EMBEDDED_SIGNATURE_KEY,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "signature_updated": true }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("sig_audit"))?;
    tx.commit().map_err(|_| AppError::internal("sig_commit"))?;
    Ok(sig)
}

pub fn remove_business_signature(db: &Database) -> Result<(), AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("sig_remove_tx"))?;
    tx.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, '')
         ON CONFLICT(key) DO UPDATE SET value = ''",
        [EMBEDDED_SIGNATURE_KEY],
    )
    .map_err(|_| AppError::internal("sig_remove_meta"))?;
    record_audit(
        &tx,
        "app_meta",
        EMBEDDED_SIGNATURE_KEY,
        "update",
        Some(&dev_id),
        None,
        Some(&serde_json::json!({ "signature_removed": true }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("sig_remove_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("sig_remove_commit"))?;
    Ok(())
}

pub fn update_document_series_prefixes(
    db: &Database,
    updates: Vec<UpdateSeriesPrefixInput>,
) -> Result<(), AppError> {
    let mut fields = BTreeMap::new();
    let mut clean: Vec<(String, String)> = Vec::with_capacity(updates.len());
    for item in updates {
        let p = item.prefix.trim().to_owned();
        if p.is_empty() || p.len() > 16 {
            fields.insert(
                format!("series.{}", item.id),
                "Prefix must be between 1 and 16 characters.".into(),
            );
        } else {
            clean.push((item.id, p));
        }
    }
    if !fields.is_empty() {
        return Err(validation_fields_error(
            fields,
            "Invalid document series prefix.",
        ));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("series_tx"))?;
    let now = chrono::Utc::now().to_rfc3339();
    for (id, prefix) in clean {
        let changed = tx
            .execute(
                "UPDATE document_series SET prefix = ?1, updated_at = ?2 WHERE id = ?3",
                params![prefix, now, id],
            )
            .map_err(|_| AppError::internal("series_update"))?;
        if changed > 0 {
            record_audit(
                &tx,
                "document_series",
                &id,
                "update",
                Some(&dev_id),
                None,
                Some(&serde_json::json!({ "prefix": prefix }).to_string()),
                &dev_id,
            )
            .map_err(|_| AppError::internal("series_audit"))?;
        }
    }
    tx.commit()
        .map_err(|_| AppError::internal("series_commit"))?;
    Ok(())
}

const INVOICE_TEMPLATE_META_KEY: &str = "sales.invoice_template";

pub fn get_invoice_template_preference(
    db: &Database,
) -> Result<InvoiceTemplatePreferenceDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM app_meta WHERE key = ?1",
            [INVOICE_TEMPLATE_META_KEY],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("invoice_template_read"))?;
    let template_id = stored
        .as_deref()
        .filter(|id| is_valid_template_id(id))
        .unwrap_or("classic")
        .to_owned();
    Ok(InvoiceTemplatePreferenceDto { template_id })
}

pub fn set_invoice_template_preference(
    db: &Database,
    template_id: String,
) -> Result<InvoiceTemplatePreferenceDto, AppError> {
    let trimmed = template_id.trim();
    if !is_valid_template_id(trimmed) {
        let mut fields = BTreeMap::new();
        fields.insert(
            "template_id".into(),
            "Unsupported invoice template selection.".into(),
        );
        return Err(validation_fields_error(
            fields,
            "Invalid invoice template selection.",
        ));
    }

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("invoice_template_tx"))?;

    let prev: Option<String> = tx
        .query_row(
            "SELECT value FROM app_meta WHERE key = ?1",
            [INVOICE_TEMPLATE_META_KEY],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("invoice_template_lookup"))?;

    tx.execute(
        "INSERT INTO app_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![INVOICE_TEMPLATE_META_KEY, trimmed],
    )
    .map_err(|_| AppError::internal("invoice_template_write"))?;

    record_audit(
        &tx,
        "app_meta",
        INVOICE_TEMPLATE_META_KEY,
        "update",
        Some(&dev_id),
        Some(
            &serde_json::json!({ "template_id": prev.unwrap_or_else(|| "classic".into()) })
                .to_string(),
        ),
        Some(&serde_json::json!({ "template_id": trimmed }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("invoice_template_audit"))?;

    tx.commit()
        .map_err(|_| AppError::internal("invoice_template_commit"))?;

    Ok(InvoiceTemplatePreferenceDto {
        template_id: trimmed.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use billing_core::gstin::compute_gstin_checksum;

    fn test_db() -> (tempfile::TempDir, Database) {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::db::open(&dir.path().join("billing.sqlite")).unwrap();
        (dir, db)
    }

    fn valid_gstin(state: &str, pan: &str) -> String {
        let prefix = format!("{state}{pan}1Z");
        let cs = compute_gstin_checksum(&prefix).unwrap();
        format!("{prefix}{cs}")
    }

    fn sample_setup_input() -> CompleteSetupInput {
        let pan = "AAPFU0939F";
        CompleteSetupInput {
            legal_name: "Tectune Industries Pvt Ltd".into(),
            trade_name: Some("Tectune".into()),
            registration_type: "regular".into(),
            gstin: Some(valid_gstin("27", pan)),
            pan: Some(pan.into()),
            address_line1: Some("Plot 42, MIDC".into()),
            address_line2: None,
            city: Some("Pune".into()),
            state_code: "27".into(),
            pincode: Some("411001".into()),
            phone: Some("9876543210".into()),
            email: Some("billing@tectune.in".into()),
            bank_name: Some("HDFC Bank".into()),
            bank_account_no: Some("1234567890".into()),
            bank_ifsc: Some("HDFC0001234".into()),
            bank_branch: Some("Pune Main".into()),
            bank_upi_id: Some("tectune@hdfcbank".into()),
            invoice_terms: Some("Subject to Pune jurisdiction.".into()),
            invoice_footer: Some("Thank you for your business.".into()),
            fy_label: "2026-27".into(),
            fy_start_date: "2026-04-01".into(),
            fy_end_date: "2027-03-31".into(),
            sales_invoice_prefix: "INV".into(),
            credit_note_prefix: "CN".into(),
            debit_note_prefix: "DN".into(),
            quotation_prefix: "QT".into(),
            purchase_invoice_prefix: "PINV".into(),
            receipt_prefix: "RCPT".into(),
            payment_prefix: "PAY".into(),
        }
    }

    #[test]
    fn setup_happy_path_is_idempotent_guarded_and_audits() {
        let (dir, db) = test_db();
        assert!(!get_setup_status(&db).unwrap().is_complete);
        assert!(list_states(&db).unwrap().len() >= 36);

        let status = complete_setup(&db, sample_setup_input()).unwrap();
        assert!(status.is_complete);
        assert!(status.business_id.is_some());
        assert!(status.financial_year_id.is_some());

        // Refuses to run setup twice
        let second = complete_setup(&db, sample_setup_input()).unwrap_err();
        assert_eq!(second.code, "SETUP_ALREADY_COMPLETE");

        let settings = get_business_settings(&db, dir.path()).unwrap();
        assert_eq!(settings.profile.legal_name, "Tectune Industries Pvt Ltd");
        assert_eq!(settings.document_series.len(), 15);
        assert_eq!(
            settings.active_financial_year.as_ref().unwrap().label,
            "2026-27"
        );

        // Update profile
        let updated = update_business_profile(
            &db,
            dir.path(),
            UpdateBusinessProfileInput {
                id: settings.profile.id.clone(),
                legal_name: "Tectune Industries LLP".into(),
                trade_name: None,
                registration_type: "regular".into(),
                gstin: settings.profile.gstin.clone(),
                pan: settings.profile.pan.clone(),
                address_line1: None,
                address_line2: None,
                city: None,
                state_code: "27".into(),
                pincode: None,
                phone: None,
                email: None,
                bank_name: None,
                bank_account_no: None,
                bank_ifsc: None,
                bank_branch: None,
                bank_upi_id: None,
                invoice_terms: Some("Updated terms".into()),
                invoice_footer: None,
                einvoice_applicable: Some(false),
                turnover_10cr_or_more: Some(false),
                hsn_min_digits: None,
            },
        )
        .unwrap();
        assert_eq!(updated.profile.legal_name, "Tectune Industries LLP");

        // Logo upload validates magic bytes and size
        let bad_logo = upload_business_logo(&db, dir.path(), b"<svg></svg>").unwrap_err();
        assert_eq!(bad_logo.code, "VALIDATION_ERROR");

        let png_bytes = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];
        let data_url = upload_business_logo(&db, dir.path(), &png_bytes).unwrap();
        assert!(data_url.starts_with("data:image/png;base64,"));

        // Prefix update
        let inv_series = settings
            .document_series
            .iter()
            .find(|s| s.doc_type == "sales_invoice")
            .unwrap();
        update_document_series_prefixes(
            &db,
            vec![UpdateSeriesPrefixInput {
                id: inv_series.id.clone(),
                prefix: "TI-26".into(),
            }],
        )
        .unwrap();
        let reloaded = get_business_settings(&db, dir.path()).unwrap();
        let updated_series = reloaded
            .document_series
            .iter()
            .find(|s| s.id == inv_series.id)
            .unwrap();
        assert_eq!(updated_series.prefix, "TI-26");
    }

    #[test]
    fn setup_validation_returns_field_errors() {
        let (_dir, db) = test_db();
        let mut input = sample_setup_input();
        input.legal_name = "   ".into();
        input.gstin = Some("27INVALID000000".into());
        input.pincode = Some("123".into());
        input.fy_start_date = "2027-04-01".into();
        input.fy_end_date = "2026-03-31".into();

        let err = complete_setup(&db, input).unwrap_err();
        assert_eq!(err.code, "VALIDATION_ERROR");
        let fields = err.fields.unwrap();
        assert!(fields.contains_key("legal_name"));
        assert!(fields.contains_key("gstin"));
        assert!(fields.contains_key("pincode"));
        assert!(fields.contains_key("fy_end_date"));
    }

    #[test]
    fn invoice_template_preference_defaults_and_persists() {
        let (_dir, db) = test_db();
        complete_setup(&db, sample_setup_input()).unwrap();

        let initial = get_invoice_template_preference(&db).unwrap();
        assert_eq!(initial.template_id, "classic");

        let updated = set_invoice_template_preference(&db, "modern_blue".into()).unwrap();
        assert_eq!(updated.template_id, "modern_blue");
        assert_eq!(
            get_invoice_template_preference(&db).unwrap().template_id,
            "modern_blue"
        );

        let invalid = set_invoice_template_preference(&db, "unknown".into()).unwrap_err();
        assert_eq!(invalid.code, "VALIDATION_ERROR");
    }
}
