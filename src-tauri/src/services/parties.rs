// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Parties (customers & vendors) CRUD, validation, CSV import/export, and audit logging.

use crate::{
    db::Database,
    services::{AppError, audit::record_audit},
};
use billing_core::{
    gstin::{is_valid_gst_state_code, validate_gstin, validate_pan},
    money_string, parse_money,
};
use rusqlite::{Connection, OptionalExtension, params, types::Value};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::collections::{BTreeMap, HashSet};

pub(crate) const MAX_CSV_BYTES: usize = super::tabular_import::MAX_IMPORT_BYTES;

#[derive(Debug, Clone, Serialize, Type)]
pub struct PartyDto {
    pub id: String,
    pub name: String,
    pub party_type: String,
    pub gstin: Option<String>,
    pub pan: Option<String>,
    pub billing_address_line1: Option<String>,
    pub billing_address_line2: Option<String>,
    pub billing_city: Option<String>,
    pub billing_state_code: Option<String>,
    pub billing_pincode: Option<String>,
    pub shipping_address_line1: Option<String>,
    pub shipping_address_line2: Option<String>,
    pub shipping_city: Option<String>,
    pub shipping_state_code: Option<String>,
    pub shipping_pincode: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub credit_days: u32,
    pub credit_limit: String,
    /// The price list this party buys at; None falls back to the default list.
    pub price_list_id: Option<String>,
    pub opening_balance: String,
    pub opening_balance_type: String,
    pub is_active: bool,
    /// Quote-only party: no GSTIN required and hidden from ledgers/ageing
    /// until it appears on an issued sales invoice.
    pub is_prospect: bool,
    /// MSME classification (`micro` | `small` | `medium`) when declared.
    pub msme_type: Option<String>,
    /// Udyam registration number when declared.
    pub udyam_number: Option<String>,
    /// GSTIN verification status (`unverified` | `active` | `cancelled` |
    /// `suspended` | `inactive` | `unknown`).
    pub gstin_status: Option<String>,
    /// Date the GSTIN was last verified (YYYY-MM-DD).
    pub gstin_verified_on: Option<String>,
    /// Source of the verification (for example `manual_portal` or a provider).
    pub gstin_verification_source: Option<String>,
    /// True when the GSTIN was verified more than 90 days ago.
    #[specta(optional)]
    pub gstin_verification_stale: bool,
    pub deleted_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PartyMutationResult {
    pub party: PartyDto,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PartyDuplicateCheck {
    pub duplicate_gstin: bool,
    pub duplicate_name: bool,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct PartyInput {
    pub name: String,
    pub party_type: String,
    pub gstin: Option<String>,
    pub pan: Option<String>,
    pub billing_address_line1: Option<String>,
    pub billing_address_line2: Option<String>,
    pub billing_city: Option<String>,
    pub billing_state_code: Option<String>,
    pub billing_pincode: Option<String>,
    pub shipping_address_line1: Option<String>,
    pub shipping_address_line2: Option<String>,
    pub shipping_city: Option<String>,
    pub shipping_state_code: Option<String>,
    pub shipping_pincode: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub credit_days: u32,
    pub credit_limit: String,
    #[serde(default)]
    pub price_list_id: Option<String>,
    pub opening_balance: String,
    pub opening_balance_type: String,
    /// Quote-only party. Name is enough; GSTIN, address and balances may be
    /// omitted and defaults are applied. Defaults to `false`.
    #[serde(default)]
    pub is_prospect: Option<bool>,
    /// MSME classification (`micro` | `small` | `medium`), optional.
    #[serde(default)]
    pub msme_type: Option<String>,
    /// Udyam registration number, optional.
    #[serde(default)]
    pub udyam_number: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ListPartiesInput {
    pub search: Option<String>,
    /// `"all"` | `"customer"` | `"vendor"` | `"both"`
    pub party_type: Option<String>,
    /// `"active"` | `"inactive"` | `"all"`
    pub active_filter: Option<String>,
    /// `"name"` | `"party_type"` | `"gstin"` | `"opening_balance_paise"` | `"created_at"`
    pub sort_by: Option<String>,
    /// `"asc"` | `"desc"`
    pub sort_dir: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct ListPartiesResult {
    pub items: Vec<PartyDto>,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PartyCsvPreviewRow {
    pub row_number: u32,
    pub name: String,
    pub party_type: String,
    pub gstin: Option<String>,
    pub valid: bool,
    pub warnings: Vec<String>,
    pub errors: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PartyCsvPreviewResult {
    pub total_rows: u32,
    pub valid_rows: u32,
    pub error_rows: u32,
    pub rows: Vec<PartyCsvPreviewRow>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct PartyCsvCommitResult {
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

struct ValidatedParty {
    name: String,
    party_type: String,
    gstin: Option<String>,
    pan: Option<String>,
    billing_address_line1: Option<String>,
    billing_address_line2: Option<String>,
    billing_city: Option<String>,
    billing_state_code: Option<String>,
    billing_pincode: Option<String>,
    shipping_address_line1: Option<String>,
    shipping_address_line2: Option<String>,
    shipping_city: Option<String>,
    shipping_state_code: Option<String>,
    shipping_pincode: Option<String>,
    phone: Option<String>,
    email: Option<String>,
    credit_days: i64,
    credit_limit_paise: i64,
    opening_balance_paise: i64,
    opening_balance_type: String,
    is_prospect: bool,
    price_list_id: Option<String>,
    msme_type: Option<String>,
    udyam_number: Option<String>,
    warnings: Vec<String>,
}

fn validate_party_input(input: PartyInput) -> Result<ValidatedParty, BTreeMap<String, String>> {
    let mut fields = BTreeMap::new();
    let is_prospect = input.is_prospect.unwrap_or(false);

    let name = input.name.trim().to_owned();
    if name.is_empty() {
        fields.insert("name".into(), "Party name is required.".into());
    }

    let mut party_type = input.party_type.trim().to_owned();
    if is_prospect && party_type.is_empty() {
        party_type = "customer".into();
    }
    if !matches!(party_type.as_str(), "customer" | "vendor" | "both") {
        fields.insert(
            "party_type".into(),
            "Party type must be customer, vendor, or both.".into(),
        );
    }

    let gstin_opt = opt_trimmed(input.gstin).map(|s| s.to_uppercase());
    let mut billing_state = opt_trimmed(input.billing_state_code);
    let mut embedded_pan: Option<String> = None;

    if let Some(ref g) = gstin_opt {
        match validate_gstin(g) {
            Ok(parsed) => {
                embedded_pan = Some(parsed.pan().to_owned());
                if let Some(ref st) = billing_state {
                    if !is_valid_gst_state_code(st) {
                        fields.insert(
                            "billing_state_code".into(),
                            "Select a valid billing state.".into(),
                        );
                    } else if st != parsed.state_code() {
                        fields.insert(
                            "billing_state_code".into(),
                            "Billing state must match the GSTIN state code.".into(),
                        );
                    }
                } else {
                    // Auto-fill billing state from GSTIN when omitted
                    billing_state = Some(parsed.state_code().to_owned());
                }
            }
            Err(err) => {
                fields.insert("gstin".into(), err.to_string());
            }
        }
    } else if let Some(ref st) = billing_state
        && !is_valid_gst_state_code(st)
    {
        fields.insert(
            "billing_state_code".into(),
            "Select a valid billing state.".into(),
        );
    }

    let mut pan_opt = opt_trimmed(input.pan).map(|s| s.to_uppercase());
    if let Some(ref p) = pan_opt {
        if let Err(err) = validate_pan(p) {
            fields.insert("pan".into(), err.to_string());
        } else if let Some(ref gp) = embedded_pan
            && gp != p
        {
            fields.insert(
                "pan".into(),
                "PAN does not match the PAN embedded in GSTIN.".into(),
            );
        }
    } else if embedded_pan.is_some() {
        pan_opt = embedded_pan;
    }

    let shipping_state = opt_trimmed(input.shipping_state_code);
    if let Some(ref st) = shipping_state
        && !is_valid_gst_state_code(st)
    {
        fields.insert(
            "shipping_state_code".into(),
            "Select a valid shipping state.".into(),
        );
    }

    let billing_pincode = opt_trimmed(input.billing_pincode);
    if let Some(ref pin) = billing_pincode
        && (pin.len() != 6 || !pin.bytes().all(|b| b.is_ascii_digit()))
    {
        fields.insert(
            "billing_pincode".into(),
            "Billing pincode must be 6 digits.".into(),
        );
    }

    let shipping_pincode = opt_trimmed(input.shipping_pincode);
    if let Some(ref pin) = shipping_pincode
        && (pin.len() != 6 || !pin.bytes().all(|b| b.is_ascii_digit()))
    {
        fields.insert(
            "shipping_pincode".into(),
            "Shipping pincode must be 6 digits.".into(),
        );
    }

    let email = opt_trimmed(input.email);
    if let Some(ref em) = email
        && (em.contains(char::is_whitespace) || !em.contains('@') || !em.contains('.'))
    {
        fields.insert("email".into(), "Enter a valid email address.".into());
    }

    let credit_limit_str = input.credit_limit.trim();
    let credit_limit_paise = if credit_limit_str.is_empty() {
        0
    } else {
        match parse_money(credit_limit_str) {
            Ok(v) if v >= 0 => v,
            Ok(_) => {
                fields.insert(
                    "credit_limit".into(),
                    "Credit limit cannot be negative.".into(),
                );
                0
            }
            Err(_) => {
                fields.insert(
                    "credit_limit".into(),
                    "Enter a valid decimal amount (e.g. 50000.00).".into(),
                );
                0
            }
        }
    };

    let opening_str = input.opening_balance.trim();
    let opening_balance_paise = if opening_str.is_empty() {
        0
    } else {
        match parse_money(opening_str) {
            Ok(v) if v >= 0 => v,
            Ok(_) => {
                fields.insert(
                    "opening_balance".into(),
                    "Opening balance cannot be negative; use Dr/Cr type instead.".into(),
                );
                0
            }
            Err(_) => {
                fields.insert(
                    "opening_balance".into(),
                    "Enter a valid decimal amount (e.g. 1250.00).".into(),
                );
                0
            }
        }
    };

    let opening_balance_type = if is_prospect && input.opening_balance_type.trim().is_empty() {
        "dr".to_owned()
    } else {
        input.opening_balance_type.trim().to_lowercase()
    };
    if !matches!(opening_balance_type.as_str(), "dr" | "cr") {
        fields.insert(
            "opening_balance_type".into(),
            "Opening balance type must be dr or cr.".into(),
        );
    }

    let msme_type = opt_trimmed(input.msme_type).map(|v| v.to_lowercase());
    if let Some(ref msme) = msme_type
        && !matches!(msme.as_str(), "micro" | "small" | "medium")
    {
        fields.insert(
            "msme_type".into(),
            "MSME type must be micro, small, or medium.".into(),
        );
    }
    let udyam_number = opt_trimmed(input.udyam_number).map(|v| v.to_uppercase());
    let mut warnings: Vec<String> = Vec::new();
    if let Some(ref udyam) = udyam_number {
        let valid_chars = udyam.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if udyam.chars().count() < 5 || udyam.chars().count() > 40 || !valid_chars {
            fields.insert(
                "udyam_number".into(),
                "Udyam number must be 5–40 letters, digits or hyphens.".into(),
            );
        } else {
            let bytes = udyam.as_bytes();
            let pattern_ok = udyam.starts_with("UDYAM-")
                && bytes.len() == 19
                && udyam.chars().filter(|c| *c == '-').count() == 3;
            if !pattern_ok {
                warnings.push(
                    "Udyam number does not match the usual UDYAM-XX-00-0000000 format; confirm it with the party."
                        .into(),
                );
            }
        }
    }

    if !fields.is_empty() {
        return Err(fields);
    }

    Ok(ValidatedParty {
        name,
        party_type,
        gstin: gstin_opt,
        pan: pan_opt,
        billing_address_line1: opt_trimmed(input.billing_address_line1),
        billing_address_line2: opt_trimmed(input.billing_address_line2),
        billing_city: opt_trimmed(input.billing_city),
        billing_state_code: billing_state,
        billing_pincode,
        shipping_address_line1: opt_trimmed(input.shipping_address_line1),
        shipping_address_line2: opt_trimmed(input.shipping_address_line2),
        shipping_city: opt_trimmed(input.shipping_city),
        shipping_state_code: shipping_state,
        shipping_pincode,
        phone: opt_trimmed(input.phone),
        email,
        credit_days: i64::from(input.credit_days),
        credit_limit_paise,
        opening_balance_paise,
        opening_balance_type,
        is_prospect,
        price_list_id: opt_trimmed(input.price_list_id),
        msme_type,
        udyam_number,
        warnings,
    })
}

fn device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

fn map_party_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PartyDto> {
    Ok(PartyDto {
        id: r.get(0)?,
        name: r.get(1)?,
        party_type: r.get(2)?,
        gstin: r.get(3)?,
        pan: r.get(4)?,
        billing_address_line1: r.get(5)?,
        billing_address_line2: r.get(6)?,
        billing_city: r.get(7)?,
        billing_state_code: r.get(8)?,
        billing_pincode: r.get(9)?,
        shipping_address_line1: r.get(10)?,
        shipping_address_line2: r.get(11)?,
        shipping_city: r.get(12)?,
        shipping_state_code: r.get(13)?,
        shipping_pincode: r.get(14)?,
        phone: r.get(15)?,
        email: r.get(16)?,
        credit_days: u32::try_from(r.get::<_, i64>(17)?).unwrap_or(0),
        credit_limit: money_string(r.get::<_, i64>(18)?),
        price_list_id: r.get(26)?,
        opening_balance: money_string(r.get::<_, i64>(19)?),
        opening_balance_type: r.get(20)?,
        is_active: r.get::<_, i64>(21)? != 0,
        is_prospect: r.get::<_, i64>(25)? != 0,
        msme_type: r.get(27)?,
        udyam_number: r.get(28)?,
        gstin_status: r.get(29)?,
        gstin_verified_on: r.get(30)?,
        gstin_verification_source: r.get(31)?,
        gstin_verification_stale: r
            .get::<_, Option<String>>(30)?
            .and_then(|v| chrono::NaiveDate::parse_from_str(&v, "%Y-%m-%d").ok())
            .is_some_and(|d| (chrono::Local::now().date_naive() - d).num_days() > 90),
        deleted_at: r.get(22)?,
        created_at: r.get(23)?,
        updated_at: r.get(24)?,
    })
}

const PARTY_SELECT_COLS: &str = "id, name, party_type, gstin, pan,
    billing_address_line1, billing_address_line2, billing_city, billing_state_code, billing_pincode,
    shipping_address_line1, shipping_address_line2, shipping_city, shipping_state_code, shipping_pincode,
    phone, email, credit_days, credit_limit_paise, opening_balance_paise, opening_balance_type,
    is_active, deleted_at, created_at, updated_at, is_prospect, price_list_id, msme_type, udyam_number,
    gstin_status, gstin_verified_on, gstin_verification_source";

fn query_party_by_id(conn: &Connection, id: &str) -> Result<PartyDto, AppError> {
    let sql = format!("SELECT {PARTY_SELECT_COLS} FROM parties WHERE id = ?1");
    conn.query_row(&sql, [id], map_party_row)
        .optional()
        .map_err(|_| AppError::internal("get_party"))?
        .ok_or_else(|| AppError {
            code: "NOT_FOUND".into(),
            message: "Party not found.".into(),
            fields: None,
        })
}

fn check_duplicates_conn(
    conn: &Connection,
    name: Option<&str>,
    gstin: Option<&str>,
    exclude_id: Option<&str>,
) -> Result<PartyDuplicateCheck, AppError> {
    let exclude = exclude_id.unwrap_or("");
    let duplicate_gstin = if let Some(g) = gstin.map(str::trim).filter(|s| !s.is_empty()) {
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM parties WHERE gstin = ?1 AND is_active = 1 AND id != ?2)",
            params![g.to_uppercase(), exclude],
            |r| r.get::<_, bool>(0),
        )
        .map_err(|_| AppError::internal("check_duplicate_gstin"))?
    } else {
        false
    };

    let duplicate_name = if let Some(n) = name.map(str::trim).filter(|s| !s.is_empty()) {
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM parties WHERE lower(trim(name)) = lower(?1) AND is_active = 1 AND id != ?2)",
            params![n, exclude],
            |r| r.get::<_, bool>(0),
        )
        .map_err(|_| AppError::internal("check_duplicate_name"))?
    } else {
        false
    };

    let mut warnings = Vec::new();
    if duplicate_gstin {
        warnings.push("An active party with this GSTIN already exists.".into());
    }
    if duplicate_name {
        warnings.push("Another active party with the same name already exists.".into());
    }

    Ok(PartyDuplicateCheck {
        duplicate_gstin,
        duplicate_name,
        warnings,
    })
}

pub fn check_party_duplicates(
    db: &Database,
    name: Option<String>,
    gstin: Option<String>,
    exclude_id: Option<String>,
) -> Result<PartyDuplicateCheck, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    check_duplicates_conn(
        &conn,
        name.as_deref(),
        gstin.as_deref(),
        exclude_id.as_deref(),
    )
}

fn insert_party_tx(
    tx: &Connection,
    v: &ValidatedParty,
    dev_id: &str,
    now: &str,
) -> Result<(String, Vec<String>), AppError> {
    let dup = check_duplicates_conn(tx, Some(&v.name), v.gstin.as_deref(), None)?;
    if dup.duplicate_gstin {
        let mut fields = BTreeMap::new();
        fields.insert(
            "gstin".into(),
            "An active party with this GSTIN already exists.".into(),
        );
        return Err(AppError {
            code: "DUPLICATE_GSTIN".into(),
            message: "An active party with this GSTIN already exists.".into(),
            fields: Some(fields),
        });
    }

    let id = uuid::Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO parties (
            id, name, party_type, gstin, pan,
            billing_address_line1, billing_address_line2, billing_city, billing_state_code, billing_pincode,
            shipping_address_line1, shipping_address_line2, shipping_city, shipping_state_code, shipping_pincode,
            phone, email, credit_days, credit_limit_paise, opening_balance_paise, opening_balance_type,
            is_active, is_prospect, price_list_id, device_id, created_at, updated_at,
            msme_type, udyam_number
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5,
            ?6, ?7, ?8, ?9, ?10,
            ?11, ?12, ?13, ?14, ?15,
            ?16, ?17, ?18, ?19, ?20, ?21,
            1, ?22, ?25, ?23, ?24, ?24,
            ?26, ?27
        )",
        params![
            id,
            v.name,
            v.party_type,
            v.gstin,
            v.pan,
            v.billing_address_line1,
            v.billing_address_line2,
            v.billing_city,
            v.billing_state_code,
            v.billing_pincode,
            v.shipping_address_line1,
            v.shipping_address_line2,
            v.shipping_city,
            v.shipping_state_code,
            v.shipping_pincode,
            v.phone,
            v.email,
            v.credit_days,
            v.credit_limit_paise,
            v.opening_balance_paise,
            v.opening_balance_type,
            i64::from(v.is_prospect),
            dev_id,
            now,
            v.price_list_id,
            v.msme_type,
            v.udyam_number,
        ],
    )
    .map_err(|_| AppError::internal("insert_party"))?;

    let after_json = serde_json::json!({
        "id": id,
        "name": v.name,
        "party_type": v.party_type,
        "gstin": v.gstin,
        "opening_balance_paise": v.opening_balance_paise,
        "opening_balance_type": v.opening_balance_type,
    })
    .to_string();
    record_audit(
        tx,
        "parties",
        &id,
        "create",
        Some(dev_id),
        None,
        Some(&after_json),
        dev_id,
    )
    .map_err(|_| AppError::internal("audit_create_party"))?;

    crate::services::accounting::sync_party_opening_journal_tx(tx, &id, dev_id, now, false)?;

    Ok((id, dup.warnings))
}

pub fn create_party(db: &Database, input: PartyInput) -> Result<PartyMutationResult, AppError> {
    let validated = validate_party_input(input)
        .map_err(|f| validation_error(f, "Please fix the highlighted fields."))?;

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("create_party_tx"))?;
    let now = chrono::Utc::now().to_rfc3339();
    let (id, mut warnings) = insert_party_tx(&tx, &validated, &dev_id, &now)?;
    warnings.extend(validated.warnings.clone());
    tx.commit()
        .map_err(|_| AppError::internal("create_party_commit"))?;
    let party = query_party_by_id(&conn, &id)?;
    Ok(PartyMutationResult { party, warnings })
}

/// Create a lightweight quote-only party from just a name and phone. Prospects
/// need no GSTIN or address and remain out of ledgers/ageing until they appear
/// on an issued sales invoice.
pub fn create_prospect(
    db: &Database,
    name: String,
    phone: Option<String>,
) -> Result<PartyMutationResult, AppError> {
    create_party(
        db,
        PartyInput {
            name,
            party_type: "customer".into(),
            gstin: None,
            pan: None,
            billing_address_line1: None,
            billing_address_line2: None,
            billing_city: None,
            billing_state_code: None,
            billing_pincode: None,
            shipping_address_line1: None,
            shipping_address_line2: None,
            shipping_city: None,
            shipping_state_code: None,
            shipping_pincode: None,
            phone,
            email: None,
            credit_days: 0,
            credit_limit: "0".into(),
            opening_balance: "0".into(),
            opening_balance_type: "dr".into(),
            is_prospect: Some(true),
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        },
    )
}

pub fn update_party(
    db: &Database,
    id: String,
    input: PartyInput,
) -> Result<PartyMutationResult, AppError> {
    let validated = validate_party_input(input)
        .map_err(|f| validation_error(f, "Please fix the highlighted fields."))?;

    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("update_party_tx"))?;

    let before = query_party_by_id(&tx, &id)?;
    let dup = check_duplicates_conn(
        &tx,
        Some(&validated.name),
        validated.gstin.as_deref(),
        Some(&id),
    )?;
    if dup.duplicate_gstin {
        let mut fields = BTreeMap::new();
        fields.insert(
            "gstin".into(),
            "An active party with this GSTIN already exists.".into(),
        );
        return Err(AppError {
            code: "DUPLICATE_GSTIN".into(),
            message: "An active party with this GSTIN already exists.".into(),
            fields: Some(fields),
        });
    }

    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE parties SET
            name = ?1, party_type = ?2, gstin = ?3, pan = ?4,
            billing_address_line1 = ?5, billing_address_line2 = ?6, billing_city = ?7,
            billing_state_code = ?8, billing_pincode = ?9,
            shipping_address_line1 = ?10, shipping_address_line2 = ?11, shipping_city = ?12,
            shipping_state_code = ?13, shipping_pincode = ?14,
            phone = ?15, email = ?16, credit_days = ?17, credit_limit_paise = ?18,
            opening_balance_paise = ?19, opening_balance_type = ?20,
            is_prospect = ?21, updated_at = ?22, price_list_id = ?24,
            msme_type = ?25, udyam_number = ?26,
            version = version + 1
         WHERE id = ?23",
        params![
            validated.name,
            validated.party_type,
            validated.gstin,
            validated.pan,
            validated.billing_address_line1,
            validated.billing_address_line2,
            validated.billing_city,
            validated.billing_state_code,
            validated.billing_pincode,
            validated.shipping_address_line1,
            validated.shipping_address_line2,
            validated.shipping_city,
            validated.shipping_state_code,
            validated.shipping_pincode,
            validated.phone,
            validated.email,
            validated.credit_days,
            validated.credit_limit_paise,
            validated.opening_balance_paise,
            validated.opening_balance_type,
            i64::from(validated.is_prospect),
            now,
            id,
            validated.price_list_id,
            validated.msme_type,
            validated.udyam_number,
        ],
    )
    .map_err(|_| AppError::internal("update_party_exec"))?;

    if before.gstin != validated.gstin {
        tx.execute(
            "UPDATE parties
             SET gstin_status = NULL, gstin_verified_on = NULL,
                 gstin_verification_source = NULL
             WHERE id = ?1",
            [&id],
        )
        .map_err(|_| AppError::internal("clear_party_gstin_verification"))?;
    }
    let before_json = serde_json::json!({
        "name": before.name,
        "party_type": before.party_type,
        "gstin": before.gstin,
    })
    .to_string();
    let after_json = serde_json::json!({
        "name": validated.name,
        "party_type": validated.party_type,
        "gstin": validated.gstin,
    })
    .to_string();
    record_audit(
        &tx,
        "parties",
        &id,
        "update",
        Some(&dev_id),
        Some(&before_json),
        Some(&after_json),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_update_party"))?;

    crate::services::accounting::sync_party_opening_journal_tx(&tx, &id, &dev_id, &now, false)?;

    tx.commit()
        .map_err(|_| AppError::internal("update_party_commit"))?;
    let party = query_party_by_id(&conn, &id)?;
    let mut warnings = dup.warnings;
    warnings.extend(validated.warnings.clone());
    Ok(PartyMutationResult { party, warnings })
}

pub fn deactivate_party(db: &Database, id: String) -> Result<PartyDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("deactivate_party_tx"))?;
    let existing = query_party_by_id(&tx, &id)?;
    if !existing.is_active {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Party is already inactive.".into(),
            fields: None,
        });
    }
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE parties SET is_active = 0, deleted_at = ?1, updated_at = ?1, version = version + 1 WHERE id = ?2",
        params![now, id],
    )
    .map_err(|_| AppError::internal("deactivate_party_exec"))?;
    record_audit(
        &tx,
        "parties",
        &id,
        "delete",
        Some(&dev_id),
        Some(&serde_json::json!({ "is_active": true }).to_string()),
        Some(&serde_json::json!({ "is_active": false, "deleted_at": now }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_deactivate_party"))?;
    tx.commit()
        .map_err(|_| AppError::internal("deactivate_party_commit"))?;
    query_party_by_id(&conn, &id)
}

pub fn restore_party(db: &Database, id: String) -> Result<PartyDto, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("restore_party_tx"))?;
    let existing = query_party_by_id(&tx, &id)?;
    if existing.is_active {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Party is already active.".into(),
            fields: None,
        });
    }
    if let Some(ref g) = existing.gstin {
        let dup = check_duplicates_conn(&tx, None, Some(g), Some(&id))?;
        if dup.duplicate_gstin {
            return Err(AppError {
                code: "DUPLICATE_GSTIN".into(),
                message: "Cannot restore: another active party already uses this GSTIN.".into(),
                fields: None,
            });
        }
    }
    let now = chrono::Utc::now().to_rfc3339();
    tx.execute(
        "UPDATE parties SET is_active = 1, deleted_at = NULL, updated_at = ?1, version = version + 1 WHERE id = ?2",
        params![now, id],
    )
    .map_err(|_| AppError::internal("restore_party_exec"))?;
    record_audit(
        &tx,
        "parties",
        &id,
        "restore",
        Some(&dev_id),
        Some(&serde_json::json!({ "is_active": false }).to_string()),
        Some(&serde_json::json!({ "is_active": true }).to_string()),
        &dev_id,
    )
    .map_err(|_| AppError::internal("audit_restore_party"))?;
    tx.commit()
        .map_err(|_| AppError::internal("restore_party_commit"))?;
    query_party_by_id(&conn, &id)
}

pub fn get_party(db: &Database, id: String) -> Result<PartyDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    query_party_by_id(&conn, &id)
}

fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub fn list_parties(db: &Database, input: ListPartiesInput) -> Result<ListPartiesResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;

    let mut where_clauses: Vec<&str> = Vec::new();
    let mut sql_params: Vec<Value> = Vec::new();

    // B08: the seeded walk-in customer is a counter-only identity, not a real
    // party in the register, ledger or ageing. Hide it from party lists; the
    // POS screen loads it by id.
    where_clauses.push("is_walkin = 0");

    match input.active_filter.as_deref().unwrap_or("active") {
        "active" => where_clauses.push("is_active = 1"),
        "inactive" => where_clauses.push("is_active = 0"),
        "all" => {}
        _ => {
            return Err(AppError {
                code: "VALIDATION_ERROR".into(),
                message: "Invalid active filter.".into(),
                fields: None,
            });
        }
    }

    match input.party_type.as_deref().unwrap_or("all") {
        "all" => {}
        t @ ("customer" | "vendor" | "both") => {
            where_clauses.push("party_type = ?");
            sql_params.push(Value::Text(t.to_owned()));
        }
        _ => {
            return Err(AppError {
                code: "VALIDATION_ERROR".into(),
                message: "Invalid party type filter.".into(),
                fields: None,
            });
        }
    }

    if let Some(search) = input
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let pattern = format!("%{}%", escape_like(search));
        where_clauses.push(
            "(name LIKE ? ESCAPE '\\' OR COALESCE(gstin, '') LIKE ? ESCAPE '\\' OR COALESCE(phone, '') LIKE ? ESCAPE '\\' OR COALESCE(billing_city, '') LIKE ? ESCAPE '\\')",
        );
        for _ in 0..4 {
            sql_params.push(Value::Text(pattern.clone()));
        }
    }

    let where_sql = if where_clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", where_clauses.join(" AND "))
    };

    let sort_col = match input.sort_by.as_deref().unwrap_or("name") {
        "name" => "name COLLATE NOCASE",
        "party_type" => "party_type",
        "gstin" => "COALESCE(gstin, '')",
        "opening_balance" => "opening_balance_paise",
        "created_at" => "created_at",
        _ => "name COLLATE NOCASE",
    };
    let sort_dir = match input.sort_dir.as_deref().unwrap_or("asc") {
        "desc" => "DESC",
        _ => "ASC",
    };

    let count_sql = format!("SELECT COUNT(*) FROM parties {where_sql}");
    let total: i64 = conn
        .query_row(
            &count_sql,
            rusqlite::params_from_iter(sql_params.iter()),
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("count_parties"))?;

    let limit = i64::from(input.limit.unwrap_or(200).clamp(1, 500));
    let offset = i64::from(input.offset.unwrap_or(0));

    let list_sql = format!(
        "SELECT {PARTY_SELECT_COLS} FROM parties {where_sql} ORDER BY {sort_col} {sort_dir}, id ASC LIMIT ? OFFSET ?"
    );
    let mut query_params = sql_params;
    query_params.push(Value::Integer(limit));
    query_params.push(Value::Integer(offset));

    let mut stmt = conn
        .prepare(&list_sql)
        .map_err(|_| AppError::internal("list_parties_prepare"))?;
    let rows = stmt
        .query_map(
            rusqlite::params_from_iter(query_params.iter()),
            map_party_row,
        )
        .map_err(|_| AppError::internal("list_parties_query"))?;

    let mut items = Vec::new();
    for row in rows {
        items.push(row.map_err(|_| AppError::internal("list_parties_row"))?);
    }

    Ok(ListPartiesResult {
        items,
        total: u32::try_from(total).unwrap_or(0),
    })
}

/// Parses RFC-4180 CSV bytes into rows of trimmed cells.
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

fn parse_csv_parties(
    conn: &Connection,
    bytes: &[u8],
) -> Result<(Vec<PartyCsvPreviewRow>, Vec<ValidatedParty>), AppError> {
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
    let type_col = idx("party_type");

    let get = |row: &[String], col: Option<usize>| -> Option<String> {
        col.and_then(|i| row.get(i)).cloned()
    };

    let mut seen_gstins: HashSet<String> = HashSet::new();
    let mut seen_names: HashSet<String> = HashSet::new();
    let mut preview_rows = Vec::with_capacity(raw_rows.len() - 1);
    let mut validated_rows = Vec::new();

    for (offset, row) in raw_rows.iter().skip(1).enumerate() {
        let row_number = u32::try_from(offset + 2).unwrap_or(0);
        let name = row.get(name_col).cloned().unwrap_or_default();
        let party_type = get(row, type_col).unwrap_or_else(|| "customer".into());
        let credit_days: u32 = match get(row, idx("credit_days")) {
            Some(ref s) if !s.is_empty() => match s.parse() {
                Ok(n) => n,
                Err(_) => {
                    let mut errors = BTreeMap::new();
                    errors.insert(
                        "credit_days".into(),
                        "Credit days must be a non-negative integer.".into(),
                    );
                    preview_rows.push(PartyCsvPreviewRow {
                        row_number,
                        name,
                        party_type,
                        gstin: get(row, idx("gstin")),
                        valid: false,
                        warnings: vec![],
                        errors,
                    });
                    continue;
                }
            },
            _ => 0,
        };

        let input = PartyInput {
            is_prospect: None,
            name: name.clone(),
            party_type: party_type.clone(),
            gstin: get(row, idx("gstin")),
            pan: get(row, idx("pan")),
            billing_address_line1: get(row, idx("billing_address_line1")),
            billing_address_line2: get(row, idx("billing_address_line2")),
            billing_city: get(row, idx("billing_city")),
            billing_state_code: get(row, idx("billing_state_code")),
            billing_pincode: get(row, idx("billing_pincode")),
            shipping_address_line1: get(row, idx("shipping_address_line1")),
            shipping_address_line2: get(row, idx("shipping_address_line2")),
            shipping_city: get(row, idx("shipping_city")),
            shipping_state_code: get(row, idx("shipping_state_code")),
            shipping_pincode: get(row, idx("shipping_pincode")),
            phone: get(row, idx("phone")),
            email: get(row, idx("email")),
            credit_days,
            credit_limit: get(row, idx("credit_limit")).unwrap_or_else(|| "0.00".into()),
            opening_balance: get(row, idx("opening_balance")).unwrap_or_else(|| "0.00".into()),
            opening_balance_type: get(row, idx("opening_balance_type"))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "dr".into()),
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        };

        match validate_party_input(input) {
            Ok(v) => {
                let mut errors = BTreeMap::new();
                let dup = check_duplicates_conn(conn, Some(&v.name), v.gstin.as_deref(), None)?;
                let mut warnings = dup.warnings;

                if let Some(ref g) = v.gstin
                    && (dup.duplicate_gstin || !seen_gstins.insert(g.clone()))
                {
                    errors.insert(
                        "gstin".into(),
                        "Duplicate GSTIN in database or earlier CSV row.".into(),
                    );
                }

                let lower_name = v.name.to_lowercase();
                if !seen_names.insert(lower_name) && !dup.duplicate_name {
                    warnings.push("Duplicate party name within CSV.".into());
                }

                let valid = errors.is_empty();
                preview_rows.push(PartyCsvPreviewRow {
                    row_number,
                    name: v.name.clone(),
                    party_type: v.party_type.clone(),
                    gstin: v.gstin.clone(),
                    valid,
                    warnings,
                    errors,
                });
                if valid {
                    validated_rows.push(v);
                }
            }
            Err(errors) => {
                preview_rows.push(PartyCsvPreviewRow {
                    row_number,
                    name,
                    party_type,
                    gstin: get(row, idx("gstin")),
                    valid: false,
                    warnings: vec![],
                    errors,
                });
            }
        }
    }

    Ok((preview_rows, validated_rows))
}

pub fn preview_parties_csv_import(
    db: &Database,
    bytes: Vec<u8>,
) -> Result<PartyCsvPreviewResult, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let (rows, _) = parse_csv_parties(&conn, &bytes)?;
    let total_rows = u32::try_from(rows.len()).unwrap_or(0);
    let valid_rows = u32::try_from(rows.iter().filter(|r| r.valid).count()).unwrap_or(0);
    let error_rows = total_rows.saturating_sub(valid_rows);
    Ok(PartyCsvPreviewResult {
        total_rows,
        valid_rows,
        error_rows,
        rows,
    })
}

pub fn commit_parties_csv_import(
    db: &Database,
    bytes: Vec<u8>,
) -> Result<PartyCsvCommitResult, AppError> {
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let dev_id = device_id(&conn)?;
    let (preview_rows, validated_rows) = parse_csv_parties(&conn, &bytes)?;
    if preview_rows.iter().any(|r| !r.valid) {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "Fix CSV row errors before importing.".into(),
            fields: None,
        });
    }

    let tx = conn
        .transaction()
        .map_err(|_| AppError::internal("csv_import_tx"))?;
    let now = chrono::Utc::now().to_rfc3339();
    for v in &validated_rows {
        insert_party_tx(&tx, v, &dev_id, &now)?;
    }
    tx.commit()
        .map_err(|_| AppError::internal("csv_import_commit"))?;

    Ok(PartyCsvCommitResult {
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

pub fn export_parties_csv(db: &Database, input: ListPartiesInput) -> Result<String, AppError> {
    let mut export_input = input;
    export_input.limit = Some(500);
    export_input.offset = Some(0);
    let list = list_parties(db, export_input)?;

    let mut out = String::from(
        "name,party_type,gstin,pan,billing_address_line1,billing_address_line2,billing_city,billing_state_code,billing_pincode,shipping_address_line1,shipping_address_line2,shipping_city,shipping_state_code,shipping_pincode,phone,email,credit_days,credit_limit,opening_balance,opening_balance_type,is_active\n",
    );
    for p in list.items {
        let cells = [
            p.name,
            p.party_type,
            p.gstin.unwrap_or_default(),
            p.pan.unwrap_or_default(),
            p.billing_address_line1.unwrap_or_default(),
            p.billing_address_line2.unwrap_or_default(),
            p.billing_city.unwrap_or_default(),
            p.billing_state_code.unwrap_or_default(),
            p.billing_pincode.unwrap_or_default(),
            p.shipping_address_line1.unwrap_or_default(),
            p.shipping_address_line2.unwrap_or_default(),
            p.shipping_city.unwrap_or_default(),
            p.shipping_state_code.unwrap_or_default(),
            p.shipping_pincode.unwrap_or_default(),
            p.phone.unwrap_or_default(),
            p.email.unwrap_or_default(),
            p.credit_days.to_string(),
            p.credit_limit,
            p.opening_balance,
            p.opening_balance_type,
            if p.is_active { "true" } else { "false" }.into(),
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

    fn sample_party(name: &str, gstin: Option<String>) -> PartyInput {
        PartyInput {
            is_prospect: None,
            name: name.into(),
            party_type: "customer".into(),
            gstin,
            pan: None,
            billing_address_line1: Some("12 MG Road".into()),
            billing_address_line2: None,
            billing_city: Some("Pune".into()),
            billing_state_code: None, // Should auto-fill from GSTIN
            billing_pincode: Some("411001".into()),
            shipping_address_line1: Some("Warehouse 4".into()),
            shipping_address_line2: None,
            shipping_city: Some("Bengaluru".into()),
            shipping_state_code: Some("29".into()),
            shipping_pincode: Some("560001".into()),
            phone: Some("9876543210".into()),
            email: Some("accounts@example.com".into()),
            credit_days: 30,
            credit_limit: "100000.00".into(),
            opening_balance: "2500.50".into(),
            opening_balance_type: "dr".into(),
            price_list_id: None,
            msme_type: None,
            udyam_number: None,
        }
    }

    #[test]
    fn crud_autofill_audit_deactivate_restore_and_duplicates() {
        let (_dir, db) = test_db();
        let gstin = valid_gstin("27", "AAPFU0939F");

        // Create auto-fills billing_state_code and pan from GSTIN
        let created = create_party(&db, sample_party("Acme Traders", Some(gstin.clone()))).unwrap();
        assert_eq!(created.party.billing_state_code.as_deref(), Some("27"));
        assert_eq!(created.party.pan.as_deref(), Some("AAPFU0939F"));
        assert_eq!(created.party.opening_balance, "2500.50");
        assert!(created.warnings.is_empty());

        // Duplicate GSTIN rejected
        let dup_gstin_err =
            create_party(&db, sample_party("Other Co", Some(gstin.clone()))).unwrap_err();
        assert_eq!(dup_gstin_err.code, "DUPLICATE_GSTIN");

        // Duplicate name emits warning (unregistered)
        let dup_name = create_party(&db, sample_party("Acme Traders", None)).unwrap();
        assert!(!dup_name.warnings.is_empty());

        // Search & filter
        let list = list_parties(
            &db,
            ListPartiesInput {
                search: Some("Acme".into()),
                party_type: Some("customer".into()),
                active_filter: Some("active".into()),
                sort_by: Some("name".into()),
                sort_dir: Some("asc".into()),
                limit: Some(50),
                offset: Some(0),
            },
        )
        .unwrap();
        assert_eq!(list.total, 2);

        // Update + Deactivate + Restore
        let mut up_in = sample_party("Acme Traders Pvt Ltd", Some(gstin));
        up_in.party_type = "both".into();
        let updated = update_party(&db, created.party.id.clone(), up_in).unwrap();
        assert_eq!(updated.party.party_type, "both");

        let deactivated = deactivate_party(&db, created.party.id.clone()).unwrap();
        assert!(!deactivated.is_active);
        assert!(deactivated.deleted_at.is_some());

        let restored = restore_party(&db, created.party.id.clone()).unwrap();
        assert!(restored.is_active);
        assert!(restored.deleted_at.is_none());

        // Verify audit_log captured create, update, delete, restore
        let conn = db.0.lock().unwrap();
        let audit_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM audit_log WHERE entity = 'parties' AND entity_id = ?1",
                [&created.party.id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(audit_count, 4);
    }

    #[test]
    fn csv_dry_run_commit_and_export() {
        let (_dir, db) = test_db();
        let gstin = valid_gstin("27", "AAPFU0939F");

        let bad_csv = format!(
            "name,party_type,gstin,opening_balance,opening_balance_type\nValid Party,customer,{gstin},100.00,dr\n,vendor,INVALID,50.00,cr\n"
        );
        let preview = preview_parties_csv_import(&db, bad_csv.as_bytes().to_vec()).unwrap();
        assert_eq!(preview.total_rows, 2);
        assert_eq!(preview.valid_rows, 1);
        assert_eq!(preview.error_rows, 1);
        assert!(!preview.rows[1].valid);
        assert!(preview.rows[1].errors.contains_key("name"));
        assert!(preview.rows[1].errors.contains_key("gstin"));

        // Commit rejects invalid CSV
        assert!(commit_parties_csv_import(&db, bad_csv.as_bytes().to_vec()).is_err());

        // Commit valid CSV
        let good_csv = format!(
            "name,party_type,gstin,opening_balance,opening_balance_type\nValid Party,customer,{gstin},100.00,dr\n\"Sharma, Sons\",vendor,,250.50,cr\n"
        );
        let committed = commit_parties_csv_import(&db, good_csv.as_bytes().to_vec()).unwrap();
        assert_eq!(committed.imported_count, 2);
        {
            let conn = db.0.lock().unwrap();
            // insert_party_tx records one audit entry per imported party inside the import transaction.
            let row_audit: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM audit_log WHERE entity = 'parties' AND action = 'create'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(row_audit, 2);
        }

        let exported = export_parties_csv(
            &db,
            ListPartiesInput {
                search: None,
                party_type: None,
                active_filter: Some("active".into()),
                sort_by: Some("name".into()),
                sort_dir: Some("asc".into()),
                limit: None,
                offset: None,
            },
        )
        .unwrap();
        assert!(exported.contains("\"Sharma, Sons\""));
        assert!(exported.contains(&gstin));
    }

    #[test]
    fn create_prospect_records_party_create_audit_entry() {
        let (_dir, db) = test_db();
        let prospect =
            create_prospect(&db, "Prospect Co".into(), Some("9876500000".into())).unwrap();
        assert!(prospect.party.is_prospect);
        let conn = db.0.lock().unwrap();
        let (action, after_json): (String, String) = conn
            .query_row(
                "SELECT action, after_json FROM audit_log
                 WHERE entity = 'parties' AND entity_id = ?1",
                [&prospect.party.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(action, "create");
        let after: serde_json::Value = serde_json::from_str(&after_json).unwrap();
        assert_eq!(after["name"], "Prospect Co");
        assert_eq!(after["party_type"], "customer");
    }
}
