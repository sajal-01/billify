// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Engine and model vocabulary.
//!
//! These types are shared by the Rust engine layer, the IPC surface and the
//! model manager UI. Sizes and memory are integer bytes; throughput is an
//! integer tokens-per-second estimate. No floats cross the boundary.

use serde::{Deserialize, Serialize};
use specta::Type;

/// Which implementation serves a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum EngineKind {
    /// Deterministic in-process engine. Always available; used by tests and
    /// by anyone without a model installed.
    Stub,
    /// Native LiteRT-LM via the C-ABI shim (desktop) or Kotlin plugin (Android).
    Litert,
    /// Loopback OpenAI-compatible server, development only.
    External,
}

impl EngineKind {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Stub => "stub",
            Self::Litert => "litert",
            Self::External => "external",
        }
    }
}

/// Gemma 4 on-device tiers. E2B is the default; E4B is opt-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ModelTier {
    /// ~2.58 GB. Works on ordinary business laptops and mid-range phones.
    E2b,
    /// ~3.65 GB. Higher quality; opt-in because Windows CPU peak RAM is ~9.4 GB.
    E4b,
}

impl ModelTier {
    pub const fn id(self) -> &'static str {
        match self {
            Self::E2b => "gemma-4-e2b",
            Self::E4b => "gemma-4-e4b",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::E2b => "Gemma 4 E2B",
            Self::E4b => "Gemma 4 E4B",
        }
    }

    /// Published bundle size in bytes, used to check disk before download.
    pub const fn approx_size_bytes(self) -> i64 {
        match self {
            // Pinned artifact sizes, see `services/ai/catalogue.rs`.
            Self::E2b => 2_588_147_712,
            Self::E4b => 3_659_530_240,
        }
    }

    /// Published peak memory for a CPU-only x64 desktop run. The probe uses
    /// this to refuse a tier rather than let the process be killed.
    pub const fn approx_peak_ram_bytes(self) -> i64 {
        match self {
            Self::E2b => 3_505 * 1024 * 1024,
            Self::E4b => 9_372 * 1024 * 1024,
        }
    }
}

/// What an engine can actually do on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EngineProbe {
    /// Ready, with an optional acceleration backend name (`gpu`, `cpu`, `npu`).
    Ready { backend: String },
    /// Present but no weights installed.
    NeedsModel,
    /// Not usable here, with a safe reason that the UI maps to guidance.
    Unavailable { reason: String },
}

impl EngineProbe {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready { .. })
    }
}

/// Static capability advertisement, so the UI can disable controls honestly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct EngineCapability {
    pub engine: EngineKind,
    /// Vision input wired end to end. False in phase 1.
    pub vision: bool,
    /// Audio input wired end to end. False in phase 1.
    pub audio: bool,
    /// Tool calling exposed to the agent loop. False until AGENT-ROADMAP A6.
    pub tools: bool,
    /// Token-level streaming.
    pub streaming: bool,
    /// A separate thought channel is available.
    pub reasoning_channel: bool,
    /// Maximum context window in tokens, when known.
    pub max_context_tokens: Option<u32>,
}

impl EngineCapability {
    /// Honest phase-1 capability for the native engine: text only, streaming.
    pub const fn text_only(engine: EngineKind) -> Self {
        Self {
            engine,
            vision: false,
            audio: false,
            tools: false,
            streaming: true,
            reasoning_channel: true,
            max_context_tokens: None,
        }
    }
}

/// Install state of a model bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ModelState {
    /// Known, not downloaded.
    NotInstalled,
    Downloading,
    /// Downloaded and hash-verified.
    Ready,
    /// Present but failed verification; must be removed.
    Corrupt,
}

/// One model bundle as the frontend sees it.
///
/// Byte counts are decimal strings, matching `AppInfo.database_size_bytes`:
/// Specta refuses `i64`/`u64` because JavaScript numbers lose precision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct ModelInfo {
    pub tier: ModelTier,
    pub state: ModelState,
    pub size_bytes: String,
    pub peak_ram_bytes: String,
    /// Accelerated backends measured as usable on this device.
    pub backends: Vec<String>,
    /// True when selecting this tier requires an explicit RAM acknowledgement.
    pub requires_confirmation: bool,
    /// 0–100 while downloading, otherwise `None`.
    pub progress_percent: Option<u8>,
    /// Model terms for this tier are accepted (or developer mode is on).
    pub terms_accepted: bool,
    /// Development builds expose both tiers before the native engine ships.
    pub developer_visible: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tier_sizes_match_published_bundles() {
        assert_eq!(ModelTier::E2b.approx_size_bytes(), 2_588_147_712);
        assert_eq!(ModelTier::E4b.approx_size_bytes(), 3_659_530_240);
        assert!(ModelTier::E4b.approx_peak_ram_bytes() > ModelTier::E2b.approx_peak_ram_bytes());
    }

    #[test]
    fn probe_serialises_with_a_tagged_kind() {
        let json = serde_json::to_value(EngineProbe::Ready {
            backend: "gpu".into(),
        })
        .unwrap();
        assert_eq!(json["kind"], "ready");
        assert_eq!(json["backend"], "gpu");
        assert!(
            EngineProbe::Ready {
                backend: "cpu".into()
            }
            .is_ready()
        );
        assert!(!EngineProbe::NeedsModel.is_ready());
    }

    #[test]
    fn phase_one_capability_is_truthful() {
        let capability = EngineCapability::text_only(EngineKind::Litert);
        assert!(!capability.vision);
        assert!(!capability.tools);
        assert!(!capability.audio);
        assert!(capability.streaming);
    }

    #[test]
    fn engine_ids_are_stable_strings() {
        assert_eq!(EngineKind::Stub.id(), "stub");
        assert_eq!(EngineKind::Litert.id(), "litert");
        assert_eq!(EngineKind::External.id(), "external");
    }
}
