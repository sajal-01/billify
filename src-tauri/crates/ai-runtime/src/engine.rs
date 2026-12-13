// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! The one trait every local model path implements.

use agent_core::{
    AgentError, ChatChunk, ChatRequest, ChatResult, EngineCapability, EngineKind, EngineProbe,
    ModelInfo,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// Receives streamed chunks from an engine.
///
/// Implementations must be cheap and must not block: the IPC layer forwards to
/// Tauri events, which are themselves non-blocking.
pub type ChunkSink = Arc<dyn Fn(ChatChunk) + Send + Sync>;

/// A local inference engine.
///
/// [`Self::chat`] is blocking and is always called on a worker thread. It must
/// poll [`Cancellation`] between chunks so a cancelled run stops promptly.
pub trait ModelEngine: Send + Sync {
    fn kind(&self) -> EngineKind;

    fn capability(&self) -> EngineCapability;

    /// Cheap readiness check. Must never panic and never load weights.
    fn probe(&self) -> EngineProbe;

    /// Installed bundles. The stub reports none.
    fn list_models(&self) -> Vec<ModelInfo>;

    /// Run one turn, emitting chunks into `sink`, and return the assembled
    /// result. Implementations must emit exactly one `ChatChunk::Done` on
    /// success and must not emit after it.
    fn chat(
        &self,
        request: ChatRequest,
        sink: ChunkSink,
        cancel: Cancellation,
    ) -> Result<ChatResult, AgentError>;
}

/// Cooperative cancellation shared with a running inference call.
#[derive(Debug, Clone, Default)]
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// Returns an `AI_CANCELLED` error when the run was stopped.
    pub fn check(&self) -> Result<(), AgentError> {
        if self.is_cancelled() {
            Err(AgentError::new(agent_core::AgentErrorCode::AiCancelled))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_starts_clear_and_stays_cancelled() {
        let cancellation = Cancellation::new();
        assert!(!cancellation.is_cancelled());
        assert!(cancellation.check().is_ok());
        cancellation.cancel();
        assert!(cancellation.is_cancelled());
        assert_eq!(
            cancellation.check().unwrap_err().code,
            agent_core::AgentErrorCode::AiCancelled
        );
    }

    #[test]
    fn cancellation_clones_share_state() {
        let cancellation = Cancellation::new();
        let clone = cancellation.clone();
        clone.cancel();
        assert!(cancellation.is_cancelled());
    }
}
