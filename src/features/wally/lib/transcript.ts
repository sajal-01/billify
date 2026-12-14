// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { Part } from "@/types/generated/bindings";

export type TranscriptEntry = {
  key: string;
  role: "user" | "assistant";
  text: string;
  reasoning: string;
  activity: { name: string; summary: string; ok: boolean }[];
  /** Documents the user can open (created drafts, conversions, issue requests). */
  links: { label: string; href: string }[];
  createdAt: string;
};

/**
 * Reduce a persisted or streaming message's parts to a render model.
 *
 * Reasoning and activity never contribute to `text`: the visible answer must be
 * exactly the text parts, matching `Message::plain_text()` on the Rust side.
 */
export function toTranscriptEntry(
  key: string,
  role: "user" | "assistant",
  parts: Part[],
  createdAt: string,
): TranscriptEntry {
  let text = "";
  let reasoning = "";
  const activity: TranscriptEntry["activity"] = [];
  const links: TranscriptEntry["links"] = [];
  for (const part of parts) {
    switch (part.type) {
      case "text":
        text += part.text;
        break;
      case "reasoning":
        reasoning += part.text;
        break;
      case "tool_call":
        activity.push({ name: part.name, summary: part.summary, ok: true });
        break;
      case "tool_result":
        activity.push({ name: part.name, summary: part.summary, ok: part.ok });
        break;
      case "deep_link":
        links.push({ label: part.label, href: part.href });
        break;
    }
  }
  return { key, role, text, reasoning, activity, links, createdAt };
}

/** Cheap stable key for a streaming delta sequence. */
export function entryKey(messageId: string, suffix = ""): string {
  return suffix ? `${messageId}:${suffix}` : messageId;
}

/** Time-only label; the app formats dates elsewhere with `formatDate`. */
export function timeLabel(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  // Older turns stored the engine's placeholder epoch timestamp; showing
  // 12:00 AM would be worse than showing no time at all.
  if (date.getFullYear() < 2000) return "";
  return date.toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
  });
}
