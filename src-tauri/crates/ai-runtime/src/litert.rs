// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Windows and 64-bit Android CPU adapter for the pinned LiteRT-LM 0.20.1 C ABI.
//! Only tool declarations cross the ABI: no executor or callback is registered.

use crate::{Cancellation, ChunkSink, ModelEngine};
use agent_core::{
    AgentError, AgentErrorCode, ChatChunk, ChatRequest, ChatResult, EngineCapability, EngineKind,
    EngineProbe, Message, ModelInfo, Part, Role, TokenUsage, ToolCallProposal, ToolSchema, new_id,
    prompt::WALLY_SYSTEM_PROMPT_V3,
};
#[cfg(target_os = "android")]
use libloading::os::unix::Library;
#[cfg(windows)]
use libloading::os::windows::{
    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, Library,
};
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    path::{Path, PathBuf},
    ptr::{self, NonNull},
    sync::{Mutex, mpsc},
    time::{Duration, Instant},
};

type Raw = *mut c_void;
type Str = *const c_char;
type Out = *mut Raw;
type Status = c_int;
type Delete = unsafe extern "C" fn(Raw);

macro_rules! api {
    ($($name:ident: $ty:ty),+ $(,)?) => {
        struct Api { $($name: $ty,)+ _library: Library }
        impl Api {
            fn open(path: &Path) -> Result<Self, AgentError> {
                #[cfg(windows)]
                if !path.is_absolute() { return Err(unavailable("The packaged LiteRT-LM runtime was not found.")); }
                // Only the installer resource directory and System32 can resolve dependencies.
                #[cfg(target_os = "android")]
                let library = unsafe { Library::new("liblitert-lm.so") }
                    .map_err(|_| unavailable("Android could not load the packaged LiteRT-LM runtime."))?;
                #[cfg(target_os = "android")]
                let _ = path;
                #[cfg(windows)]
                let library = unsafe { Library::load_with_flags(path, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32) }
                    .map_err(|_| unavailable("The packaged LiteRT-LM runtime could not be loaded."))?;
                Ok(Self { $($name: *unsafe { library.get::<$ty>(concat!("litert_lm_", stringify!($name), "\0").as_bytes()) }
                    .map_err(|_| unavailable("The packaged LiteRT-LM runtime has an incompatible ABI."))?,)+ _library: library })
            }
        }
    };
}

api! {
    engine_settings_create: unsafe extern "C" fn(Str, Str, Str, Str, Out) -> Status,
    engine_settings_delete: Delete,
    engine_settings_set_max_num_tokens: unsafe extern "C" fn(Raw, c_int) -> Status,
    engine_settings_set_cache_dir: unsafe extern "C" fn(Raw, Str) -> Status,
    engine_create: unsafe extern "C" fn(Raw, Out) -> Status,
    engine_delete: Delete,
    session_config_create: unsafe extern "C" fn(Out) -> Status,
    session_config_delete: Delete,
    session_config_set_max_output_tokens: unsafe extern "C" fn(Raw, c_int) -> Status,
    conversation_config_create: unsafe extern "C" fn(Out) -> Status,
    conversation_config_delete: Delete,
    conversation_config_set_session_config: unsafe extern "C" fn(Raw, Raw) -> Status,
    conversation_config_set_system_message: unsafe extern "C" fn(Raw, Str) -> Status,
    conversation_config_set_tools: unsafe extern "C" fn(Raw, Str) -> Status,
    thinking_config_create: unsafe extern "C" fn(Out) -> Status,
    thinking_config_delete: Delete,
    thinking_config_set_enable_thinking: unsafe extern "C" fn(Raw, bool) -> Status,
    conversation_config_set_thinking_config: unsafe extern "C" fn(Raw, Raw) -> Status,
    conversation_create: unsafe extern "C" fn(Raw, Raw, Out) -> Status,
    conversation_delete: Delete,
    conversation_send_message: unsafe extern "C" fn(Raw, Str, Str, Raw, Out) -> Status,
    conversation_cancel_process: unsafe extern "C" fn(Raw) -> Status,
    json_response_get_string: unsafe extern "C" fn(Raw, *mut Str) -> Status,
    json_response_delete: Delete,
}

fn unavailable(hint: &str) -> AgentError {
    AgentError::with_hint(AgentErrorCode::AiUnavailable, hint)
}

fn check(status: Status, step: &'static str) -> Result<(), AgentError> {
    if status == 0 {
        return Ok(());
    }
    tracing::warn!(status, step, "LiteRT-LM operation failed");
    Err(unavailable(step))
}

fn string(text: &str) -> Result<CString, AgentError> {
    CString::new(text).map_err(|_| AgentError::new(AgentErrorCode::InvalidInput))
}

struct Handle(NonNull<c_void>, Delete);
impl Handle {
    fn new(
        delete: Delete,
        step: &'static str,
        create: impl FnOnce(Out) -> Status,
    ) -> Result<Self, AgentError> {
        let mut out = ptr::null_mut();
        check(create(&mut out), step)?;
        Ok(Self(
            NonNull::new(out).ok_or_else(|| unavailable(step))?,
            delete,
        ))
    }
    fn raw(&self) -> Raw {
        self.0.as_ptr()
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { (self.1)(self.raw()) }
    }
}

#[cfg(windows)]
const CONTEXT_TOKENS: u32 = 8192;
#[cfg(target_os = "android")]
const CONTEXT_TOKENS: u32 = 4096;
#[cfg(target_os = "android")]
const MAX_OUTPUT_TOKENS: u32 = 512;
#[cfg(windows)]
const MAX_OUTPUT_TOKENS: u32 = 1536;

struct Loaded {
    // Drop the engine before unloading the library containing its destructor.
    engine: Handle,
    api: Api,
    ready: bool,
}
// SAFETY: the engine is accessed serially under `LiteRtEngine::loaded`; native
// inference and deletion do not overlap. Only the documented cancellation API
// accesses a live conversation from a second thread.
unsafe impl Send for Loaded {}

pub struct LiteRtEngine {
    dll: PathBuf,
    model: PathBuf,
    loaded: Mutex<Option<Loaded>>,
    failure: Mutex<Option<String>>,
}

impl LiteRtEngine {
    pub fn new(dll: PathBuf, model: PathBuf) -> Self {
        Self {
            dll,
            model,
            loaded: Mutex::new(None),
            failure: Mutex::new(None),
        }
    }

    fn load(&self) -> Result<Loaded, AgentError> {
        let api = Api::open(&self.dll)?;
        let model = string(
            self.model
                .to_str()
                .ok_or_else(|| unavailable("Invalid model path."))?,
        )?;
        let cache = self
            .model
            .parent()
            .ok_or_else(|| unavailable("Invalid model path."))?
            .join("cache");
        std::fs::create_dir_all(&cache)
            .map_err(|_| unavailable("Could not create the model cache."))?;
        let cache = string(
            cache
                .to_str()
                .ok_or_else(|| unavailable("Invalid model cache path."))?,
        )?;
        // SAFETY: pointers are C strings and the settings and engine use the same loaded ABI.
        unsafe {
            let settings = Handle::new(
                api.engine_settings_delete,
                "Could not create LiteRT model settings.",
                |out| {
                    (api.engine_settings_create)(
                        model.as_ptr(),
                        c"cpu".as_ptr(),
                        ptr::null(),
                        ptr::null(),
                        out,
                    )
                },
            )?;
            check(
                (api.engine_settings_set_max_num_tokens)(settings.raw(), CONTEXT_TOKENS as c_int),
                "Could not set the model context budget.",
            )?;
            check(
                (api.engine_settings_set_cache_dir)(settings.raw(), cache.as_ptr()),
                "Could not configure the model cache.",
            )?;
            let engine = Handle::new(
                api.engine_delete,
                "LiteRT-LM could not load the selected model.",
                |out| (api.engine_create)(settings.raw(), out),
            )?;
            drop(settings);
            Ok(Loaded {
                engine,
                api,
                ready: false,
            })
        }
    }

    fn generate(&self, request: &ChatRequest, cancel: &Cancellation) -> Result<Value, AgentError> {
        let mut held = loop {
            cancel.check()?;
            match self.loaded.try_lock() {
                Ok(held) => break held,
                Err(std::sync::TryLockError::WouldBlock) => {
                    std::thread::sleep(Duration::from_millis(25))
                }
                Err(_) => return Err(unavailable("The model worker stopped.")),
            }
        };
        let result: Result<Value, AgentError> = (|| {
            if held.is_none() {
                *held = Some(self.load()?);
            }
            cancel.check()?;
            let loaded = held.as_mut().expect("model loaded above");
            let result = loaded.generate(request, cancel)?;
            loaded.ready = true;
            Ok(result)
        })();
        if let Ok(mut failure) = self.failure.lock() {
            match &result {
                Ok(_) => *failure = None,
                Err(error) if error.code != AgentErrorCode::AiCancelled => {
                    *failure = error.hint.clone()
                }
                _ => {}
            }
        }
        result
    }
}

impl Loaded {
    fn generate(&self, request: &ChatRequest, cancel: &Cancellation) -> Result<Value, AgentError> {
        let api = &self.api;
        let tools = string(&declarations(&request.tools).to_string())?;
        let system = string(&format!(
            "{WALLY_SYSTEM_PROMPT_V3}\nUse native functions for live tasks. For invoice issue, call the offered issue function so Rust checks approval. Report a successful draft or pending approval and stop. Never repeat an action. Once lookups return the party and item IDs, use them to finish the requested task."
        ))?;
        let output_tokens = request.max_output_tokens.clamp(1, MAX_OUTPUT_TOKENS);
        // Reserve room for the native template, system prompt, declarations and reply.
        let overhead = (system.as_bytes().len() + tools.as_bytes().len()).div_ceil(3) as u32 + 256;
        let available = CONTEXT_TOKENS.saturating_sub(output_tokens + overhead);
        let history_budget = if request.effort == agent_core::ChatEffort::Fast {
            available.min(1600)
        } else {
            available
        };
        let prompt = pack_prompt(request, history_budget)?;
        let message =
            string(&json!({"role":"user","content":[{"type":"text","text":prompt}]}).to_string())?;
        // SAFETY: all handles are owned here, and the cancellation thread is
        // joined before the conversation or library may be destroyed.
        unsafe {
            let session = Handle::new(
                api.session_config_delete,
                "Could not create LiteRT session settings.",
                |out| (api.session_config_create)(out),
            )?;
            check(
                (api.session_config_set_max_output_tokens)(session.raw(), output_tokens as c_int),
                "Could not set the generation budget.",
            )?;
            let config = Handle::new(
                api.conversation_config_delete,
                "Could not create LiteRT conversation settings.",
                |out| (api.conversation_config_create)(out),
            )?;
            check(
                (api.conversation_config_set_session_config)(config.raw(), session.raw()),
                "Could not configure the LiteRT session.",
            )?;
            check(
                (api.conversation_config_set_system_message)(config.raw(), system.as_ptr()),
                "Could not set the system prompt.",
            )?;
            let thinking = Handle::new(
                api.thinking_config_delete,
                "Could not create LiteRT thinking settings.",
                |out| (api.thinking_config_create)(out),
            )?;
            check(
                (api.thinking_config_set_enable_thinking)(
                    thinking.raw(),
                    request.effort == agent_core::ChatEffort::Deep,
                ),
                "Could not set LiteRT thinking mode.",
            )?;
            check(
                (api.conversation_config_set_thinking_config)(config.raw(), thinking.raw()),
                "Could not configure LiteRT thinking mode.",
            )?;
            if !request.tools.is_empty() {
                check(
                    (api.conversation_config_set_tools)(config.raw(), tools.as_ptr()),
                    "Could not declare the billing tools.",
                )?;
            }
            let conversation = Handle::new(
                api.conversation_delete,
                "Could not create the LiteRT conversation.",
                |out| (api.conversation_create)(self.engine.raw(), config.raw(), out),
            )?;
            cancel.check()?;
            let (done, stop) = mpsc::channel::<()>();
            let address = conversation.raw().expose_provenance();
            let cancel_process = api.conversation_cancel_process;
            let response = std::thread::scope(|scope| {
                scope.spawn(move || {
                    while let Err(mpsc::RecvTimeoutError::Timeout) =
                        stop.recv_timeout(Duration::from_millis(25))
                    {
                        if cancel.is_cancelled() {
                            let _ = cancel_process(ptr::with_exposed_provenance_mut(address));
                        }
                    }
                });
                let response = Handle::new(
                    api.json_response_delete,
                    "LiteRT-LM generation failed.",
                    |out| {
                        (api.conversation_send_message)(
                            conversation.raw(),
                            message.as_ptr(),
                            ptr::null(),
                            ptr::null_mut(),
                            out,
                        )
                    },
                );
                drop(done);
                response
            });
            cancel.check()?;
            let response = response?;
            let mut text = ptr::null();
            check(
                (api.json_response_get_string)(response.raw(), &mut text),
                "Could not read the LiteRT response.",
            )?;
            if text.is_null() {
                return Err(unavailable("LiteRT returned an empty response."));
            }
            serde_json::from_slice(CStr::from_ptr(text).to_bytes())
                .map_err(|_| unavailable("LiteRT returned an invalid response."))
        }
    }
}

fn pack_prompt(request: &ChatRequest, budget: u32) -> Result<String, AgentError> {
    let (latest, history) = request
        .messages
        .split_last()
        .ok_or_else(|| AgentError::new(AgentErrorCode::InvalidInput))?;
    let latest = format!("Latest message or tool results:\n{}", latest.plain_text());
    // Estimate only serialized text. UI-only parts (links, approvals, tool
    // trace) should not crowd actual conversation history out of the prompt.
    let mut remaining = (budget as usize * 3).saturating_sub(latest.len());
    let mut kept = Vec::new();
    for turn in history.iter().rev().filter(|turn| turn.engine != "system") {
        let text = turn.plain_text();
        if text.is_empty() {
            continue;
        }
        let row = format!("{}: {text}\n", turn.role.as_str());
        if row.len() > remaining {
            break;
        }
        remaining -= row.len();
        kept.push(row);
    }
    let mut prompt = String::new();
    for row in kept.into_iter().rev() {
        prompt.push_str(&row);
    }
    prompt.push_str(&latest);
    Ok(prompt)
}

fn declarations(tools: &[ToolSchema]) -> Value {
    json!(tools.iter().map(|tool| json!({"type":"function", "function": {
        "name":native_name(&tool.name), "description":tool.description, "parameters":serde_json::from_str::<Value>(&tool.input_schema).expect("registered tool schema")
    }})).collect::<Vec<_>>())
}

fn native_name(action: &str) -> String {
    action.replace('.', "_")
}

fn proposals(response: &Value, tools: &[ToolSchema]) -> Result<Vec<ToolCallProposal>, AgentError> {
    let Some(calls) = response.get("tool_calls") else {
        return Ok(Vec::new());
    };
    let invalid = || {
        AgentError::with_hint(
            AgentErrorCode::InvalidInput,
            "Wally proposed an invalid or unoffered billing tool.",
        )
    };
    let calls = calls.as_array().ok_or_else(invalid)?;
    if calls.len() > 4 {
        return Err(invalid());
    }
    calls
        .iter()
        .map(|call| {
            let function = &call["function"];
            let name = function["name"].as_str().ok_or_else(invalid)?;
            let args = function["arguments"].as_object().ok_or_else(invalid)?;
            let mut matching = tools.iter().filter(|tool| native_name(&tool.name) == name);
            let tool = matching.next().ok_or_else(invalid)?;
            if matching.next().is_some() {
                return Err(invalid());
            }
            Ok(ToolCallProposal {
                action_key: tool.name.clone(),
                arguments: json!(args).to_string(),
            })
        })
        .collect()
}

impl ModelEngine for LiteRtEngine {
    fn kind(&self) -> EngineKind {
        EngineKind::Litert
    }
    fn capability(&self) -> EngineCapability {
        EngineCapability {
            tools: true,
            streaming: false,
            reasoning_channel: false,
            max_context_tokens: Some(CONTEXT_TOKENS),
            ..EngineCapability::text_only(EngineKind::Litert)
        }
    }
    fn probe(&self) -> EngineProbe {
        if !self.model.is_file() {
            return EngineProbe::NeedsModel;
        }
        #[cfg(windows)]
        if !self.dll.is_file() {
            return EngineProbe::Unavailable {
                reason: "The packaged LiteRT-LM runtime is missing.".into(),
            };
        }
        if let Some(reason) = self.failure.lock().ok().and_then(|f| f.clone()) {
            return EngineProbe::Unavailable { reason };
        }
        if self
            .loaded
            .try_lock()
            .is_ok_and(|held| held.as_ref().is_some_and(|model| model.ready))
        {
            return EngineProbe::Ready {
                backend: "LiteRT-LM CPU".into(),
            };
        }
        EngineProbe::Unavailable {
            reason: "The installed model loads on the first chat request.".into(),
        }
    }
    fn list_models(&self) -> Vec<ModelInfo> {
        Vec::new()
    }
    fn chat(
        &self,
        request: ChatRequest,
        sink: ChunkSink,
        cancel: Cancellation,
    ) -> Result<ChatResult, AgentError> {
        let start = Instant::now();
        let reply = self.generate(&request, &cancel)?;
        cancel.check()?;
        let proposals = proposals(&reply, &request.tools)?;
        let text: String = reply["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| item["text"].as_str())
            .collect();
        if text.trim().is_empty() && proposals.is_empty() {
            return Err(unavailable(
                "LiteRT returned no answer or billing tool call.",
            ));
        }
        let mut parts = Vec::new();
        if !text.is_empty() && proposals.is_empty() {
            sink(ChatChunk::Text {
                delta: text.clone(),
            });
            parts.push(Part::text(text));
        }
        for proposal in &proposals {
            sink(ChatChunk::ToolCall {
                proposal: proposal.clone(),
            });
        }
        let usage = TokenUsage {
            latency_ms: u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX),
            ..TokenUsage::default()
        };
        sink(ChatChunk::Done { usage });
        Ok(ChatResult {
            message: Message {
                id: new_id(),
                role: Role::Assistant,
                parts,
                engine: self.kind().id().into(),
                model: request.model,
                created_at: chrono::Utc::now().to_rfc3339(),
            },
            usage,
            proposals,
        })
    }
}

#[cfg(test)]
mod prompt_tests {
    use super::*;

    fn turn(text: &str, engine: &str) -> Message {
        Message {
            id: new_id(),
            role: Role::User,
            parts: vec![Part::text(text)],
            engine: engine.into(),
            model: String::new(),
            created_at: String::new(),
        }
    }

    #[test]
    fn preserves_latest_task_and_budget_for_visible_history() {
        let mut recent = turn("Recent history", "user");
        recent.parts.push(Part::ToolResult {
            name: "lookup".into(),
            summary: "not sent to the model".repeat(50),
            ok: true,
        });
        let request = ChatRequest {
            messages: vec![
                turn(&"old history".repeat(100), "user"),
                recent,
                turn("Stale tool output", "system"),
                turn("Latest task", "system"),
            ],
            model: String::new(),
            locale: "en".into(),
            max_output_tokens: 384,
            effort: Default::default(),
            tools: Vec::new(),
        };
        let prompt = pack_prompt(&request, 24).unwrap();
        assert_eq!(
            prompt,
            "user: Recent history\nLatest message or tool results:\nLatest task"
        );
        assert!(pack_prompt(&request, 0).unwrap().ends_with("Latest task"));
    }
}
