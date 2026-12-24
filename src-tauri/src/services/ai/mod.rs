// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Engine selection and model bookkeeping.
//! Production inference never falls back to demonstration output.

pub mod capabilities;
pub mod catalogue;
pub mod download;
#[cfg(test)]
mod download_tests;

use crate::db::Database;
use crate::services::AppError;
use agent_core::{
    AgentError, AgentErrorCode, ChatRequest, ChatResult, EngineCapability, EngineKind, EngineProbe,
    ModelInfo, ModelState, ModelTier,
};
use ai_runtime::{Cancellation, ChunkSink, ModelEngine};
use rusqlite::{OptionalExtension, params};
#[cfg(any(
    all(windows, target_arch = "x86_64"),
    all(target_os = "android", target_pointer_width = "64")
))]
use std::{path::Path, sync::Mutex};
use std::{path::PathBuf, sync::Arc};

#[derive(Default)]
pub struct ModelManager {
    #[cfg(target_os = "android")]
    android: Option<tauri::AppHandle>,
    #[cfg(any(
        all(windows, target_arch = "x86_64"),
        all(target_os = "android", target_pointer_width = "64")
    ))]
    paths: Option<(PathBuf, PathBuf)>,
    #[cfg(any(
        all(windows, target_arch = "x86_64"),
        all(target_os = "android", target_pointer_width = "64")
    ))]
    native: Mutex<Option<NativeSlot>>,
}

#[cfg(any(
    all(windows, target_arch = "x86_64"),
    all(target_os = "android", target_pointer_width = "64")
))]
struct NativeSlot {
    path: PathBuf,
    modified: Option<std::time::SystemTime>,
    engine: Arc<dyn ModelEngine>,
}

struct OfflineEngine(EngineProbe);
impl ModelEngine for OfflineEngine {
    fn kind(&self) -> EngineKind {
        EngineKind::Litert
    }
    fn capability(&self) -> EngineCapability {
        EngineCapability::text_only(self.kind())
    }
    fn probe(&self) -> EngineProbe {
        self.0.clone()
    }
    fn list_models(&self) -> Vec<ModelInfo> {
        Vec::new()
    }
    fn chat(
        &self,
        _: ChatRequest,
        _: ChunkSink,
        cancel: Cancellation,
    ) -> Result<ChatResult, AgentError> {
        cancel.check()?;
        Err(match &self.0 {
            EngineProbe::NeedsModel => AgentError::new(AgentErrorCode::AiModelMissing),
            EngineProbe::Unavailable { reason } => {
                AgentError::with_hint(AgentErrorCode::AiUnavailable, reason)
            }
            EngineProbe::Ready { .. } => AgentError::new(AgentErrorCode::Internal),
        })
    }
}

fn offline(reason: &str) -> Arc<dyn ModelEngine> {
    Arc::new(OfflineEngine(EngineProbe::Unavailable {
        reason: reason.into(),
    }))
}

impl ModelManager {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(not(target_os = "android"))]
    pub fn with_paths(models_dir: PathBuf, resources_dir: PathBuf) -> Self {
        #[cfg(any(
            all(windows, target_arch = "x86_64"),
            all(target_os = "android", target_pointer_width = "64")
        ))]
        return Self {
            paths: Some((
                models_dir,
                resources_dir.join("native/litert/litert-lm.dll"),
            )),
            ..Self::default()
        };
        #[cfg(not(any(
            all(windows, target_arch = "x86_64"),
            all(target_os = "android", target_pointer_width = "64")
        )))]
        {
            let _ = (models_dir, resources_dir);
            Self::default()
        }
    }

    #[cfg(target_os = "android")]
    pub fn with_android(models_dir: PathBuf, app: tauri::AppHandle) -> Self {
        #[cfg(target_pointer_width = "32")]
        let _ = models_dir;
        Self {
            android: Some(app),
            #[cfg(target_pointer_width = "64")]
            paths: Some((models_dir, PathBuf::from("liblitert-lm.so"))),
            ..Self::default()
        }
    }

    #[cfg(target_os = "android")]
    fn device_info(&self) -> Option<capabilities::DeviceInfo> {
        use tauri::Manager;
        self.android
            .as_ref()?
            .try_state::<capabilities::AndroidPlatform>()?
            .device_info()
    }

    #[cfg(target_os = "android")]
    pub fn android_limit(&self, tier: ModelTier, starting_turn: bool) -> Option<&'static str> {
        capabilities::android_ai_limit(
            self.device_info(),
            tier,
            cfg!(target_pointer_width = "64"),
            starting_turn,
        )
    }

    pub fn release_model(&self) {
        #[cfg(any(
            all(windows, target_arch = "x86_64"),
            all(target_os = "android", target_pointer_width = "64")
        ))]
        if let Ok(mut held) = self.native.lock() {
            held.take();
        }
    }

    pub fn active_engine(
        &self,
        db: &Database,
        kind: EngineKind,
        tier: ModelTier,
    ) -> Result<Arc<dyn ModelEngine>, AppError> {
        #[cfg(target_os = "android")]
        if let Some(reason) = self.android_limit(tier, false) {
            return Ok(offline(reason));
        }
        if kind != EngineKind::Litert {
            return Ok(offline("Select an installed LiteRT model."));
        }
        #[cfg(not(any(
            all(windows, target_arch = "x86_64"),
            all(target_os = "android", target_pointer_width = "64")
        )))]
        {
            let _ = (db, tier);
            Ok(offline("Native inference is not available in this build."))
        }
        #[cfg(any(
            all(windows, target_arch = "x86_64"),
            all(target_os = "android", target_pointer_width = "64")
        ))]
        {
            let Some((models_dir, dll)) = &self.paths else {
                return Ok(offline("The packaged runtime is not configured."));
            };
            let Some((path, modified)) = verified_artifact(db, models_dir, tier)? else {
                self.release_model();
                return Ok(Arc::new(OfflineEngine(EngineProbe::NeedsModel)));
            };
            let mut held = self
                .native
                .lock()
                .map_err(|_| AppError::internal("wally_native_lock"))?;
            if let Some(slot) = held
                .as_ref()
                .filter(|slot| slot.path == path && slot.modified == modified)
            {
                return Ok(slot.engine.clone());
            }
            let engine: Arc<dyn ModelEngine> =
                Arc::new(ai_runtime::LiteRtEngine::new(dll.clone(), path.clone()));
            *held = Some(NativeSlot {
                path,
                modified,
                engine: engine.clone(),
            });
            Ok(engine)
        }
    }

    /// Total physical memory, when the platform reports it.
    pub fn total_ram_bytes(&self) -> Option<i64> {
        #[cfg(target_os = "android")]
        return self.device_info().map(|info| info.total_bytes);
        #[cfg(not(target_os = "android"))]
        capabilities::total_ram_bytes()
    }

    /// Free space on the application data volume.
    pub fn free_disk_bytes(&self) -> Option<i64> {
        #[cfg(target_os = "android")]
        return self.device_info().map(|info| info.free_disk_bytes);
        #[cfg(not(target_os = "android"))]
        capabilities::free_disk_bytes()
    }
}

#[cfg(any(
    all(windows, target_arch = "x86_64"),
    all(target_os = "android", target_pointer_width = "64")
))]
fn verified_artifact(
    db: &Database,
    dir: &Path,
    tier: ModelTier,
) -> Result<Option<(PathBuf, Option<std::time::SystemTime>)>, AppError> {
    let artifact = catalogue::artifact(tier);
    let path = dir.join(artifact.local_name());
    let Ok(metadata) = path.metadata() else {
        return Ok(None);
    };
    if !metadata.is_file() || i64::try_from(metadata.len()).ok() != Some(artifact.size_bytes) {
        return Ok(None);
    }
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let verified: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM wally_models WHERE engine='litert' AND state='ready'
         AND tier=?1 AND file_name=?2 AND size_bytes=?3 AND sha256=?4 AND verified_at IS NOT NULL)",
            params![
                tier.id().rsplit('-').next(),
                artifact.local_name(),
                artifact.size_bytes,
                artifact.sha256
            ],
            |row| row.get(0),
        )
        .map_err(|_| AppError::internal("wally_verified_model"))?;
    Ok(verified.then(|| (path, metadata.modified().ok())))
}

/// Model catalogue for the settings UI.
///
/// Contract sizes come from the published bundles; nothing here is measured.
pub fn model_catalog(db: &Database) -> Result<Vec<ModelInfo>, AppError> {
    let installed = installed_models(db)?;
    let backends = capabilities::available_backends();
    let visible = developer_mode(db)?;

    let mut out = Vec::with_capacity(2);
    for tier in [ModelTier::E2b, ModelTier::E4b] {
        let row = installed.iter().find(|(candidate, ..)| *candidate == tier);
        let state = row.map_or(ModelState::NotInstalled, |(_, state, ..)| *state);
        let progress = row.and_then(|(_, _, _, progress)| *progress);
        let artifact = catalogue::artifact(tier);
        out.push(ModelInfo {
            tier,
            state,
            // Publish the real pinned artifact size, not a rounded estimate.
            size_bytes: artifact.size_bytes.to_string(),
            peak_ram_bytes: tier.approx_peak_ram_bytes().to_string(),
            backends: backends.clone(),
            requires_confirmation: tier == ModelTier::E4b,
            progress_percent: progress,
            terms_accepted: terms_accepted(db, tier)? || visible,
            developer_visible: visible,
        });
    }
    Ok(out)
}

/// One catalogue row: tier, state, file name and in-flight progress.
type InstalledRow = (ModelTier, ModelState, String, Option<u8>);

fn installed_models(db: &Database) -> Result<Vec<InstalledRow>, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let mut statement = conn
        .prepare(
            "SELECT tier, state, file_name, downloaded_bytes, size_bytes
             FROM wally_models",
        )
        .map_err(|_| AppError::internal("wally_models_list"))?;
    let rows = statement
        .query_map([], |row| {
            let tier: String = row.get(0)?;
            let state: String = row.get(1)?;
            let file: String = row.get(2)?;
            let downloaded: i64 = row.get(3)?;
            let total: i64 = row.get(4)?;
            Ok((tier, state, file, downloaded, total))
        })
        .map_err(|_| AppError::internal("wally_models_list"))?;
    let mut out = Vec::new();
    for row in rows {
        let (tier, state, file, downloaded, total) =
            row.map_err(|_| AppError::internal("wally_models_list"))?;
        let tier = if tier == "e4b" {
            ModelTier::E4b
        } else {
            ModelTier::E2b
        };
        let state = match state.as_str() {
            "ready" => ModelState::Ready,
            "downloading" => ModelState::Downloading,
            "corrupt" => ModelState::Corrupt,
            _ => ModelState::NotInstalled,
        };
        let progress = (state == ModelState::Downloading && total > 0).then(|| {
            u8::try_from((downloaded.saturating_mul(100) / total).clamp(0, 100)).unwrap_or(0)
        });
        out.push((tier, state, file, progress));
    }
    Ok(out)
}

/// Terms version shown to the user. Bump when the text changes so an old
/// acceptance cannot silently cover new terms.
pub const MODEL_TERMS_VERSION: u32 = 1;

/// Has this tier's terms been accepted for the current terms version?
pub fn terms_accepted(db: &Database, tier: ModelTier) -> Result<bool, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM wally_model_terms WHERE tier = ?1 AND terms_version = ?2",
            params![
                tier.id().rsplit('-').next().unwrap_or("e2b"),
                i64::from(MODEL_TERMS_VERSION)
            ],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("wally_terms_read"))?;
    Ok(found.is_some())
}

/// Record acceptance. Re-accepting is idempotent for the same version.
pub fn accept_terms(db: &Database, tier: ModelTier) -> Result<(), AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let device: String = conn
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton=1",
            [],
            |row| row.get(0),
        )
        .map_err(|_| AppError::internal("wally_device_identity"))?;
    conn.execute(
        "INSERT INTO wally_model_terms (tier, terms_version, accepted_at, device_id)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (tier) DO UPDATE SET
           terms_version = excluded.terms_version,
           accepted_at = excluded.accepted_at,
           device_id = excluded.device_id",
        params![
            tier.id().rsplit('-').next().unwrap_or("e2b"),
            i64::from(MODEL_TERMS_VERSION),
            chrono::Utc::now().to_rfc3339(),
            device
        ],
    )
    .map_err(|_| AppError::internal("wally_terms_write"))?;
    Ok(())
}

/// Development override for the terms gate and for exposing a tier before the
/// native engine ships. Off by default; a support log can tell how a model
/// arrived because the terms row is absent in this path.
#[cfg(not(billify_dev))]
pub fn developer_mode(_: &Database) -> Result<bool, AppError> {
    Ok(false)
}

#[cfg(billify_dev)]
pub fn developer_mode(db: &Database) -> Result<bool, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let value: i64 = conn
        .query_row(
            "SELECT developer_mode FROM wally_settings WHERE singleton = 1",
            [],
            |row| row.get(0),
        )
        .map_err(|_| AppError::internal("wally_settings_read"))?;
    Ok(value == 1)
}

/// Test-only shortcut that forces developer mode regardless of build profile.
///
/// The integration tests need the same bypass the UI toggle provides, but they
/// run under `cargo test`, which may not be a debug assertion build.
#[cfg(test)]
pub fn record_engine_state(db: &Database, enabled: bool) -> Result<(), AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    conn.execute(
        "UPDATE wally_settings SET developer_mode = ?1 WHERE singleton = 1",
        params![i64::from(enabled)],
    )
    .map_err(|_| AppError::internal("wally_settings_write"))?;
    Ok(())
}

#[cfg(any(billify_dev, test))]
pub fn set_developer_mode(db: &Database, enabled: bool) -> Result<(), AppError> {
    // Refuse outside dev-channel builds: the override exists for development only.
    if enabled && !cfg!(billify_dev) {
        return Err(AppError {
            code: "DEVELOPER_MODE_UNAVAILABLE".into(),
            message: "Developer mode is only available in a development build.".into(),
            fields: None,
        });
    }
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    conn.execute(
        "UPDATE wally_settings SET developer_mode = ?1, updated_at = ?2 WHERE singleton = 1",
        params![i64::from(enabled), chrono::Utc::now().to_rfc3339()],
    )
    .map_err(|_| AppError::internal("wally_settings_write"))?;
    Ok(())
}

/// Record a verified bundle. Called by the downloader once a hash matches.
pub fn record_installed(
    db: &Database,
    tier: ModelTier,
    file_name: &str,
    size_bytes: i64,
    sha256: &str,
    engine: EngineKind,
) -> Result<(), AppError> {
    record_installed_with(db, tier, file_name, size_bytes, sha256, engine, "")
}

/// Revision-aware variant. The revision is the pinned commit the bytes came
/// from, so support can identify exactly which checkpoint is installed.
pub fn record_installed_with(
    db: &Database,
    tier: ModelTier,
    file_name: &str,
    size_bytes: i64,
    sha256: &str,
    engine: EngineKind,
    revision: &str,
) -> Result<(), AppError> {
    if !sha256.starts_with("sha256:") || sha256.len() != 71 {
        return Err(AppError {
            code: "INVALID_INPUT".into(),
            message: "The model checksum is not in the expected form.".into(),
            fields: None,
        });
    }
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let device: String = conn
        .query_row(
            "SELECT device_id FROM device_info WHERE singleton=1",
            [],
            |row| row.get(0),
        )
        .map_err(|_| AppError::internal("wally_device_identity"))?;
    let at = chrono::Utc::now().to_rfc3339();
    conn.execute(
        "INSERT INTO wally_models
         (id, engine, tier, file_name, size_bytes, sha256, state, installed_at,
          verified_at, device_id, downloaded_bytes, revision, last_error)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'ready', ?7, ?7, ?8, ?5, ?9, NULL)
         ON CONFLICT (engine, tier) DO UPDATE SET
           file_name = excluded.file_name,
           size_bytes = excluded.size_bytes,
           sha256 = excluded.sha256,
           state = 'ready',
           installed_at = excluded.installed_at,
           verified_at = excluded.verified_at,
           downloaded_bytes = excluded.downloaded_bytes,
           revision = excluded.revision,
           last_error = NULL",
        params![
            agent_core::new_id(),
            engine.id(),
            tier.id().rsplit('-').next().unwrap_or("e2b"),
            file_name,
            size_bytes,
            sha256,
            at,
            device,
            revision
        ],
    )
    .map_err(|_| AppError::internal("wally_model_record"))?;
    Ok(())
}

/// Remove a bundle record after deleting its file.
pub fn forget_model(db: &Database, tier: ModelTier) -> Result<(), AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    conn.execute(
        "DELETE FROM wally_models WHERE tier = ?1",
        params![tier.id().rsplit('-').next().unwrap_or("e2b")],
    )
    .map_err(|_| AppError::internal("wally_model_remove"))?;
    Ok(())
}

/// True when at least one verified bundle exists.
pub fn has_verified_model(db: &Database) -> Result<bool, AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM wally_models WHERE state = 'ready' LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| AppError::internal("wally_models_list"))?;
    Ok(found.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_db() -> Database {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.keep().join("billing.sqlite");
        crate::db::open(&path).unwrap()
    }

    #[test]
    fn catalog_lists_both_tiers_uninstalled() {
        let db = test_db();
        let catalog = model_catalog(&db).unwrap();
        assert_eq!(catalog.len(), 2);
        assert!(catalog.iter().all(|m| m.state == ModelState::NotInstalled));
        assert!(
            catalog
                .iter()
                .find(|m| m.tier == ModelTier::E4b)
                .unwrap()
                .requires_confirmation
        );
        assert!(capabilities::available_backends().contains(&"cpu".to_string()));
    }

    #[test]
    fn recording_a_model_requires_a_prefixed_checksum() {
        let db = test_db();
        let error = record_installed(
            &db,
            ModelTier::E2b,
            "m.litertlm",
            10,
            "abcdef",
            EngineKind::Litert,
        )
        .unwrap_err();
        assert_eq!(error.code, "INVALID_INPUT");

        record_installed(
            &db,
            ModelTier::E2b,
            "m.litertlm",
            2_583,
            &format!("sha256:{}", "a".repeat(64)),
            EngineKind::Litert,
        )
        .unwrap();
        assert!(has_verified_model(&db).unwrap());
        let catalog = model_catalog(&db).unwrap();
        let e2b = catalog.iter().find(|m| m.tier == ModelTier::E2b).unwrap();
        assert_eq!(e2b.state, ModelState::Ready);
    }

    #[test]
    fn recording_is_idempotent_per_engine_and_tier() {
        let db = test_db();
        let digest = format!("sha256:{}", "b".repeat(64));
        for _ in 0..3 {
            record_installed(
                &db,
                ModelTier::E2b,
                "m.litertlm",
                1,
                &digest,
                EngineKind::Litert,
            )
            .unwrap();
        }
        let count: i64 = {
            let conn = db.0.lock().unwrap();
            conn.query_row("SELECT COUNT(*) FROM wally_models", [], |row| row.get(0))
                .unwrap()
        };
        assert_eq!(count, 1);
    }

    #[test]
    fn forgetting_a_model_clears_readiness() {
        let db = test_db();
        record_installed(
            &db,
            ModelTier::E2b,
            "m.litertlm",
            1,
            &format!("sha256:{}", "c".repeat(64)),
            EngineKind::Litert,
        )
        .unwrap();
        forget_model(&db, ModelTier::E2b).unwrap();
        assert!(!has_verified_model(&db).unwrap());
    }

    #[test]
    fn manager_never_falls_back_to_a_demo_engine() {
        let manager = ModelManager::new();
        let db = test_db();
        for kind in [EngineKind::Stub, EngineKind::Litert, EngineKind::External] {
            let engine = manager.active_engine(&db, kind, ModelTier::E2b).unwrap();
            assert_eq!(engine.kind(), EngineKind::Litert);
            assert!(!engine.probe().is_ready());
        }
    }
}
