// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! G01: optional licensed GSTIN lookup provider (off by default, no bundled
//! credentials), cached results, confirmation before filling party fields,
//! recorded source and verified-on date, plus "create or update party" offers
//! from imported files (IRN response, purchase register / GSTR-2B / IMS data).

use crate::{
    db::Database,
    services::{AppError, audit::record_audit, os_keychain},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use billing_core::gstin::inspect_gstin;
use chrono::Local;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

const KEYCHAIN_SERVICE: &str = "gstin-lookup-provider";
fn keychain_account() -> String {
    match super::workspaces::active_slot() {
        1 => "api_key".into(),
        slot => format!("api_key_workspace_{slot}"),
    }
}
const PROVIDER_HTTP_TIMEOUT_SECS: u64 = 10;
const PROVIDER_MAX_BYTES: usize = 262_144;

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(field.to_owned(), message.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: "Some fields need attention.".into(),
        fields: Some(fields),
    }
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

fn today() -> String {
    Local::now().date_naive().format("%Y-%m-%d").to_string()
}

fn load_device_id(conn: &Connection) -> Result<String, AppError> {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton = 1",
        [],
        |r| r.get(0),
    )
    .map_err(|_| AppError::internal("device_identity"))
}

// ---------------------------------------------------------------------------
// Optional provider interface (none enabled, no bundled credentials)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ProviderLookupResult {
    pub gstin: String,
    pub status: String,
    pub legal_name: Option<String>,
    pub trade_name: Option<String>,
    pub state_code: Option<String>,
    pub address: Option<String>,
    pub source: String,
    pub verified_on: String,
    pub raw_json: Option<String>,
}

/// A licensed GSTIN-lookup provider. Billify ships no provider; the user must
/// enable and configure their own in Settings. Only the GSTIN is sent.
pub trait GstinLookupProvider: Send + Sync {
    #[allow(clippy::too_many_arguments)]
    fn lookup(
        &self,
        gstin: &str,
        endpoint_url: &str,
        auth_header: &str,
        auth_scheme: &str,
        api_key: &str,
        source: &str,
        verified_on: &str,
    ) -> Result<ProviderLookupResult, AppError>;
}

pub fn normalise_provider_status(raw: &str) -> String {
    let value = raw.trim().to_ascii_lowercase();
    if value.contains("cancel") {
        "cancelled".into()
    } else if value.contains("suspend") {
        "suspended".into()
    } else if value.contains("inactive") || value.contains("in-active") {
        "inactive".into()
    } else if value.contains("active") {
        "active".into()
    } else {
        "unknown".into()
    }
}

fn provider_text(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(found) = obj.get(*key) {
            match found {
                Value::String(s) => {
                    let t = s.trim();
                    if !t.is_empty() {
                        return Some(t.to_owned());
                    }
                }
                Value::Number(n) => return Some(n.to_string()),
                Value::Object(_) => {
                    // Some providers wrap an address object with an `adr` text.
                    if let Some(inner) = found
                        .as_object()
                        .and_then(|o| provider_text(o, &["adr", "address", "addr"]))
                    {
                        return Some(inner);
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// Parses a provider JSON response tolerantly (top-level or inside `data`).
pub fn parse_provider_response(
    gstin: &str,
    body: &str,
    source: &str,
    verified_on: &str,
) -> Result<ProviderLookupResult, AppError> {
    let value: Value = serde_json::from_str(body).map_err(|_| AppError {
        code: "GSTIN_PROVIDER_RESPONSE".into(),
        message: "The GSTIN provider returned a response that is not valid JSON.".into(),
        fields: None,
    })?;
    let root = value.as_object().ok_or_else(|| AppError {
        code: "GSTIN_PROVIDER_RESPONSE".into(),
        message: "The GSTIN provider returned an unexpected JSON shape.".into(),
        fields: None,
    })?;
    let obj = match root.get("data") {
        Some(Value::Object(inner)) => inner,
        _ => root,
    };
    let status_raw = provider_text(
        obj,
        &[
            "status",
            "sts",
            "gstin_status",
            "registration_status",
            "status_of_gstin",
        ],
    )
    .ok_or_else(|| AppError {
        code: "GSTIN_PROVIDER_RESPONSE".into(),
        message: "The GSTIN provider response has no status field.".into(),
        fields: None,
    })?;
    let returned_gstin = provider_text(obj, &["gstin", "Gstin", "GSTIN"]).unwrap_or_default();
    if !returned_gstin.is_empty() && !returned_gstin.eq_ignore_ascii_case(gstin) {
        return Err(AppError {
            code: "GSTIN_PROVIDER_RESPONSE".into(),
            message: "The GSTIN provider response is for a different GSTIN.".into(),
            fields: None,
        });
    }
    let state_code = provider_text(obj, &["state_code", "stcd", "stateCode", "stc"])
        .map(|v| {
            let digits: String = v.chars().filter(char::is_ascii_digit).take(2).collect();
            digits
        })
        .filter(|v| v.len() == 2);
    Ok(ProviderLookupResult {
        gstin: gstin.to_ascii_uppercase(),
        status: normalise_provider_status(&status_raw),
        legal_name: provider_text(obj, &["legal_name", "lgnm", "legalName", "legalname"]),
        trade_name: provider_text(obj, &["trade_name", "tradeNam", "tradeNm", "tradename"]),
        state_code,
        address: provider_text(obj, &["address", "pradr", "adr", "addr", "address_line"]),
        source: source.to_owned(),
        verified_on: verified_on.to_owned(),
        raw_json: Some(body.to_owned()),
    })
}

/// Generic JSON-over-HTTPS adapter for a provider the user has an agreement
/// with. It sends only the GSTIN (as the `gstin` query parameter, or replaces
/// `{gstin}` in the configured endpoint) plus the API key header. It performs
/// no scraping and no captcha bypass.
pub struct HttpJsonProvider;

impl GstinLookupProvider for HttpJsonProvider {
    fn lookup(
        &self,
        gstin: &str,
        endpoint_url: &str,
        auth_header: &str,
        auth_scheme: &str,
        api_key: &str,
        source: &str,
        verified_on: &str,
    ) -> Result<ProviderLookupResult, AppError> {
        let url = if endpoint_url.contains("{gstin}") {
            endpoint_url.replace("{gstin}", gstin)
        } else if endpoint_url.contains('?') {
            format!("{endpoint_url}&gstin={gstin}")
        } else {
            format!("{endpoint_url}?gstin={gstin}")
        };
        let parsed = reqwest::Url::parse(&url)
            .map_err(|_| field_err("endpoint_url", "Enter a valid HTTPS endpoint URL."))?;
        if parsed.scheme() != "https" || parsed.host_str().is_none() {
            return Err(field_err(
                "endpoint_url",
                "The provider endpoint must be an HTTPS URL.",
            ));
        }
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(PROVIDER_HTTP_TIMEOUT_SECS))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| AppError::internal("gstin_provider_client"))?;
        let header_name = if auth_header.trim().is_empty() {
            "Authorization"
        } else {
            auth_header.trim()
        };
        let header_value = if auth_scheme.trim().is_empty() {
            api_key.to_owned()
        } else {
            format!("{} {api_key}", auth_scheme.trim())
        };
        let response = client
            .get(parsed)
            .header(header_name, header_value)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .map_err(|_| AppError {
                code: "GSTIN_PROVIDER_UNAVAILABLE".into(),
                message: "The configured GSTIN provider could not be reached.".into(),
                fields: None,
            })?;
        if !response.status().is_success() {
            return Err(AppError {
                code: "GSTIN_PROVIDER_UNAVAILABLE".into(),
                message: format!(
                    "The GSTIN provider returned HTTP {}.",
                    response.status().as_u16()
                ),
                fields: None,
            });
        }
        let body = response.text().map_err(|_| AppError {
            code: "GSTIN_PROVIDER_RESPONSE".into(),
            message: "The GSTIN provider response could not be read.".into(),
            fields: None,
        })?;
        if body.len() > PROVIDER_MAX_BYTES {
            return Err(AppError {
                code: "GSTIN_PROVIDER_RESPONSE".into(),
                message: "The GSTIN provider response is too large.".into(),
                fields: None,
            });
        }
        parse_provider_response(gstin, &body, source, verified_on)
    }
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct GstinProviderSettingsDto {
    pub enabled: bool,
    pub provider_name: String,
    pub endpoint_url: Option<String>,
    pub auth_header: String,
    pub auth_scheme: String,
    pub cache_days: u32,
    pub has_api_key: bool,
    pub updated_by: Option<String>,
    pub updated_at: String,
    pub notice: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct SetGstinProviderSettingsInput {
    pub enabled: bool,
    pub provider_name: String,
    pub endpoint_url: Option<String>,
    pub api_key: Option<String>,
    pub clear_api_key: Option<bool>,
    pub auth_header: Option<String>,
    pub auth_scheme: Option<String>,
    pub cache_days: Option<u32>,
}

fn read_provider_settings_conn(conn: &Connection) -> Result<GstinProviderSettingsDto, AppError> {
    let (
        enabled,
        provider_name,
        endpoint_url,
        auth_header,
        auth_scheme,
        cache_days,
        updated_by,
        updated_at,
    ) = conn
        .query_row(
            "SELECT enabled, provider_name, endpoint_url, auth_header, auth_scheme,
                    cache_days, updated_by, updated_at
             FROM gstin_provider_settings WHERE singleton = 1",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)? != 0,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, String>(7)?,
                ))
            },
        )
        .map_err(|_| AppError::internal("gstin_provider_settings_load"))?;
    let has_api_key = os_keychain::read_secret(KEYCHAIN_SERVICE, &keychain_account())
        .ok()
        .flatten()
        .is_some();
    Ok(GstinProviderSettingsDto {
        enabled,
        provider_name,
        endpoint_url,
        auth_header,
        auth_scheme,
        cache_days: u32::try_from(cache_days).unwrap_or(30),
        has_api_key,
        updated_by,
        updated_at,
        notice: "No GSTIN lookup provider is enabled by default and Billify bundles no credentials. If you configure your own licensed provider it is off until you enable it here, sends only the GSTIN, keeps the API key in the OS keychain, caches results, and requires confirmation before filling any field. Use the GST portal search link for free manual checks.".into(),
    })
}

pub fn get_gstin_provider_settings(db: &Database) -> Result<GstinProviderSettingsDto, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    read_provider_settings_conn(&conn)
}

fn validate_https_endpoint(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    let parsed = reqwest::Url::parse(trimmed)
        .map_err(|_| field_err("endpoint_url", "Enter a valid HTTPS endpoint URL."))?;
    if parsed.scheme() != "https" || parsed.host_str().is_none() {
        return Err(field_err(
            "endpoint_url",
            "The provider endpoint must be an HTTPS URL.",
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(field_err(
            "endpoint_url",
            "Do not put credentials in the endpoint URL; use the API key field.",
        ));
    }
    Ok(trimmed.to_owned())
}

pub fn set_gstin_provider_settings(
    db: &Database,
    input: SetGstinProviderSettingsInput,
) -> Result<GstinProviderSettingsDto, AppError> {
    let provider_name = input.provider_name.trim().to_owned();
    if input.enabled && provider_name.is_empty() {
        return Err(field_err(
            "provider_name",
            "Enter the name of your licensed GSTIN provider.",
        ));
    }
    if provider_name.chars().count() > 120 {
        return Err(field_err(
            "provider_name",
            "Provider name must be 120 characters or fewer.",
        ));
    }
    let endpoint_url = match opt_trimmed(input.endpoint_url) {
        Some(url) => Some(validate_https_endpoint(&url)?),
        None => None,
    };
    if input.enabled && endpoint_url.is_none() {
        return Err(field_err(
            "endpoint_url",
            "Enter the HTTPS lookup endpoint of your provider.",
        ));
    }
    let auth_header = opt_trimmed(input.auth_header).unwrap_or_else(|| "Authorization".into());
    if auth_header.len() > 64
        || !auth_header
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err(field_err(
            "auth_header",
            "Use letters, digits or hyphens for the header name.",
        ));
    }
    let auth_scheme = input
        .auth_scheme
        .unwrap_or_else(|| "Bearer".into())
        .trim()
        .to_owned();
    if auth_scheme.len() > 32 || !auth_scheme.chars().all(|c| !c.is_control()) {
        return Err(field_err("auth_scheme", "Enter a valid auth scheme."));
    }
    let cache_days = input.cache_days.unwrap_or(30);
    if cache_days > 365 {
        return Err(field_err(
            "cache_days",
            "Cache days must be between 0 and 365.",
        ));
    }
    if let Some(key) = input
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
    {
        os_keychain::store_secret(KEYCHAIN_SERVICE, &keychain_account(), key)?;
    }
    if input.clear_api_key.unwrap_or(false) {
        os_keychain::delete_secret(KEYCHAIN_SERVICE, &keychain_account())?;
    }
    let has_key = os_keychain::read_secret(KEYCHAIN_SERVICE, &keychain_account())
        .ok()
        .flatten()
        .is_some();
    if input.enabled && !has_key {
        return Err(field_err(
            "api_key",
            "Enter the API key for your provider; it is stored in the OS keychain.",
        ));
    }
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let device = load_device_id(&conn)?;
    let actor = crate::services::auth::current_actor().unwrap_or_else(|| device.clone());
    let now = chrono::Utc::now().to_rfc3339();
    let before = read_provider_settings_conn(&conn)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("gstin_provider_tx"))?;
    tx.execute(
        "UPDATE gstin_provider_settings
         SET enabled = ?1, provider_name = ?2, endpoint_url = ?3,
             auth_header = ?4, auth_scheme = ?5, cache_days = ?6,
             updated_by = ?7, updated_at = ?8
         WHERE singleton = 1",
        params![
            i64::from(input.enabled),
            provider_name,
            endpoint_url,
            auth_header,
            auth_scheme,
            i64::from(cache_days),
            actor,
            now,
        ],
    )
    .map_err(|_| AppError::internal("gstin_provider_update"))?;
    record_audit(
        &tx,
        "gstin_provider_settings",
        "1",
        "update",
        Some(&actor),
        Some(
            &serde_json::json!({
                "enabled": before.enabled,
                "provider_name": before.provider_name,
                "endpoint_url": before.endpoint_url,
                "has_api_key": before.has_api_key,
            })
            .to_string(),
        ),
        Some(
            &serde_json::json!({
                "enabled": input.enabled,
                "provider_name": provider_name,
                "endpoint_url": endpoint_url,
                "has_api_key": has_key,
            })
            .to_string(),
        ),
        &device,
    )
    .map_err(|_| AppError::internal("gstin_provider_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("gstin_provider_commit"))?;
    read_provider_settings_conn(&conn)
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct LookupGstinInput {
    pub gstin: String,
    pub refresh: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct GstinLookupPreviewDto {
    pub gstin: String,
    pub status: String,
    pub legal_name: Option<String>,
    pub trade_name: Option<String>,
    pub state_code: Option<String>,
    pub address: Option<String>,
    pub source: String,
    pub verified_on: String,
    pub from_cache: bool,
    pub stale_after_days: u32,
    pub notice: String,
}

type CachedPreviewRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
);

type CachedLookupRow = (String, Option<String>, Option<String>, String, String);

fn cached_preview(
    conn: &Connection,
    gstin: &str,
    cache_days: u32,
    refresh: bool,
) -> Result<Option<GstinLookupPreviewDto>, AppError> {
    if refresh {
        return Ok(None);
    }
    let row: Option<CachedPreviewRow> = conn
        .query_row(
            "SELECT status, legal_name, trade_name, state_code, address, source, verified_on
             FROM gstin_lookup_cache WHERE gstin = ?1",
            [gstin],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional()
        .map_err(|_| AppError::internal("gstin_cache_lookup"))?;
    let Some((status, legal_name, trade_name, state_code, address, source, verified_on)) = row
    else {
        return Ok(None);
    };
    let fresh = chrono::NaiveDate::parse_from_str(&verified_on, "%Y-%m-%d")
        .ok()
        .is_some_and(|d| {
            let age = (Local::now().date_naive() - d).num_days();
            cache_days > 0 && age <= i64::from(cache_days)
        });
    if !fresh {
        return Ok(None);
    }
    Ok(Some(GstinLookupPreviewDto {
        gstin: gstin.to_owned(),
        status,
        legal_name,
        trade_name,
        state_code,
        address,
        source,
        verified_on,
        from_cache: true,
        stale_after_days: crate::services::gstin_validation::GSTIN_STALE_AFTER_DAYS,
        notice: "Cached provider result. Confirm before filling any party field.".into(),
    }))
}

/// Performs (or reuses the cache for) a lookup using the supplied provider.
/// Used by the command with `HttpJsonProvider` and by tests with a fake provider.
pub fn lookup_gstin_with_provider_using(
    db: &Database,
    input: LookupGstinInput,
    provider: &dyn GstinLookupProvider,
) -> Result<GstinLookupPreviewDto, AppError> {
    lookup_gstin_with_provider_using_key(db, input, provider, None)
}

/// Same as [`lookup_gstin_with_provider_using`], with an optional explicit API
/// key (used by tests so they never touch the real OS keychain entry).
pub fn lookup_gstin_with_provider_using_key(
    db: &Database,
    input: LookupGstinInput,
    provider: &dyn GstinLookupProvider,
    api_key_override: Option<&str>,
) -> Result<GstinLookupPreviewDto, AppError> {
    let inspection = inspect_gstin(&input.gstin);
    if !inspection.valid {
        let message = inspection
            .errors
            .first()
            .map(|e| e.message.clone())
            .unwrap_or_else(|| "Enter a valid GSTIN.".into());
        return Err(field_err("gstin", message));
    }
    let gstin = inspection.normalised;
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let settings = read_provider_settings_conn(&conn)?;
    if !settings.enabled {
        return Err(AppError {
            code: "GSTIN_LOOKUP_DISABLED".into(),
            message: "No licensed GSTIN lookup provider is enabled. Enable and configure your provider in Settings, or use the Verify on GST portal link.".into(),
            fields: None,
        });
    }
    if let Some(preview) = cached_preview(
        &conn,
        &gstin,
        settings.cache_days,
        input.refresh.unwrap_or(false),
    )? {
        return Ok(preview);
    }
    let endpoint = settings.endpoint_url.clone().ok_or_else(|| {
        field_err(
            "endpoint_url",
            "Configure the provider endpoint URL in Settings.",
        )
    })?;
    let api_key = match api_key_override {
        Some(key) => key.to_owned(),
        None => os_keychain::read_secret(KEYCHAIN_SERVICE, &keychain_account())
            .ok()
            .flatten()
            .ok_or_else(|| field_err("api_key", "Enter the provider API key in Settings."))?,
    };
    let verified_on = today();
    let source = if settings.provider_name.is_empty() {
        "provider".to_owned()
    } else {
        format!("provider:{}", settings.provider_name)
    };
    let result = provider.lookup(
        &gstin,
        &endpoint,
        &settings.auth_header,
        &settings.auth_scheme,
        &api_key,
        &source,
        &verified_on,
    )?;
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("gstin_cache_tx"))?;
    tx.execute(
        "INSERT INTO gstin_lookup_cache (
            gstin, status, legal_name, trade_name, state_code, address,
            source, verified_on, raw_json, created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)
         ON CONFLICT(gstin) DO UPDATE SET
            status = excluded.status, legal_name = excluded.legal_name,
            trade_name = excluded.trade_name, state_code = excluded.state_code,
            address = excluded.address, source = excluded.source,
            verified_on = excluded.verified_on, raw_json = excluded.raw_json,
            updated_at = excluded.updated_at",
        params![
            result.gstin,
            result.status,
            result.legal_name,
            result.trade_name,
            result.state_code,
            result.address,
            result.source,
            result.verified_on,
            result.raw_json,
            now,
        ],
    )
    .map_err(|_| AppError::internal("gstin_cache_upsert"))?;
    tx.commit()
        .map_err(|_| AppError::internal("gstin_cache_commit"))?;
    Ok(GstinLookupPreviewDto {
        gstin: result.gstin,
        status: result.status,
        legal_name: result.legal_name,
        trade_name: result.trade_name,
        state_code: result.state_code,
        address: result.address,
        source: result.source,
        verified_on: result.verified_on,
        from_cache: false,
        stale_after_days: crate::services::gstin_validation::GSTIN_STALE_AFTER_DAYS,
        notice: "Review this preview; applying it fills only empty party fields and records the source and verified-on date.".into(),
    })
}

pub fn lookup_gstin_with_provider(
    db: &Database,
    input: LookupGstinInput,
) -> Result<GstinLookupPreviewDto, AppError> {
    lookup_gstin_with_provider_using(db, input, &HttpJsonProvider)
}

// ---------------------------------------------------------------------------
// Party GSTIN verification status, warnings and applying a confirmed lookup
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ApplyGstinLookupInput {
    pub party_id: String,
    pub gstin: String,
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct RecordPartyGstinStatusInput {
    pub party_id: String,
    pub status: String,
}

const ALLOWED_GSTIN_STATUSES: [&str; 6] = [
    "unverified",
    "active",
    "cancelled",
    "suspended",
    "inactive",
    "unknown",
];

type PartyGstinRow = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn load_party_gstin_row(conn: &Connection, party_id: &str) -> Result<PartyGstinRow, AppError> {
    conn.query_row(
        "SELECT gstin, billing_address_line1, billing_state_code, pan
         FROM parties WHERE id = ?1 AND deleted_at IS NULL",
        [party_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )
    .optional()
    .map_err(|_| AppError::internal("party_gstin_row"))?
    .ok_or_else(|| AppError {
        code: "NOT_FOUND".into(),
        message: "Party not found.".into(),
        fields: None,
    })
}

/// Applies a cached provider lookup after the user confirmed the preview. Only
/// empty party fields are filled (existing user data is never overwritten) and
/// the source and verified-on date are recorded.
pub fn apply_gstin_provider_result(
    db: &Database,
    input: ApplyGstinLookupInput,
) -> Result<crate::services::parties::PartyDto, AppError> {
    let inspection = inspect_gstin(&input.gstin);
    if !inspection.valid {
        return Err(field_err("gstin", "Enter a valid GSTIN."));
    }
    let gstin = inspection.normalised;
    let party_id = input.party_id.trim().to_owned();
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let cache: Option<CachedLookupRow> = conn
        .query_row(
            "SELECT status, legal_name, address, source, verified_on
             FROM gstin_lookup_cache WHERE gstin = ?1",
            [&gstin],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .optional()
        .map_err(|_| AppError::internal("gstin_cache_apply_lookup"))?;
    let Some((status, legal_name, address, source, verified_on)) = cache else {
        return Err(AppError {
            code: "GSTIN_LOOKUP_MISSING".into(),
            message: "Run the provider lookup preview before applying it.".into(),
            fields: None,
        });
    };
    let device = load_device_id(&conn)?;
    let actor = crate::services::auth::current_actor().unwrap_or_else(|| device.clone());
    let now = chrono::Utc::now().to_rfc3339();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("apply_gstin_tx"))?;
    let (party_gstin, addr1, state_code, pan) = load_party_gstin_row(&tx, &party_id)?;
    let party_gstin = party_gstin.unwrap_or_default().trim().to_ascii_uppercase();
    if party_gstin != gstin {
        return Err(field_err(
            "party_id",
            "The lookup GSTIN does not match the party's GSTIN.",
        ));
    }
    let mut new_addr1 = addr1;
    if new_addr1
        .as_deref()
        .map(|v| v.trim().is_empty())
        .unwrap_or(true)
        && let Some(addr) = address.as_deref().map(str::trim).filter(|a| !a.is_empty())
    {
        new_addr1 = Some(addr.chars().take(200).collect());
    }
    let mut new_state = state_code;
    if new_state
        .as_deref()
        .map(|v| v.trim().is_empty())
        .unwrap_or(true)
    {
        new_state = inspection.state_code.clone();
    }
    let mut new_pan = pan.filter(|p| !p.trim().is_empty());
    if new_pan.is_none() {
        new_pan = inspection.pan.clone();
    }
    let _ = legal_name;
    tx.execute(
        "UPDATE parties SET
            billing_address_line1 = ?1,
            billing_state_code = COALESCE(billing_state_code, ?2),
            pan = COALESCE(NULLIF(trim(COALESCE(pan, '')), ''), ?3),
            gstin_status = ?4,
            gstin_verified_on = ?5,
            gstin_verification_source = ?6,
            updated_at = ?7
         WHERE id = ?8",
        params![
            new_addr1,
            new_state,
            new_pan,
            status,
            verified_on,
            source,
            now,
            party_id,
        ],
    )
    .map_err(|_| AppError::internal("apply_gstin_update"))?;
    record_audit(
        &tx,
        "parties",
        &party_id,
        "update",
        Some(&actor),
        None,
        Some(
            &serde_json::json!({
                "gstin": gstin,
                "status": status,
                "source": source,
                "verified_on": verified_on,
            })
            .to_string(),
        ),
        &device,
    )
    .map_err(|_| AppError::internal("apply_gstin_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("apply_gstin_commit"))?;
    drop(conn);
    crate::services::parties::get_party(db, party_id)
}

/// Records a manual status observed by the user on the GST portal ("Verify on
/// GST portal" opens the portal search page). Sets last verified on to today
/// and source to `manual_portal`.
pub fn record_party_gstin_status(
    db: &Database,
    input: RecordPartyGstinStatusInput,
) -> Result<crate::services::parties::PartyDto, AppError> {
    let status = input.status.trim().to_lowercase();
    if !ALLOWED_GSTIN_STATUSES.contains(&status.as_str()) {
        return Err(field_err(
            "status",
            "Choose unverified, active, cancelled, suspended, inactive, or unknown.",
        ));
    }
    let party_id = input.party_id.trim().to_owned();
    let mut conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let device = load_device_id(&conn)?;
    let actor = crate::services::auth::current_actor().unwrap_or_else(|| device.clone());
    let now = chrono::Utc::now().to_rfc3339();
    let verified_on = today();
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| AppError::internal("record_gstin_tx"))?;
    let (party_gstin, _, _, _) = load_party_gstin_row(&tx, &party_id)?;
    if party_gstin
        .as_deref()
        .map(|g| g.trim().is_empty())
        .unwrap_or(true)
    {
        return Err(field_err(
            "party_id",
            "Add a GSTIN to the party before recording a verification.",
        ));
    }
    tx.execute(
        "UPDATE parties SET
            gstin_status = ?1,
            gstin_verified_on = ?2,
            gstin_verification_source = 'manual_portal',
            updated_at = ?3
         WHERE id = ?4",
        params![status, verified_on, now, party_id],
    )
    .map_err(|_| AppError::internal("record_gstin_update"))?;
    record_audit(
        &tx,
        "parties",
        &party_id,
        "update",
        Some(&actor),
        None,
        Some(
            &serde_json::json!({
                "status": status,
                "source": "manual_portal",
                "verified_on": verified_on,
            })
            .to_string(),
        ),
        &device,
    )
    .map_err(|_| AppError::internal("record_gstin_audit"))?;
    tx.commit()
        .map_err(|_| AppError::internal("record_gstin_commit"))?;
    drop(conn);
    crate::services::parties::get_party(db, party_id)
}

/// Warning shown at issue time when the party's GSTIN is marked cancelled.
pub fn get_party_gstin_warning(
    db: &Database,
    party_id: String,
) -> Result<Option<String>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let status: Option<Option<String>> = conn
        .query_row(
            "SELECT gstin_status FROM parties WHERE id = ?1",
            [&party_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("party_gstin_warning"))?;
    let Some(status) = status else {
        return Ok(None);
    };
    Ok(match status.as_deref() {
        Some("cancelled") => Some(
            "The party's GSTIN is marked cancelled. Verify it on the GST portal before issuing documents.".into(),
        ),
        _ => None,
    })
}

// ---------------------------------------------------------------------------
// Offer "create or update party" from imported files
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Type)]
pub struct ImportedPartyCandidateDto {
    /// `irn_response` | `gstr2b_import`
    pub source: String,
    /// `customer` | `vendor`
    pub role: String,
    pub gstin: String,
    pub name: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state_code: Option<String>,
    pub pincode: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub gstin_valid: bool,
    pub gstin_message: Option<String>,
    pub existing_party_id: Option<String>,
    pub existing_party_name: Option<String>,
    /// `create` | `update` | `invalid`
    pub action: String,
}

fn find_party_by_gstin(
    conn: &Connection,
    gstin: &str,
) -> Result<Option<(String, String)>, AppError> {
    conn.query_row(
        "SELECT id, name FROM parties
         WHERE gstin = ?1 AND deleted_at IS NULL
         ORDER BY is_active DESC, created_at ASC LIMIT 1",
        [gstin],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(|_| AppError::internal("party_by_gstin"))
}

#[allow(clippy::too_many_arguments)]
fn build_candidate(
    conn: &Connection,
    source: &str,
    role: &str,
    gstin: &str,
    name: Option<String>,
    address_line1: Option<String>,
    address_line2: Option<String>,
    city: Option<String>,
    state_code: Option<String>,
    pincode: Option<String>,
    phone: Option<String>,
    email: Option<String>,
) -> Result<ImportedPartyCandidateDto, AppError> {
    let inspection = inspect_gstin(gstin);
    let normalised = inspection.normalised.clone();
    let existing = if inspection.valid {
        find_party_by_gstin(conn, &normalised)?
    } else {
        None
    };
    let action = if !inspection.valid {
        "invalid"
    } else if existing.is_some() {
        "update"
    } else {
        "create"
    };
    Ok(ImportedPartyCandidateDto {
        source: source.to_owned(),
        role: role.to_owned(),
        gstin: normalised,
        name: opt_trimmed(name),
        address_line1: opt_trimmed(address_line1),
        address_line2: opt_trimmed(address_line2),
        city: opt_trimmed(city),
        state_code: opt_trimmed(state_code).or(inspection.state_code.clone()),
        pincode: opt_trimmed(pincode),
        phone: opt_trimmed(phone),
        email: opt_trimmed(email),
        gstin_valid: inspection.valid,
        gstin_message: inspection.errors.first().map(|e| e.message.clone()),
        existing_party_id: existing.as_ref().map(|(id, _)| id.clone()),
        existing_party_name: existing.map(|(_, name)| name),
        action: action.to_owned(),
    })
}

fn valid_gstin_field(raw: &str) -> Result<String, AppError> {
    let inspection = inspect_gstin(raw);
    if !inspection.valid {
        return Err(field_err(
            "gstin",
            inspection
                .errors
                .first()
                .map(|e| e.message.clone())
                .unwrap_or_else(|| "Enter a valid GSTIN.".into()),
        ));
    }
    Ok(inspection.normalised)
}

/// Supplier party candidates from imported received invoices (purchase-register
/// template, generic CSV/XLSX, and the IMS / GSTR-2B adapter download JSON).
/// Uses only the fields those files contain: supplier GSTIN and name.
pub fn preview_received_invoice_party_candidates(
    db: &Database,
    gstin: &str,
    tax_period: &str,
) -> Result<Vec<ImportedPartyCandidateDto>, AppError> {
    let gstin = valid_gstin_field(gstin)?;
    let period = tax_period.trim();
    if period.len() != 7 || period.as_bytes()[4] != b'-' {
        return Err(field_err(
            "tax_period",
            "Enter the return period as YYYY-MM.",
        ));
    }
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let rows: Vec<(String, Option<String>)> = {
        let mut stmt = conn
            .prepare(
                "SELECT r.supplier_gstin,
                        (SELECT r2.supplier_name FROM received_invoices r2
                         WHERE r2.gstin = r.gstin AND r2.tax_period = r.tax_period
                           AND r2.supplier_gstin = r.supplier_gstin
                         ORDER BY r2.updated_at DESC LIMIT 1)
                 FROM received_invoices r
                 WHERE r.gstin = ?1 AND r.tax_period = ?2
                 GROUP BY r.supplier_gstin
                 ORDER BY r.supplier_gstin",
            )
            .map_err(|_| AppError::internal("party_candidates_received_prepare"))?;
        stmt.query_map(params![gstin, period], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| AppError::internal("party_candidates_received_map"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| AppError::internal("party_candidates_received_collect"))?
    };
    let mut out = Vec::new();
    for (supplier_gstin, supplier_name) in rows {
        out.push(build_candidate(
            &conn,
            "gstr2b_import",
            "vendor",
            &supplier_gstin,
            supplier_name,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
        )?);
    }
    Ok(out)
}

fn jwt_claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn text_of(value: &Value, keys: &[&str]) -> Option<String> {
    let obj = value.as_object()?;
    for key in keys {
        match obj.get(*key) {
            Some(Value::String(s)) => {
                let t = s.trim();
                if !t.is_empty() {
                    return Some(t.to_owned());
                }
            }
            Some(Value::Number(n)) => return Some(n.to_string()),
            _ => {}
        }
    }
    None
}

/// Buyer and seller candidates from an IRP signed response JSON. Uses only the
/// fields the signed invoice really contains (BuyerDtls / SellerDtls: Gstin,
/// LglNm, TrdNm, Addr1, Addr2, Loc, Pin, Stcd, Ph, Em).
pub fn preview_irn_response_party_candidates(
    db: &Database,
    response_json: &str,
) -> Result<Vec<ImportedPartyCandidateDto>, AppError> {
    if response_json.len() > 2_000_000 {
        return Err(field_err(
            "response_json",
            "The response file exceeds the 2 MB limit.",
        ));
    }
    let response: Value = serde_json::from_str(response_json)
        .map_err(|_| field_err("response_json", "The file is not valid JSON."))?;
    let signed = text_of(
        &response,
        &["SignedInvoice", "SignedQRCode", "SignedQrCode"],
    )
    .ok_or_else(|| {
        field_err(
            "response_json",
            "The IRP response has no SignedInvoice or SignedQRCode payload.",
        )
    })?;
    let claims = jwt_claims(&signed)
        .ok_or_else(|| field_err("response_json", "The signed payload could not be decoded."))?;
    let invoice: Value = match claims.get("data") {
        Some(Value::String(data)) => serde_json::from_str(data).map_err(|_| {
            field_err(
                "response_json",
                "The signed invoice data is not valid JSON.",
            )
        })?,
        Some(Value::Object(_)) => claims["data"].clone(),
        _ => claims.clone(),
    };
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut out = Vec::new();
    for (key, role) in [("BuyerDtls", "customer"), ("SellerDtls", "vendor")] {
        let Some(details) = invoice.get(key).filter(|v| v.is_object()) else {
            continue;
        };
        let Some(gstin) = text_of(details, &["Gstin", "GSTIN"]) else {
            continue;
        };
        out.push(build_candidate(
            &conn,
            "irn_response",
            role,
            &gstin,
            text_of(details, &["LglNm", "LegalName"])
                .or_else(|| text_of(details, &["TrdNm", "TradeName"])),
            text_of(details, &["Addr1"]),
            text_of(details, &["Addr2"]),
            text_of(details, &["Loc"]),
            text_of(details, &["Stcd"]),
            text_of(details, &["Pin"]),
            text_of(details, &["Ph"]),
            text_of(details, &["Em"]),
        )?);
    }
    Ok(out)
}

#[derive(Debug, Clone, Deserialize, Type)]
pub struct ApplyImportedPartyInput {
    pub source: String,
    pub role: String,
    pub gstin: String,
    pub name: Option<String>,
    pub address_line1: Option<String>,
    pub address_line2: Option<String>,
    pub city: Option<String>,
    pub state_code: Option<String>,
    pub pincode: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    #[serde(default)]
    pub confirm_update: bool,
}

pub fn apply_imported_party_candidate(
    db: &Database,
    input: ApplyImportedPartyInput,
) -> Result<crate::services::parties::PartyMutationResult, AppError> {
    let role = input.role.trim().to_lowercase();
    if !matches!(role.as_str(), "customer" | "vendor" | "both") {
        return Err(field_err("role", "Choose customer or vendor."));
    }
    let source = input.source.trim().to_owned();
    let inspection = inspect_gstin(&input.gstin);
    if !inspection.valid {
        return Err(field_err(
            "gstin",
            inspection
                .errors
                .first()
                .map(|e| e.message.clone())
                .unwrap_or_else(|| "Enter a valid GSTIN.".into()),
        ));
    }
    let gstin = inspection.normalised.clone();
    let name = opt_trimmed(input.name);
    let verified_on = today();
    let existing = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        find_party_by_gstin(&conn, &gstin)?
    };
    if let Some((party_id, _existing_name)) = existing {
        if !input.confirm_update {
            return Err(AppError {
                code: "CONFIRMATION_REQUIRED".into(),
                message: "A party with this GSTIN already exists. Confirm to fill its empty fields from the import.".into(),
                fields: None,
            });
        }
        let mut conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        let device = load_device_id(&conn)?;
        let actor = crate::services::auth::current_actor().unwrap_or_else(|| device.clone());
        let now = chrono::Utc::now().to_rfc3339();
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| AppError::internal("import_party_update_tx"))?;
        type ExistingPartyRow = (
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
            Option<String>,
        );
        let existing_row: ExistingPartyRow = tx
            .query_row(
                "SELECT name, party_type, pan, billing_address_line1, billing_city,
                        billing_state_code, billing_pincode, phone, email
                 FROM parties WHERE id = ?1",
                [&party_id],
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
                    ))
                },
            )
            .map_err(|_| AppError::internal("import_party_existing"))?;
        let fill = |existing: Option<&str>, candidate: &Option<String>| -> Option<String> {
            if existing.map(|v| !v.trim().is_empty()).unwrap_or(false) {
                None
            } else {
                candidate.clone()
            }
        };
        let want_customer = role == "customer" || role == "both";
        let want_vendor = role == "vendor" || role == "both";
        let new_type = match existing_row.1.as_str() {
            "both" => "both",
            "customer" if want_vendor => "both",
            "vendor" if want_customer => "both",
            _ => existing_row.1.as_str(),
        };
        let new_pan = fill(existing_row.2.as_deref(), &inspection.pan);
        let new_addr1 = fill(existing_row.3.as_deref(), &input.address_line1);
        let new_city = fill(existing_row.4.as_deref(), &input.city);
        let new_state = fill(
            existing_row.5.as_deref(),
            &Some(inspection.state_code.clone().unwrap_or_default()).filter(|v| !v.is_empty()),
        );
        let new_pin = fill(existing_row.6.as_deref(), &input.pincode);
        let new_phone = fill(existing_row.7.as_deref(), &input.phone);
        let new_email = fill(existing_row.8.as_deref(), &input.email);
        let changed = new_type != existing_row.1
            || new_pan.is_some()
            || new_addr1.is_some()
            || new_city.is_some()
            || new_state.is_some()
            || new_pin.is_some()
            || new_phone.is_some()
            || new_email.is_some();
        tx.execute(
            "UPDATE parties SET
                party_type = ?1,
                pan = COALESCE(NULLIF(trim(COALESCE(pan, '')), ''), ?2),
                billing_address_line1 = COALESCE(NULLIF(trim(COALESCE(billing_address_line1, '')), ''), ?3),
                billing_city = COALESCE(NULLIF(trim(COALESCE(billing_city, '')), ''), ?4),
                billing_state_code = COALESCE(NULLIF(trim(COALESCE(billing_state_code, '')), ''), ?5),
                billing_pincode = COALESCE(NULLIF(trim(COALESCE(billing_pincode, '')), ''), ?6),
                phone = COALESCE(NULLIF(trim(COALESCE(phone, '')), ''), ?7),
                email = COALESCE(NULLIF(trim(COALESCE(email, '')), ''), ?8),
                gstin_verified_on = COALESCE(gstin_verified_on, ?9),
                gstin_verification_source = COALESCE(gstin_verification_source, ?10),
                gstin_status = COALESCE(gstin_status, 'unverified'),
                updated_at = ?11
             WHERE id = ?12",
            params![
                new_type,
                new_pan,
                new_addr1,
                new_city,
                new_state,
                new_pin,
                new_phone,
                new_email,
                verified_on,
                source,
                now,
                party_id,
            ],
        )
        .map_err(|_| AppError::internal("import_party_update"))?;
        record_audit(
            &tx,
            "parties",
            &party_id,
            "update",
            Some(&actor),
            None,
            Some(
                &serde_json::json!({
                    "source": source,
                    "gstin": gstin,
                    "fields_filled": changed,
                })
                .to_string(),
            ),
            &device,
        )
        .map_err(|_| AppError::internal("import_party_update_audit"))?;
        tx.commit()
            .map_err(|_| AppError::internal("import_party_update_commit"))?;
        drop(conn);
        let party = crate::services::parties::get_party(db, party_id)?;
        let warnings = if changed {
            Vec::new()
        } else {
            vec!["The existing party already has these fields; nothing was overwritten.".into()]
        };
        return Ok(crate::services::parties::PartyMutationResult { party, warnings });
    }

    let name = name.ok_or_else(|| {
        field_err(
            "name",
            "The imported file has no party name for this GSTIN; enter the name to create the party.",
        )
    })?;
    let state_code = input
        .state_code
        .as_deref()
        .filter(|s| s.len() == 2)
        .map(str::to_owned)
        .or_else(|| inspection.state_code.clone());
    let party_input = crate::services::parties::PartyInput {
        is_prospect: None,
        name,
        party_type: role.clone(),
        gstin: Some(gstin.clone()),
        pan: inspection.pan.clone(),
        billing_address_line1: opt_trimmed(input.address_line1),
        billing_address_line2: opt_trimmed(input.address_line2),
        billing_city: opt_trimmed(input.city),
        billing_state_code: state_code,
        billing_pincode: opt_trimmed(input.pincode),
        shipping_address_line1: None,
        shipping_address_line2: None,
        shipping_city: None,
        shipping_state_code: None,
        shipping_pincode: None,
        phone: opt_trimmed(input.phone),
        email: opt_trimmed(input.email),
        credit_days: 0,
        credit_limit: "0.00".into(),
        price_list_id: None,
        opening_balance: "0.00".into(),
        opening_balance_type: if role == "vendor" {
            "cr".into()
        } else {
            "dr".into()
        },
        msme_type: None,
        udyam_number: None,
    };
    let mut result = crate::services::parties::create_party(db, party_input)?;
    {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        let device = load_device_id(&conn)?;
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE parties SET
                gstin_status = COALESCE(gstin_status, 'unverified'),
                gstin_verified_on = COALESCE(gstin_verified_on, ?1),
                gstin_verification_source = COALESCE(gstin_verification_source, ?2),
                updated_at = ?3
             WHERE id = ?4",
            params![verified_on, source, now, result.party.id],
        )
        .map_err(|_| AppError::internal("import_party_mark_source"))?;
        let _ = device;
    }
    result.party = crate::services::parties::get_party(db, result.party.id.clone())?;
    Ok(result)
}
