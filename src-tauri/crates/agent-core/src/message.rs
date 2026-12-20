// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Chat message model.
//!
//! This is the persisted and streamed shape. It is deliberately *not* the
//! `ai`-SDK `UIMessage`: the store must stay stable across frontend library
//! upgrades, and the adapter lives in the frontend.

use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    User,
    Assistant,
}

impl Role {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "user" => Some(Self::User),
            "assistant" => Some(Self::Assistant),
            _ => None,
        }
    }
}

/// One ordered piece of a message. Stored as JSON, streamed as deltas.
///
/// Phase 1 only emits `Text`, `Reasoning` and `Error` from real engines; the
/// stub engine also emits `ToolCall`/`ToolResult` so the activity UI is
/// exercised before tools are enabled for real (AGENT-ROADMAP A6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Part {
    Text {
        text: String,
    },
    /// A separate thought channel. Never rendered as the answer.
    Reasoning {
        text: String,
    },
    /// A narration line for an action the agent took or considered.
    ToolCall {
        name: String,
        /// Human-readable summary; never raw JSON in the UI.
        summary: String,
    },
    ToolResult {
        name: String,
        summary: String,
        ok: bool,
    },
    /// A document the user can open in the app (created draft, conversion
    /// target, or a pending issue request). The agent never follows it; only
    /// the user's click navigates.
    DeepLink {
        label: String,
        href: String,
    },
    /// A previewable document produced by Rust from a tool result. The model
    /// cannot set this: Rust validates the record exists and is readable by the
    /// signed-in user, and only React text is rendered from it.
    DocumentRef {
        doc_type: String,
        id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        version: Option<u32>,
        title: String,
    },
    /// An approval card created by Rust when a write needs the user's consent.
    ApprovalRef {
        approval_id: String,
        action_key: String,
        summary: String,
        status: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        record_type: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        record_id: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        record_version: Option<u32>,
    },
}

impl Part {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text { text: text.into() }
    }

    pub fn reasoning(text: impl Into<String>) -> Self {
        Self::Reasoning { text: text.into() }
    }

    /// Concatenated text parts only, for persistence summaries and copy.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text { text } => Some(text),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Message {
    pub id: String,
    pub role: Role,
    pub parts: Vec<Part>,
    /// Engine id that produced this message (`stub`, `litert`, `external`).
    pub engine: String,
    /// Model identifier, for example `gemma-4-e2b`.
    pub model: String,
    pub created_at: String,
}

impl Message {
    /// Plain text of the message (text parts joined). Used for titles.
    pub fn plain_text(&self) -> String {
        self.parts
            .iter()
            .filter_map(Part::as_text)
            .collect::<Vec<_>>()
            .join("")
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum ChatEffort {
    Fast,
    #[default]
    Balanced,
    Deep,
}

impl ChatEffort {
    pub fn output_tokens(self) -> u32 {
        match self {
            Self::Fast => 384,
            Self::Balanced => 1024,
            Self::Deep => 1536,
        }
    }
}

/// Request handed to an engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ChatRequest {
    /// Prior turns plus the new user turn, oldest first.
    pub messages: Vec<Message>,
    pub model: String,
    /// BCP-47-ish tag. Phase 1 supports `en` and `hi` only.
    pub locale: String,
    pub max_output_tokens: u32,
    #[serde(default)]
    pub effort: ChatEffort,
    /// Tools the model may propose. Empty means plain chat.
    #[serde(default)]
    pub tools: Vec<ToolSchema>,
}

impl ChatRequest {
    /// Clamp to the supported locales so a bad tag never reaches a prompt.
    pub fn normalized_locale(&self) -> &'static str {
        match self.locale.as_str() {
            "hi" => "hi",
            _ => "en",
        }
    }

    /// Drop oldest turns until the estimated prompt fits the budget.
    ///
    /// Deliberately crude (characters per token) because phase 1 has no
    /// tokenizer in Rust; it is a guard against unbounded history, not a
    /// precision feature. The system prompt and the newest turn are always kept.
    pub fn truncated(&self, budget_tokens: u32) -> ChatRequest {
        const CHARS_PER_TOKEN: usize = 4;
        let budget_chars = budget_tokens as usize * CHARS_PER_TOKEN;
        let mut kept: Vec<Message> = Vec::new();
        let mut used = 0usize;
        for message in self.messages.iter().rev() {
            let cost: usize = message.parts.iter().map(part_cost).sum();
            // Always keep the newest message even if it alone exceeds budget.
            if used + cost > budget_chars && !kept.is_empty() {
                break;
            }
            used += cost;
            kept.push(message.clone());
        }
        kept.reverse();
        ChatRequest {
            messages: kept,
            ..self.clone()
        }
    }
}

fn part_cost(part: &Part) -> usize {
    match part {
        Part::Text { text } | Part::Reasoning { text } => text.chars().count(),
        Part::ToolCall { name, summary } | Part::ToolResult { name, summary, .. } => {
            name.chars().count() + summary.chars().count()
        }
        Part::DeepLink { label, href } => label.chars().count() + href.chars().count(),
        Part::DocumentRef {
            doc_type,
            id,
            version,
            title,
        } => {
            doc_type.chars().count()
                + id.chars().count()
                + title.chars().count()
                + version.map_or(0, |_| 4)
        }
        Part::ApprovalRef {
            approval_id,
            action_key,
            summary,
            status,
            ..
        } => {
            approval_id.chars().count()
                + action_key.chars().count()
                + summary.chars().count()
                + status.chars().count()
        }
    }
}

/// A tool the model may call. Descriptions are user-facing and never contain
/// SQL, paths or URLs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ToolSchema {
    /// Dotted action key, for example `sales.invoice.list`.
    pub name: String,
    /// One-line description of what the tool does and when to use it.
    pub description: String,
    /// JSON Schema for the arguments object, as serialised JSON.
    pub input_schema: String,
}

/// Tool arguments supplied by the model. Never trusted: they go through
/// schema validation and policy before a service is called.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ToolCallProposal {
    pub action_key: String,
    /// Arguments as serialised JSON. Parsed and validated server-side.
    pub arguments: String,
}

/// A single streamed fragment. The UI appends these in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChatChunk {
    /// A fragment of the visible answer.
    Text { delta: String },
    /// A fragment of reasoning/thinking output.
    Reasoning { delta: String },
    /// A narration event for the activity trace.
    Activity { part: Part },
    /// The model proposed a tool call. Untrusted until validated.
    ToolCall { proposal: ToolCallProposal },
    /// Terminal success. Carries usage and timing for the run record.
    Done { usage: TokenUsage },
}

/// Integer token accounting and wall-clock timing for one run.
///
/// `latency_ms` is `u32` because Specta cannot export `u64` safely; 49 days of
/// milliseconds exceeds every real run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, Type)]
pub struct TokenUsage {
    pub prompt_tokens: u32,
    pub output_tokens: u32,
    pub latency_ms: u32,
}

/// Fully assembled result of a run, after the stream completes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct ChatResult {
    pub message: Message,
    pub usage: TokenUsage,
    /// Tool calls the model proposed during this turn. Empty for plain chat.
    #[serde(default)]
    pub proposals: Vec<ToolCallProposal>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(role: Role, text: &str) -> Message {
        Message {
            id: "id".into(),
            role,
            parts: vec![Part::text(text)],
            engine: "stub".into(),
            model: "gemma-4-e2b".into(),
            created_at: "2026-12-12T00:00:00Z".into(),
        }
    }

    #[test]
    fn parts_round_trip_through_json() {
        let parts = vec![
            Part::text("hello"),
            Part::reasoning("thinking"),
            Part::ToolCall {
                name: "lookup_party".into(),
                summary: "Searched parties".into(),
            },
        ];
        let json = serde_json::to_string(&parts).unwrap();
        let back: Vec<Part> = serde_json::from_str(&json).unwrap();
        assert_eq!(parts, back);
        assert!(json.contains("\"type\":\"tool_call\""));
    }

    #[test]
    fn role_parsing_rejects_unknown_values() {
        assert_eq!(Role::parse("user"), Some(Role::User));
        assert_eq!(Role::parse("assistant"), Some(Role::Assistant));
        assert_eq!(Role::parse("system"), None);
        assert_eq!(Role::User.as_str(), "user");
    }

    #[test]
    fn plain_text_ignores_reasoning_and_activity() {
        let mut msg = message(Role::Assistant, "Total is 11800.00");
        msg.parts.push(Part::reasoning("internal"));
        msg.parts.push(Part::ToolResult {
            name: "x".into(),
            summary: "y".into(),
            ok: true,
        });
        assert_eq!(msg.plain_text(), "Total is 11800.00");
    }

    #[test]
    fn unknown_locale_falls_back_to_english() {
        let mut request = ChatRequest {
            messages: vec![message(Role::User, "hi")],
            model: "m".into(),
            locale: "fr".into(),
            effort: ChatEffort::default(),
            max_output_tokens: 64,
            tools: Vec::new(),
        };
        assert_eq!(request.normalized_locale(), "en");
        request.locale = "hi".into();
        assert_eq!(request.normalized_locale(), "hi");
    }

    #[test]
    fn truncation_drops_oldest_turns_and_keeps_the_newest() {
        let mut messages = Vec::new();
        for index in 0..20 {
            messages.push(message(Role::User, &format!("message number {index}")));
        }
        let request = ChatRequest {
            messages,
            model: "m".into(),
            locale: "en".into(),
            effort: ChatEffort::default(),
            max_output_tokens: 64,
            tools: Vec::new(),
        };
        // ~5 tokens per message at 4 chars/token.
        let truncated = request.truncated(32);
        assert!(truncated.messages.len() < request.messages.len());
        assert_eq!(
            truncated.messages.last().unwrap().plain_text(),
            request.messages.last().unwrap().plain_text()
        );
    }

    #[test]
    fn truncation_keeps_the_newest_turn_even_when_over_budget() {
        let request = ChatRequest {
            messages: vec![message(Role::User, &"x".repeat(4000))],
            model: "m".into(),
            locale: "en".into(),
            effort: ChatEffort::default(),
            max_output_tokens: 64,
            tools: Vec::new(),
        };
        assert_eq!(request.truncated(8).messages.len(), 1);
    }

    #[test]
    fn usage_defaults_to_zero_without_floats() {
        let usage = TokenUsage::default();
        assert_eq!(usage.output_tokens, 0);
        assert_eq!(serde_json::to_value(usage).unwrap()["latency_ms"], 0);
    }

    #[test]
    fn document_ref_and_approval_ref_round_trip_as_typed_parts() {
        let parts = vec![
            Part::DocumentRef {
                doc_type: "sales_invoice".into(),
                id: "inv-1".into(),
                version: Some(2),
                title: "INV-1".into(),
            },
            Part::ApprovalRef {
                approval_id: "ap-1".into(),
                action_key: "sales.invoice.issue".into(),
                summary: "Issue INV-1".into(),
                status: "pending".into(),
                record_type: Some("sales_invoice".into()),
                record_id: Some("inv-1".into()),
                record_version: Some(2),
            },
        ];
        let json = serde_json::to_string(&parts).unwrap();
        assert!(json.contains("\"type\":\"document_ref\""));
        assert!(json.contains("\"type\":\"approval_ref\""));
        let back: Vec<Part> = serde_json::from_str(&json).unwrap();
        assert_eq!(parts, back);
    }
}
