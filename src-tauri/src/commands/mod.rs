// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use crate::{
    db::Database,
    services::{
        self, AppError, AppInfo, DbHealth,
        gst_preview::{InvoicePreviewInput, InvoicePreviewResult},
    },
};
use std::sync::Arc;

#[tauri::command]
#[specta::specta]
pub async fn app_info(db: tauri::State<'_, Arc<Database>>) -> Result<AppInfo, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::app_info(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn db_health(db: tauri::State<'_, Arc<Database>>) -> Result<DbHealth, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::db_health(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub fn calc_invoice_preview(input: InvoicePreviewInput) -> Result<InvoicePreviewResult, AppError> {
    services::gst_preview::calc_invoice_preview(input)
}
