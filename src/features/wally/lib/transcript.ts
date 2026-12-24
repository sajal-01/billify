// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { Part } from "@/types/generated/bindings";

export type DocumentRef = {
  docType: string;
  id: string;
  version?: number;
  title: string;
};

export type ApprovalRef = {
  approvalId: string;
  actionKey: string;
  summary: string;
  status: string;
  recordType?: string;
  recordId?: string;
  recordVersion?: number;
};

export type TranscriptEntry = {
  key: string;
  role: "user" | "assistant";
  text: string;
  activity: {
    name: string;
    summary: string;
    status: "running" | "success" | "error";
  }[];
  /** Documents the user can open (created drafts, conversions, issue requests). */
  links: { label: string; href: string }[];
  /** Typed previewable documents created by Rust from tool results. */
  documents: DocumentRef[];
  /** Approval cards created by Rust when a write needs the user's consent. */
  approvals: ApprovalRef[];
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

  const activity: TranscriptEntry["activity"] = [];
  const links: TranscriptEntry["links"] = [];
  const documents: DocumentRef[] = [];
  const approvals: ApprovalRef[] = [];
  for (const part of parts) {
    switch (part.type) {
      case "text":
        text += part.text;
        break;
      case "reasoning":
        break;
      case "tool_call":
        activity.push({
          name: part.name,
          summary: part.summary,
          status: "running",
        });
        break;
      case "tool_result": {
        const last = activity[activity.length - 1];
        if (last?.name === part.name && last.status === "running")
          activity.pop();
        activity.push({
          name: part.name,
          summary: part.summary,
          status: part.ok ? "success" : "error",
        });
        break;
      }
      case "deep_link":
        if (
          /^\/(?!\/)/.test(part.href) &&
          !/[\\\s]/.test(part.href) &&
          !links.some((link) => link.href === part.href)
        ) {
          links.push({ label: part.label, href: part.href });
        }
        break;
      case "document_ref":
        documents.push({
          docType: part.doc_type,
          id: part.id,
          version: part.version ?? undefined,
          title: part.title,
        });
        break;
      case "approval_ref":
        approvals.push({
          approvalId: part.approval_id,
          actionKey: part.action_key,
          summary: part.summary,
          status: part.status,
          recordType: part.record_type ?? undefined,
          recordId: part.record_id ?? undefined,
          recordVersion: part.record_version ?? undefined,
        });
        break;
    }
  }
  return {
    key,
    role,
    text,

    activity,
    links,
    documents,
    approvals,
    createdAt,
  };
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
