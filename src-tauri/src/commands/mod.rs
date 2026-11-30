// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use crate::{
    db::Database,
    services::{
        self, AppError, AppInfo, DbHealth,
        gst_preview::{InvoicePreviewInput, InvoicePreviewResult},
        setup::{
            BusinessSettingsDto, CompleteSetupInput, SetupStatus, StateOption,
            UpdateBusinessProfileInput, UpdateSeriesPrefixInput,
        },
    },
};
use std::sync::Arc;
use tauri::Manager;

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

#[tauri::command]
#[specta::specta]
pub async fn get_setup_status(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<SetupStatus, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::setup::get_setup_status(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_states(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<StateOption>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::setup::list_states(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn complete_setup(
    db: tauri::State<'_, Arc<Database>>,
    input: CompleteSetupInput,
) -> Result<SetupStatus, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::setup::complete_setup(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_business_settings(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
) -> Result<BusinessSettingsDto, AppError> {
    let db = Arc::clone(&db);
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|_| AppError::internal("app_data_dir"))?;
    tauri::async_runtime::spawn_blocking(move || {
        services::setup::get_business_settings(&db, &data_dir)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_business_profile(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: UpdateBusinessProfileInput,
) -> Result<BusinessSettingsDto, AppError> {
    let db = Arc::clone(&db);
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|_| AppError::internal("app_data_dir"))?;
    tauri::async_runtime::spawn_blocking(move || {
        services::setup::update_business_profile(&db, &data_dir, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn upload_business_logo(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    bytes: Vec<u8>,
) -> Result<String, AppError> {
    let db = Arc::clone(&db);
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|_| AppError::internal("app_data_dir"))?;
    tauri::async_runtime::spawn_blocking(move || {
        services::setup::upload_business_logo(&db, &data_dir, &bytes)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_document_series_prefixes(
    db: tauri::State<'_, Arc<Database>>,
    updates: Vec<UpdateSeriesPrefixInput>,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::setup::update_document_series_prefixes(&db, updates)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}
