// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Streaming filter that hides tool-call blocks from the visible answer.
//!
//! The model streams tokens. A fenced block may be a tool call (hidden) or an
//! ordinary code snippet (shown). Until a fence closes we do not know which, so
//! the filter holds the block back, then either drops it or releases it whole.
//! Text outside a fence streams immediately with a two-character lookahead so a
//! fence that straddles two deltas is still detected.

use crate::tools::is_tool_block;

const FENCE: &str = "```";

#[derive(Debug, Default)]
pub struct ToolStreamFilter {
    /// Text received but not yet released.
    held: String,
    /// Inside a fenced block.
    in_fence: bool,
}

impl ToolStreamFilter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one delta and return the text that may be shown now.
    pub fn push(&mut self, delta: &str) -> String {
        self.held.push_str(delta);
        let mut out = String::new();
        loop {
            if self.in_fence {
                // A closing fence ends the block. Release it unless it is a tool call.
                let Some(close) = find_closing_fence(&self.held) else {
                    return out;
                };
                let end = close + FENCE.len();
                let block = self.held[..end].to_string();
                self.held = self.held[end..].to_string();
                self.in_fence = false;
                if !is_tool_block(fence_body(&block)) {
                    out.push_str(&block);
                }
            } else {
                match self.held.find(FENCE) {
                    Some(start) => {
                        out.push_str(&self.held[..start]);
                        self.held = self.held[start..].to_string();
                        self.in_fence = true;
                    }
                    None => {
                        // Release everything except a possible partial fence.
                        let safe = self.held.len().saturating_sub(FENCE.len() - 1);
                        if safe == 0 {
                            return out;
                        }
                        if !self.held.is_char_boundary(safe) {
                            return out;
                        }
                        out.push_str(&self.held[..safe]);
                        self.held = self.held[safe..].to_string();
                        return out;
                    }
                }
            }
        }
    }

    /// Flush at end of turn. An unterminated fence is discarded: it is either a
    /// truncated tool call or a broken snippet, and neither should be shown.
    pub fn finish(&mut self) -> String {
        let mut out = String::new();
        if !self.in_fence {
            out.push_str(&self.held);
        }
        self.held.clear();
        self.in_fence = false;
        out
    }
}

fn find_closing_fence(text: &str) -> Option<usize> {
    // Skip the opening fence and an optional language tag.
    let after_open = text.strip_prefix(FENCE)?;
    let body_start = if let Some(rest) = after_open.strip_prefix("json") {
        FENCE.len() + (after_open.len() - rest.len())
    } else if let Some(rest) = after_open.strip_prefix("JSON") {
        FENCE.len() + (after_open.len() - rest.len())
    } else {
        FENCE.len()
    };
    text[body_start..]
        .find(FENCE)
        .map(|index| body_start + index)
}

fn fence_body(block: &str) -> &str {
    let body = block.strip_prefix(FENCE).unwrap_or(block);
    let body = body
        .strip_prefix("json")
        .or_else(|| body.strip_prefix("JSON"))
        .unwrap_or(body);
    body.strip_suffix(FENCE).unwrap_or(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(deltas: &[&str]) -> String {
        let mut filter = ToolStreamFilter::new();
        let mut out = String::new();
        for delta in deltas {
            out.push_str(&filter.push(delta));
        }
        out.push_str(&filter.finish());
        out
    }

    #[test]
    fn a_tool_block_is_never_shown() {
        let out = feed(&[
            "Let me look. ",
            "```json\n{\"tool\": \"parties.list\",",
            " \"arguments\": {}}\n```",
            " Found it.",
        ]);
        assert_eq!(out, "Let me look.  Found it.");
    }

    #[test]
    fn a_normal_answer_is_unchanged() {
        assert_eq!(feed(&["Hello", " there", "."]), "Hello there.");
    }

    #[test]
    fn an_unrelated_code_block_is_shown_whole() {
        let out = feed(&["Here:\n```json\n{\"a\": 1}\n```\nDone."]);
        assert!(out.contains("{\"a\": 1}"));
        assert!(out.ends_with("Done."));
    }

    #[test]
    fn a_fence_split_across_deltas_is_still_detected() {
        let out = feed(&[
            "x ``",
            "`json\n{\"tool\": \"a\", \"arguments\": {}}\n`",
            "`` y",
        ]);
        assert_eq!(out, "x  y");
    }

    #[test]
    fn an_unterminated_fence_is_discarded() {
        assert_eq!(feed(&["text ```json {\"tool\": \"a\""]), "text ");
    }

    #[test]
    fn the_filter_never_panics_on_multibyte_text() {
        let out = feed(&["नमस्ते ", "दुनिया"]);
        assert_eq!(out, "नमस्ते दुनिया");
    }
}
