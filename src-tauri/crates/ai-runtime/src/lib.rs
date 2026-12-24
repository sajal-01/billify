// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Engine orchestration for Wally.
//!
//! Only this crate decides *which* engine serves a request. Inference is
//! blocking and must run on a worker thread; nothing here touches the database.

pub mod engine;
#[cfg(any(test, feature = "test-support"))]
pub mod stub;

#[cfg(any(
    all(windows, target_arch = "x86_64"),
    all(target_os = "android", target_pointer_width = "64")
))]
mod litert;
#[cfg(any(
    all(windows, target_arch = "x86_64"),
    all(target_os = "android", target_pointer_width = "64")
))]
pub use litert::LiteRtEngine;

pub use engine::{Cancellation, ChunkSink, ModelEngine};
#[cfg(any(test, feature = "test-support"))]
pub use stub::StubEngine;

use agent_core::{EngineCapability, EngineKind, EngineProbe};

/// Static description of an engine, for the status endpoint.
pub fn describe(engine: &dyn ModelEngine, probe: EngineProbe) -> EngineStatusDto {
    EngineStatusDto {
        engine: engine.kind(),
        probe,
        capability: engine.capability(),
    }
}

/// Wire shape shared with the frontend.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct EngineStatusDto {
    pub engine: EngineKind,
    pub probe: EngineProbe,
    pub capability: EngineCapability,
}
