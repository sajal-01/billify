// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Agent error taxonomy.
//!
//! Only a code and a safe, user-facing message cross IPC. Internal detail
//! (model paths, URLs, engine stack traces) is logged, never returned, matching
//! the `AppError` contract in `services/mod.rs`.

use serde::{Deserialize, Serialize};
use specta::Type;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AgentErrorCode {
    /// No engine can serve a request on this device.
    AiUnavailable,
    /// No model bundle is installed.
    AiModelMissing,
    /// The installed bundle failed its integrity check.
    AiModelCorrupt,
    /// The engine timed out.
    AiTimeout,
    /// The user cancelled the run.
    AiCancelled,
    /// The device failed the readiness probe (RAM, disk, backend).
    DeviceNotReady,
    /// A download failed; it is resumable.
    DownloadFailed,
    /// Input was rejected before reaching a model.
    InvalidInput,
    /// Anything else. Detail is logged with a static operation name.
    Internal,
}

impl AgentErrorCode {
    /// HTTP-independent numeric code for the UI. Stable across releases.
    pub const fn numeric(self) -> u16 {
        match self {
            Self::AiUnavailable => 1001,
            Self::AiModelMissing => 1002,
            Self::AiModelCorrupt => 1003,
            Self::AiTimeout => 1004,
            Self::AiCancelled => 1005,
            Self::DeviceNotReady => 1006,
            Self::DownloadFailed => 1007,
            Self::InvalidInput => 1008,
            Self::Internal => 1099,
        }
    }

    pub const fn message(self) -> &'static str {
        match self {
            Self::AiUnavailable => {
                "The on-device AI engine is not available in this build. Wally can still be used in demonstration mode."
            }
            Self::AiModelMissing => {
                "No AI model is installed. Open the model settings to download one."
            }
            Self::AiModelCorrupt => {
                "The installed AI model failed verification. Remove it and download it again."
            }
            Self::AiTimeout => "The AI model took too long to respond.",
            Self::AiCancelled => "The response was stopped.",
            Self::DeviceNotReady => {
                "This device does not meet the requirements for the selected AI model."
            }
            Self::DownloadFailed => "The model download did not complete. You can resume it.",
            Self::InvalidInput => "That message could not be sent.",
            Self::Internal => "The AI request could not be completed. Please try again.",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct AgentError {
    pub code: AgentErrorCode,
    pub message: String,
    /// Optional safe hint shown under the message, for example a requirement
    /// that was not met. Never contains a path or URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl AgentError {
    pub fn new(code: AgentErrorCode) -> Self {
        Self {
            code,
            message: code.message().to_string(),
            hint: None,
        }
    }

    pub fn with_hint(code: AgentErrorCode, hint: impl Into<String>) -> Self {
        Self {
            code,
            message: code.message().to_string(),
            hint: Some(hint.into()),
        }
    }

    /// Code-only internal error: logs a static operation name, leaks nothing.
    pub fn internal(operation: &'static str) -> Self {
        tracing::error!(operation, "Agent operation failed");
        Self::new(AgentErrorCode::Internal)
    }
}

impl fmt::Display for AgentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code.numeric(), self.message)
    }
}

impl std::error::Error for AgentError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_never_echo_internal_detail() {
        for code in [
            AgentErrorCode::AiUnavailable,
            AgentErrorCode::AiModelMissing,
            AgentErrorCode::AiModelCorrupt,
            AgentErrorCode::AiTimeout,
            AgentErrorCode::AiCancelled,
            AgentErrorCode::DeviceNotReady,
            AgentErrorCode::DownloadFailed,
            AgentErrorCode::InvalidInput,
            AgentErrorCode::Internal,
        ] {
            let message = code.message();
            assert!(!message.is_empty());
            assert!(!message.contains("http"), "no URLs in messages");
            assert!(!message.contains('/'), "no paths in messages");
            assert!(!message.contains('\\'), "no paths in messages");
        }
    }

    #[test]
    fn internal_error_logs_operation_but_does_not_serialise_it() {
        let error = AgentError::internal("wally_test_operation");
        let json = serde_json::to_string(&error).unwrap();
        assert!(!json.contains("wally_test_operation"));
        assert!(json.contains("\"code\":\"INTERNAL\""));
    }

    #[test]
    fn codes_serialise_as_screaming_snake_case() {
        assert_eq!(
            serde_json::to_string(&AgentErrorCode::AiModelMissing).unwrap(),
            "\"AI_MODEL_MISSING\""
        );
    }
}
