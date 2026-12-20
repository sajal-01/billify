// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Development engine: Gemma 4 through a LiteRT-LM stdio bridge.
//!
//! This is the documented development path from the approved plan. It is not
//! the shipped engine: a release build uses the native bridge on each platform.
//! It exists so the download, verification and chat surfaces can be exercised
//! against real weights today.
//!
//! Why stdio rather than a local server: no port is opened, no HTTP listener
//! exists inside the desktop app, and the webview CSP (`connect-src 'self'
//! ipc:`) is unchanged. Rust owns the child process and speaks one JSON line
//! per message in each direction.

use ai_runtime::{Cancellation, ChunkSink, ModelEngine};

use agent_core::{
    AgentError, AgentErrorCode, ChatChunk, ChatRequest, ChatResult, EngineCapability, EngineKind,
    EngineProbe, Message, ModelInfo, ModelState, ModelTier, Part, Role, TokenUsage,
    ToolStreamFilter, new_id, parse_tool_proposals, prompt::WALLY_SYSTEM_PROMPT_V3, tools_prompt,
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::Mutex,
};

/// Environment variable naming the Python executable. Absent means "try
/// `python`, then `python3`", which is enough for a developer machine.
const PYTHON_ENV: &str = "BILLIFY_AI_PYTHON";

const BRIDGE_SCRIPT: &str = include_str!("../../../native/wally_bridge.py");

/// A long-lived bridge process. One per app session.
pub struct SidecarEngine {
    /// Directory holding the verified weights.
    models_dir: PathBuf,
    /// Tier the installed weights correspond to.
    tier: Mutex<Option<(ModelTier, PathBuf)>>,
    /// The child process and its pipes. Created on first use.
    process: Mutex<Option<Bridge>>,
}

struct Bridge {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Bridge {
    fn start(model_path: &PathBuf, max_tokens: u32) -> Result<Self, AgentError> {
        let script = write_script()?;
        let python = if cfg!(billify_dev) {
            std::env::var(PYTHON_ENV).unwrap_or_else(|_| "python".to_string())
        } else {
            "python".to_string()
        };
        let mut command = Command::new(&python);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .arg(script)
            .arg("--model")
            .arg(model_path)
            .arg("--max-tokens")
            .arg(max_tokens.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| {
                AgentError::with_hint(
                    AgentErrorCode::AiUnavailable,
                    "Python with the litert-lm package is required for the development engine.",
                )
            })?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| AgentError::new(AgentErrorCode::Internal))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AgentError::new(AgentErrorCode::Internal))?;
        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
            next_id: 0,
        })
    }

    /// Send one turn and stream the reply into `sink`.
    fn send(
        &mut self,
        request: &ChatRequest,
        sink: &ChunkSink,
        cancel: &Cancellation,
    ) -> Result<ChatResult, AgentError> {
        self.next_id += 1;
        let request_id = if request.messages.is_empty() {
            "chat".to_string()
        } else {
            new_id()
        };
        let prompt = request
            .messages
            .last()
            .map(Message::plain_text)
            .unwrap_or_default();
        if prompt.trim().is_empty() {
            return Err(AgentError::new(AgentErrorCode::InvalidInput));
        }

        // History is flattened into the prompt: the bridge keeps one model
        // conversation alive, and a per-turn transcript is simpler to reason
        // about than relying on its internal state.
        let history: Vec<Value> = request.messages[..request.messages.len() - 1]
            .iter()
            .map(|message| {
                json!({
                    "role": message.role.as_str(),
                    "text": message.plain_text(),
                })
            })
            .collect();

        let payload = json!({
            "id": request_id,
            "prompt": build_prompt(&prompt, &history),
            "system": format!("{WALLY_SYSTEM_PROMPT_V3}\n\n{}", tools_prompt(&request.tools)),
            "max_tokens": request.max_output_tokens,
            "locale": request.normalized_locale(),
            "history": history,
        });
        writeln!(self.stdin, "{payload}").map_err(|_| sidecar_gone())?;
        self.stdin.flush().map_err(|_| sidecar_gone())?;

        let mut answer = String::new();
        let mut streamed = String::new();
        let mut reasoning = String::new();
        let mut usage = TokenUsage::default();
        let mut filter = ToolStreamFilter::new();

        loop {
            cancel.check()?;
            let mut line = String::new();
            let read = self
                .stdout
                .read_line(&mut line)
                .map_err(|_| sidecar_gone())?;
            if read == 0 {
                return Err(sidecar_gone());
            }
            let Ok(event) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            match event["type"].as_str().unwrap_or_default() {
                "ready" | "trace" => {}
                "reasoning" => {
                    let delta = event["delta"].as_str().unwrap_or_default();
                    reasoning.push_str(delta);
                    sink(ChatChunk::Reasoning {
                        delta: delta.to_string(),
                    });
                }
                "text" => {
                    let delta = event["delta"].as_str().unwrap_or_default();
                    answer.push_str(delta);
                    // Hold back fenced blocks so a tool call never flashes as
                    // raw JSON in the transcript.
                    let visible = filter.push(delta);
                    if !visible.is_empty() {
                        streamed.push_str(&visible);
                        sink(ChatChunk::Text { delta: visible });
                    }
                }
                "done" => {
                    usage.output_tokens = event["output_tokens"]
                        .as_u64()
                        .and_then(|value| u32::try_from(value).ok())
                        .unwrap_or(0);
                    usage.latency_ms = event["latency_ms"]
                        .as_u64()
                        .and_then(|value| u32::try_from(value).ok())
                        .unwrap_or(0);
                    break;
                }
                "error" => {
                    return Err(map_code(
                        event["code"].as_str().unwrap_or("INTERNAL"),
                        event["message"].as_str().unwrap_or(""),
                    ));
                }
                _ => {}
            }
        }

        if answer.trim().is_empty() {
            // A tool-only turn has no prose; the call blocks are the payload.
            if parse_tool_proposals(&answer).is_empty() {
                return Err(AgentError::new(AgentErrorCode::Internal));
            }
        }
        usage.prompt_tokens = usage.prompt_tokens.max(estimate_tokens(&prompt));

        let proposals = parse_tool_proposals(&answer);
        for proposal in &proposals {
            sink(ChatChunk::ToolCall {
                proposal: proposal.clone(),
            });
        }
        let tail = filter.finish();
        if !tail.is_empty() {
            streamed.push_str(&tail);
            sink(ChatChunk::Text { delta: tail });
        }
        let visible = streamed.trim().to_string();

        let mut parts = Vec::new();
        if !reasoning.is_empty() {
            parts.push(Part::reasoning(reasoning));
        }
        if !visible.is_empty() {
            parts.push(Part::text(visible));
        }

        let message = Message {
            id: new_id(),
            role: Role::Assistant,
            parts,
            engine: EngineKind::Litert.id().into(),
            model: request.model.clone(),
            created_at: chrono::Utc::now().to_rfc3339(),
        };
        sink(ChatChunk::Done { usage });
        Ok(ChatResult {
            message,
            usage,
            proposals,
        })
    }

    fn shutdown(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Flatten prior turns into the single prompt line the bridge receives.
fn build_prompt(prompt: &str, history: &[Value]) -> String {
    if history.is_empty() {
        return prompt.to_string();
    }
    let mut out = String::from("Conversation so far:\n");
    for turn in history {
        let role = turn["role"].as_str().unwrap_or("user");
        let text = turn["text"].as_str().unwrap_or_default();
        if text.is_empty() {
            continue;
        }
        out.push_str(&format!("{role}: {text}\n"));
    }
    out.push_str("\nNew message:\n");
    out.push_str(prompt);
    out
}

fn estimate_tokens(text: &str) -> u32 {
    if text.is_empty() {
        return 0;
    }
    u32::try_from(text.chars().count().div_ceil(4))
        .unwrap_or(u32::MAX)
        .max(1)
}

fn map_code(code: &str, message: &str) -> AgentError {
    let parsed = match code {
        "AI_MODEL_MISSING" => AgentErrorCode::AiModelMissing,
        "AI_MODEL_CORRUPT" => AgentErrorCode::AiModelCorrupt,
        "AI_TIMEOUT" => AgentErrorCode::AiTimeout,
        "AI_CANCELLED" => AgentErrorCode::AiCancelled,
        "AI_UNAVAILABLE" => AgentErrorCode::AiUnavailable,
        "INVALID_INPUT" => AgentErrorCode::InvalidInput,
        other => {
            tracing::error!(operation = "wally_sidecar", code = other);
            AgentErrorCode::Internal
        }
    };
    if message.is_empty() {
        AgentError::new(parsed)
    } else {
        AgentError::with_hint(parsed, message.chars().take(200).collect::<String>())
    }
}

fn sidecar_gone() -> AgentError {
    AgentError::with_hint(
        AgentErrorCode::AiUnavailable,
        "The model process stopped. Restart Billify to start it again.",
    )
}

/// Write the embedded bridge script to a per-process temp file.
fn write_script() -> Result<PathBuf, AgentError> {
    let dir = std::env::temp_dir().join("billify-wally");
    std::fs::create_dir_all(&dir).map_err(|_| AgentError::new(AgentErrorCode::Internal))?;
    let path = dir.join("wally_bridge.py");
    // Rewrite each start so an upgraded app never runs a stale bridge.
    std::fs::write(&path, BRIDGE_SCRIPT).map_err(|_| AgentError::new(AgentErrorCode::Internal))?;
    Ok(path)
}

impl SidecarEngine {
    pub fn new(models_dir: PathBuf) -> Self {
        Self {
            models_dir,
            tier: Mutex::new(None),
            process: Mutex::new(None),
        }
    }

    /// Locate installed weights for the requested tier.
    fn model_path(&self, tier: ModelTier) -> Option<PathBuf> {
        let name = match tier {
            ModelTier::E2b => "gemma-4-E2B-it.litertlm",
            ModelTier::E4b => "gemma-4-E4B-it.litertlm",
        };
        let candidate = self.models_dir.join(name);
        candidate.is_file().then_some(candidate)
    }

    fn record_tier(&self, tier: ModelTier, path: PathBuf) {
        if let Ok(mut held) = self.tier.lock() {
            *held = Some((tier, path));
        }
    }
}

impl ModelEngine for SidecarEngine {
    fn kind(&self) -> EngineKind {
        EngineKind::Litert
    }

    fn capability(&self) -> EngineCapability {
        EngineCapability {
            reasoning_channel: true,
            ..EngineCapability::text_only(EngineKind::Litert)
        }
    }

    fn probe(&self) -> EngineProbe {
        let any = [ModelTier::E2b, ModelTier::E4b]
            .into_iter()
            .any(|tier| self.model_path(tier).is_some());
        if !any {
            return EngineProbe::NeedsModel;
        }
        // The bridge is spawned lazily; availability is only certain once a
        // request runs, so the probe stays honest about that.
        EngineProbe::Ready {
            backend: "litert-lm".into(),
        }
    }

    fn list_models(&self) -> Vec<ModelInfo> {
        [ModelTier::E2b, ModelTier::E4b]
            .into_iter()
            .map(|tier| ModelInfo {
                tier,
                state: if self.model_path(tier).is_some() {
                    ModelState::Ready
                } else {
                    ModelState::NotInstalled
                },
                size_bytes: tier.approx_size_bytes().to_string(),
                peak_ram_bytes: tier.approx_peak_ram_bytes().to_string(),
                backends: vec!["cpu".into()],
                requires_confirmation: tier == ModelTier::E4b,
                progress_percent: None,
                terms_accepted: true,
                developer_visible: cfg!(billify_dev),
            })
            .collect()
    }

    fn chat(
        &self,
        request: ChatRequest,
        sink: ChunkSink,
        cancel: Cancellation,
    ) -> Result<ChatResult, AgentError> {
        // Prefer the configured tier, falling back to whichever bundle exists.
        let requested = if request.model.contains("e4b") {
            ModelTier::E4b
        } else {
            ModelTier::E2b
        };
        let (tier, path) = self
            .model_path(requested)
            .map(|path| (requested, path))
            .or_else(|| {
                [ModelTier::E4b, ModelTier::E2b]
                    .into_iter()
                    .find_map(|tier| self.model_path(tier).map(|path| (tier, path)))
            })
            .ok_or_else(|| AgentError::new(AgentErrorCode::AiModelMissing))?;
        self.record_tier(tier, path.clone());

        let mut guard = self
            .process
            .lock()
            .map_err(|_| AgentError::new(AgentErrorCode::Internal))?;

        // Restart the child if it exited between turns, for example after an
        // out-of-memory kill.
        let needs_restart = guard
            .as_mut()
            .is_some_and(|bridge| !matches!(bridge.child.try_wait(), Ok(None)));
        if needs_restart && let Some(mut bridge) = guard.take() {
            bridge.shutdown();
        }
        if guard.is_none() {
            *guard = Some(Bridge::start(&path, request.max_output_tokens)?);
        }
        let bridge = guard
            .as_mut()
            .ok_or_else(|| AgentError::new(AgentErrorCode::Internal))?;
        bridge.send(&request, &sink, &cancel)
    }
}

impl Drop for SidecarEngine {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.process.lock()
            && let Some(mut bridge) = guard.take()
        {
            bridge.shutdown();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_flattening_keeps_order_and_labels() {
        let prompt = build_prompt(
            "and the rest?",
            &[
                json!({"role": "user", "text": "hi"}),
                json!({"role": "assistant", "text": "hello"}),
            ],
        );
        assert!(prompt.starts_with("Conversation so far:"));
        let user = prompt.find("user: hi").unwrap();
        let assistant = prompt.find("assistant: hello").unwrap();
        assert!(user < assistant);
        assert!(prompt.ends_with("and the rest?"));
    }

    #[test]
    fn empty_history_is_the_bare_prompt() {
        assert_eq!(build_prompt("hello", &[]), "hello");
    }

    #[test]
    fn token_estimate_floor_is_one() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("x"), 1);
    }

    #[test]
    fn probe_reports_needs_model_without_weights() {
        let engine = SidecarEngine::new(std::env::temp_dir().join("billify-wally-absent"));
        assert_eq!(engine.probe(), EngineProbe::NeedsModel);
        assert_eq!(engine.kind(), EngineKind::Litert);
        assert!(
            engine
                .list_models()
                .iter()
                .all(|m| m.state == ModelState::NotInstalled)
        );
    }

    #[test]
    fn probe_finds_an_installed_bundle() {
        let dir = std::env::temp_dir().join(format!("wally-test-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("gemma-4-E2B-it.litertlm"), b"x").unwrap();
        let engine = SidecarEngine::new(dir.clone());
        assert!(matches!(engine.probe(), EngineProbe::Ready { .. }));
        assert_eq!(
            engine
                .list_models()
                .into_iter()
                .find(|m| m.tier == ModelTier::E2b)
                .unwrap()
                .state,
            ModelState::Ready
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unknown_error_codes_do_not_leak_the_raw_code() {
        let error = map_code("SOME_PROVIDER_DETAIL", "boom");
        assert_eq!(error.code, AgentErrorCode::Internal);
        assert!(error.message.contains("could not be completed") || error.hint.is_some());
    }

    #[test]
    fn bridge_script_is_embedded() {
        // The bridge now uses the synchronous call, which was verified against
        // the real runtime; the assertion tracks that decision.
        assert!(BRIDGE_SCRIPT.contains("conversation.send_message(prompt)"));
        assert!(BRIDGE_SCRIPT.contains("litert_lm"));
        assert!(BRIDGE_SCRIPT.contains("os.makedirs(cache_dir"));
    }
}
