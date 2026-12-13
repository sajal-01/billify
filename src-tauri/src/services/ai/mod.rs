// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Engine selection and model bookkeeping.
//!
//! Phase 1 ships one usable implementation, [`StubEngine`]. The native
//! LiteRT-LM engine is added behind the same [`ModelEngine`] trait in the next
//! build step; until it is compiled in, selection must degrade to an honest
//! `Unavailable` probe rather than failing at request time.

pub mod capabilities;
pub mod catalogue;
pub mod download;
#[cfg(test)]
mod download_tests;
pub mod sidecar;

use crate::db::Database;
use crate::services::AppError;
use agent_core::{EngineKind, ModelInfo, ModelState, ModelTier};
use ai_runtime::{ModelEngine, StubEngine};
use rusqlite::{OptionalExtension, params};
use std::sync::Arc;

/// Owns the active engine for the process and caches it.
///
/// The manager is cheap to clone (`Arc` inside) and never holds the database
/// lock. Engine construction is lazy so app startup is unaffected.
pub struct ModelManager {
    stub: Arc<dyn ModelEngine>,
    /// Motore reale, costruito pigramente al primo uso.
    litert: std::sync::OnceLock<Arc<dyn ModelEngine>>,
    models_dir: std::sync::Mutex<Option<std::path::PathBuf>>,
}

impl Default for ModelManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ModelManager {
    pub fn new() -> Self {
        Self {
            stub: Arc::new(StubEngine::new()),
            litert: std::sync::OnceLock::new(),
            models_dir: std::sync::Mutex::new(None),
        }
    }

    /// Tell the manager where weights live and how to reach the database.
    ///
    /// Called once at startup. Without it, `litert` selection stays on the
    /// stub, which keeps tests and a fresh install working.
    pub fn configure(&self, models_dir: std::path::PathBuf) {
        if let Ok(mut held) = self.models_dir.lock() {
            *held = Some(models_dir);
        }
    }

    fn litert_engine(&self) -> Option<Arc<dyn ModelEngine>> {
        let dir = self.models_dir.lock().ok().and_then(|dir| dir.clone())?;
        Some(
            self.litert
                .get_or_init(|| Arc::new(sidecar::SidecarEngine::new(dir)) as Arc<dyn ModelEngine>)
                .clone(),
        )
    }

    /// Resolve the engine for a configured kind.
    ///
    /// `litert` and `external` intentionally return the stub until their
    /// implementations land, so a settings row written by a future build never
    /// makes an older build unusable.
    pub fn active_engine(&self, kind: EngineKind) -> Arc<dyn ModelEngine> {
        match kind {
            EngineKind::Litert => self
                .litert_engine()
                .unwrap_or_else(|| Arc::clone(&self.stub)),
            // `external` is not implemented; the stub is the honest fallback.
            EngineKind::External | EngineKind::Stub => Arc::clone(&self.stub),
        }
    }

    /// Total physical memory, when the platform reports it.
    pub fn total_ram_bytes(&self) -> Option<i64> {
        capabilities::total_ram_bytes()
    }

    /// Free space on the application data volume.
    pub fn free_disk_bytes(&self) -> Option<i64> {
        capabilities::free_disk_bytes()
    }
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

pub fn set_developer_mode(db: &Database, enabled: bool) -> Result<(), AppError> {
    // Refuse in a release build: the override exists for development only.
    if enabled && !cfg!(debug_assertions) {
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
    fn manager_falls_back_to_the_stub_engine() {
        let manager = ModelManager::new();
        for kind in [EngineKind::Stub, EngineKind::Litert, EngineKind::External] {
            let engine = manager.active_engine(kind);
            assert_eq!(engine.kind(), EngineKind::Stub);
            assert!(engine.probe().is_ready());
        }
    }
}
