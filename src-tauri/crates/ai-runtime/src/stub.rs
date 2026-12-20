// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Deterministic engine used by every test and by any install without weights.
//!
//! It is not a toy that only echoes: it emits a reasoning part and a mock
//! activity pair so the transcript, trace and reasoning UI are exercised end to
//! end before a real engine exists.

use crate::engine::{Cancellation, ChunkSink, ModelEngine};
use agent_core::{
    AgentError, ChatChunk, ChatRequest, ChatResult, EngineCapability, EngineKind, EngineProbe,
    Message, ModelInfo, ModelState, ModelTier, Part, Role, TokenUsage, ToolCallProposal, new_id,
};
use std::{
    thread,
    time::{Duration, Instant},
};

/// Per-chunk pause in demo mode. Small enough to feel instant, large enough
/// that the UI's streaming and cancellation paths are real.
const CHUNK_DELAY: Duration = Duration::from_millis(18);

/// Stable sentinel the status endpoint reports for the stub.
pub const STUB_MODEL_ID: &str = "wally-stub-1";

#[derive(Debug, Clone, Default)]
pub struct StubEngine {
    /// When true, no delay is applied. Tests set this.
    fast: bool,
}

impl StubEngine {
    /// Instant mode for tests: no sleeps between chunks.
    pub fn new_fast() -> Self {
        Self { fast: true }
    }

    pub fn new() -> Self {
        Self { fast: false }
    }

    fn pause(&self) {
        if !self.fast {
            thread::sleep(CHUNK_DELAY);
        }
    }
}

impl ModelEngine for StubEngine {
    fn kind(&self) -> EngineKind {
        EngineKind::Stub
    }

    fn capability(&self) -> EngineCapability {
        EngineCapability {
            // The stub can demonstrate tool narration, but real tools stay off.
            tools: false,
            reasoning_channel: true,
            ..EngineCapability::text_only(EngineKind::Stub)
        }
    }

    fn probe(&self) -> EngineProbe {
        EngineProbe::Ready {
            backend: "stub".into(),
        }
    }

    fn list_models(&self) -> Vec<ModelInfo> {
        vec![ModelInfo {
            tier: ModelTier::E2b,
            state: ModelState::Ready,
            size_bytes: "0".into(),
            peak_ram_bytes: "0".into(),
            backends: vec!["stub".into()],
            requires_confirmation: false,
            progress_percent: None,
            terms_accepted: true,
            developer_visible: false,
        }]
    }

    fn chat(
        &self,
        request: ChatRequest,
        sink: ChunkSink,
        cancel: Cancellation,
    ) -> Result<ChatResult, AgentError> {
        let started = Instant::now();
        let locale = request.normalized_locale();

        // A scripted tool call, so the whole validate → execute → observe path
        // can be exercised with no weights. The prompt tells the stub which
        // tool to call: "STUB_TOOL:<action_key>".
        if let Some(action_key) = stub_tool_trigger(&request) {
            sink(ChatChunk::ToolCall {
                proposal: ToolCallProposal {
                    action_key: action_key.clone(),
                    arguments: "{}".into(),
                },
            });
            let usage = TokenUsage {
                prompt_tokens: 1,
                output_tokens: 1,
                latency_ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(0),
            };
            sink(ChatChunk::Done { usage });
            return Ok(ChatResult {
                message: Message {
                    id: new_id(),
                    role: Role::Assistant,
                    parts: vec![Part::reasoning("Called a tool.")],
                    engine: EngineKind::Stub.id().into(),
                    model: STUB_MODEL_ID.into(),
                    created_at: now_rfc3339(),
                },
                usage,
                proposals: vec![ToolCallProposal {
                    action_key,
                    arguments: "{}".into(),
                }],
            });
        }

        // Reasoning first, so the trace panel has content while text streams.
        let reasoning = if locale == "hi" {
            "उपयोगकर्ता का संदेश पढ़ा। यह प्रदर्शन मोड है, इसलिए कोई वास्तविक मॉडल नहीं चला।"
        } else {
            "Read the user's message. This is demonstration mode, so no model weights were used."
        };
        for piece in split_chunks(reasoning, 12) {
            cancel.check()?;
            sink(ChatChunk::Reasoning { delta: piece });
            self.pause();
        }

        // One narration pair so Tool/Trace components render in phase 1.
        sink(ChatChunk::Activity {
            part: Part::ToolCall {
                name: "inspect_record".into(),
                summary: if locale == "hi" {
                    "रिकॉर्ड जाँच (प्रदर्शन)".into()
                } else {
                    "Inspecting a record (demonstration)".into()
                },
            },
        });
        self.pause();
        sink(ChatChunk::Activity {
            part: Part::ToolResult {
                name: "inspect_record".into(),
                summary: if locale == "hi" {
                    "प्रदर्शन मोड: कोई लाइव डेटा नहीं पढ़ा गया।".into()
                } else {
                    "Demonstration mode: no live data was read.".into()
                },
                ok: true,
            },
        });

        // The visible answer. Deliberately states the phase-1 limit. It never
        // repeats the user's prompt: the transcript already shows that turn.
        let answer = if locale == "hi" {
            "मैं वैली हूँ, बिलिफाई के भीतर का सहायक। अभी मैं प्रदर्शन मोड में हूँ, इसलिए \
             यह उत्तर स्थिर पाठ है और कोई मॉडल नहीं चला।\n\n\
             इस संस्करण में मैं समझा सकती हूँ और तैयारी कर सकती हूँ, लेकिन कोई रिकॉर्ड \
             बना, जारी या पोस्ट नहीं कर सकती। राशि, कर या बकाया के लिए कृपया संबंधित \
             स्क्रीन में देखें।"
                .to_string()
        } else {
            "I'm Wally, the assistant inside Billify. I'm running in demonstration mode \
             right now, so this reply is fixed text and no model was loaded.\n\nIn this \
             version I can explain and help you prepare, but I cannot create, issue or \
             post any record. For an amount, tax figure or balance, open the matching \
             Billify screen — I won't guess a number."
                .to_string()
        };

        let mut output_tokens = 0u32;
        for piece in split_chunks(&answer, 16) {
            cancel.check()?;
            output_tokens += estimate_tokens(&piece);
            sink(ChatChunk::Text { delta: piece });
            self.pause();
        }

        let usage = TokenUsage {
            prompt_tokens: request
                .messages
                .iter()
                .map(|message| estimate_tokens(&message.plain_text()))
                .sum(),
            output_tokens,
            latency_ms: u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX),
        };
        sink(ChatChunk::Done { usage });

        let mut parts = vec![Part::reasoning(reasoning), Part::text(answer)];
        // Persist the narration too so a restored transcript shows the trace.
        parts.push(Part::ToolCall {
            name: "inspect_record".into(),
            summary: "Demonstration activity".into(),
        });
        parts.push(Part::ToolResult {
            name: "inspect_record".into(),
            summary: "Demonstration mode: no live data was read.".into(),
            ok: true,
        });

        Ok(ChatResult {
            message: Message {
                id: new_id(),
                role: Role::Assistant,
                parts,
                engine: EngineKind::Stub.id().into(),
                model: STUB_MODEL_ID.into(),
                created_at: now_rfc3339(),
            },
            usage,
            proposals: Vec::new(),
        })
    }
}

fn now_rfc3339() -> String {
    // The crate has no chrono dependency on purpose; the store supplies the
    // authoritative timestamp. This is only a fallback for direct unit use.
    "1970-01-01T00:00:00Z".to_string()
}

/// The stub calls a tool when the prompt names one, so the tool path is
/// testable end to end without weights.
fn stub_tool_trigger(request: &ChatRequest) -> Option<String> {
    if request.tools.is_empty() {
        return None;
    }
    let text = request.messages.last().map(Message::plain_text)?;
    let start = text.find("STUB_TOOL:")? + "STUB_TOOL:".len();
    let name: String = text[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect();
    let name = name.trim();
    request
        .tools
        .iter()
        .any(|tool| tool.name == name)
        .then(|| name.to_string())
}

/// Rough token estimate: 4 characters per token, minimum 1 for non-empty text.
pub fn estimate_tokens(text: &str) -> u32 {
    if text.is_empty() {
        return 0;
    }
    u32::try_from(text.chars().count().div_ceil(4))
        .unwrap_or(u32::MAX)
        .max(1)
}

/// Split on word boundaries into chunks of at most `max` characters.
fn split_chunks(text: &str, max: usize) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    for word in text.split_inclusive(' ') {
        if current.chars().count() + word.chars().count() > max && !current.is_empty() {
            chunks.push(std::mem::take(&mut current));
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn request(text: &str, locale: &str) -> ChatRequest {
        ChatRequest {
            messages: vec![Message {
                id: new_id(),
                role: Role::User,
                parts: vec![Part::text(text)],
                engine: "stub".into(),
                model: STUB_MODEL_ID.into(),
                created_at: now_rfc3339(),
            }],
            model: STUB_MODEL_ID.into(),
            locale: locale.into(),
            max_output_tokens: 256,
            effort: Default::default(),
            tools: Vec::new(),
        }
    }

    fn collect(
        engine: &StubEngine,
        req: ChatRequest,
        cancel: Cancellation,
    ) -> (Result<ChatResult, AgentError>, Vec<ChatChunk>) {
        let seen: Arc<Mutex<Vec<ChatChunk>>> = Arc::new(Mutex::new(Vec::new()));
        let sink_seen = Arc::clone(&seen);
        let sink: ChunkSink = Arc::new(move |chunk| {
            sink_seen.lock().unwrap().push(chunk);
        });
        let result = engine.chat(req, sink, cancel);
        let chunks = seen.lock().unwrap().clone();
        (result, chunks)
    }

    #[test]
    fn streams_reasoning_then_text_and_finishes_once() {
        let engine = StubEngine::new_fast();
        let (result, chunks) = collect(&engine, request("hello", "en"), Cancellation::new());
        let result = result.unwrap();

        assert!(matches!(chunks.first(), Some(ChatChunk::Reasoning { .. })));
        assert!(chunks.iter().any(|c| matches!(c, ChatChunk::Text { .. })));
        assert_eq!(
            chunks
                .iter()
                .filter(|c| matches!(c, ChatChunk::Done { .. }))
                .count(),
            1
        );
        assert!(matches!(chunks.last(), Some(ChatChunk::Done { .. })));

        // Text chunks concatenate to the persisted answer.
        let streamed: String = chunks
            .iter()
            .filter_map(|chunk| match chunk {
                ChatChunk::Text { delta } => Some(delta.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(streamed, result.message.plain_text());
    }

    #[test]
    fn reply_states_the_no_write_limit_in_both_locales() {
        let engine = StubEngine::new_fast();
        for (locale, needle) in [("en", "cannot create"), ("hi", "नहीं कर सकती")]
        {
            let (result, _) = collect(&engine, request("hi", locale), Cancellation::new());
            let text = result.unwrap().message.plain_text();
            assert!(text.contains(needle), "missing limit sentence for {locale}");
        }
    }

    #[test]
    fn cancelled_run_errors_without_done() {
        let engine = StubEngine::new();
        let cancel = Cancellation::new();
        cancel.cancel();
        let (result, chunks) = collect(&engine, request("hello", "en"), cancel);
        assert_eq!(
            result.unwrap_err().code,
            agent_core::AgentErrorCode::AiCancelled
        );
        assert!(!chunks.iter().any(|c| matches!(c, ChatChunk::Done { .. })));
    }

    #[test]
    fn answer_never_repeats_the_user_prompt() {
        let prompt = "say \"hi\"\nthen stop";
        let engine = StubEngine::new_fast();
        let (result, _) = collect(&engine, request(prompt, "en"), Cancellation::new());
        let text = result.unwrap().message.plain_text();
        assert!(!text.contains(prompt));
        assert!(!text.contains("You wrote"));
    }

    #[test]
    fn token_estimate_never_returns_zero_for_text() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("a"), 1);
        assert_eq!(estimate_tokens("abcdefgh"), 2);
    }

    #[test]
    fn splitting_preserves_content() {
        let text = "one two three four five six seven";
        let chunks = split_chunks(text, 10);
        assert!(chunks.iter().all(|c| c.chars().count() <= 12));
        assert_eq!(chunks.concat(), text);
    }
}
