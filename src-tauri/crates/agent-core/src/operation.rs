// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Operation keys and payload binding (AGENT-ROADMAP §4.5 and A1).
//!
//! A write carries an `operation_key` chosen by the caller and a `payload_hash`
//! computed here. The same key with the same payload replays the stored result;
//! the same key with a different payload is refused. This is what makes a retry
//! safe without the runtime guessing whether a step committed.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

use crate::payload_hash;

/// A caller-supplied idempotency key, validated before it reaches storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct OperationKey(String);

/// Longest operation key accepted. UUIDs are 36 characters; longer keys are
/// almost always an accident or an attempt to smuggle a payload.
pub const MAX_OPERATION_KEY_LEN: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationKeyError {
    Empty,
    TooLong,
    InvalidCharacter,
}

impl std::fmt::Display for OperationKeyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::Empty => "An operation key is required.",
            Self::TooLong => "The operation key is too long.",
            Self::InvalidCharacter => {
                "The operation key may contain only letters, digits, '-', '_' and '.'."
            }
        };
        f.write_str(message)
    }
}

impl std::error::Error for OperationKeyError {}

impl OperationKey {
    /// Accepts letters, digits, `-`, `_` and `.`; rejects everything else so a
    /// key can never carry SQL, a path or a URL.
    pub fn parse(raw: &str) -> Result<Self, OperationKeyError> {
        let key = raw.trim();
        if key.is_empty() {
            return Err(OperationKeyError::Empty);
        }
        if key.len() > MAX_OPERATION_KEY_LEN {
            return Err(OperationKeyError::TooLong);
        }
        if !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(OperationKeyError::InvalidCharacter);
        }
        Ok(Self(key.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for OperationKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// How a stored operation key reconciles with a new attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayDecision {
    /// No prior attempt: run the action and store the result.
    Fresh,
    /// Same key and same payload: return the stored result, run nothing.
    Replay,
    /// Same key, different payload: refuse.
    Conflict,
}

/// Compare a new payload against the one recorded for an operation key.
pub fn decide_replay(stored_payload_hash: &str, new_payload: &Value) -> ReplayDecision {
    if stored_payload_hash == payload_hash(new_payload) {
        ReplayDecision::Replay
    } else {
        ReplayDecision::Conflict
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn operation_keys_accept_uuid_like_shapes() {
        for key in [
            "0197f0d6-7d31-7a1f-9c25-2c4f0a1b2c3d",
            "retry_1.2",
            "abc123",
        ] {
            assert!(OperationKey::parse(key).is_ok(), "{key}");
        }
    }

    #[test]
    fn operation_keys_reject_empty_oversized_and_unsafe_values() {
        assert_eq!(OperationKey::parse("   "), Err(OperationKeyError::Empty));
        assert_eq!(
            OperationKey::parse(&"a".repeat(MAX_OPERATION_KEY_LEN + 1)),
            Err(OperationKeyError::TooLong)
        );
        for bad in ["a b", "a/b", "a;b", "a'b", "a\"b", "a\nb", "a\u{0000}b"] {
            assert_eq!(
                OperationKey::parse(bad),
                Err(OperationKeyError::InvalidCharacter),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn a_key_is_trimmed_before_validation() {
        assert_eq!(OperationKey::parse("  op-1  ").unwrap().as_str(), "op-1");
    }

    #[test]
    fn an_identical_payload_replays_and_a_changed_payload_conflicts() {
        let payload = json!({ "party_id": "p1", "amount": "100.00" });
        let stored = payload_hash(&payload);
        assert_eq!(decide_replay(&stored, &payload), ReplayDecision::Replay);
        // Key order does not change the hash.
        assert_eq!(
            decide_replay(&stored, &json!({ "amount": "100.00", "party_id": "p1" })),
            ReplayDecision::Replay
        );
        assert_eq!(
            decide_replay(&stored, &json!({ "party_id": "p1", "amount": "101.00" })),
            ReplayDecision::Conflict
        );
    }
}
