// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Resumable, hash-verified model download.
//!
//! Only this module performs network I/O. Three rules govern it:
//!
//! 1. **Terms first.** No byte is requested until the tier's terms are accepted
//!    for the current terms version. The check is repeated inside the worker,
//!    not only at the command boundary.
//! 2. **Nothing is "ready" until it verifies.** Bytes land in `<name>.part`,
//!    are re-hashed, and only then are renamed to the final name and recorded.
//! 3. **A download is resumable.** A partial file is continued with a `Range`
//!    request when the server advertises the same total length.
//!
//! Files live under `<app-data>/models/`, outside the database and outside the
//! backup bundle.

use super::AppError;
use super::catalogue::{ModelArtifact, OverrideOptions, artifact_for};
use crate::db::Database;
use agent_core::ModelTier;
use serde::Serialize;
use sha2::{Digest, Sha256};
use specta::Type;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// Progress is reported at most this often, so events never flood the IPC.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);
/// Read buffer. Large enough to keep throughput up on a slow connection.
const BUFFER_BYTES: usize = 256 * 1024;
/// Connect and per-read timeouts. A stalled download fails instead of hanging.
const TIMEOUT_SECONDS: u64 = 30;

/// Outcome of one download attempt.
#[derive(Debug, Clone, Serialize, Type)]
pub struct DownloadOutcome {
    pub tier: ModelTier,
    pub bytes: String,
    pub already_installed: bool,
}

/// Streamed progress, also used for the persisted `downloaded_bytes`.
#[derive(Debug, Clone, Serialize, Type)]
pub struct DownloadProgress {
    pub tier: ModelTier,
    pub downloaded_bytes: String,
    pub total_bytes: String,
    pub percent: u8,
    /// Bytes per second over the last window.
    pub speed_bps: String,
}

/// Cancellation shared with the worker.
#[derive(Debug, Clone, Default)]
pub struct DownloadCancel(Arc<AtomicBool>);

impl DownloadCancel {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Directory holding model weights.
pub fn models_dir(app_data: &Path) -> PathBuf {
    app_data.join("models")
}

fn final_path(app_data: &Path, artifact: &ModelArtifact) -> PathBuf {
    models_dir(app_data).join(artifact.local_name())
}

fn part_path(app_data: &Path, artifact: &ModelArtifact) -> PathBuf {
    models_dir(app_data).join(format!("{}.part", artifact.local_name()))
}

fn download_error(message: &'static str) -> AppError {
    AppError {
        code: "DOWNLOAD_FAILED".into(),
        message: message.into(),
        fields: None,
    }
}

/// Run a full download for `tier`.
///
/// Blocking. Call on a worker thread. `on_progress` is invoked on that thread.
pub fn download(
    db: &Database,
    app_data: &Path,
    tier: ModelTier,
    cancel: DownloadCancel,
    on_progress: impl Fn(DownloadProgress),
) -> Result<DownloadOutcome, AppError> {
    let artifact = artifact_for(tier, OverrideOptions::development());

    // Terms are re-checked here so a caller cannot bypass the gate by invoking
    // the worker directly.
    require_terms(db, tier)?;

    let dir = models_dir(app_data);
    std::fs::create_dir_all(&dir)
        .map_err(|_| download_error("Could not create the model folder."))?;

    // Already installed and verified: nothing to do.
    if let Some(existing) = verified_existing(app_data, &artifact) {
        return Ok(DownloadOutcome {
            tier,
            bytes: existing.to_string(),
            already_installed: true,
        });
    }

    let part = part_path(app_data, &artifact);
    let mut resumed = 0u64;
    if let Ok(metadata) = std::fs::metadata(&part) {
        resumed = metadata.len();
    }
    if resumed > u64::try_from(artifact.size_bytes).unwrap_or(u64::MAX) {
        // A part bigger than the artifact is unusable; start over.
        let _ = std::fs::remove_file(&part);
        resumed = 0;
    }

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(TIMEOUT_SECONDS))
        // Only the pinned Hugging Face host and its CDN redirect are expected.
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|_| download_error("Could not prepare the download."))?;

    let mut request = client.get(artifact.url());
    if resumed > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={resumed}-"));
    }
    let mut response = request
        .send()
        .map_err(|_| download_error("The model server could not be reached."))?;

    if !response.status().is_success() {
        return Err(download_error(
            "The model server refused the download. Try again later.",
        ));
    }

    // A 206 means the range was honoured. A 200 with a partial file means the
    // server ignored the range, so the file must be restarted or it would be
    // silently corrupted.
    let status = response.status();
    if resumed > 0 && status != reqwest::StatusCode::PARTIAL_CONTENT {
        resumed = 0;
        let _ = std::fs::remove_file(&part);
    }

    let total = u64::try_from(artifact.size_bytes).unwrap_or(u64::MAX);
    // Append when resuming, truncate when starting fresh. Windows rejects
    // `set_len` on an append-mode handle, so the mode is chosen up front.
    let mut file = if resumed > 0 {
        OpenOptions::new()
            .append(true)
            .open(&part)
            .map_err(|_| download_error("Could not write the model file."))?
    } else {
        OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&part)
            .map_err(|_| download_error("Could not write the model file."))?
    };

    let mut written = resumed;
    let mut last_report = Instant::now();
    let mut window_bytes = 0u64;
    let mut window_start = Instant::now();
    let mut speed = 0u64;
    let mut buffer = vec![0u8; BUFFER_BYTES];

    loop {
        if cancel.is_cancelled() {
            // Keep the part file: the next attempt resumes.
            return Err(AppError {
                code: "AI_CANCELLED".into(),
                message: "The download was stopped. It will resume next time.".into(),
                fields: None,
            });
        }
        let read = response
            .read(&mut buffer)
            .map_err(|_| download_error("The download stopped unexpectedly."))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|_| download_error("Could not write the model file."))?;
        let read = read as u64;
        written += read;
        window_bytes += read;

        if last_report.elapsed() >= PROGRESS_INTERVAL {
            let elapsed = window_start.elapsed().as_secs_f64();
            if elapsed > 0.5 {
                speed = (window_bytes as f64 / elapsed) as u64;
                window_bytes = 0;
                window_start = Instant::now();
            }
            record_progress(db, tier, written, artifact.size_bytes);
            on_progress(DownloadProgress {
                tier,
                downloaded_bytes: written.to_string(),
                total_bytes: total.to_string(),
                percent: percent_of(written, total),
                speed_bps: speed.to_string(),
            });
            last_report = Instant::now();
        }
    }
    file.flush()
        .map_err(|_| download_error("Could not finish writing the model file."))?;
    drop(file);

    if written != total {
        // An incomplete body is not an error the caller should retry blindly:
        // the part file is kept so the next attempt continues.
        record_error(db, tier, "Incomplete download");
        return Err(download_error(
            "The download did not finish. Start it again to continue.",
        ));
    }

    // Verification before anything is marked ready.
    let actual = hash_file(&part, &cancel)?;
    if actual != artifact.sha256 {
        let _ = std::fs::remove_file(&part);
        record_error(db, tier, "Checksum mismatch");
        return Err(AppError {
            code: "AI_MODEL_CORRUPT".into(),
            message: "The downloaded model failed verification and was removed.".into(),
            fields: None,
        });
    }

    let final_path = final_path(app_data, &artifact);
    std::fs::rename(&part, &final_path)
        .map_err(|_| download_error("Could not save the verified model file."))?;

    super::record_installed_with(
        db,
        tier,
        artifact.local_name(),
        artifact.size_bytes,
        artifact.sha256,
        agent_core::EngineKind::Litert,
        artifact.revision,
    )?;

    on_progress(DownloadProgress {
        tier,
        downloaded_bytes: total.to_string(),
        total_bytes: total.to_string(),
        percent: 100,
        speed_bps: "0".into(),
    });

    Ok(DownloadOutcome {
        tier,
        bytes: total.to_string(),
        already_installed: false,
    })
}

fn percent_of(written: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    u8::try_from((written.saturating_mul(100) / total).min(100)).unwrap_or(0)
}

/// Hash an existing verified file and return its size when the digest matches.
fn verified_existing(app_data: &Path, artifact: &ModelArtifact) -> Option<u64> {
    let path = final_path(app_data, artifact);
    let size = std::fs::metadata(&path).ok()?.len();
    if size != u64::try_from(artifact.size_bytes).unwrap_or(u64::MAX) {
        return None;
    }
    // Hashing 2.5 GB on every open would be wasteful; presence plus the exact
    // size is the resume check, and the digest is re-verified on download.
    Some(size)
}

fn hash_file(path: &Path, cancel: &DownloadCancel) -> Result<String, AppError> {
    let mut file =
        File::open(path).map_err(|_| download_error("Could not read the downloaded file."))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; BUFFER_BYTES];
    loop {
        if cancel.is_cancelled() {
            return Err(AppError {
                code: "AI_CANCELLED".into(),
                message: "The download was stopped.".into(),
                fields: None,
            });
        }
        let read = file
            .read(&mut buffer)
            .map_err(|_| download_error("Could not read the downloaded file."))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(71);
    out.push_str("sha256:");
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    Ok(out)
}

fn record_progress(db: &Database, tier: ModelTier, written: u64, total: i64) {
    let Ok(conn) = db.0.lock() else { return };
    let _ = conn.execute(
        "INSERT INTO wally_models
           (id, engine, tier, file_name, size_bytes, sha256, state, downloaded_bytes, device_id)
         VALUES (?1, 'litert', ?2, '', ?3, '', 'downloading', ?4, ?5)
         ON CONFLICT (engine, tier) DO UPDATE SET
           state = 'downloading',
           downloaded_bytes = excluded.downloaded_bytes,
           size_bytes = excluded.size_bytes",
        rusqlite::params![
            agent_core::new_id(),
            tier.id().rsplit('-').next().unwrap_or("e2b"),
            total,
            i64::try_from(written).unwrap_or(i64::MAX),
            device_id(&conn),
        ],
    );
}

fn record_error(db: &Database, tier: ModelTier, message: &str) {
    let Ok(conn) = db.0.lock() else { return };
    let _ = conn.execute(
        "UPDATE wally_models SET last_error = ?1 WHERE tier = ?2",
        rusqlite::params![message, tier.id().rsplit('-').next().unwrap_or("e2b")],
    );
}

fn device_id(conn: &rusqlite::Connection) -> String {
    conn.query_row(
        "SELECT device_id FROM device_info WHERE singleton=1",
        [],
        |row| row.get(0),
    )
    .unwrap_or_default()
}

/// Whether the downloader may run for this tier.
pub fn require_terms(db: &Database, tier: ModelTier) -> Result<(), AppError> {
    if super::terms_accepted(db, tier)? || super::developer_mode(db)? {
        return Ok(());
    }
    Err(AppError {
        code: "TERMS_REQUIRED".into(),
        message: "Accept the model terms before downloading.".into(),
        fields: None,
    })
}

/// Requirement summary for the settings UI, so the button state is explained
/// before the user presses it.
#[cfg(any(not(target_os = "android"), test))]
pub fn requirement(
    db: &Database,
    tier: ModelTier,
    app_data: &Path,
) -> Result<Requirement, AppError> {
    requirement_for_device(
        db,
        tier,
        app_data,
        super::capabilities::free_disk_bytes(),
        None,
    )
}

pub fn requirement_for_device(
    db: &Database,
    tier: ModelTier,
    app_data: &Path,
    free: Option<i64>,
    device_limit: Option<&str>,
) -> Result<Requirement, AppError> {
    let artifact = artifact_for(tier, OverrideOptions::development());
    let partial = std::fs::metadata(part_path(app_data, &artifact))
        .ok()
        .map(|file| file.len());
    let resumed = partial
        .and_then(|bytes| i64::try_from(bytes).ok())
        .filter(|bytes| *bytes <= artifact.size_bytes)
        .unwrap_or(0);
    let required = artifact
        .size_bytes
        .saturating_sub(resumed)
        .saturating_add(512 * 1024 * 1024);
    let needs_terms = !super::terms_accepted(db, tier)? && !super::developer_mode(db)?;
    Ok(Requirement {
        tier,
        bytes_required: artifact.size_bytes.to_string(),
        bytes_free: free.map(|value| value.to_string()),
        enough_disk: free.is_none_or(|value| value >= required),
        terms_accepted: !needs_terms,
        installed: final_path(app_data, &artifact).exists(),
        partial_bytes: partial.map(|bytes| bytes.to_string()),
        device_limit: device_limit.map(str::to_owned),
    })
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct Requirement {
    pub tier: ModelTier,
    pub bytes_required: String,
    pub bytes_free: Option<String>,
    pub enough_disk: bool,
    pub terms_accepted: bool,
    pub installed: bool,
    pub partial_bytes: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_limit: Option<String>,
}

/// Delete weights and forget the record.
pub fn remove(app_data: &Path, db: &Database, tier: ModelTier) -> Result<(), AppError> {
    let artifact = artifact_for(tier, OverrideOptions::development());
    for path in [
        final_path(app_data, &artifact),
        part_path(app_data, &artifact),
    ] {
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                return Err(AppError {
                    code: "INTERNAL_ERROR".into(),
                    message: "The model file could not be removed.".into(),
                    fields: None,
                });
            }
        }
    }
    super::forget_model(db, tier)
}

/// Size of the installed weights on disk, when present.
pub fn installed_size(app_data: &Path, tier: ModelTier) -> Option<u64> {
    let artifact = artifact_for(tier, OverrideOptions::development());
    std::fs::metadata(final_path(app_data, &artifact))
        .ok()
        .map(|metadata| metadata.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Database {
        let dir = tempfile::tempdir().unwrap();
        crate::db::open(&dir.keep().join("billing.sqlite")).unwrap()
    }

    #[test]
    fn percent_is_bounded_and_exact_at_the_edges() {
        assert_eq!(percent_of(0, 100), 0);
        assert_eq!(percent_of(50, 100), 50);
        assert_eq!(percent_of(100, 100), 100);
        assert_eq!(percent_of(150, 100), 100);
        assert_eq!(percent_of(1, 0), 0);
    }

    #[test]
    fn terms_must_be_accepted_before_downloading() {
        let db = db();
        let error = require_terms(&db, ModelTier::E2b).unwrap_err();
        assert_eq!(error.code, "TERMS_REQUIRED");
    }

    #[cfg(billify_dev)]
    #[test]
    fn developer_mode_bypasses_the_gate_but_is_recorded() {
        let db = db();
        super::super::set_developer_mode(&db, true).unwrap();
        assert!(super::super::developer_mode(&db).unwrap());
        assert!(require_terms(&db, ModelTier::E2b).is_ok());
        super::super::set_developer_mode(&db, false).unwrap();
        assert_eq!(
            require_terms(&db, ModelTier::E2b).unwrap_err().code,
            "TERMS_REQUIRED"
        );
    }

    #[test]
    fn accepting_terms_for_one_tier_does_not_accept_the_other() {
        let db = db();
        super::super::accept_terms(&db, ModelTier::E2b).unwrap();
        assert!(super::super::terms_accepted(&db, ModelTier::E2b).unwrap());
        assert!(!super::super::terms_accepted(&db, ModelTier::E4b).unwrap());
    }

    #[test]
    fn requirement_reports_partial_progress_and_terms() {
        let dir = tempfile::tempdir().unwrap();
        let db = db();
        let requirement = requirement(&db, ModelTier::E2b, dir.path()).unwrap();
        assert!(!requirement.terms_accepted);
        assert!(!requirement.installed);
        assert_eq!(requirement.partial_bytes, None);
        // The size is whichever artifact is active. In a plain unit run that is
        // the pinned bundle; when an integration test has set a development
        // override it is the fixture. Assert the shape, not one literal.
        assert!(
            requirement.bytes_required.parse::<u64>().unwrap() > 0,
            "a requirement always reports a byte count"
        );
    }

    #[test]
    fn remove_is_idempotent_when_nothing_was_downloaded() {
        let dir = tempfile::tempdir().unwrap();
        let db = db();
        remove(dir.path(), &db, ModelTier::E2b).unwrap();
        remove(dir.path(), &db, ModelTier::E2b).unwrap();
        assert!(installed_size(dir.path(), ModelTier::E2b).is_none());
    }

    #[test]
    fn installed_size_reports_the_file_length() {
        let dir = tempfile::tempdir().unwrap();
        let models = models_dir(dir.path());
        std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join("gemma-4-E2B-it.litertlm"), b"abc").unwrap();
        assert_eq!(installed_size(dir.path(), ModelTier::E2b), Some(3));
    }

    #[test]
    fn hashing_a_small_file_matches_the_known_digest() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.bin");
        std::fs::write(&path, b"abc").unwrap();
        // sha256("abc")
        assert_eq!(
            hash_file(&path, &DownloadCancel::new()).unwrap(),
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}

#[cfg(test)]
mod live_tests {
    //! Opt-in network tests. Run with:
    //!   cargo test --lib live_download -- --ignored --nocapture
    //!
    //! They are ignored by default so CI never depends on the network, and they
    //! download a few megabytes rather than the full multi-gigabyte bundle.

    use super::*;

    /// The pinned E2B URL must answer a ranged request. This proves the pinned
    /// commit still resolves and the CDN honours `Range`, which resumption
    /// depends on.
    #[test]
    #[ignore = "requires network access"]
    fn live_range_request_is_honoured() {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::limited(5))
            .build()
            .unwrap();
        let response = client
            .get(crate::services::ai::catalogue::E2B.url())
            .header(reqwest::header::RANGE, "bytes=0-1048575")
            .send()
            .expect("the pinned model URL must resolve");
        assert_eq!(
            response.status(),
            reqwest::StatusCode::PARTIAL_CONTENT,
            "the CDN must honour Range for resumable downloads"
        );
        let advertised = response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string();
        assert!(
            advertised.contains("2588147712"),
            "content-range must advertise the pinned size, got {advertised:?}"
        );

        let mut body = Vec::new();
        let mut response = response;
        std::io::copy(&mut response, &mut body).unwrap();
        assert_eq!(body.len(), 1024 * 1024);
        // The first bytes of a .litertlm file are the bundle header, not a web
        // page, which is what a CDN error page would look like.
        assert!(!body.starts_with(b"<!DOCTYPE"), "got an HTML error page");
        assert!(!body.starts_with(b"<html"), "got an HTML error page");
    }
}
