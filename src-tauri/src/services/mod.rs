// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

pub mod accounting;
pub mod accounting_reports;
pub mod agent;
pub mod agent_approvals;
pub mod agent_documents;
pub mod agent_execution;
pub mod agent_manifest;
pub mod agent_policy;
pub mod agent_registry;
pub mod agent_router;
pub mod agent_runs;
pub mod agent_schemas;
pub mod agent_tools;
pub mod agent_tools_ext;
pub mod ai;
pub mod approvals;
pub mod audit;
pub(crate) mod auth;
pub mod automation;
mod backup_bundle;
pub mod banking;
pub mod banking_reconcile;
pub mod banking_statement;
pub mod batches;
pub mod catalog;
pub mod hsn_reference;
pub mod construction;
mod data_export;
pub mod data_safety;
pub mod documents;
pub mod edition;
pub mod einvoice_registration;
pub(crate) mod einvoice_snapshot;
pub mod expenses;
pub(crate) mod gst_export;
pub mod gst_preview;
pub mod gstin_lookup;
pub mod gstin_validation;
pub mod gstr2b_adapter;
pub mod gstr_preparation;
pub mod inventory;
pub mod invoice_templates;
pub(crate) mod item_rates;
pub mod manufacturing;
pub mod notifications;
pub mod orders;
pub mod os_keychain;
pub mod parties;
pub mod payments;
pub mod pdf_export;
pub mod permissions;
pub mod pos;
pub mod pricing;
pub mod profitability;
pub mod purchases;
pub mod rcm_self_invoice;
pub mod received_invoices;
pub mod recurring;
pub mod reminders;
pub mod reports;
mod reports_ageing;
mod reports_inventory;
mod reports_trade;
pub mod sales;
pub mod setup;
pub mod sharing;
pub mod system_stats;
pub mod tabular_import;
pub mod update;
pub mod variants;
mod wally_extract;
pub mod wally_storage;
pub(crate) mod workspaces;
pub mod xlsx_writer;

use serde::Serialize;
use specta::Type;

#[derive(Debug, Serialize, Type)]
pub struct AppError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<std::collections::BTreeMap<String, String>>,
}

impl AppError {
    pub fn internal(operation: &'static str) -> Self {
        // Do not log SQL, paths, command arguments, or database error text.
        tracing::error!(operation, "Backend operation failed");
        let message =
            "The operation could not be completed. Please restart and try again.".to_owned();
        Self {
            code: "INTERNAL_ERROR".into(),
            message,
            fields: None,
        }
    }
}

#[derive(Serialize, Type)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub schema_version: u32,
    pub device_id: String,
    pub platform: String,
    pub architecture: String,
    pub sqlite_version: String,
    pub database_size_bytes: String,
    pub app_binary_size_bytes: Option<String>,
}

#[derive(Serialize, Type)]
pub struct DbHealth {
    pub healthy: bool,
}

pub fn app_info(db: &crate::db::Database) -> Result<AppInfo, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let schema_version = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| AppError::internal("schema_version"))?;
    let device_id = conn
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton=1",
            [],
            |r| r.get(0),
        )
        .map_err(|_| AppError::internal("device_identity"))?;
    let sqlite_version: String = conn
        .query_row("SELECT sqlite_version()", [], |r| r.get(0))
        .map_err(|_| AppError::internal("sqlite_version"))?;
    let page_count: i64 = conn
        .pragma_query_value(None, "page_count", |r| r.get(0))
        .map_err(|_| AppError::internal("database_page_count"))?;
    let page_size: i64 = conn
        .pragma_query_value(None, "page_size", |r| r.get(0))
        .map_err(|_| AppError::internal("database_page_size"))?;
    let database_size_bytes = page_count
        .checked_mul(page_size)
        .and_then(|size| u64::try_from(size).ok())
        .ok_or_else(|| AppError::internal("database_size"))?;
    let app_binary_size_bytes = std::env::current_exe()
        .ok()
        .and_then(|path| std::fs::metadata(path).ok())
        .map(|metadata| metadata.len());
    Ok(AppInfo {
        name: env!("CARGO_PKG_NAME").into(),
        version: env!("CARGO_PKG_VERSION").into(),
        schema_version,
        device_id,
        platform: std::env::consts::OS.into(),
        architecture: std::env::consts::ARCH.into(),
        sqlite_version,
        database_size_bytes: database_size_bytes.to_string(),
        app_binary_size_bytes: app_binary_size_bytes.map(|size| size.to_string()),
    })
}

pub fn db_health(db: &crate::db::Database) -> Result<DbHealth, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut stmt = conn
        .prepare("PRAGMA quick_check")
        .map_err(|_| AppError::internal("quick_check"))?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|_| AppError::internal("quick_check"))?;
    let mut healthy = true;
    for row in rows {
        healthy &= row.map_err(|_| AppError::internal("quick_check"))? == "ok";
    }
    Ok(DbHealth { healthy })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn errors_have_only_safe_contract_fields() {
        let value = serde_json::to_value(AppError::internal("test_operation")).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 2);
        assert_eq!(value["code"], "INTERNAL_ERROR");
        assert!(!value.to_string().contains("test_operation"));
    }
    #[test]
    fn metadata_and_health_use_migrated_database() {
        let temp = tempfile::tempdir().unwrap();
        let db = crate::db::open(&temp.path().join("billing.sqlite")).unwrap();
        let info = app_info(&db).unwrap();
        assert_eq!(info.schema_version, crate::db::schema_version());
        assert_eq!(info.platform, std::env::consts::OS);
        assert_eq!(info.architecture, std::env::consts::ARCH);
        assert!(!info.sqlite_version.is_empty());
        assert!(info.database_size_bytes.parse::<u64>().unwrap() > 0);
        assert!(info.app_binary_size_bytes.is_some());
        assert_eq!(
            uuid::Uuid::parse_str(&info.device_id)
                .unwrap()
                .get_version_num(),
            7
        );
        assert!(db_health(&db).unwrap().healthy);
    }
}
