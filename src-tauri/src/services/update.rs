// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! OTA update core: manifest parsing, policy matrix, state machine, safe-install
//! guard, device install ID and Android artifact verification (R01 Stage 3).
//!
//! The Tauri updater plugin is wired on desktop only in `commands::update`.
//! Everything in this module is platform-neutral and unit tested without a
//! network or a running webview.

use super::{AppError, edition::Edition};
use base64::Engine as _;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const APP_CHANNEL: &str = env!("BILLIFY_CHANNEL");
pub const STABLE_MANIFEST_URL: &str = env!("BILLIFY_STABLE_MANIFEST_URL");
pub const DEV_MANIFEST_URL: &str = env!("BILLIFY_DEV_MANIFEST_URL");
pub const RELEASE_HOST_PREFIX: &str = env!("BILLIFY_RELEASE_HOST_PREFIX");

/// Base64 public key printed by `tauri signer generate`, read at build time
/// from `tauri.conf.json` (`plugins.updater.pubkey`). The Android verifier uses
/// the same key as the Tauri desktop updater.
pub const UPDATE_PUBLIC_KEY: &str = env!("BILLIFY_UPDATE_PUBLIC_KEY");

pub const EVENT_STATUS: &str = "update:status";
pub const CLOUD_CHECK_INTERVAL_SECS: u64 = 6 * 60 * 60;
pub const CLOUD_STARTUP_DELAY_SECS: u64 = 30;
pub const AUTO_INSTALL_DELAY_SECS: u64 = 30;
pub const MAX_TITLE_CHARS: usize = 120;
pub const MAX_DESCRIPTION_CHARS: usize = 600;
pub const MAX_NOTES_CHARS: usize = 2000;
const MAX_URL_CHARS: usize = 2048;
const MAX_SIGNATURE_CHARS: usize = 4096;
const MAX_SIZE_BYTES: u64 = 20 * 1024 * 1024 * 1024;
const INSTALL_ID_FILE: &str = "install_id";

/// Managed state holding the per-install random UUID v4. Not exposed to the
/// frontend and not sent anywhere in R01.
pub struct InstallId(pub String);

/// RAII guard that marks a Rust-side backup/export operation as in progress so
/// an update install waits until it finishes.
pub struct WorkGuardToken {
    runtime: std::sync::Arc<UpdateRuntime>,
    kind: &'static str,
}

impl WorkGuardToken {
    pub fn acquire(
        runtime: &std::sync::Arc<UpdateRuntime>,
        kind: &'static str,
    ) -> Result<Self, AppError> {
        runtime.set_work_guard(kind, true)?;
        Ok(Self {
            runtime: std::sync::Arc::clone(runtime),
            kind,
        })
    }
}

impl Drop for WorkGuardToken {
    fn drop(&mut self) {
        let _ = self.runtime.set_work_guard(self.kind, false);
    }
}

pub const WORK_GUARD_KINDS: [&str; 5] =
    ["dirty_form", "pos_cart", "backup", "export", "wally_task"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum UpdateFlag {
    Essential,
    Auto,
    Bugfix,
    Feature,
}

impl UpdateFlag {
    /// Unknown or missing flags are treated as `feature` (notify only).
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
            "essential" => Self::Essential,
            "auto" => Self::Auto,
            "bugfix" => Self::Bugfix,
            "feature" => Self::Feature,
            _ => Self::Feature,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Essential => "essential",
            Self::Auto => "auto",
            Self::Bugfix => "bugfix",
            Self::Feature => "feature",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestI18n {
    pub title: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformArtifact {
    pub url: String,
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AndroidArtifact {
    pub version_code: u64,
    pub url: String,
    pub sha256: String,
    pub signature: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedManifest {
    pub version: String,
    pub notes: String,
    pub pub_date: Option<String>,
    pub flag: UpdateFlag,
    pub title: String,
    pub description: String,
    pub min_supported_version: Option<String>,
    pub size_bytes: BTreeMap<String, u64>,
    pub channel: String,
    pub kind: String,
    pub i18n: BTreeMap<String, ManifestI18n>,
    pub windows: Option<PlatformArtifact>,
    pub android: Option<AndroidArtifact>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdatePolicy {
    pub auto_download: bool,
    pub auto_install: bool,
    pub notify_only: bool,
    pub persistent_notice: bool,
    pub blocking_below_min: bool,
}

/// The full policy matrix from R01 Stage 3. Free edition never auto-checks,
/// auto-downloads or auto-installs.
pub fn policy_for(flag: UpdateFlag, edition: Edition) -> UpdatePolicy {
    match edition {
        Edition::Free => UpdatePolicy {
            auto_download: false,
            auto_install: false,
            notify_only: false,
            persistent_notice: false,
            blocking_below_min: false,
        },
        Edition::Cloud => match flag {
            UpdateFlag::Essential => UpdatePolicy {
                auto_download: true,
                auto_install: false,
                notify_only: false,
                persistent_notice: true,
                blocking_below_min: true,
            },
            UpdateFlag::Auto | UpdateFlag::Bugfix => UpdatePolicy {
                auto_download: true,
                auto_install: true,
                notify_only: false,
                persistent_notice: false,
                blocking_below_min: false,
            },
            UpdateFlag::Feature => UpdatePolicy {
                auto_download: false,
                auto_install: false,
                notify_only: true,
                persistent_notice: false,
                blocking_below_min: false,
            },
        },
    }
}

#[derive(Debug, Clone, Serialize, Type, PartialEq, Eq)]
pub struct UpdateInfoDto {
    pub version: String,
    pub flag: UpdateFlag,
    pub title: String,
    pub description: String,
    pub notes: String,
    pub pub_date: Option<String>,
    /// Decimal byte count as a string (IPC-safe; no BigInt-style numbers).
    pub size_bytes: Option<String>,
    pub min_supported_version: Option<String>,
    pub kind: String,
    pub i18n_hi_title: Option<String>,
    pub i18n_hi_description: Option<String>,
}

impl UpdateInfoDto {
    pub fn from_manifest(manifest: &ParsedManifest, platform: &str) -> Self {
        let hi = manifest.i18n.get("hi");
        Self {
            version: manifest.version.clone(),
            flag: manifest.flag,
            title: manifest.title.clone(),
            description: manifest.description.clone(),
            notes: manifest.notes.clone(),
            pub_date: manifest.pub_date.clone(),
            size_bytes: manifest
                .size_bytes
                .get(platform)
                .copied()
                .or_else(|| manifest.android.as_ref().map(|a| a.size_bytes))
                .map(|bytes| bytes.to_string()),
            min_supported_version: manifest.min_supported_version.clone(),
            kind: manifest.kind.clone(),
            i18n_hi_title: hi.map(|value| value.title.clone()),
            i18n_hi_description: hi.map(|value| value.description.clone()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Type, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum UpdatePhase {
    Idle,
    Checking,
    Available,
    Downloading {
        bytes: String,
        total_bytes: Option<String>,
        percent: Option<u8>,
    },
    Verifying,
    Ready,
    Installing,
    Restarting,
    Error {
        message: String,
        retry: bool,
    },
    UpToDate {
        last_checked: String,
    },
}

impl UpdatePhase {
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Checking => "checking",
            Self::Available => "available",
            Self::Downloading { .. } => "downloading",
            Self::Verifying => "verifying",
            Self::Ready => "ready",
            Self::Installing => "installing",
            Self::Restarting => "restarting",
            Self::Error { .. } => "error",
            Self::UpToDate { .. } => "up_to_date",
        }
    }
}

#[derive(Debug, Clone, Serialize, Type)]
pub struct UpdateStatusDto {
    pub state: UpdatePhase,
    pub current_version: String,
    pub last_checked: Option<String>,
    pub update: Option<UpdateInfoDto>,
    pub update_required: bool,
    pub auto_install: bool,
    pub auto_install_at: Option<String>,
    pub channel: String,
    pub edition: Edition,
}

#[derive(Debug, Clone)]
struct RuntimeState {
    phase: UpdatePhase,
    info: Option<UpdateInfoDto>,
    manifest: Option<ParsedManifest>,
    last_checked: Option<String>,
    update_required: bool,
    auto_install: bool,
    auto_install_at: Option<String>,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self {
            phase: UpdatePhase::Idle,
            info: None,
            manifest: None,
            last_checked: None,
            update_required: false,
            auto_install: false,
            auto_install_at: None,
        }
    }
}

/// Update state machine shared by the poll command and status events. It never
/// relies on the frontend to remember progress.
pub struct UpdateRuntime {
    state: Mutex<RuntimeState>,
    work: Mutex<BTreeSet<String>>,
    #[cfg(billify_dev)]
    endpoint_override: Mutex<Option<String>>,
    auto_cancel: AtomicBool,
    install_lock: AtomicBool,
}

impl Default for UpdateRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdateRuntime {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(RuntimeState::default()),
            work: Mutex::new(BTreeSet::new()),
            #[cfg(billify_dev)]
            endpoint_override: Mutex::new(None),
            auto_cancel: AtomicBool::new(false),
            install_lock: AtomicBool::new(false),
        }
    }

    pub fn status(&self, edition: Edition) -> UpdateStatusDto {
        let Ok(state) = self.state.lock() else {
            return UpdateStatusDto {
                state: UpdatePhase::Error {
                    message: "The update state is unavailable. Restart Billify.".into(),
                    retry: true,
                },
                current_version: current_version(),
                last_checked: None,
                update: None,
                update_required: false,
                auto_install: false,
                auto_install_at: None,
                channel: APP_CHANNEL.into(),
                edition,
            };
        };
        UpdateStatusDto {
            state: state.phase.clone(),
            current_version: current_version(),
            last_checked: state.last_checked.clone(),
            update: state.info.clone(),
            update_required: state.update_required,
            auto_install: state.auto_install,
            auto_install_at: state.auto_install_at.clone(),
            channel: APP_CHANNEL.into(),
            edition,
        }
    }

    pub fn current_phase(&self) -> UpdatePhase {
        self.state
            .lock()
            .map(|state| state.phase.clone())
            .unwrap_or(UpdatePhase::Idle)
    }

    pub fn manifest(&self) -> Option<ParsedManifest> {
        self.state
            .lock()
            .ok()
            .and_then(|state| state.manifest.clone())
    }

    pub fn update_info(&self) -> Option<UpdateInfoDto> {
        self.state.lock().ok().and_then(|state| state.info.clone())
    }

    pub fn set_checking(&self) {
        self.auto_cancel.store(false, Ordering::SeqCst);
        if let Ok(mut state) = self.state.lock() {
            state.phase = UpdatePhase::Checking;
            state.info = None;
            state.manifest = None;
            state.update_required = false;
            state.auto_install = false;
            state.auto_install_at = None;
        }
    }

    pub fn set_up_to_date(&self, checked_at: &str) {
        if let Ok(mut state) = self.state.lock() {
            state.phase = UpdatePhase::UpToDate {
                last_checked: checked_at.to_owned(),
            };
            state.last_checked = Some(checked_at.to_owned());
            state.info = None;
            state.manifest = None;
            state.update_required = false;
            state.auto_install = false;
            state.auto_install_at = None;
        }
    }

    pub fn set_error(&self, message: &str, retry: bool) {
        if let Ok(mut state) = self.state.lock() {
            state.phase = UpdatePhase::Error {
                message: clean_text(message, 300),
                retry,
            };
            state.auto_install = false;
            state.auto_install_at = None;
        }
    }

    pub fn set_available(
        &self,
        manifest: ParsedManifest,
        policy: UpdatePolicy,
        checked_at: &str,
        platform: &str,
    ) {
        let info = UpdateInfoDto::from_manifest(&manifest, platform);
        let update_required = policy.blocking_below_min
            && below_min_supported(
                &current_version(),
                manifest.min_supported_version.as_deref(),
            );
        if let Ok(mut state) = self.state.lock() {
            state.phase = UpdatePhase::Available;
            state.info = Some(info);
            state.manifest = Some(manifest);
            state.last_checked = Some(checked_at.to_owned());
            state.update_required = update_required;
            state.auto_install = false;
            state.auto_install_at = None;
        }
    }

    pub fn set_downloading(&self, bytes: u64, total_bytes: Option<u64>, percent: Option<u8>) {
        if let Ok(mut state) = self.state.lock() {
            state.phase = UpdatePhase::Downloading {
                bytes: bytes.to_string(),
                total_bytes: total_bytes.map(|value| value.to_string()),
                percent: percent.map(|value| value.min(100)),
            };
        }
    }

    pub fn set_verifying(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.phase = UpdatePhase::Verifying;
        }
    }

    pub fn set_ready(&self, auto_install: bool, auto_install_at: Option<String>) {
        if let Ok(mut state) = self.state.lock() {
            state.phase = UpdatePhase::Ready;
            state.auto_install = auto_install;
            state.auto_install_at = auto_install_at;
        }
    }

    pub fn set_installing(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.phase = UpdatePhase::Installing;
            state.auto_install = false;
            state.auto_install_at = None;
        }
    }

    pub fn set_restarting(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.phase = UpdatePhase::Restarting;
        }
    }

    pub fn cancel_auto_install(&self) {
        self.auto_cancel.store(true, Ordering::SeqCst);
        if let Ok(mut state) = self.state.lock() {
            state.auto_install = false;
            state.auto_install_at = None;
            if matches!(state.phase, UpdatePhase::Ready) {
                state.phase = UpdatePhase::Ready;
            }
        }
    }

    pub fn auto_install_cancelled(&self) -> bool {
        self.auto_cancel.load(Ordering::SeqCst)
    }

    /// Single-flight guard shared by the manual Install command and the
    /// background auto-install worker.
    pub fn try_acquire_install(&self) -> bool {
        !self.install_lock.swap(true, Ordering::SeqCst)
    }

    pub fn release_install(&self) {
        self.install_lock.store(false, Ordering::SeqCst);
    }

    pub fn set_work_guard(&self, kind: &str, active: bool) -> Result<(), AppError> {
        if !WORK_GUARD_KINDS.contains(&kind) {
            return Err(AppError {
                code: "VALIDATION_ERROR".into(),
                message: "Unknown work guard kind.".into(),
                fields: None,
            });
        }
        let mut work = self
            .work
            .lock()
            .map_err(|_| AppError::internal("update_work_guard"))?;
        if active {
            work.insert(kind.to_owned());
        } else {
            work.remove(kind);
        }
        Ok(())
    }

    pub fn clear_work_guards(&self) {
        if let Ok(mut work) = self.work.lock() {
            work.clear();
        }
    }

    /// Returns the first reason install must wait, including a running Wally
    /// task reported by the Rust run registry.
    pub fn unsafe_work_reason(&self, wally_active: usize) -> Option<String> {
        if wally_active > 0 {
            return Some("wally_task".into());
        }
        self.work
            .lock()
            .ok()
            .and_then(|work| work.iter().next().cloned())
    }

    pub fn ensure_safe_to_install(&self, wally_active: usize) -> Result<(), AppError> {
        match self.unsafe_work_reason(wally_active) {
            None => Ok(()),
            Some(reason) => Err(AppError {
                code: "UNSAVED_WORK".into(),
                message: "Save or finish your open work before installing the update.".into(),
                fields: Some(BTreeMap::from([("reason".to_owned(), reason)])),
            }),
        }
    }

    #[cfg(billify_dev)]
    pub fn set_endpoint_override(&self, url: Option<String>) -> Result<(), AppError> {
        let cleaned = match url {
            Some(value) if !value.trim().is_empty() => Some(validate_override_url(&value)?),
            _ => None,
        };
        let mut guard = self
            .endpoint_override
            .lock()
            .map_err(|_| AppError::internal("update_endpoint_override"))?;
        *guard = cleaned;
        Ok(())
    }

    pub fn endpoint_override(&self) -> Option<String> {
        #[cfg(billify_dev)]
        {
            return self
                .endpoint_override
                .lock()
                .ok()
                .and_then(|guard| guard.clone());
        }
        #[cfg(not(billify_dev))]
        {
            None
        }
    }
}

pub fn current_version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

pub fn current_platform() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "windows-x86_64"
    }
    #[cfg(all(target_os = "android", target_arch = "aarch64"))]
    {
        "android-aarch64"
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "android", target_arch = "aarch64")
    )))]
    {
        "unsupported"
    }
}

pub fn is_android() -> bool {
    cfg!(target_os = "android")
}

fn invalid(message: &str) -> AppError {
    AppError {
        code: "MANIFEST_INVALID".into(),
        message: message.to_owned(),
        fields: None,
    }
}

pub fn clean_text(value: &str, max_chars: usize) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect::<String>()
        .trim()
        .chars()
        .take(max_chars)
        .collect()
}

fn validate_url(raw: &str, allow_insecure: bool) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_URL_CHARS
        || trimmed
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '<' | '>' | '"'))
    {
        return Err(invalid("The update URL is not valid."));
    }
    let parsed = url::Url::parse(trimmed).map_err(|_| invalid("The update URL is not valid."))?;
    let scheme_ok = parsed.scheme() == "https" || (allow_insecure && parsed.scheme() == "http");
    if !scheme_ok || parsed.host_str().is_none() || !parsed.username().is_empty() {
        return Err(invalid("The update URL is not valid."));
    }
    Ok(trimmed.to_owned())
}

/// Validate a dev-only endpoint override. Unlike release URLs it may be HTTP
/// so a local static server can serve test manifests.
pub fn validate_override_url(raw: &str) -> Result<String, AppError> {
    validate_url(raw, true)
}

/// Release host allowlist check used by `open_external_url` for the Android
/// fallback installer. Only the configured release repository prefix is
/// accepted, with a plain path segment list.
pub fn is_allowed_release_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix(RELEASE_HOST_PREFIX) else {
        return false;
    };
    if rest.is_empty() || rest.len() > 512 {
        return false;
    }
    if rest
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '?' | '#' | '%'))
    {
        return false;
    }
    let mut segments = 0;
    for segment in rest.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return false;
        }
        if !segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return false;
        }
        segments += 1;
    }
    segments >= 2
}

fn parse_semver(raw: &str) -> Option<Version> {
    Version::parse(raw.trim().trim_start_matches('v')).ok()
}

/// True only when `available` is strictly newer than `installed`; equal or
/// older versions are ignored (no downgrades).
pub fn is_newer_version(available: &str, installed: &str) -> Result<bool, AppError> {
    let available =
        parse_semver(available).ok_or_else(|| invalid("The update version is invalid."))?;
    let installed =
        parse_semver(installed).ok_or_else(|| invalid("The installed version is invalid."))?;
    Ok(available > installed)
}

pub fn below_min_supported(installed: &str, min_supported: Option<&str>) -> bool {
    let Some(min) = min_supported else {
        return false;
    };
    match (parse_semver(installed), parse_semver(min)) {
        (Some(installed), Some(min)) => installed < min,
        _ => false,
    }
}

fn parse_sha256(raw: &str) -> Result<String, AppError> {
    let value = raw.trim().to_ascii_lowercase();
    if value.len() != 64 || !value.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid("The update checksum is not valid."));
    }
    Ok(value)
}

fn parse_signature(raw: &str) -> Result<String, AppError> {
    let value = raw.trim();
    if value.is_empty() || value.len() > MAX_SIGNATURE_CHARS {
        return Err(invalid("The update signature is not valid."));
    }
    Ok(value.to_owned())
}

/// Parse and validate the static Tauri manifest plus our `billify` block.
/// Unknown `flag` values become `feature`; wrong `channel` or any `kind`
/// other than `full` are rejected.
pub fn parse_manifest(
    raw: &serde_json::Value,
    app_channel: &str,
    allow_insecure: bool,
) -> Result<ParsedManifest, AppError> {
    let root = raw
        .as_object()
        .ok_or_else(|| invalid("The update manifest is not an object."))?;
    let version_raw = root
        .get("version")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| invalid("The update manifest has no version."))?;
    let version = parse_semver(version_raw)
        .ok_or_else(|| invalid("The update version is invalid."))?
        .to_string();
    let billify = root
        .get("billify")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| invalid("The update manifest has no Billify block."))?;

    let channel = billify
        .get("channel")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if channel.is_empty() {
        return Err(invalid("The update manifest has no channel."));
    }
    if channel != app_channel {
        return Err(AppError {
            code: "MANIFEST_CHANNEL_MISMATCH".into(),
            message: "This update belongs to a different build channel.".into(),
            fields: None,
        });
    }
    let kind = billify
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if kind != "full" {
        return Err(AppError {
            code: "UNSUPPORTED_UPDATE_KIND".into(),
            message: "This update package kind is not supported.".into(),
            fields: None,
        });
    }

    let flag = UpdateFlag::parse(billify.get("flag").and_then(serde_json::Value::as_str));
    let title = clean_text(
        billify
            .get("title")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(""),
        MAX_TITLE_CHARS,
    );
    let title = if title.is_empty() {
        "Update available".to_owned()
    } else {
        title
    };
    let notes = clean_text(
        root.get("notes")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(""),
        MAX_NOTES_CHARS,
    );
    let description_raw = billify
        .get("description")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let description = clean_text(description_raw, MAX_DESCRIPTION_CHARS);
    let description = if description.is_empty() {
        clean_text(&notes, MAX_DESCRIPTION_CHARS)
    } else {
        description
    };
    let pub_date = root
        .get("pub_date")
        .and_then(serde_json::Value::as_str)
        .map(|value| clean_text(value, 64))
        .filter(|value| !value.is_empty());

    let min_supported_version = match billify
        .get("min_supported_version")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) => Some(
            parse_semver(raw)
                .ok_or_else(|| invalid("The minimum supported version is invalid."))?
                .to_string(),
        ),
        None => None,
    };

    let mut size_bytes = BTreeMap::new();
    if let Some(sizes) = billify.get("size_bytes") {
        let sizes = sizes
            .as_object()
            .ok_or_else(|| invalid("The update sizes are not valid."))?;
        if sizes.len() > 32 {
            return Err(invalid("The update manifest has too many size entries."));
        }
        for (platform, value) in sizes {
            if platform.is_empty() || platform.len() > 64 {
                return Err(invalid("The update platform name is invalid."));
            }
            let bytes = value
                .as_u64()
                .filter(|bytes| *bytes > 0 && *bytes <= MAX_SIZE_BYTES)
                .ok_or_else(|| invalid("The update size is not valid."))?;
            size_bytes.insert(platform.clone(), bytes);
        }
    }

    let mut i18n = BTreeMap::new();
    if let Some(localized) = billify.get("i18n") {
        let localized = localized
            .as_object()
            .ok_or_else(|| invalid("The update translations are not valid."))?;
        if localized.len() > 8 {
            return Err(invalid("The update manifest has too many translations."));
        }
        for (language, value) in localized {
            if language.is_empty() || language.len() > 16 {
                return Err(invalid("The update language code is invalid."));
            }
            let entry = value
                .as_object()
                .ok_or_else(|| invalid("The update translation is not valid."))?;
            let title = clean_text(
                entry
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(""),
                MAX_TITLE_CHARS,
            );
            let description = clean_text(
                entry
                    .get("description")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(""),
                MAX_DESCRIPTION_CHARS,
            );
            i18n.insert(language.clone(), ManifestI18n { title, description });
        }
    }

    let mut windows = None;
    if let Some(platforms) = root.get("platforms") {
        let platforms = platforms
            .as_object()
            .ok_or_else(|| invalid("The update platforms are not valid."))?;
        if platforms.len() > 32 {
            return Err(invalid("The update manifest has too many platforms."));
        }
        if let Some(entry) = platforms.get("windows-x86_64") {
            let entry = entry
                .as_object()
                .ok_or_else(|| invalid("The Windows update entry is not valid."))?;
            let url = validate_url(
                entry
                    .get("url")
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| invalid("The Windows update URL is missing."))?,
                allow_insecure,
            )?;
            let signature = parse_signature(
                entry
                    .get("signature")
                    .and_then(serde_json::Value::as_str)
                    .ok_or_else(|| invalid("The Windows update signature is missing."))?,
            )?;
            windows = Some(PlatformArtifact { url, signature });
        }
    }

    let mut android = None;
    if let Some(entry) = billify.get("android") {
        let entry = entry
            .as_object()
            .ok_or_else(|| invalid("The Android update entry is not valid."))?;
        let version_code = entry
            .get("version_code")
            .and_then(serde_json::Value::as_u64)
            .filter(|code| *code > 0 && *code <= 2_100_000_000)
            .ok_or_else(|| invalid("The Android version code is not valid."))?;
        let url = validate_url(
            entry
                .get("url")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| invalid("The Android update URL is missing."))?,
            allow_insecure,
        )?;
        let sha256 = parse_sha256(
            entry
                .get("sha256")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| invalid("The Android update checksum is missing."))?,
        )?;
        let signature = parse_signature(
            entry
                .get("signature")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| invalid("The Android update signature is missing."))?,
        )?;
        let size_bytes = entry
            .get("size_bytes")
            .and_then(serde_json::Value::as_u64)
            .filter(|bytes| *bytes > 0 && *bytes <= MAX_SIZE_BYTES)
            .ok_or_else(|| invalid("The Android update size is not valid."))?;
        android = Some(AndroidArtifact {
            version_code,
            url,
            sha256,
            signature,
            size_bytes,
        });
    }

    Ok(ParsedManifest {
        version,
        notes,
        pub_date,
        flag,
        title,
        description,
        min_supported_version,
        size_bytes,
        channel: channel.to_owned(),
        kind: kind.to_owned(),
        i18n,
        windows,
        android,
    })
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> Result<(), AppError> {
    let expected = parse_sha256(expected_hex).map_err(|_| verification_failed())?;
    if sha256_hex(bytes) != expected {
        return Err(verification_failed());
    }
    Ok(())
}

fn verification_failed() -> AppError {
    AppError {
        code: "UPDATE_VERIFICATION_FAILED".into(),
        message: "The update package failed verification and was not installed.".into(),
        fields: None,
    }
}

/// Verify a minisign signature produced by `tauri signer sign` against the
/// same public key configured for the Tauri updater. No home-made crypto.
pub fn verify_minisign(
    bytes: &[u8],
    signature_base64: &str,
    public_key_base64: &str,
) -> Result<(), AppError> {
    verify_minisign_signature(bytes, signature_base64, public_key_base64).map(|_| ())
}

fn verify_minisign_signature(
    bytes: &[u8],
    signature_base64: &str,
    public_key_base64: &str,
) -> Result<minisign_verify::Signature, AppError> {
    if public_key_base64.trim().is_empty() || public_key_base64.starts_with("REPLACE_") {
        return Err(verification_failed());
    }
    let decode_text = |value: &str| -> Result<String, AppError> {
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(value.trim())
            .map_err(|_| verification_failed())?;
        String::from_utf8(decoded).map_err(|_| verification_failed())
    };
    let public_key_text = decode_text(public_key_base64)?;
    let public_key =
        minisign_verify::PublicKey::decode(&public_key_text).map_err(|_| verification_failed())?;
    let signature_text = decode_text(signature_base64)?;
    let signature =
        minisign_verify::Signature::decode(&signature_text).map_err(|_| verification_failed())?;
    public_key
        .verify(bytes, &signature, true)
        .map_err(|_| verification_failed())?;
    Ok(signature)
}

/// Full Android pre-install verification: SHA-256 first, then the minisign
/// signature bound to the announced version. A tampered package never reaches
/// the installer.
pub fn verify_android_artifact(
    bytes: &[u8],
    expected_sha256: &str,
    signature_base64: &str,
    public_key_base64: &str,
    expected_version: &str,
) -> Result<(), AppError> {
    verify_sha256(bytes, expected_sha256)?;
    let signature = verify_minisign_signature(bytes, signature_base64, public_key_base64)?;
    let signed_version = signature
        .trusted_comment()
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
        .ok_or_else(verification_failed)?;
    let signed = parse_semver(signed_version).ok_or_else(verification_failed)?;
    let expected = parse_semver(expected_version).ok_or_else(verification_failed)?;
    if signed != expected {
        return Err(verification_failed());
    }
    Ok(())
}

/// Background update source. Free uses the public manifest; Cloud can later
/// supply a private endpoint and token headers through the same interface.
pub trait UpdateSource: Send + Sync {
    fn manifest_url(&self, edition: Edition) -> String;
    fn headers(&self, _edition: Edition) -> Vec<(String, String)> {
        Vec::new()
    }
}

pub struct PublicUpdateSource {
    channel: String,
    override_url: Option<String>,
}

impl PublicUpdateSource {
    pub fn new(channel: impl Into<String>, override_url: Option<String>) -> Self {
        Self {
            channel: channel.into(),
            override_url,
        }
    }

    pub fn for_app(override_url: Option<String>) -> Self {
        Self::new(APP_CHANNEL, override_url)
    }
}

impl UpdateSource for PublicUpdateSource {
    fn manifest_url(&self, _edition: Edition) -> String {
        if let Some(url) = &self.override_url {
            return url.clone();
        }
        if self.channel == "dev" {
            DEV_MANIFEST_URL.to_owned()
        } else {
            STABLE_MANIFEST_URL.to_owned()
        }
    }
}

pub fn resolve_manifest_url(channel: &str, override_url: Option<&str>) -> Result<String, AppError> {
    if let Some(url) = override_url {
        return validate_override_url(url);
    }
    Ok(if channel == "dev" {
        DEV_MANIFEST_URL.to_owned()
    } else {
        STABLE_MANIFEST_URL.to_owned()
    })
}

/// Fetches a manifest JSON document. Tests inject a mock to prove Free edition
/// never reaches the network in the background.
pub trait ManifestFetcher {
    fn fetch(&self, url: &str) -> Result<serde_json::Value, String>;
}

/// Runs a background (Cloud) check. Under Free edition it returns `Ok(None)`
/// without calling the fetcher.
pub fn run_background_check(
    edition: Edition,
    fetcher: &dyn ManifestFetcher,
    url: &str,
) -> Result<Option<serde_json::Value>, AppError> {
    if edition == Edition::Free {
        return Ok(None);
    }
    fetcher.fetch(url).map(Some).map_err(|_| AppError {
        code: "UPDATE_NETWORK_ERROR".into(),
        message: "Could not check for updates. Check your connection and try again.".into(),
        fields: None,
    })
}

/// Cloud check delay: 6 hours, ±10% jitter from `seed`, with exponential
/// backoff on consecutive failures capped at 24 hours.
pub fn cloud_check_delay(failures: u32, seed: u64) -> Duration {
    let base = CLOUD_CHECK_INTERVAL_SECS;
    let jitter_percent = (seed % 21) as i64 - 10;
    let jittered = (base as i64 * (100 + jitter_percent) / 100).max(1) as u64;
    let multiplier = 1u64 << failures.min(3);
    Duration::from_secs(jittered.saturating_mul(multiplier).min(24 * 60 * 60))
}

/// Stable random install ID (UUID v4) stored in app data on first run. It is
/// never derived from hardware and, in R01, never sent anywhere.
pub fn load_or_create_install_id(dir: &Path) -> Result<String, AppError> {
    std::fs::create_dir_all(dir).map_err(|_| AppError::internal("install_id_dir"))?;
    let path = dir.join(INSTALL_ID_FILE);
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if let Ok(id) = uuid::Uuid::parse_str(trimmed)
            && id.get_version_num() == 4
        {
            return Ok(id.to_string());
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    std::fs::write(&path, &id).map_err(|_| AppError::internal("install_id_write"))?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn manifest_json() -> serde_json::Value {
        serde_json::json!({
            "version": "1.2.4",
            "notes": "Bug fixes",
            "pub_date": "2026-12-18T10:00:00Z",
            "platforms": {
                "windows-x86_64": {
                    "url": "https://github.com/OWNER/billify-releases/releases/download/v1.2.4/Billify_1.2.4_x64-setup.exe",
                    "signature": "dGVzdC1zaWduYXR1cmU="
                }
            },
            "billify": {
                "channel": "production",
                "kind": "full",
                "flag": "auto",
                "title": "Faster billing",
                "description": "Speed improvements and fixes.",
                "min_supported_version": "1.0.0",
                "size_bytes": { "windows-x86_64": 31457280 },
                "android": {
                    "version_code": 10204,
                    "url": "https://github.com/OWNER/billify-releases/releases/download/v1.2.4/billify-1.2.4-android.apk",
                    "sha256": "a".repeat(64),
                    "signature": "dGVzdC1zaWduYXR1cmU=",
                    "size_bytes": 41943040
                },
                "i18n": { "hi": { "title": "तेज़ बिलिंग", "description": "सुधार" } }
            }
        })
    }

    #[test]
    fn parses_valid_manifest_and_caps_untrusted_text() {
        let parsed = parse_manifest(&manifest_json(), "production", false).unwrap();
        assert_eq!(parsed.version, "1.2.4");
        assert_eq!(parsed.flag, UpdateFlag::Auto);
        assert_eq!(parsed.kind, "full");
        assert_eq!(parsed.title, "Faster billing");
        assert_eq!(parsed.size_bytes["windows-x86_64"], 31457280);
        assert_eq!(parsed.android.as_ref().unwrap().version_code, 10204);
        assert_eq!(parsed.i18n["hi"].title, "तेज़ बिलिंग");
        assert_eq!(
            UpdateInfoDto::from_manifest(&parsed, "windows-x86_64")
                .size_bytes
                .as_deref(),
            Some("31457280")
        );

        let mut raw = manifest_json();
        raw["billify"]["title"] = serde_json::json!("x".repeat(400));
        raw["billify"]["description"] = serde_json::json!("y".repeat(1000));
        raw["notes"] = serde_json::json!("z".repeat(5000));
        let parsed = parse_manifest(&raw, "production", false).unwrap();
        assert_eq!(parsed.title.chars().count(), MAX_TITLE_CHARS);
        assert_eq!(parsed.description.chars().count(), MAX_DESCRIPTION_CHARS);
        assert_eq!(parsed.notes.chars().count(), MAX_NOTES_CHARS);
    }

    #[test]
    fn rejects_wrong_channel_unknown_kind_and_bad_urls() {
        let raw = manifest_json();
        let err = parse_manifest(&raw, "dev", false).unwrap_err();
        assert_eq!(err.code, "MANIFEST_CHANNEL_MISMATCH");

        let mut patch = manifest_json();
        patch["billify"]["kind"] = serde_json::json!("patch");
        let err = parse_manifest(&patch, "production", false).unwrap_err();
        assert_eq!(err.code, "UNSUPPORTED_UPDATE_KIND");

        let mut insecure = manifest_json();
        insecure["platforms"]["windows-x86_64"]["url"] =
            serde_json::json!("http://example.com/update.exe");
        assert!(parse_manifest(&insecure, "production", false).is_err());
        assert!(parse_manifest(&insecure, "production", true).is_ok());

        let mut bad_hash = manifest_json();
        bad_hash["billify"]["android"]["sha256"] = serde_json::json!("not-a-hash");
        assert!(parse_manifest(&bad_hash, "production", false).is_err());
    }

    #[test]
    fn unknown_flag_is_treated_as_feature() {
        for flag in ["mystery", "", "FEATURE", "experimental"] {
            assert_eq!(UpdateFlag::parse(Some(flag)), UpdateFlag::Feature);
        }
        let mut raw = manifest_json();
        raw["billify"]["flag"] = serde_json::json!("experimental");
        let parsed = parse_manifest(&raw, "production", false).unwrap();
        assert_eq!(parsed.flag, UpdateFlag::Feature);
    }

    #[test]
    fn version_comparison_blocks_downgrades() {
        assert!(is_newer_version("1.2.4", "1.2.3").unwrap());
        assert!(!is_newer_version("1.2.3", "1.2.3").unwrap());
        assert!(!is_newer_version("1.2.2", "1.2.3").unwrap());
        assert!(is_newer_version("v2.0.0", "1.9.9").unwrap());
        assert!(is_newer_version("1.2.3", "not-a-version").is_err());
        assert!(below_min_supported("1.0.0", Some("1.1.0")));
        assert!(!below_min_supported("1.2.0", Some("1.1.0")));
        assert!(!below_min_supported("1.0.0", None));
    }

    #[test]
    fn policy_matrix_covers_every_flag_and_edition() {
        for flag in [
            UpdateFlag::Essential,
            UpdateFlag::Auto,
            UpdateFlag::Bugfix,
            UpdateFlag::Feature,
        ] {
            let free = policy_for(flag, Edition::Free);
            assert!(!free.auto_download);
            assert!(!free.auto_install);
            assert!(!free.blocking_below_min);
            assert!(!free.persistent_notice);
        }
        let essential = policy_for(UpdateFlag::Essential, Edition::Cloud);
        assert!(essential.auto_download && !essential.auto_install && essential.persistent_notice);
        assert!(essential.blocking_below_min);
        for flag in [UpdateFlag::Auto, UpdateFlag::Bugfix] {
            let cloud = policy_for(flag, Edition::Cloud);
            assert!(cloud.auto_download && cloud.auto_install);
        }
        let feature = policy_for(UpdateFlag::Feature, Edition::Cloud);
        assert!(feature.notify_only && !feature.auto_download && !feature.auto_install);
    }

    #[test]
    fn state_machine_tracks_progress_ready_and_auto_install() {
        let runtime = UpdateRuntime::new();
        assert_eq!(runtime.current_phase().name(), "idle");
        runtime.set_checking();
        assert_eq!(runtime.current_phase().name(), "checking");
        let manifest = parse_manifest(&manifest_json(), "production", false).unwrap();
        runtime.set_available(
            manifest,
            policy_for(UpdateFlag::Auto, Edition::Cloud),
            "2026-12-18T10:00:00Z",
            "windows-x86_64",
        );
        let status = runtime.status(Edition::Cloud);
        assert_eq!(status.state.name(), "available");
        assert_eq!(status.update.unwrap().version, "1.2.4");
        runtime.set_downloading(100, Some(400), Some(25));
        assert!(matches!(
            runtime.current_phase(),
            UpdatePhase::Downloading {
                percent: Some(25),
                ..
            }
        ));
        runtime.set_verifying();
        assert_eq!(runtime.current_phase().name(), "verifying");
        runtime.set_ready(true, Some("2026-12-18T10:01:00Z".into()));
        assert!(runtime.status(Edition::Cloud).auto_install);
        runtime.cancel_auto_install();
        let status = runtime.status(Edition::Cloud);
        assert!(!status.auto_install);
        assert!(status.auto_install_at.is_none());
        assert_eq!(status.state.name(), "ready");
        runtime.set_installing();
        runtime.set_restarting();
        assert_eq!(runtime.current_phase().name(), "restarting");
        runtime.set_error("Network error", true);
        assert!(matches!(
            runtime.current_phase(),
            UpdatePhase::Error { retry: true, .. }
        ));
    }

    #[test]
    fn safe_install_guard_blocks_dirty_work_and_wally_runs() {
        let runtime = UpdateRuntime::new();
        runtime.ensure_safe_to_install(0).unwrap();
        runtime.set_work_guard("dirty_form", true).unwrap();
        let err = runtime.ensure_safe_to_install(0).unwrap_err();
        assert_eq!(err.code, "UNSAVED_WORK");
        runtime.set_work_guard("dirty_form", false).unwrap();
        runtime.ensure_safe_to_install(0).unwrap();
        runtime.set_work_guard("pos_cart", true).unwrap();
        assert_eq!(runtime.unsafe_work_reason(0).as_deref(), Some("pos_cart"));
        runtime.clear_work_guards();
        assert_eq!(runtime.unsafe_work_reason(2).as_deref(), Some("wally_task"));
        assert!(runtime.set_work_guard("unknown", true).is_err());
    }

    #[test]
    fn free_edition_background_check_never_calls_transport() {
        struct CountingFetcher {
            calls: AtomicUsize,
        }
        impl ManifestFetcher for CountingFetcher {
            fn fetch(&self, _url: &str) -> Result<serde_json::Value, String> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                Ok(serde_json::json!({"ok": true}))
            }
        }
        let fetcher = CountingFetcher {
            calls: AtomicUsize::new(0),
        };
        let result =
            run_background_check(Edition::Free, &fetcher, "https://example.test/latest.json")
                .unwrap();
        assert!(result.is_none());
        assert_eq!(fetcher.calls.load(Ordering::SeqCst), 0);

        let result =
            run_background_check(Edition::Cloud, &fetcher, "https://example.test/latest.json")
                .unwrap();
        assert!(result.is_some());
        assert_eq!(fetcher.calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn cloud_schedule_has_jitter_and_backoff_capped_at_a_day() {
        let low = cloud_check_delay(0, 0).as_secs();
        let high = cloud_check_delay(0, 20).as_secs();
        assert!(low < CLOUD_CHECK_INTERVAL_SECS && high > CLOUD_CHECK_INTERVAL_SECS);
        assert!(low >= CLOUD_CHECK_INTERVAL_SECS * 85 / 100);
        assert!(high <= CLOUD_CHECK_INTERVAL_SECS * 115 / 100);
        assert!(cloud_check_delay(1, 10) > cloud_check_delay(0, 10));
        assert!(cloud_check_delay(2, 10) > cloud_check_delay(1, 10));
        assert_eq!(cloud_check_delay(10, 20).as_secs(), 24 * 60 * 60);
    }

    #[test]
    fn install_id_is_uuid_v4_and_stable_across_restarts() {
        let temp = tempfile::tempdir().unwrap();
        let first = load_or_create_install_id(temp.path()).unwrap();
        let parsed = uuid::Uuid::parse_str(&first).unwrap();
        assert_eq!(parsed.get_version_num(), 4);
        let second = load_or_create_install_id(temp.path()).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn tampered_or_bad_hash_package_never_verifies() {
        let bytes = b"verified package bytes";
        let good = sha256_hex(bytes);
        verify_sha256(bytes, &good).unwrap();
        let err = verify_sha256(b"tampered", &good).unwrap_err();
        assert_eq!(err.code, "UPDATE_VERIFICATION_FAILED");
        let err = verify_android_artifact(bytes, &good, "not-base64", UPDATE_PUBLIC_KEY, "1.2.4")
            .unwrap_err();
        assert_eq!(err.code, "UPDATE_VERIFICATION_FAILED");
        let err = verify_minisign(bytes, "dGVzdA==", "dGVzdA==").unwrap_err();
        assert_eq!(err.code, "UPDATE_VERIFICATION_FAILED");
    }

    #[test]
    fn update_sources_and_override_validation() {
        let stable = PublicUpdateSource::new("production", None);
        assert_eq!(stable.manifest_url(Edition::Free), STABLE_MANIFEST_URL);
        assert!(stable.headers(Edition::Free).is_empty());
        let dev = PublicUpdateSource::new("dev", None);
        assert_eq!(dev.manifest_url(Edition::Cloud), DEV_MANIFEST_URL);
        let local =
            PublicUpdateSource::new("dev", Some("http://127.0.0.1:8080/latest.json".into()));
        assert_eq!(
            local.manifest_url(Edition::Free),
            "http://127.0.0.1:8080/latest.json"
        );
        assert!(resolve_manifest_url("dev", Some("http://localhost:8080/latest.json")).is_ok());
        assert!(resolve_manifest_url("dev", Some("file:///tmp/latest.json")).is_err());
        assert!(validate_override_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn real_minisign_vector_verifies_and_rejects_tampering_or_version_mismatch() {
        // Generated once for this test with `tauri signer generate` and
        // `tauri signer sign --app-version 1.2.4`; this is a throwaway test key.
        const PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEVFOEZCNDVFMDkxQUE3RjUKUldUMXB4b0pYclNQN2k5RzdRVkhDeDVuaTNFNEExNjdtTzZFSGZscklCT3ZMYnZ3eXBOc2VhVHIK";
        const SIGNATURE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVUMXB4b0pYclNQN3BsazZyZkdPU3JkQTcyaWI5K09rTkR5UVdnSzFXQTZuMzZtZDBnUmhrT05IVXRTK0VmNEJRRzlaWkZ3eFZLUUZzUkcwdWFOMkNjMzNDamUwVjQxS2dFPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3NTk3NjY4CWZpbGU6YXBwLmFwawl2ZXJzaW9uOjEuMi40CnJVSG5IZUlzSW94VmJNWlZXeE5TaUJLYjNYV1k4YWd1QTQra2FNaVV4RXFJNGppU0plZENQSUEyZU5BNWhlbkhXZ1Y3cDExMGFEQWxsMk9LUnorRkJ3PT0K";
        let bytes = b"billify-test-apk-bytes";
        let sha = sha256_hex(bytes);
        verify_android_artifact(bytes, &sha, SIGNATURE, PUBLIC_KEY, "1.2.4").unwrap();
        assert!(
            verify_android_artifact(b"tampered", &sha, SIGNATURE, PUBLIC_KEY, "1.2.4").is_err()
        );
        assert!(verify_android_artifact(bytes, &sha, SIGNATURE, PUBLIC_KEY, "1.2.5").is_err());
        assert!(verify_minisign(bytes, SIGNATURE, UPDATE_PUBLIC_KEY).is_err());
    }

    #[test]
    fn release_host_allowlist_is_exact_prefix() {
        assert!(is_allowed_release_url(
            "https://github.com/OWNER/billify-releases/releases/download/v1.2.4/billify-1.2.4-android.apk"
        ));
        for bad in [
            "https://github.com/OTHER/billify-releases/releases/download/v1/app.apk",
            "http://github.com/OWNER/billify-releases/releases/download/v1/app.apk",
            "https://github.com/OWNER/billify-releases/releases/download/../evil/app.apk",
            "https://github.com/OWNER/billify-releases/releases/download/v1/app.apk?x=1",
            "https://github.com/OWNER/billify-releases/releases/download/v1",
        ] {
            assert!(!is_allowed_release_url(bad), "accepted {bad}");
        }
    }

    #[test]
    fn update_source_reads_no_hardware_identifiers() {
        let source = include_str!("update.rs");
        let production = source.split("#[cfg(test)]").next().unwrap_or(source);
        let code: String = production
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .map(|line| line.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n");
        for banned in [
            "mac_address",
            "imei",
            "serial_number",
            "MachineGuid",
            "hardware_id",
            "get_mac",
        ] {
            assert!(
                !code.contains(banned),
                "hardware identifier API found: {banned}"
            );
        }
    }
}
