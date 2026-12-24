// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! The pinned model catalogue.
//!
//! Every entry is a real, public, ungated LiteRT-LM bundle published by
//! Google's `litert-community` organisation on Hugging Face. Sizes and SHA-256
//! digests were read from the repository blob metadata on 2026-12-12 and are
//! pinned here as constants: the downloader refuses a file whose hash does not
//! match, so a re-uploaded checkpoint cannot silently replace the weights this
//! build was tested with.
//!
//! Changing an entry is a release decision: bump [`CATALOGUE_VERSION`], update
//! the digest from the repository metadata, and re-run the download test.
//!
//! Licensing: both bundles are Apache-2.0 (Gemma 4). The user accepts the
//! model terms before any bytes are requested — see [`crate::services::ai::model_catalog`]
//! and the `wally_model_terms_accept` command.

use agent_core::ModelTier;

/// Bumped whenever a URL, size or digest changes.
pub const CATALOGUE_VERSION: u32 = 1;

/// One pinned, verifiable model artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelArtifact {
    pub tier: ModelTier,
    /// File name as published in the repository.
    pub file_name: &'static str,
    /// Exact byte length from the repository metadata.
    pub size_bytes: i64,
    /// `sha256:<hex>` of the complete file.
    pub sha256: &'static str,
    /// Pinned commit, so `main` moving does not change the artifact identity.
    pub revision: &'static str,
    /// Repository path used to build the download URL.
    pub repo: &'static str,
}

impl ModelArtifact {
    /// Download URL pinned to the commit rather than a branch.
    ///
    /// A development override carries a complete URL with an empty revision.
    pub fn url(&self) -> String {
        #[cfg(billify_dev)]
        if self.revision.is_empty() {
            return self.repo.to_string();
        }
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, self.file_name
        )
    }

    /// File name on disk. Kept stable so a resumed download finds its parts.
    pub fn local_name(&self) -> &'static str {
        self.file_name
    }
}

/// The standard CPU/GPU unified checkpoint for E2B.
///
/// The repository also publishes `-gpu`, `-web`, NPU and Core AI variants. This
/// build ships the unified checkpoint for both tiers: it is the artifact the
/// published desktop and Android CPU/GPU benchmarks use, and one artifact keeps
/// verification and support tractable.
pub const E2B: ModelArtifact = ModelArtifact {
    tier: ModelTier::E2b,
    file_name: "gemma-4-E2B-it.litertlm",
    size_bytes: 2_588_147_712,
    sha256: "sha256:181938105e0eefd105961417e8da75903eacda102c4fce9ce90f50b97139a63c",
    revision: "0cf3bf1bda4b23e529296ca85ea8ba97807e027c",
    repo: "litert-community/gemma-4-E2B-it-litert-lm",
};

pub const E4B: ModelArtifact = ModelArtifact {
    tier: ModelTier::E4b,
    file_name: "gemma-4-E4B-it.litertlm",
    size_bytes: 3_659_530_240,
    sha256: "sha256:0b2a8980ce155fd97673d8e820b4d29d9c7d99b8fa6806f425d969b145bd52e0",
    revision: "f254b5ba6e36f7d89cc7892e268e9877bc20f0a0",
    repo: "litert-community/gemma-4-E4B-it-litert-lm",
};

pub fn artifact(tier: ModelTier) -> ModelArtifact {
    match tier {
        ModelTier::E2b => E2B,
        ModelTier::E4b => E4B,
    }
}

/// Development override: point a tier at another pinned artifact.
///
/// Set `BILLIFY_AI_MODEL_E2B_URL`, `BILLIFY_AI_MODEL_E2B_SHA256` and
/// `BILLIFY_AI_MODEL_E2B_SIZE` (and the `E4B` equivalents) to exercise the
/// downloader, resume and verification against a small fixture. It is ignored
/// in a release build, and a release build also ignores it at compile time so
/// no shipped binary can be redirected by an environment variable.
#[cfg(not(billify_dev))]
pub fn artifact_for(tier: ModelTier, _: OverrideOptions) -> ModelArtifact {
    artifact(tier)
}

#[cfg(billify_dev)]
pub fn artifact_for(tier: ModelTier, override_options: OverrideOptions) -> ModelArtifact {
    if !override_options.allowed {
        return artifact(tier);
    }
    let prefix = match tier {
        ModelTier::E2b => "BILLIFY_AI_MODEL_E2B",
        ModelTier::E4b => "BILLIFY_AI_MODEL_E4B",
    };
    let Ok(url) = std::env::var(format!("{prefix}_URL")) else {
        return artifact(tier);
    };
    let Ok(sha256) = std::env::var(format!("{prefix}_SHA256")) else {
        return artifact(tier);
    };
    let Ok(size) = std::env::var(format!("{prefix}_SIZE")) else {
        return artifact(tier);
    };
    let Ok(size) = size.parse::<i64>() else {
        return artifact(tier);
    };
    if sha256.len() != 71 || size <= 0 {
        return artifact(tier);
    }
    // The override supplies a complete URL, so `repo` carries it verbatim and
    // `revision` is empty; `url()` below must not re-prefix it.
    ModelArtifact {
        tier,
        file_name: match tier {
            ModelTier::E2b => "gemma-4-E2B-it.litertlm",
            ModelTier::E4b => "gemma-4-E4B-it.litertlm",
        },
        size_bytes: size,
        sha256: Box::leak(sha256.into_boxed_str()),
        revision: "",
        repo: Box::leak(url.into_boxed_str()),
    }
}

/// Whether environment overrides may apply. Only dev-channel builds allow it;
/// production-channel binaries ignore the variables entirely.
#[derive(Debug, Clone, Copy)]
pub struct OverrideOptions {
    #[cfg(any(billify_dev, test))]
    pub allowed: bool,
}

impl OverrideOptions {
    pub const fn development() -> Self {
        Self {
            #[cfg(any(billify_dev, test))]
            allowed: cfg!(billify_dev),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digests_are_well_formed() {
        for artifact in [E2B, E4B] {
            assert_eq!(
                artifact.sha256.len(),
                71,
                "{} digest length",
                artifact.file_name
            );
            assert!(artifact.sha256.starts_with("sha256:"));
            let hex = &artifact.sha256["sha256:".len()..];
            assert!(
                hex.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
                "{} digest must be lowercase hex",
                artifact.file_name
            );
        }
    }

    #[test]
    fn sizes_match_published_blobs() {
        assert_eq!(E2B.size_bytes, 2_588_147_712);
        assert_eq!(E4B.size_bytes, 3_659_530_240);
        const { assert!(E4B.size_bytes > E2B.size_bytes) };
    }

    #[test]
    fn url_is_pinned_to_a_commit_not_a_branch() {
        let url = E2B.url();
        assert!(url.starts_with("https://huggingface.co/litert-community/"));
        assert!(url.contains("/resolve/0cf3bf1bda4b23e529296ca85ea8ba97807e027c/"));
        assert!(!url.contains("/resolve/main/"), "must not track a branch");
        assert!(url.ends_with("gemma-4-E2B-it.litertlm"));
    }

    #[test]
    fn tier_maps_to_the_expected_artifact() {
        assert_eq!(artifact(ModelTier::E2b), E2B);
        assert_eq!(artifact(ModelTier::E4b), E4B);
        assert_eq!(E2B.local_name(), "gemma-4-E2B-it.litertlm");
    }
}
