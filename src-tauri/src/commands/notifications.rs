// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Notification center and notification-settings IPC commands (R01 Stage 2).

use crate::{
    db::Database,
    services::{
        AppError,
        notifications::{self, NotificationDto, NotificationInput, NotificationSettings},
    },
};
use std::sync::Arc;
use tauri::State;

async fn run<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(operation)
        .await
        .map_err(|_| AppError::internal("notifications_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn notifications_list(
    db: State<'_, Arc<Database>>,
    include_dismissed: bool,
) -> Result<Vec<NotificationDto>, AppError> {
    let db = Arc::clone(&db);
    run(move || notifications::list(&db, include_dismissed)).await
}

#[tauri::command]
#[specta::specta]
pub async fn notifications_push(
    db: State<'_, Arc<Database>>,
    input: NotificationInput,
    caller: Option<String>,
) -> Result<NotificationDto, AppError> {
    crate::commands::require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    run(move || notifications::push(&db, input)).await
}

#[tauri::command]
#[specta::specta]
pub async fn notifications_mark_read(
    db: State<'_, Arc<Database>>,
    id: String,
    caller: Option<String>,
) -> Result<(), AppError> {
    crate::commands::require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    run(move || notifications::mark_read(&db, &id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn notifications_mark_all_read(
    db: State<'_, Arc<Database>>,
    caller: Option<String>,
) -> Result<u32, AppError> {
    crate::commands::require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    run(move || notifications::mark_all_read(&db)).await
}

#[tauri::command]
#[specta::specta]
pub async fn notifications_dismiss(
    db: State<'_, Arc<Database>>,
    id: String,
    caller: Option<String>,
) -> Result<(), AppError> {
    crate::commands::require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    run(move || notifications::dismiss(&db, &id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn notifications_clear(
    db: State<'_, Arc<Database>>,
    caller: Option<String>,
) -> Result<u32, AppError> {
    crate::commands::require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    run(move || notifications::clear(&db)).await
}

#[tauri::command]
#[specta::specta]
pub async fn notification_settings_get(
    db: State<'_, Arc<Database>>,
) -> Result<NotificationSettings, AppError> {
    let db = Arc::clone(&db);
    run(move || notifications::get_settings(&db)).await
}

#[tauri::command]
#[specta::specta]
pub async fn notification_settings_set(
    db: State<'_, Arc<Database>>,
    settings: NotificationSettings,
    caller: Option<String>,
) -> Result<NotificationSettings, AppError> {
    crate::commands::require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    let actor = caller.unwrap_or_else(|| "user".into());
    run(move || notifications::set_settings(&db, settings, Some(&actor))).await
}
