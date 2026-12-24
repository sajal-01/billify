// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! OTA update IPC commands and platform installers (R01 Stage 3).
//!
//! The desktop updater plugin is compiled and registered on desktop only. On
//! Android the same state machine is driven by our own download + SHA-256 +
//! minisign verification, then handed to the Kotlin installer plugin.

use crate::{
    db::Database,
    services::{
        AppError,
        agent::RunRegistry,
        automation::Automation,
        data_safety,
        edition::{self, Edition},
        notifications::{self, NotificationInput, NotificationSeverity},
        update::{
            self, APP_CHANNEL, EVENT_STATUS, ParsedManifest, PublicUpdateSource, UpdateFlag,
            UpdateFlag as Flag, UpdateInfoDto, UpdatePhase, UpdateRuntime, UpdateSource,
            UpdateStatusDto, current_platform, current_version, is_newer_version, parse_manifest,
            policy_for, resolve_manifest_url,
        },
    },
};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

#[cfg(desktop)]
struct DesktopPending {
    update: tauri_plugin_updater::Update,
    bytes: Option<Vec<u8>>,
}

#[cfg(target_os = "android")]
struct AndroidPending {
    url: String,
    path: Option<std::path::PathBuf>,
}

/// Downloaded state held between check/download and the user's Install click.
/// On desktop the Tauri updater keeps verified bytes in memory; quitting before
/// Install means the next launch repeats the check and download.
pub struct PendingUpdates {
    #[cfg(desktop)]
    desktop: Mutex<Option<DesktopPending>>,
    #[cfg(target_os = "android")]
    android: Mutex<Option<AndroidPending>>,
}

impl Default for PendingUpdates {
    fn default() -> Self {
        Self::new()
    }
}

impl PendingUpdates {
    pub fn new() -> Self {
        Self {
            #[cfg(desktop)]
            desktop: Mutex::new(None),
            #[cfg(target_os = "android")]
            android: Mutex::new(None),
        }
    }

    #[cfg(desktop)]
    fn set_desktop(&self, pending: DesktopPending) {
        if let Ok(mut guard) = self.desktop.lock() {
            *guard = Some(pending);
        }
    }

    #[cfg(desktop)]
    fn desktop_update(&self) -> Option<tauri_plugin_updater::Update> {
        self.desktop
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().map(|pending| pending.update.clone()))
    }

    #[cfg(desktop)]
    fn set_desktop_bytes(&self, bytes: Option<Vec<u8>>) {
        if let Ok(mut guard) = self.desktop.lock()
            && let Some(pending) = guard.as_mut()
        {
            pending.bytes = bytes;
        }
    }

    #[cfg(desktop)]
    fn take_desktop(&self) -> Option<DesktopPending> {
        self.desktop.lock().ok().and_then(|mut guard| guard.take())
    }

    #[cfg(target_os = "android")]
    fn set_android(&self, pending: AndroidPending) {
        if let Ok(mut guard) = self.android.lock() {
            *guard = Some(pending);
        }
    }

    #[cfg(target_os = "android")]
    fn set_android_path(&self, path: Option<std::path::PathBuf>) {
        if let Ok(mut guard) = self.android.lock()
            && let Some(pending) = guard.as_mut()
        {
            pending.path = path;
        }
    }

    #[cfg(target_os = "android")]
    fn take_android(&self) -> Option<AndroidPending> {
        self.android.lock().ok().and_then(|mut guard| guard.take())
    }
}

#[cfg(target_os = "android")]
fn network_error() -> AppError {
    AppError {
        code: "UPDATE_NETWORK_ERROR".into(),
        message: "Could not check for updates. Check your connection and try again.".into(),
        fields: None,
    }
}

#[cfg(desktop)]
fn config_error() -> AppError {
    AppError {
        code: "UPDATE_CONFIG_ERROR".into(),
        message: "Updates are not configured for this build.".into(),
        fields: None,
    }
}

fn not_ready_error() -> AppError {
    AppError {
        code: "UPDATE_NOT_READY".into(),
        message: "There is no verified update ready to install.".into(),
        fields: None,
    }
}

fn emit_status(app: &AppHandle, runtime: &UpdateRuntime, edition: Edition) {
    let _ = app.emit(EVENT_STATUS, runtime.status(edition));
}

fn run_wally_active(app: &AppHandle) -> usize {
    app.try_state::<Arc<RunRegistry>>()
        .map(|registry| registry.active_count())
        .unwrap_or(0)
}

fn push_update_notification(
    db: &Database,
    manifest: &ParsedManifest,
    severity: NotificationSeverity,
    action: &str,
) {
    let _ = notifications::push(
        db,
        NotificationInput {
            kind: "update".into(),
            severity,
            title: manifest.title.clone(),
            body: manifest.description.clone(),
            dedupe_key: Some(format!("update:available:{}", manifest.version)),
            action: Some(action.into()),
        },
    );
}

fn source_for(runtime: &UpdateRuntime, _edition: Edition) -> PublicUpdateSource {
    let override_url = runtime.endpoint_override();
    PublicUpdateSource::new(APP_CHANNEL, override_url)
}

fn resolve_url(runtime: &UpdateRuntime, edition: Edition) -> Result<String, AppError> {
    let source = source_for(runtime, edition);
    let url = source.manifest_url(edition);
    if runtime.endpoint_override().is_some() {
        update::validate_override_url(&url)
    } else {
        resolve_manifest_url(APP_CHANNEL, None)
    }
}

async fn perform_check(
    app: AppHandle,
    db: Arc<Database>,
    runtime: Arc<UpdateRuntime>,
    pending: Arc<PendingUpdates>,
) -> Result<UpdateStatusDto, AppError> {
    let automation = Arc::clone(&app.state::<Arc<Automation>>());
    automation.require_online()?;
    let edition = edition::edition(&db)?;
    if !runtime.try_acquire_install() {
        return Ok(runtime.status(edition));
    }
    let result = check_inner(app.clone(), db, Arc::clone(&runtime), pending, edition).await;
    if let Err(error) = &result
        && matches!(runtime.current_phase(), UpdatePhase::Checking)
    {
        runtime.set_error(&error.message, true);
        emit_status(&app, &runtime, edition);
    }
    automation.record(
        "app",
        "update_check",
        if result.is_err() || matches!(runtime.current_phase(), UpdatePhase::Error { .. }) {
            "error"
        } else {
            "completed"
        },
    );
    runtime.release_install();
    result
}

async fn check_inner(
    app: AppHandle,
    db: Arc<Database>,
    runtime: Arc<UpdateRuntime>,
    pending: Arc<PendingUpdates>,
    edition: Edition,
) -> Result<UpdateStatusDto, AppError> {
    #[cfg(target_os = "android")]
    if !android_sideload_updates(&app).await {
        return Ok(runtime.status(edition));
    }
    if matches!(
        runtime.current_phase(),
        UpdatePhase::Checking
            | UpdatePhase::Ready
            | UpdatePhase::Downloading { .. }
            | UpdatePhase::Verifying
            | UpdatePhase::Installing
            | UpdatePhase::Restarting
    ) {
        return Ok(runtime.status(edition));
    }
    let manifest_url = resolve_url(&runtime, edition)?;
    let allow_insecure = runtime.endpoint_override().is_some();
    runtime.set_checking();
    emit_status(&app, &runtime, edition);
    let checked_at = chrono::Utc::now().to_rfc3339();

    #[cfg(desktop)]
    {
        desktop_check(
            app,
            db,
            runtime.clone(),
            pending,
            edition,
            &manifest_url,
            allow_insecure,
            &checked_at,
        )
        .await?;
    }
    #[cfg(target_os = "android")]
    {
        let _ = (allow_insecure, manifest_url);
        android_check(app, db, runtime.clone(), pending, edition, &checked_at).await?;
    }
    #[cfg(not(any(desktop, target_os = "android")))]
    {
        let _ = (app, db, pending, manifest_url, allow_insecure, checked_at);
        runtime.set_error("Updates are not supported on this platform.", false);
    }

    Ok(runtime.status(edition))
}

#[tauri::command]
#[specta::specta]
pub async fn update_check(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    runtime: State<'_, Arc<UpdateRuntime>>,
    pending: State<'_, Arc<PendingUpdates>>,
) -> Result<UpdateStatusDto, AppError> {
    perform_check(
        app,
        Arc::clone(&db),
        Arc::clone(&runtime),
        Arc::clone(&pending),
    )
    .await
}

/// Explicit check using the same native network gate as scheduled checks.
#[tauri::command]
#[specta::specta]
pub async fn update_auto_check(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    runtime: State<'_, Arc<UpdateRuntime>>,
    pending: State<'_, Arc<PendingUpdates>>,
    caller: Option<String>,
) -> Result<UpdateStatusDto, AppError> {
    crate::commands::require_user_caller(caller.as_deref())?;
    perform_check(
        app,
        Arc::clone(&db),
        Arc::clone(&runtime),
        Arc::clone(&pending),
    )
    .await
}

/// Background scheduler hook, gated by the persisted internet preference.
pub async fn run_scheduled_check(
    app: AppHandle,
    db: Arc<Database>,
    runtime: Arc<UpdateRuntime>,
    pending: Arc<PendingUpdates>,
) -> Result<UpdateStatusDto, AppError> {
    perform_check(app, db, runtime, pending).await
}

#[tauri::command]
#[specta::specta]
pub async fn update_status(
    db: State<'_, Arc<Database>>,
    runtime: State<'_, Arc<UpdateRuntime>>,
) -> Result<UpdateStatusDto, AppError> {
    let edition = edition::edition(&db).unwrap_or(Edition::Free);
    Ok(runtime.status(edition))
}

#[tauri::command]
#[specta::specta]
pub async fn update_cancel_auto_install(
    db: State<'_, Arc<Database>>,
    runtime: State<'_, Arc<UpdateRuntime>>,
    caller: Option<String>,
) -> Result<UpdateStatusDto, AppError> {
    crate::commands::require_user_caller(caller.as_deref())?;
    runtime.cancel_auto_install();
    let edition = edition::edition(&db).unwrap_or(Edition::Free);
    Ok(runtime.status(edition))
}

#[tauri::command]
#[specta::specta]
pub async fn update_set_work_guard(
    db: State<'_, Arc<Database>>,
    runtime: State<'_, Arc<UpdateRuntime>>,
    kind: String,
    active: bool,
    caller: Option<String>,
) -> Result<UpdateStatusDto, AppError> {
    crate::commands::require_user_caller(caller.as_deref())?;
    runtime.set_work_guard(&kind, active)?;
    let edition = edition::edition(&db).unwrap_or(Edition::Free);
    Ok(runtime.status(edition))
}

#[cfg(billify_dev)]
#[tauri::command]
#[specta::specta]
pub async fn update_set_endpoint_override(
    runtime: State<'_, Arc<UpdateRuntime>>,
    url: Option<String>,
    caller: Option<String>,
) -> Result<Option<String>, AppError> {
    crate::commands::require_user_caller(caller.as_deref())?;
    runtime.set_endpoint_override(url)?;
    Ok(runtime.endpoint_override())
}

#[cfg(billify_dev)]
#[tauri::command]
#[specta::specta]
pub async fn update_get_endpoint_override(
    runtime: State<'_, Arc<UpdateRuntime>>,
) -> Result<Option<String>, AppError> {
    Ok(runtime.endpoint_override())
}

#[tauri::command]
#[specta::specta]
pub async fn update_install(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    runtime: State<'_, Arc<UpdateRuntime>>,
    pending: State<'_, Arc<PendingUpdates>>,
    caller: Option<String>,
) -> Result<UpdateStatusDto, AppError> {
    crate::commands::require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    let runtime = Arc::clone(&runtime);
    let pending = Arc::clone(&pending);
    let edition = edition::edition(&db)?;
    if !matches!(runtime.current_phase(), UpdatePhase::Ready) {
        return Err(not_ready_error());
    }
    perform_install(app, db, runtime.clone(), pending, edition).await?;
    Ok(runtime.status(edition))
}

#[tauri::command]
#[specta::specta]
pub async fn update_download(
    app: AppHandle,
    db: State<'_, Arc<Database>>,
    runtime: State<'_, Arc<UpdateRuntime>>,
    pending: State<'_, Arc<PendingUpdates>>,
) -> Result<UpdateStatusDto, AppError> {
    let automation = Arc::clone(&app.state::<Arc<Automation>>());
    automation.require_online()?;
    let edition = edition::edition(&db)?;
    if !runtime.try_acquire_install() {
        return Err(not_ready_error());
    }
    let result = async {
        if !matches!(runtime.current_phase(), UpdatePhase::Available) {
            return Err(not_ready_error());
        }
        let manifest = runtime.manifest().ok_or_else(not_ready_error)?;
        if update::UPDATE_PUBLIC_KEY.trim().is_empty() {
            return Err(AppError {
                code: "UPDATE_SIGNING_UNCONFIGURED".into(),
                message: "This build has no release signing key configured.".into(),
                fields: None,
            });
        }
        runtime.set_verifying();
        emit_status(&app, &runtime, edition);
        #[cfg(desktop)]
        {
            let artifact = pending.desktop_update().ok_or_else(not_ready_error)?;
            download_desktop(
                app.clone(),
                Arc::clone(&runtime),
                Arc::clone(&pending),
                artifact,
                manifest,
                edition,
            )
            .await
        }
        #[cfg(target_os = "android")]
        {
            download_android(
                app.clone(),
                Arc::clone(&runtime),
                Arc::clone(&pending),
                manifest,
                edition,
            )
            .await
        }
        #[cfg(not(any(desktop, target_os = "android")))]
        {
            let _ = (manifest, pending);
            Err(config_error())
        }
    }
    .await;
    if let Err(error) = &result
        && matches!(
            runtime.current_phase(),
            UpdatePhase::Verifying | UpdatePhase::Downloading { .. }
        )
    {
        runtime.set_error(&error.message, true);
        emit_status(&app, &runtime, edition);
    }
    automation.record(
        "app",
        "update_download",
        if result.is_ok() { "verified" } else { "error" },
    );
    runtime.release_install();
    result.map(|()| runtime.status(edition))
}

async fn perform_install(
    app: AppHandle,
    db: Arc<Database>,
    runtime: Arc<UpdateRuntime>,
    pending: Arc<PendingUpdates>,
    edition: Edition,
) -> Result<(), AppError> {
    if !runtime.try_acquire_install() {
        return Err(AppError {
            code: "UPDATE_IN_PROGRESS".into(),
            message: "The update is already being installed.".into(),
            fields: None,
        });
    }
    let result = perform_install_inner(&app, &db, &runtime, &pending, edition).await;
    if result.is_err() {
        app.state::<Arc<Automation>>()
            .record("app", "update_install", "error");
    }
    runtime.release_install();
    result
}

async fn perform_install_inner(
    app: &AppHandle,
    db: &Arc<Database>,
    runtime: &Arc<UpdateRuntime>,
    pending: &Arc<PendingUpdates>,
    edition: Edition,
) -> Result<(), AppError> {
    if !matches!(runtime.current_phase(), UpdatePhase::Ready) {
        return Err(not_ready_error());
    }
    runtime.ensure_safe_to_install(run_wally_active(app))?;

    // Verified automatic backup before every install.
    let data_dir = crate::services::workspaces::data_dir(app)?;
    let db_backup = Arc::clone(db);
    let backup = tauri::async_runtime::spawn_blocking(move || {
        data_safety::pre_update_backup(&db_backup, &data_dir).map(|_| ())
    })
    .await
    .map_err(|_| AppError::internal("pre_update_backup_worker"))?;
    if let Err(_error) = backup {
        let message =
            "The automatic backup before the update failed. The update was not installed.";
        runtime.set_error(message, true);
        emit_status(app, runtime, edition);
        return Err(AppError {
            code: "UPDATE_BACKUP_FAILED".into(),
            message: message.into(),
            fields: None,
        });
    }

    runtime.ensure_safe_to_install(run_wally_active(app))?;
    app.state::<Arc<Automation>>()
        .record("app", "update_install", "handoff");
    runtime.set_installing();
    emit_status(app, runtime, edition);

    #[cfg(desktop)]
    {
        let Some(pending_update) = pending.take_desktop() else {
            let message = "The downloaded update is no longer available. Check again.";
            runtime.set_error(message, true);
            emit_status(app, runtime, edition);
            return Err(not_ready_error());
        };
        let Some(bytes) = pending_update.bytes else {
            let message = "The update has not finished downloading. Try again.";
            runtime.set_error(message, true);
            emit_status(app, runtime, edition);
            return Err(not_ready_error());
        };
        let install_result =
            tauri::async_runtime::spawn_blocking(move || pending_update.update.install(&bytes))
                .await
                .map_err(|_| AppError::internal("update_install_worker"))?;
        if install_result.is_err() {
            let message = "The update could not be installed. Check again and retry.";
            runtime.set_error(message, true);
            emit_status(app, runtime, edition);
            return Err(AppError {
                code: "UPDATE_INSTALL_FAILED".into(),
                message: message.into(),
                fields: None,
            });
        }
        runtime.set_restarting();
        emit_status(app, runtime, edition);
        // Windows NSIS owns exit and relaunch; restarting here can race the installer.
        #[cfg(not(target_os = "windows"))]
        app.restart();
        #[cfg(target_os = "windows")]
        Ok(())
    }
    #[cfg(target_os = "android")]
    {
        let _ = db;
        let Some(pending_apk) = pending.take_android() else {
            let message = "The downloaded update is no longer available. Check again.";
            runtime.set_error(message, true);
            emit_status(app, runtime, edition);
            return Err(not_ready_error());
        };
        let Some(path) = pending_apk.path else {
            let message = "The update has not finished downloading. Try again.";
            runtime.set_error(message, true);
            emit_status(app, runtime, edition);
            return Err(not_ready_error());
        };
        match install_android_apk(app, &path).await {
            Ok(outcome) if outcome.needs_permission => {
                runtime.set_error(
                    "Allow Gintee to install apps, then tap Install again.",
                    true,
                );
                emit_status(app, runtime, edition);
                Ok(())
            }
            Ok(outcome) => {
                let _ = outcome.started;
                runtime.set_ready(false, None);
                emit_status(app, runtime, edition);
                Ok(())
            }
            Err(_) => {
                // Fallback: open the allowlisted release URL for manual install.
                let _ = open_release_url(app, &pending_apk.url).await;
                runtime.set_ready(false, None);
                emit_status(app, runtime, edition);
                Ok(())
            }
        }
    }
    #[cfg(not(any(desktop, target_os = "android")))]
    {
        let _ = (app, db, pending);
        runtime.set_error("Updates are not supported on this platform.", false);
        emit_status(app, runtime, edition);
        Err(config_error())
    }
}

#[cfg(target_os = "android")]
async fn open_release_url(app: &AppHandle, url: &str) -> Result<(), AppError> {
    if !update::is_allowed_release_url(url) {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: "The update URL is not allowlisted.".into(),
            fields: None,
        });
    }
    open_android_browser(app, url)
}

#[cfg(target_os = "android")]
pub(super) fn open_android_browser(app: &AppHandle, url: &str) -> Result<(), AppError> {
    let installer = app
        .try_state::<AndroidInstaller<tauri::Wry>>()
        .ok_or_else(|| AppError::internal("android_browser"))?;
    installer
        .0
        .run_mobile_plugin::<serde_json::Value>("openUrl", serde_json::json!({ "url": url }))
        .map(|_| ())
        .map_err(|_| AppError::internal("android_browser"))
}

// ---------------------------------------------------------------------------
// Desktop updater integration
// ---------------------------------------------------------------------------

#[cfg(desktop)]
#[allow(clippy::too_many_arguments)]
async fn desktop_check(
    app: AppHandle,
    db: Arc<Database>,
    runtime: Arc<UpdateRuntime>,
    pending: Arc<PendingUpdates>,
    edition: Edition,
    manifest_url: &str,
    allow_insecure: bool,
    checked_at: &str,
) -> Result<(), AppError> {
    use tauri_plugin_updater::UpdaterExt;

    let endpoint = url::Url::parse(manifest_url).map_err(|_| config_error())?;
    let source = PublicUpdateSource::for_app(None);
    let automation = Arc::clone(&app.state::<Arc<Automation>>());
    let builder = app
        .updater_builder()
        .timeout(std::time::Duration::from_secs(30));
    #[cfg(target_os = "windows")]
    let builder = builder.restart_after_install(true);
    let mut builder = builder
        .endpoints(vec![endpoint])
        .map_err(|_| config_error())?;
    for (name, value) in source.headers(edition) {
        builder = builder.header(name, value).map_err(|_| config_error())?;
    }
    let updater = builder.build().map_err(|_| config_error())?;
    automation.require_online()?;
    let result = automation.online_request(updater.check()).await?;
    automation.require_online()?;
    let mut update = match result {
        Ok(Some(update)) => update,
        Ok(None) => {
            runtime.set_up_to_date(checked_at);
            emit_status(&app, &runtime, edition);
            return Ok(());
        }
        Err(_) => {
            // A missing/unpublished manifest need not mean GitHub is unreachable.
            let reachable = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(5))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .ok();
            let reachable = match reachable {
                Some(client) => automation
                    .online_request(client.head(manifest_url).send())
                    .await?
                    .is_ok(),
                None => false,
            };

            runtime.set_error(
                if reachable {
                    "The release server is reachable, but no valid update manifest was found."
                } else {
                    "Could not reach the release server. Check your connection and try again."
                },
                true,
            );
            emit_status(&app, &runtime, edition);
            return Ok(());
        }
    };
    let manifest = match parse_manifest(&update.raw_json, APP_CHANNEL, allow_insecure) {
        Ok(manifest) => manifest,
        Err(error) => {
            runtime.set_error(&error.message, true);
            emit_status(&app, &runtime, edition);
            return Err(error);
        }
    };
    if !is_newer_version(&manifest.version, &current_version()).unwrap_or(false) {
        runtime.set_up_to_date(checked_at);
        emit_status(&app, &runtime, edition);
        return Ok(());
    }
    if !allow_insecure && !update::is_allowed_release_url(update.download_url.as_str()) {
        return Err(config_error());
    }
    #[cfg(target_os = "windows")]
    if !manifest.windows.as_ref().is_some_and(|artifact| {
        artifact.url == update.download_url.as_str() && artifact.signature == update.signature
    }) {
        return Err(config_error());
    }
    // A metadata request is short; full installers can take longer on slow links.
    update.timeout = Some(std::time::Duration::from_secs(15 * 60));
    let policy = policy_for(manifest.flag, edition);
    pending.set_desktop(DesktopPending {
        update: update.clone(),
        bytes: None,
    });
    runtime.set_available(manifest.clone(), policy, checked_at, current_platform());
    emit_status(&app, &runtime, edition);
    if edition == Edition::Cloud {
        let required = runtime.status(edition).update_required;
        push_update_notification(
            &db,
            &manifest,
            if required {
                NotificationSeverity::Warning
            } else {
                NotificationSeverity::Info
            },
            "open_update_panel",
        );
    }
    Ok(())
}

#[cfg(desktop)]
#[allow(clippy::too_many_arguments)]
async fn download_desktop(
    app: AppHandle,
    runtime: Arc<UpdateRuntime>,
    pending: Arc<PendingUpdates>,
    update: tauri_plugin_updater::Update,
    manifest: ParsedManifest,
    edition: Edition,
) -> Result<(), AppError> {
    let total_hint = manifest
        .size_bytes
        .get(current_platform())
        .copied()
        .or_else(|| manifest.android.as_ref().map(|a| a.size_bytes));
    runtime.set_downloading(0, total_hint, Some(0));
    emit_status(&app, &runtime, edition);

    let progress_app = app.clone();
    let progress_runtime = Arc::clone(&runtime);
    let mut downloaded = 0u64;
    let mut last_percent: Option<u8> = None;
    let verify_runtime = Arc::clone(&runtime);
    let verify_app = app.clone();
    let automation = Arc::clone(&app.state::<Arc<Automation>>());
    automation.require_online()?;
    let result = automation
        .online_request(update.download(
            move |chunk_len, content_length| {
                downloaded = downloaded.saturating_add(chunk_len as u64);
                let total = content_length.or(total_hint).filter(|value| *value > 0);
                let percent =
                    total.map(|total| ((downloaded.min(total).saturating_mul(100)) / total) as u8);
                progress_runtime.set_downloading(downloaded, total, percent);
                if percent != last_percent {
                    last_percent = percent;
                    emit_status(&progress_app, &progress_runtime, edition);
                }
            },
            move || {
                verify_runtime.set_verifying();
                emit_status(&verify_app, &verify_runtime, edition);
            },
        ))
        .await?;
    automation.require_online()?;
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(error) => {
            use tauri_plugin_updater::Error;
            let invalid_signature = matches!(
                error,
                Error::Minisign(_)
                    | Error::Base64(_)
                    | Error::SignatureUtf8(_)
                    | Error::SignedVersionMismatch { .. }
                    | Error::MissingSignedVersion
            );
            let message = if invalid_signature {
                "The update signature or signed version could not be verified. No update was installed."
            } else {
                "The update download failed. Check your connection and try again."
            };
            runtime.set_error(message, true);
            emit_status(&app, &runtime, edition);
            pending.set_desktop_bytes(None);
            return Err(AppError {
                code: if invalid_signature {
                    "UPDATE_VERIFICATION_FAILED"
                } else {
                    "UPDATE_DOWNLOAD_FAILED"
                }
                .into(),
                message: message.into(),
                fields: None,
            });
        }
    };

    // Tauri has verified the bytes against the build's public key and signed version.
    pending.set_desktop_bytes(Some(bytes));
    runtime.set_ready(false, None);
    emit_status(&app, &runtime, edition);
    Ok(())
}

#[cfg(target_os = "android")]
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallApkOutcome {
    started: bool,
    needs_permission: bool,
}

#[cfg(target_os = "android")]
struct AndroidInstaller<R: tauri::Runtime>(tauri::plugin::PluginHandle<R>);

#[cfg(target_os = "android")]
pub fn android_plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("billify-update-installer")
        .setup(|app, api| {
            let handle =
                api.register_android_plugin("com.tectune.gintee", "UpdateInstallerPlugin")?;
            app.manage(AndroidInstaller(handle));
            Ok(())
        })
        .build()
}

#[cfg(target_os = "android")]
async fn android_sideload_updates(app: &AppHandle) -> bool {
    #[derive(serde::Deserialize)]
    struct Policy {
        enabled: bool,
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app.try_state::<AndroidInstaller<tauri::Wry>>()
            .and_then(|installer| {
                installer
                    .0
                    .run_mobile_plugin::<Policy>("allowsSideloadUpdates", ())
                    .ok()
            })
            .is_some_and(|policy| policy.enabled)
    })
    .await
    .unwrap_or(false)
}

#[cfg(target_os = "android")]
async fn install_android_apk(
    app: &AppHandle,
    path: &std::path::Path,
) -> Result<InstallApkOutcome, AppError> {
    let installer = app
        .try_state::<AndroidInstaller<tauri::Wry>>()
        .ok_or_else(|| AppError::internal("android_installer_plugin"))?;
    installer
        .0
        .run_mobile_plugin::<InstallApkOutcome>(
            "installApk",
            serde_json::json!({ "path": path.to_string_lossy() }),
        )
        .map_err(|_| AppError::internal("android_installer_invoke"))
}

#[cfg(target_os = "android")]
async fn android_check(
    app: AppHandle,
    db: Arc<Database>,
    runtime: Arc<UpdateRuntime>,
    pending: Arc<PendingUpdates>,
    edition: Edition,
    checked_at: &str,
) -> Result<(), AppError> {
    let manifest_url = resolve_url(&runtime, edition)?;
    let allow_insecure = runtime.endpoint_override().is_some();
    let automation = Arc::clone(&app.state::<Arc<Automation>>());
    let network = Arc::clone(&automation);
    let result = tauri::async_runtime::spawn_blocking(
        move || -> Result<Option<ParsedManifest>, AppError> {
            network.require_online()?;
            let client = reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .map_err(|_| network_error())?;
            let response = client.get(&manifest_url).send();

            let response = response.map_err(|_| network_error())?;
            if !response.status().is_success() {
                return Err(network_error());
            }
            let value: serde_json::Value = response.json().map_err(|_| network_error())?;
            let manifest = parse_manifest(&value, APP_CHANNEL, allow_insecure)?;
            if !is_newer_version(&manifest.version, &current_version()).unwrap_or(false) {
                return Ok(None);
            }
            Ok(Some(manifest))
        },
    )
    .await
    .map_err(|_| AppError::internal("android_update_worker"))?;
    automation.require_online()?;

    let manifest = match result {
        Ok(Some(manifest)) => manifest,
        Ok(None) => {
            runtime.set_up_to_date(checked_at);
            emit_status(&app, &runtime, edition);
            return Ok(());
        }
        Err(error) => {
            runtime.set_error(&error.message, true);
            emit_status(&app, &runtime, edition);
            return Ok(());
        }
    };
    let Some(android) = manifest.android.clone() else {
        let message = "This update has no Android package.";
        runtime.set_error(message, true);
        emit_status(&app, &runtime, edition);
        return Err(AppError {
            code: "MANIFEST_INVALID".into(),
            message: message.into(),
            fields: None,
        });
    };
    let policy = policy_for(manifest.flag, edition);
    pending.set_android(AndroidPending {
        url: android.url.clone(),
        path: None,
    });
    runtime.set_available(manifest.clone(), policy, checked_at, current_platform());
    emit_status(&app, &runtime, edition);
    if edition == Edition::Cloud {
        let required = runtime.status(edition).update_required;
        push_update_notification(
            &db,
            &manifest,
            if required {
                NotificationSeverity::Warning
            } else {
                NotificationSeverity::Info
            },
            "open_update_panel",
        );
    }
    Ok(())
}

#[cfg(target_os = "android")]
async fn download_android(
    app: AppHandle,
    runtime: Arc<UpdateRuntime>,
    pending: Arc<PendingUpdates>,
    manifest: ParsedManifest,
    edition: Edition,
) -> Result<(), AppError> {
    let Some(android) = manifest.android.clone() else {
        return Err(AppError {
            code: "MANIFEST_INVALID".into(),
            message: "This update has no Android package.".into(),
            fields: None,
        });
    };
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|_| AppError::internal("android_cache_dir"))?
        .join("updates");
    std::fs::create_dir_all(&cache).map_err(|_| AppError::internal("android_updates_dir"))?;
    let path = cache.join(format!("gintee-{}-android.apk", manifest.version));
    runtime.set_downloading(0, Some(android.size_bytes), Some(0));
    emit_status(&app, &runtime, edition);

    let progress_runtime = Arc::clone(&runtime);
    let progress_app = app.clone();
    let download_path = path.clone();
    let artifact = android.clone();
    let automation = Arc::clone(&app.state::<Arc<Automation>>());
    let downloaded = tauri::async_runtime::spawn_blocking(move || -> Result<u64, AppError> {
        use std::io::{Read as _, Write as _};
        automation.require_online()?;
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(300))
            .build()
            .map_err(|_| network_error())?;
        let mut response = client
            .get(&artifact.url)
            .send()
            .map_err(|_| network_error())?;
        if !response.status().is_success() {
            return Err(network_error());
        }
        let total = response.content_length().or(Some(artifact.size_bytes));
        let mut file = std::fs::File::create(&download_path)
            .map_err(|_| AppError::internal("android_apk_create"))?;
        let mut buffer = [0u8; 64 * 1024];
        let mut downloaded = 0u64;
        let mut last_percent: Option<u8> = None;
        loop {
            automation.require_online()?;
            let read = response.read(&mut buffer).map_err(|_| network_error())?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])
                .map_err(|_| AppError::internal("android_apk_write"))?;
            downloaded = downloaded.saturating_add(read as u64);
            let percent = total
                .map(|total| ((downloaded.min(total).saturating_mul(100)) / total.max(1)) as u8);
            progress_runtime.set_downloading(downloaded, total, percent);
            if percent != last_percent {
                last_percent = percent;
                emit_status(&progress_app, &progress_runtime, edition);
            }
        }
        Ok(downloaded)
    })
    .await
    .map_err(|_| AppError::internal("android_download_worker"))?;

    if let Err(error) = downloaded {
        let _ = std::fs::remove_file(&path);
        runtime.set_error(
            "The update download failed. Check your connection and try again.",
            true,
        );
        emit_status(&app, &runtime, edition);
        return Err(error);
    }

    runtime.set_verifying();
    emit_status(&app, &runtime, edition);
    let verify_path = path.clone();
    let artifact = android.clone();
    let verify_version = manifest.version.clone();
    let verified = tauri::async_runtime::spawn_blocking(move || -> Result<(), AppError> {
        let bytes =
            std::fs::read(&verify_path).map_err(|_| AppError::internal("android_apk_read"))?;
        update::verify_android_artifact(
            &bytes,
            &artifact.sha256,
            &artifact.signature,
            update::UPDATE_PUBLIC_KEY,
            &verify_version,
        )
    })
    .await
    .map_err(|_| AppError::internal("android_verify_worker"))?;
    if let Err(error) = verified {
        let _ = std::fs::remove_file(&path);
        runtime.set_error(&error.message, true);
        emit_status(&app, &runtime, edition);
        return Err(error);
    }

    pending.set_android_path(Some(path));
    runtime.set_ready(false, None);
    emit_status(&app, &runtime, edition);
    Ok(())
}

// Keep the imported type names referenced on every target so cfg-gated code
// does not drift from the DTO contract.
#[allow(dead_code)]
fn _type_contract(_: UpdateFlag, _: Flag, _: UpdateInfoDto) {}
