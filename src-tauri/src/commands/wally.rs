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
        auth::Auth,
        wally_storage::{
            InvoiceReview, InvoiceReviewRef, MAX_INVOICE_BYTES, StoreScope, WallyDictationInput,
            WallyPreferences, WallyStorage,
        },
    },
};
use agent_core::{ChatChunk, ModelTier, Part};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::sync::{Arc, Mutex};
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
    auth: tauri::State<'_, Arc<Auth>>,
    stores: tauri::State<'_, Arc<WallyStorage>>,
) -> Result<WallyConversation, AppError> {
    let (db, auth, stores) = (Arc::clone(&db), Arc::clone(&auth), Arc::clone(&stores));
    tauri::async_runtime::spawn_blocking(move || {
        let scope = StoreScope::signed_in(&db, &auth)?;
        let conversation = agent::create_conversation(&db)?;
        if stores.index_session(&scope, &conversation.id).is_err() {
            tracing::warn!(operation = "wally_index_session");
        }
        Ok(conversation)
    })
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
    stores: tauri::State<'_, Arc<WallyStorage>>,
    id: String,
) -> Result<(), AppError> {
    let (db, stores) = (Arc::clone(&db), Arc::clone(&stores));
    tauri::async_runtime::spawn_blocking(move || {
        agent::delete_conversation(&db, &id)?;
        stores.forget_conversation(&id)
    })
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

// Attachments deliberately use a separate IPC path from chat sends. Only an
// explicit editor save can promote supplier invoice fields into the ledger.
#[tauri::command]
#[specta::specta]
pub async fn wally_invoice_extract(
    db: tauri::State<'_, Arc<Database>>,
    auth: tauri::State<'_, Arc<Auth>>,
    stores: tauri::State<'_, Arc<WallyStorage>>,
    conversation_id: String,
    file_name: String,
    contents_base64: String,
) -> Result<InvoiceReviewRef, AppError> {
    let (db, auth, stores) = (Arc::clone(&db), Arc::clone(&auth), Arc::clone(&stores));
    tauri::async_runtime::spawn_blocking(move || {
        let scope = StoreScope::signed_in(&db, &auth)?;
        let invalid_file = || AppError {
            code: "INVALID_INPUT".into(),
            message: "Use a valid supplier invoice file no larger than 5 MiB.".into(),
            fields: None,
        };
        if contents_base64.len() > MAX_INVOICE_BYTES.div_ceil(3) * 4 {
            return Err(invalid_file());
        }
        let bytes = STANDARD
            .decode(&contents_base64)
            .map_err(|_| invalid_file())?;
        stores
            .extract_invoice(&db, &scope, &conversation_id, &file_name, &bytes)
            .map(|review| InvoiceReviewRef { id: review.id })
    })
    .await
    .map_err(|_| AppError::internal("wally_invoice_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_invoice_review(
    db: tauri::State<'_, Arc<Database>>,
    auth: tauri::State<'_, Arc<Auth>>,
    stores: tauri::State<'_, Arc<WallyStorage>>,
    id: String,
) -> Result<InvoiceReview, AppError> {
    let (db, auth, stores) = (Arc::clone(&db), Arc::clone(&auth), Arc::clone(&stores));
    tauri::async_runtime::spawn_blocking(move || {
        stores.invoice_review(&db, &StoreScope::signed_in(&db, &auth)?, &id)
    })
    .await
    .map_err(|_| AppError::internal("wally_invoice_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_invoice_discard(
    db: tauri::State<'_, Arc<Database>>,
    auth: tauri::State<'_, Arc<Auth>>,
    stores: tauri::State<'_, Arc<WallyStorage>>,
    id: String,
) -> Result<(), AppError> {
    let (db, auth, stores) = (Arc::clone(&db), Arc::clone(&auth), Arc::clone(&stores));
    tauri::async_runtime::spawn_blocking(move || {
        stores.discard_invoice(&StoreScope::signed_in(&db, &auth)?, &id)
    })
    .await
    .map_err(|_| AppError::internal("wally_invoice_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_dictation_save(
    db: tauri::State<'_, Arc<Database>>,
    auth: tauri::State<'_, Arc<Auth>>,
    stores: tauri::State<'_, Arc<WallyStorage>>,
    input: WallyDictationInput,
) -> Result<(), AppError> {
    let (db, auth, stores) = (Arc::clone(&db), Arc::clone(&auth), Arc::clone(&stores));
    tauri::async_runtime::spawn_blocking(move || {
        stores.save_dictation(&StoreScope::signed_in(&db, &auth)?, input)
    })
    .await
    .map_err(|_| AppError::internal("wally_dictation_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_dictation_discard(
    db: tauri::State<'_, Arc<Database>>,
    auth: tauri::State<'_, Arc<Auth>>,
    stores: tauri::State<'_, Arc<WallyStorage>>,
    id: String,
) -> Result<(), AppError> {
    let (db, auth, stores) = (Arc::clone(&db), Arc::clone(&auth), Arc::clone(&stores));
    tauri::async_runtime::spawn_blocking(move || {
        stores.discard_dictation(&StoreScope::signed_in(&db, &auth)?, &id)
    })
    .await
    .map_err(|_| AppError::internal("wally_dictation_worker"))?
}

/// Open the system microphone privacy page without changing permissions.
#[tauri::command]
#[specta::specta]
pub async fn wally_microphone_settings() -> Result<(), AppError> {
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(open_windows_microphone_settings)
            .await
            .map_err(|_| microphone_settings_unavailable())?
    }
    #[cfg(not(windows))]
    {
        Err(AppError {
            code: "WALLY_MICROPHONE_SETTINGS_UNSUPPORTED".into(),
            message: "Open your device's privacy or app permissions settings and check microphone access for Gintee.".into(),
            fields: None,
        })
    }
}

#[cfg(windows)]
fn microphone_settings_unavailable() -> AppError {
    AppError {
        code: "WALLY_MICROPHONE_SETTINGS_UNAVAILABLE".into(),
        message: "Could not open microphone settings. In Windows Settings, search for Microphone privacy settings.".into(),
        fields: None,
    }
}

#[cfg(windows)]
fn open_windows_microphone_settings() -> Result<(), AppError> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        },
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    };

    let target: Vec<u16> = "ms-settings:privacy-microphone\0".encode_utf16().collect();
    // SAFETY: Initialize COM on this worker and balance successful initialization
    // on the same thread. The URI is NUL-terminated and lives through the shell call.
    let result = unsafe {
        let hr = CoInitializeEx(
            null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        if hr < 0 {
            return Err(microphone_settings_unavailable());
        }
        let result = ShellExecuteW(
            null_mut(),
            null(),
            target.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
        CoUninitialize();
        result as isize
    };
    if result > 32 {
        Ok(())
    } else {
        Err(microphone_settings_unavailable())
    }
}

#[tauri::command]
#[specta::specta]
pub async fn wally_preferences_get(
    db: tauri::State<'_, Arc<Database>>,
    auth: tauri::State<'_, Arc<Auth>>,
    stores: tauri::State<'_, Arc<WallyStorage>>,
) -> Result<WallyPreferences, AppError> {
    let (db, auth, stores) = (Arc::clone(&db), Arc::clone(&auth), Arc::clone(&stores));
    tauri::async_runtime::spawn_blocking(move || {
        stores.preferences(&StoreScope::signed_in(&db, &auth)?)
    })
    .await
    .map_err(|_| AppError::internal("wally_preferences_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_preferences_set(
    db: tauri::State<'_, Arc<Database>>,
    auth: tauri::State<'_, Arc<Auth>>,
    stores: tauri::State<'_, Arc<WallyStorage>>,
    input: WallyPreferences,
) -> Result<WallyPreferences, AppError> {
    let (db, auth, stores) = (Arc::clone(&db), Arc::clone(&auth), Arc::clone(&stores));
    tauri::async_runtime::spawn_blocking(move || {
        stores.set_preferences(&StoreScope::signed_in(&db, &auth)?, input)
    })
    .await
    .map_err(|_| AppError::internal("wally_preferences_worker"))?
}

/// Persist the user turn and start a streaming run.
// Tauri injects app state separately from the existing frontend IPC arguments.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
#[specta::specta]
pub async fn wally_chat_send(
    app: AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    models: tauri::State<'_, Arc<ModelManager>>,
    auth: tauri::State<'_, Arc<Auth>>,
    stores: tauri::State<'_, Arc<WallyStorage>>,
    conversation_id: String,
    text: String,
    effort: Option<agent_core::ChatEffort>,
) -> Result<ChatStart, AppError> {
    #[cfg(target_os = "android")]
    let turn = AndroidTurn::acquire(Arc::clone(&models))?;
    let db_arc = Arc::clone(&db);
    let models_arc = Arc::clone(&models);
    let (auth, stores) = (Arc::clone(&auth), Arc::clone(&stores));
    let (start, engine, locale, scope) = tauri::async_runtime::spawn_blocking({
        let db = Arc::clone(&db_arc);
        let conversation_id = conversation_id.clone();
        let text = text.clone();
        move || {
            let settings = agent::get_settings(&db)?;
            #[cfg(target_os = "android")]
            if let Some(reason) = models_arc.android_limit(settings.model_tier, true) {
                return Err(android_model_blocked(reason));
            }
            let engine = models_arc.active_engine(&db, settings.engine, settings.model_tier)?;
            if !engine.capability().tools {
                let reason = match engine.probe() {
                    agent_core::EngineProbe::Unavailable { reason } => reason,
                    _ => "Install a verified model for the selected tier.".into(),
                };
                return Err(AppError {
                    code: "AI_UNAVAILABLE".into(),
                    message: reason,
                    fields: None,
                });
            }
            Ok::<_, AppError>((
                agent::prepare_turn(&db, &conversation_id, &text)?,
                engine,
                settings.locale,
                StoreScope::signed_in(&db, &auth)?,
            ))
        }
    })
    .await
    .map_err(|_| AppError::internal("wally_chat_worker"))??;

    let Some(registry) = registry(&app) else {
        return Err(AppError::internal("wally_run_registry"));
    };
    let cancellation = registry.begin(&start.run_id);

    let run_id = start.run_id.clone();
    let conversation = start.conversation_id.clone();
    let started = start.clone();

    std::thread::Builder::new()
        .name("wally-chat".into())
        .spawn(move || {
            #[cfg(target_os = "android")]
            let _turn = turn;
            // Buffer first, then emit. Polling is the delivery path the UI
            // relies on; the event is a best-effort accelerator that needs the
            // window's event permission.
            let emit_app = app.clone();
            let buffer_app = app.clone();
            let completed_tools = Arc::new(Mutex::new(Vec::new()));
            let observed = Arc::clone(&completed_tools);
            let sink = agent::forwarding_sink(move |chunk: ChatChunk| {
                if let ChatChunk::Activity {
                    part: Part::ToolResult { name, ok: true, .. },
                } = &chunk
                    && let Ok(mut held) = observed.lock()
                    && held.len() < 12
                {
                    held.push(name.clone());
                }
                if let ChatChunk::Activity {
                    part: Part::ToolResult { name, ok, .. },
                } = &chunk
                    && let Some(store) =
                        buffer_app.try_state::<Arc<crate::services::automation::Automation>>()
                {
                    store.record(
                        "agent",
                        &name.replace('.', "_"),
                        if *ok { "completed" } else { "error" },
                    );
                }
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

            let prompt = started.user_message.plain_text();
            let context = stores
                .turn_context(&db_arc, &scope, &started.conversation_id, &prompt)
                .ok();
            let outcome = agent::run_with_tools_and_context(
                &db_arc,
                &started.conversation_id,
                &started.run_id,
                &locale,
                engine.as_ref(),
                sink,
                cancellation,
                context.as_ref(),
                effort.unwrap_or_default(),
            )
            .and_then(|result| {
                agent::persist_assistant(
                    &db_arc,
                    &started.conversation_id,
                    &result.message,
                    result.usage,
                )
                .map(|message| {
                    if let Ok(tools) = completed_tools.lock()
                        && stores
                            .remember_turn(
                                &scope,
                                &started.conversation_id,
                                &prompt,
                                &tools,
                                &message.parts,
                            )
                            .is_err()
                    {
                        tracing::warn!(operation = "wally_index_turn");
                    }
                    (message, result.usage)
                })
            });

            #[cfg(target_os = "android")]
            drop(engine);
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
    models: tauri::State<'_, Arc<ModelManager>>,
    tier: ModelTier,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    let models = Arc::clone(&models);
    tauri::async_runtime::spawn_blocking(move || {
        let dir = app_data_dir(&app)?;
        models.release_model();
        crate::services::ai::download::remove(&dir, &db, tier)
    })
    .await
    .map_err(|_| AppError::internal("wally_model_worker"))?
}

fn app_data_dir(app: &AppHandle) -> Result<std::path::PathBuf, AppError> {
    crate::services::workspaces::data_dir(app)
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

    pub fn cancel_all(&self) {
        if let Ok(active) = self.active.lock() {
            for token in active.values() {
                token.cancel();
            }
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

#[cfg(target_os = "android")]
fn android_model_blocked(message: &str) -> AppError {
    AppError {
        code: "AI_UNAVAILABLE".into(),
        message: message.into(),
        fields: None,
    }
}

#[cfg(target_os = "android")]
struct AndroidTurn(Arc<ModelManager>);

#[cfg(target_os = "android")]
static ANDROID_TURN_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "android")]
impl AndroidTurn {
    fn acquire(models: Arc<ModelManager>) -> Result<Self, AppError> {
        use std::sync::atomic::Ordering;
        ANDROID_TURN_ACTIVE
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map_err(|_| {
                android_model_blocked("Wally is already processing a request on this device.")
            })?;
        Ok(Self(models))
    }
}

#[cfg(target_os = "android")]
impl Drop for AndroidTurn {
    fn drop(&mut self) {
        self.0.release_model();
        ANDROID_TURN_ACTIVE.store(false, std::sync::atomic::Ordering::Release);
    }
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
        #[cfg(target_os = "android")]
        {
            let models = app.state::<Arc<ModelManager>>();
            return crate::services::ai::download::requirement_for_device(
                &db,
                tier,
                &dir,
                models.free_disk_bytes(),
                models.android_limit(tier, false),
            );
        }
        #[cfg(not(target_os = "android"))]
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

    #[cfg(target_os = "android")]
    {
        let app = app.clone();
        let dir = app_data.clone();
        let db = Arc::clone(&db_arc);
        tauri::async_runtime::spawn_blocking(move || {
            let models = app.state::<Arc<ModelManager>>();
            if let Some(reason) = models.android_limit(tier, false) {
                return Err(android_model_blocked(reason));
            }
            let requirement = crate::services::ai::download::requirement_for_device(
                &db,
                tier,
                &dir,
                models.free_disk_bytes(),
                None,
            )?;
            if !requirement.enough_disk && !requirement.installed {
                return Err(android_model_blocked(
                    "Free up storage before downloading this AI model.",
                ));
            }
            Ok(())
        })
        .await
        .map_err(|_| AppError::internal("wally_requirement_worker"))??;
    }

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
            let result = app
                .state::<Arc<crate::services::automation::Automation>>()
                .require_online()
                .and_then(|()| {
                    crate::services::ai::download::download(
                        &db_arc,
                        &app_data,
                        tier,
                        cancel,
                        move |progress| {
                            let _ = emit_app.emit(EVENT_MODEL_PROGRESS, progress);
                        },
                    )
                });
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

/// Turn the development override on or off. Compiled only in dev-channel builds.
#[cfg(billify_dev)]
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

// ---------------------------------------------------------------------------
// Agent modes, policy, approvals and runs (AGENT-MEGA Stages 5–7, 9)
// ---------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub async fn wally_conversation_mode_get(
    db: tauri::State<'_, Arc<Database>>,
    conversation_id: String,
) -> Result<crate::services::agent_policy::ConversationMode, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::agent_policy::get_conversation_mode(&db, &conversation_id)
    })
    .await
    .map_err(|_| AppError::internal("agent_mode_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn wally_conversation_mode_set(
    db: tauri::State<'_, Arc<Database>>,
    conversation_id: String,
    mode: String,
    caller: Option<String>,
) -> Result<crate::services::agent_policy::ConversationMode, AppError> {
    crate::services::agent_policy::require_user_for_policy(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::agent_policy::set_conversation_mode(
            &db,
            &conversation_id,
            &mode,
            Some("user"),
        )
    })
    .await
    .map_err(|_| AppError::internal("agent_mode_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_action_list(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<crate::services::agent_registry::ActionSummary>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || crate::services::agent_registry::summaries(&db))
        .await
        .map_err(|_| AppError::internal("agent_policy_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_policy_get(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<crate::services::agent_policy::AgentPolicySettings, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || crate::services::agent_policy::get_settings(&db))
        .await
        .map_err(|_| AppError::internal("agent_policy_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_policy_set(
    db: tauri::State<'_, Arc<Database>>,
    input: crate::services::agent_policy::SetAgentPolicyInput,
    caller: Option<String>,
) -> Result<crate::services::agent_policy::AgentPolicySettings, AppError> {
    crate::services::agent_policy::require_user_for_policy(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::agent_policy::set_settings(&db, input, Some("user"))
    })
    .await
    .map_err(|_| AppError::internal("agent_policy_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_pin_list(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<crate::services::agent_policy::AgentActionPinDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || crate::services::agent_policy::list_pins(&db))
        .await
        .map_err(|_| AppError::internal("agent_policy_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_pin_set(
    db: tauri::State<'_, Arc<Database>>,
    input: crate::services::agent_policy::SetAgentActionPinInput,
    caller: Option<String>,
) -> Result<crate::services::agent_policy::AgentActionPinDto, AppError> {
    crate::services::agent_policy::require_user_for_policy(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::agent_policy::set_pin(&db, input, Some("user"))
    })
    .await
    .map_err(|_| AppError::internal("agent_policy_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_approval_list(
    db: tauri::State<'_, Arc<Database>>,
    state: Option<String>,
    conversation_id: Option<String>,
) -> Result<Vec<crate::services::agent_approvals::AgentApprovalDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::agent_approvals::list_approvals(
            &db,
            state.as_deref(),
            conversation_id.as_deref(),
        )
    })
    .await
    .map_err(|_| AppError::internal("agent_approval_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_approval_approve(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    caller: Option<String>,
) -> Result<crate::services::agent_approvals::ApprovalDecisionResult, AppError> {
    if caller.as_deref().map(str::trim) == Some("agent") {
        return Err(AppError {
            code: "FORBIDDEN_CALLER".into(),
            message: "The assistant cannot approve its own actions.".into(),
            fields: None,
        });
    }
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let result = crate::services::agent_approvals::approve_and_execute(&db, &id, Some("user"))?;
        if let Some(outcome) = &result.outcome {
            let _ = crate::services::agent_runs::complete_step_for_approval(&db, &id, outcome);
        }
        Ok(result)
    })
    .await
    .map_err(|_| AppError::internal("agent_approval_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_approval_reject(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    caller: Option<String>,
) -> Result<crate::services::agent_approvals::AgentApprovalDto, AppError> {
    if caller.as_deref().map(str::trim) == Some("agent") {
        return Err(AppError {
            code: "FORBIDDEN_CALLER".into(),
            message: "The assistant cannot reject approvals.".into(),
            fields: None,
        });
    }
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::agent_approvals::reject(&db, &id, Some("user"))
    })
    .await
    .map_err(|_| AppError::internal("agent_approval_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_run_create(
    db: tauri::State<'_, Arc<Database>>,
    input: crate::services::agent_runs::CreateRunInput,
) -> Result<crate::services::agent_runs::AgentRunDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::agent_runs::create_run(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("agent_run_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_run_list(
    db: tauri::State<'_, Arc<Database>>,
    conversation_id: Option<String>,
) -> Result<Vec<crate::services::agent_runs::AgentRunDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::agent_runs::list_runs(&db, conversation_id.as_deref())
    })
    .await
    .map_err(|_| AppError::internal("agent_run_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_run_get(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<crate::services::agent_runs::AgentRunDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || crate::services::agent_runs::get_run(&db, &id))
        .await
        .map_err(|_| AppError::internal("agent_run_worker"))?
}

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct AgentRunStepResult {
    pub run: crate::services::agent_runs::AgentRunDto,
    pub outcome: Option<agent_core::ActionOutcome>,
}

#[tauri::command]
#[specta::specta]
pub async fn agent_run_next(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    session_id: Option<String>,
) -> Result<AgentRunStepResult, AppError> {
    let db = Arc::clone(&db);
    let session = session_id.unwrap_or_else(|| "run".into());
    tauri::async_runtime::spawn_blocking(move || {
        let (run, outcome) = crate::services::agent_runs::run_next_step(&db, &id, &session)?;
        Ok(AgentRunStepResult { run, outcome })
    })
    .await
    .map_err(|_| AppError::internal("agent_run_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_run_cancel(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    caller: Option<String>,
) -> Result<crate::services::agent_runs::AgentRunDto, AppError> {
    if caller.as_deref().map(str::trim) == Some("agent") {
        return Err(AppError {
            code: "FORBIDDEN_CALLER".into(),
            message: "The assistant cannot cancel a run; ask the user.".into(),
            fields: None,
        });
    }
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        crate::services::agent_runs::cancel_run(&db, &id, Some("user"))
    })
    .await
    .map_err(|_| AppError::internal("agent_run_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn agent_run_resume(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<crate::services::agent_runs::AgentRunDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || crate::services::agent_runs::resume_run(&db, &id))
        .await
        .map_err(|_| AppError::internal("agent_run_worker"))?
}

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct AgentActivityItem {
    pub id: String,
    pub kind: String,
    pub action_key: String,
    pub summary: String,
    pub status: String,
    pub created_at: String,
}

/// Recent agent activity for the Agent Activity view: executions, approvals
/// and run updates from the append-only audit log, newest first.
#[tauri::command]
#[specta::specta]
pub async fn agent_activity_list(
    db: tauri::State<'_, Arc<Database>>,
    limit: Option<u32>,
) -> Result<Vec<AgentActivityItem>, AppError> {
    let limit = limit.unwrap_or(50).clamp(1, 200) as i64;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        let mut stmt = conn
            .prepare(
                "SELECT id, entity, entity_id, action, after_json, actor, created_at
                 FROM audit_log
                 WHERE entity IN ('agent_executions', 'agent_approvals', 'agent_runs')
                 ORDER BY created_at DESC, id DESC LIMIT ?1",
            )
            .map_err(|_| AppError::internal("agent_activity_list"))?;
        let rows = stmt
            .query_map([limit], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, String>(6)?,
                ))
            })
            .map_err(|_| AppError::internal("agent_activity_list"))?;
        let mut items = Vec::new();
        for row in rows {
            let (id, entity, entity_id, action, after_json, actor, created_at) =
                row.map_err(|_| AppError::internal("agent_activity_list"))?;
            let parsed: serde_json::Value = after_json
                .as_deref()
                .and_then(|json| serde_json::from_str(json).ok())
                .unwrap_or(serde_json::Value::Null);
            let action_key = parsed
                .get("action_key")
                .and_then(|v| v.as_str())
                .unwrap_or(entity_id.as_str())
                .to_string();
            let summary = parsed
                .get("effect")
                .or_else(|| parsed.get("effect_text"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .unwrap_or_else(|| format!("{entity} {action}"));
            let status = parsed
                .get("status")
                .or_else(|| parsed.get("state"))
                .and_then(|v| v.as_str())
                .unwrap_or(action.as_str())
                .to_string();
            items.push(AgentActivityItem {
                id,
                kind: entity,
                action_key,
                summary,
                status,
                created_at,
            });
            let _ = actor;
        }
        Ok(items)
    })
    .await
    .map_err(|_| AppError::internal("agent_activity_worker"))?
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
