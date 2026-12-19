// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Edition IPC commands (R01 Stage 1). `edition_set` exists only in `dev`
//! channel builds.

use crate::{
    db::Database,
    services::{AppError, edition::EditionInfo},
};
use std::sync::Arc;
use tauri::State;

#[tauri::command]
#[specta::specta]
pub async fn edition_get(db: State<'_, Arc<Database>>) -> Result<EditionInfo, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || crate::services::edition::current_edition(&db))
        .await
        .map_err(|_| AppError::internal("edition_worker"))?
}

#[cfg(billify_dev)]
#[tauri::command]
#[specta::specta]
pub async fn edition_set(
    db: State<'_, Arc<Database>>,
    edition: crate::services::edition::Edition,
    caller: Option<String>,
) -> Result<EditionInfo, AppError> {
    crate::commands::require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    let actor = caller.unwrap_or_else(|| "user".into());
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::edition::set_edition(&db, edition, Some(&actor))
    })
    .await
    .map_err(|_| AppError::internal("edition_worker"))?
}
