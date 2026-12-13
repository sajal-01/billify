// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Wally IPC commands.
//!
//! Everything here is behind the existing signed-in guard from
//! `commands/auth.rs`; no command is added to that allowlist.
//!
//! Streaming shape: `wally_chat_send` persists the user turn synchronously and
//! returns a `run_id` immediately. A worker thread then runs the engine and
//! emits `wally:chunk` events, followed by `wally:done` or `wally:error`. The
//! frontend correlates events by `run_id` so a cancelled run cannot leak into
//! another transcript.

use crate::{
    db::Database,
    services::{
        AppError,
        agent::{
            self, ChatEvent, ChatFailure, ChatStart, RunRegistry, WallyConversation,
            WallyConversationSummary, WallySettings, WallySettingsInput, WallyStatus,
        },
        ai::ModelManager,
    },
};
use agent_core::{ChatChunk, EngineKind, ModelTier};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

pub const EVENT_CHUNK: &str = "wally:chunk";
pub const EVENT_DONE: &str = "wally:done";
pub const EVENT_ERROR: &str = "wally:error";
pub const EVENT_MODEL_PROGRESS: &str = "wally:model-progress";
pub const EVENT_MODEL_INSTALLED: &str = "wally:model-installed";
pub const EVENT_MODEL_ERROR: &str = "wally:model-error";

fn registry(app: &AppHandle) -> Option<Arc<RunRegistry>> {
    app.try_state::<Arc<RunRegistry>>()
        .map(|state| state.inner().clone())
}

#[tauri::command]
#[specta::specta]
pub async fn wally_status(
    db: tauri::State<'_, Arc<Database>>,
    models: tauri::State<'_, Arc<ModelManager>>,
) -> Result<WallyStatus, AppError> {
    let db = Arc::clone(&db);
    let models = Arc::clone(&models);
    tauri::async_runtime::spawn_blocking(move || agent::status(&db, &models))
        .await
        .map_err(|_| AppError::internal("wally_status_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_settings_get(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<WallySettings, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || agent::get_settings(&db))
        .await
        .map_err(|_| AppError::internal("wally_settings_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_settings_set(
    db: tauri::State<'_, Arc<Database>>,
    input: WallySettingsInput,
) -> Result<WallySettings, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || agent::set_settings(&db, input))
        .await
        .map_err(|_| AppError::internal("wally_settings_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_conversation_create(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<WallyConversation, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || agent::create_conversation(&db))
        .await
        .map_err(|_| AppError::internal("wally_conversation_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_conversation_list(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<WallyConversationSummary>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || agent::list_conversations(&db))
        .await
        .map_err(|_| AppError::internal("wally_conversation_worker"))?
}

/// One page of active conversations for the scrollable sidebar list.
#[tauri::command]
#[specta::specta]
pub async fn wally_conversation_page(
    db: tauri::State<'_, Arc<Database>>,
    offset: u32,
    limit: u32,
) -> Result<agent::WallyConversationPage, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || agent::list_conversation_page(&db, offset, limit))
        .await
        .map_err(|_| AppError::internal("wally_conversation_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_conversation_get(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<WallyConversation, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || agent::get_conversation(&db, &id))
        .await
        .map_err(|_| AppError::internal("wally_conversation_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_conversation_delete(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || agent::delete_conversation(&db, &id))
        .await
        .map_err(|_| AppError::internal("wally_conversation_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_archived_conversations(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<agent::WallyConversationSummary>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || agent::list_archived_conversations(&db))
        .await
        .map_err(|_| AppError::internal("wally_conversation_worker"))?
}

/// Archive or restore a conversation.
#[tauri::command]
#[specta::specta]
pub async fn wally_conversation_archive(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    archived: bool,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || agent::set_archived(&db, &id, archived))
        .await
        .map_err(|_| AppError::internal("wally_conversation_worker"))?
}

/// Rename a conversation. Only the stored display name changes.
#[tauri::command]
#[specta::specta]
pub async fn wally_conversation_rename(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    title: String,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || agent::rename_conversation(&db, &id, &title))
        .await
        .map_err(|_| AppError::internal("wally_conversation_worker"))?
}

/// Recent narrated agent actions, newest first, for the System health card.
#[tauri::command]
#[specta::specta]
pub async fn wally_recent_activity(
    db: tauri::State<'_, Arc<Database>>,
    limit: u32,
) -> Result<Vec<agent::WallyActivity>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || agent::recent_activity(&db, limit))
        .await
        .map_err(|_| AppError::internal("wally_activity_worker"))?
}

/// Persist the user turn and start a streaming run.
#[tauri::command]
#[specta::specta]
pub async fn wally_chat_send(
    app: AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    models: tauri::State<'_, Arc<ModelManager>>,
    conversation_id: String,
    text: String,
) -> Result<ChatStart, AppError> {
    let db_arc = Arc::clone(&db);
    let models_arc = Arc::clone(&models);
    let start = tauri::async_runtime::spawn_blocking({
        let db = Arc::clone(&db_arc);
        let conversation_id = conversation_id.clone();
        let text = text.clone();
        move || agent::prepare_turn(&db, &conversation_id, &text)
    })
    .await
    .map_err(|_| AppError::internal("wally_chat_worker"))??;

    let Some(registry) = registry(&app) else {
        return Err(AppError::internal("wally_run_registry"));
    };
    let cancellation = registry.begin(&start.run_id);
    let engine = models_arc.active_engine(
        agent::get_settings(&db_arc)
            .map(|settings| settings.engine)
            .unwrap_or(EngineKind::Stub),
    );
    let locale = agent::get_settings(&db_arc)
        .map(|settings| settings.locale)
        .unwrap_or_else(|_| "en".into());

    let run_id = start.run_id.clone();
    let conversation = start.conversation_id.clone();
    let started = start.clone();

    std::thread::Builder::new()
        .name("wally-chat".into())
        .spawn(move || {
            // Buffer first, then emit. Polling is the delivery path the UI
            // relies on; the event is a best-effort accelerator that needs the
            // window's event permission.
            let emit_app = app.clone();
            let buffer_app = app.clone();
            let sink = agent::forwarding_sink(move |chunk: ChatChunk| {
                if let Some(registry) = buffer_app.try_state::<Arc<RunRegistry>>() {
                    registry.push_chunk(&run_id, chunk.clone());
                }
                let _ = emit_app.emit(
                    EVENT_CHUNK,
                    ChatEvent {
                        run_id: run_id.clone(),
                        conversation_id: conversation.clone(),
                        chunk,
                    },
                );
            });

            let outcome = agent::run_with_tools(
                &db_arc,
                &started.conversation_id,
                &started.run_id,
                &locale,
                engine.as_ref(),
                sink,
                cancellation,
            )
            .and_then(|result| {
                agent::persist_assistant(
                    &db_arc,
                    &started.conversation_id,
                    &result.message,
                    result.usage,
                )
                .map(|message| (message, result.usage))
            });

            let mut failure: Option<ChatFailure> = None;
            match outcome {
                Ok((message, usage)) => {
                    let _ = app.emit(
                        EVENT_DONE,
                        ChatEvent {
                            run_id: started.run_id.clone(),
                            conversation_id: started.conversation_id.clone(),
                            chunk: ChatChunk::Done { usage },
                        },
                    );
                    let _ = message;
                }
                Err(error) => {
                    let fields = error.fields.unwrap_or_default();
                    let failure_payload = ChatFailure {
                        run_id: started.run_id.clone(),
                        conversation_id: started.conversation_id.clone(),
                        code: match error.code.as_str() {
                            "1005" => agent_core::AgentErrorCode::AiCancelled,
                            "1004" => agent_core::AgentErrorCode::AiTimeout,
                            "1002" => agent_core::AgentErrorCode::AiModelMissing,
                            "1001" => agent_core::AgentErrorCode::AiUnavailable,
                            _ => agent_core::AgentErrorCode::Internal,
                        },
                        message: error.message,
                        hint: fields.get("hint").cloned(),
                    };
                    let _ = app.emit(EVENT_ERROR, failure_payload.clone());
                    failure = Some(failure_payload);
                }
            }

            // Mark the run complete for both success and failure. Chunks stay
            // buffered until the poller drains them; `finished` is what stops
            // the UI's streaming state.
            if let Some(registry) = app.try_state::<Arc<RunRegistry>>() {
                registry.complete(&started.run_id, failure);
            }
        })
        .map_err(|_| AppError::internal("wally_chat_spawn"))?;

    Ok(start)
}

/// Read chunks produced by a run after `cursor`.
///
/// This is the delivery path the UI uses. Tauri events additionally stream the
/// same chunks when the window holds `core:event:allow-listen`, but polling is
/// what guarantees a reply reaches the user: a missing capability then costs
/// smoothness, never the answer.
#[tauri::command]
#[specta::specta]
pub async fn wally_chat_poll(
    app: AppHandle,
    run_id: String,
    cursor: u32,
) -> Result<agent::RunPoll, AppError> {
    let Some(registry) = registry(&app) else {
        return Err(AppError::internal("wally_run_registry"));
    };
    Ok(registry.poll(&run_id, cursor as usize))
}

/// Mark a finished run as consumed so its buffer can be released.
#[tauri::command]
#[specta::specta]
pub async fn wally_chat_close(app: AppHandle, run_id: String) -> Result<(), AppError> {
    if let Some(registry) = registry(&app) {
        registry.finish(&run_id);
    }
    Ok(())
}

/// Stop a run. Late cancels are a no-op.
#[tauri::command]
#[specta::specta]
pub async fn wally_chat_cancel(app: AppHandle, run_id: String) -> Result<bool, AppError> {
    Ok(registry(&app).is_some_and(|registry| registry.cancel(&run_id)))
}

/// Remove a downloaded bundle. Weights live outside the database, so this
/// clears the record and reports that the files are unmanaged in phase 1.
#[tauri::command]
#[specta::specta]
pub async fn wally_model_remove(
    app: AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    tier: ModelTier,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let dir = app_data_dir(&app)?;
        crate::services::ai::download::remove(&dir, &db, tier)
    })
    .await
    .map_err(|_| AppError::internal("wally_model_worker"))?
}

fn app_data_dir(app: &AppHandle) -> Result<std::path::PathBuf, AppError> {
    use tauri::Manager;
    app.path()
        .app_data_dir()
        .map_err(|_| AppError::internal("app_data_dir"))
}

/// Tracks in-flight downloads by tier so one tier cannot be started twice and
/// a cancel can reach the worker.
#[derive(Debug, Default)]
pub struct DownloadRegistry {
    active: std::sync::Mutex<
        std::collections::HashMap<ModelTier, crate::services::ai::download::DownloadCancel>,
    >,
}

impl DownloadRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin(&self, tier: ModelTier) -> crate::services::ai::download::DownloadCancel {
        let cancel = crate::services::ai::download::DownloadCancel::new();
        if let Ok(mut active) = self.active.lock() {
            active.insert(tier, cancel.clone());
        }
        cancel
    }

    pub fn contains(&self, tier: ModelTier) -> bool {
        self.active
            .lock()
            .map(|active| active.contains_key(&tier))
            .unwrap_or(false)
    }

    pub fn cancel(&self, tier: ModelTier) -> bool {
        match self
            .active
            .lock()
            .ok()
            .and_then(|active| active.get(&tier).cloned())
        {
            Some(cancel) => {
                cancel.cancel();
                true
            }
            None => false,
        }
    }

    pub fn finish(&self, tier: ModelTier) {
        if let Ok(mut active) = self.active.lock() {
            active.remove(&tier);
        }
    }
}

/// Download failure payload. Carries a code and a safe message only.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct ModelFailure {
    pub tier: ModelTier,
    pub code: String,
    pub message: String,
}

/// Accept the model terms for a tier. Must be called before a download in a
/// release build; the downloader re-checks this itself.
#[tauri::command]
#[specta::specta]
pub async fn wally_model_terms_accept(
    db: tauri::State<'_, Arc<Database>>,
    tier: ModelTier,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || crate::services::ai::accept_terms(&db, tier))
        .await
        .map_err(|_| AppError::internal("wally_terms_worker"))?
}

/// Download requirement summary, so the UI explains the button state before the
/// user commits to a multi-gigabyte transfer.
#[tauri::command]
#[specta::specta]
pub async fn wally_model_requirement(
    app: AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    tier: ModelTier,
) -> Result<crate::services::ai::download::Requirement, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let dir = app_data_dir(&app)?;
        crate::services::ai::download::requirement(&db, tier, &dir)
    })
    .await
    .map_err(|_| AppError::internal("wally_requirement_worker"))?
}

/// Start a model download on a worker thread and stream progress as events.
///
/// Returns immediately with the resolved paths' state; completion arrives as
/// `wally:model-progress` followed by `wally:model-installed` or
/// `wally:model-error`.
#[tauri::command]
#[specta::specta]
pub async fn wally_model_download(
    app: AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    tier: ModelTier,
) -> Result<(), AppError> {
    let app_data = app_data_dir(&app)?;
    let db_arc = Arc::clone(&db);

    // Fail fast on the command thread so the UI gets a typed error, not an
    // event it has to correlate.
    crate::services::ai::download::require_terms(&db_arc, tier)?;

    let Some(downloads) = app.try_state::<Arc<DownloadRegistry>>() else {
        return Err(AppError::internal("wally_download_registry"));
    };
    if downloads.contains(tier) {
        return Err(AppError {
            code: "DOWNLOAD_IN_PROGRESS".into(),
            message: "That model is already downloading.".into(),
            fields: None,
        });
    }
    let cancel = downloads.begin(tier);

    std::thread::Builder::new()
        .name("wally-download".into())
        .spawn(move || {
            let emit_app = app.clone();
            let result = crate::services::ai::download::download(
                &db_arc,
                &app_data,
                tier,
                cancel,
                move |progress| {
                    let _ = emit_app.emit(EVENT_MODEL_PROGRESS, progress);
                },
            );
            match &result {
                Ok(outcome) => {
                    let _ = app.emit(EVENT_MODEL_INSTALLED, outcome.clone());
                }
                Err(error) => {
                    let _ = app.emit(
                        EVENT_MODEL_ERROR,
                        ModelFailure {
                            tier,
                            code: error.code.clone(),
                            message: error.message.clone(),
                        },
                    );
                }
            }
            if let Some(registry) = app.try_state::<Arc<DownloadRegistry>>() {
                registry.finish(tier);
            }
        })
        .map_err(|_| AppError::internal("wally_download_spawn"))?;

    Ok(())
}

/// Stop an in-flight download. The part file is kept for the next attempt.
#[tauri::command]
#[specta::specta]
pub async fn wally_model_download_cancel(
    app: AppHandle,
    tier: ModelTier,
) -> Result<bool, AppError> {
    Ok(app
        .try_state::<Arc<DownloadRegistry>>()
        .is_some_and(|registry| registry.cancel(tier)))
}

/// Turn the development override on or off. Release builds refuse it.
#[tauri::command]
#[specta::specta]
pub async fn wally_set_developer_mode(
    db: tauri::State<'_, Arc<Database>>,
    enabled: bool,
) -> Result<bool, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::ai::set_developer_mode(&db, enabled)?;
        crate::services::ai::developer_mode(&db)
    })
    .await
    .map_err(|_| AppError::internal("wally_settings_worker"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_names_are_namespaced() {
        for name in [EVENT_CHUNK, EVENT_DONE, EVENT_ERROR] {
            assert!(name.starts_with("wally:"), "{name} must be namespaced");
        }
    }

    #[test]
    fn event_names_are_distinct() {
        let mut names = [EVENT_CHUNK, EVENT_DONE, EVENT_ERROR];
        names.sort_unstable();
        let mut deduped = names.to_vec();
        deduped.dedup();
        assert_eq!(deduped.len(), names.len());
    }
}
