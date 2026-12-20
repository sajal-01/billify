// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Pure agent domain types. No I/O, no Tauri, no database.
//!
//! This crate is the shared vocabulary between the model engines
//! ([`ai_runtime`]), the IPC layer and the Wally frontend. Everything here is
//! deterministic and unit-testable, matching the discipline of `billing-core`.

pub mod action;
pub mod agent_mode;
pub mod envelope;
pub mod error;
pub mod message;
pub mod model;
pub mod operation;
pub mod policy;
pub mod prompt;
pub mod stream_filter;
pub mod tools;
pub mod validate;

pub use action::{
    ActionDescriptor, ActionKind, ActionMode, ApprovalThreshold, keys as action_keys,
};
pub use agent_mode::{
    ActionClass, ActionPins, AgentMode, ModeDecision, PolicyLimits, decide_agent_action,
};
pub use envelope::{
    ActionOutcome, CheckResult, CheckSeverity, Effect, NextAction, OutcomeStatus, RecordRef,
};
pub use error::{AgentError, AgentErrorCode};
pub use message::{
    ChatChunk, ChatEffort, ChatRequest, ChatResult, Message, Part, Role, TokenUsage,
    ToolCallProposal, ToolSchema,
};
pub use model::{EngineCapability, EngineKind, EngineProbe, ModelInfo, ModelState, ModelTier};
pub use operation::{OperationKey, OperationKeyError, ReplayDecision};
pub use policy::{PolicyDecision, PolicyInput, PolicyRule};
pub use prompt::{WALLY_SYSTEM_PROMPT_V2, WALLY_SYSTEM_PROMPT_V3};
pub use stream_filter::ToolStreamFilter;
pub use tools::{parse_tool_proposals, render_observations, strip_tool_blocks, tools_prompt};
pub use validate::{SchemaValidation, validate_input};

/// Stable identifier for one chat turn.
///
/// A run id scopes streamed chunks so a cancelled or superseded run can never
/// write into the wrong conversation.
pub fn new_run_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Stable identifier for a persisted conversation or message row.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Canonical JSON used for hashing. Keys are sorted so an identical payload
/// always produces an identical digest.
pub fn canonical_json(value: &serde_json::Value) -> String {
    fn walk(value: &serde_json::Value, out: &mut String) {
        match value {
            serde_json::Value::Object(map) => {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort_unstable();
                out.push('{');
                for (index, key) in keys.into_iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(key).unwrap_or_default());
                    out.push(':');
                    walk(&map[key], out);
                }
                out.push('}');
            }
            serde_json::Value::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    walk(item, out);
                }
                out.push(']');
            }
            other => out.push_str(&other.to_string()),
        }
    }
    let mut out = String::new();
    walk(value, &mut out);
    out
}

/// `sha256:<hex>` digest of the canonical JSON form.
///
/// Used for model manifests and later for approval payload hashes
/// (AGENT-ROADMAP §4.1). A hash is a fingerprint, never an authorisation.
pub fn payload_hash(value: &serde_json::Value) -> String {
    use sha2::{Digest, Sha256};
    let canonical = canonical_json(value);
    let digest = Sha256::digest(canonical.as_bytes());
    let mut out = String::with_capacity(7 + digest.len() * 2);
    out.push_str("sha256:");
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn canonical_json_sorts_keys_regardless_of_insertion_order() {
        let left = json!({ "b": 2, "a": 1 });
        let right = json!({ "a": 1, "b": 2 });
        assert_eq!(canonical_json(&left), canonical_json(&right));
        assert_eq!(canonical_json(&left), r#"{"a":1,"b":2}"#);
    }

    #[test]
    fn canonical_json_preserves_decimal_tokens() {
        // arbitrary_precision keeps money-like decimals as text, never f64.
        let value = json!({ "amount": "11800.00" });
        assert_eq!(canonical_json(&value), r#"{"amount":"11800.00"}"#);
    }

    #[test]
    fn payload_hash_is_stable_and_prefixed() {
        let value = json!({ "a": 1, "b": [1, 2] });
        let first = payload_hash(&value);
        let second = payload_hash(&json!({ "b": [1, 2], "a": 1 }));
        assert_eq!(first, second);
        assert!(first.starts_with("sha256:"));
        assert_eq!(first.len(), "sha256:".len() + 64);
    }

    #[test]
    fn ids_are_uuid_v7_and_unique() {
        let a = new_id();
        let b = new_run_id();
        assert_ne!(a, b);
        for id in [a, b] {
            assert_eq!(
                uuid::Uuid::parse_str(&id).unwrap().get_version_num(),
                7,
                "ids sort by creation time"
            );
        }
    }
}
