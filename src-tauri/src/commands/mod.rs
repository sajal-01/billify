// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use crate::{
    db::Database,
    services::{
        self, AppError, AppInfo, DbHealth,
        gst_preview::{InvoicePreviewInput, InvoicePreviewResult},
        parties::{
            ListPartiesInput, ListPartiesResult, PartyCsvCommitResult, PartyCsvPreviewResult,
            PartyDto, PartyDuplicateCheck, PartyInput, PartyMutationResult,
        },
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

#[tauri::command]
#[specta::specta]
pub async fn check_party_duplicates(
    db: tauri::State<'_, Arc<Database>>,
    name: Option<String>,
    gstin: Option<String>,
    exclude_id: Option<String>,
) -> Result<PartyDuplicateCheck, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::parties::check_party_duplicates(&db, name, gstin, exclude_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_party(
    db: tauri::State<'_, Arc<Database>>,
    input: PartyInput,
) -> Result<PartyMutationResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::create_party(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_party(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    input: PartyInput,
) -> Result<PartyMutationResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::update_party(&db, id, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn deactivate_party(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<PartyDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::deactivate_party(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn restore_party(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<PartyDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::restore_party(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_party(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<PartyDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::get_party(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_parties(
    db: tauri::State<'_, Arc<Database>>,
    input: ListPartiesInput,
) -> Result<ListPartiesResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::list_parties(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn preview_parties_csv_import(
    db: tauri::State<'_, Arc<Database>>,
    bytes: Vec<u8>,
) -> Result<PartyCsvPreviewResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::parties::preview_parties_csv_import(&db, bytes)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn commit_parties_csv_import(
    db: tauri::State<'_, Arc<Database>>,
    bytes: Vec<u8>,
) -> Result<PartyCsvCommitResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::parties::commit_parties_csv_import(&db, bytes)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_parties_csv(
    db: tauri::State<'_, Arc<Database>>,
    input: ListPartiesInput,
) -> Result<String, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::export_parties_csv(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}
