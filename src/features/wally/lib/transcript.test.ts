// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it, vi } from "vitest";

// The transcript reducer is pure; no Tauri or React runtime is needed.
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { entryKey, timeLabel, toTranscriptEntry } from "./transcript";
import type { Part } from "@/types/generated/bindings";

const parts: Part[] = [
  { type: "reasoning", text: "Read the message." },
  { type: "tool_call", name: "inspect_record", summary: "Looked at a record" },
  { type: "tool_result", name: "inspect_record", summary: "No live data read", ok: true },
  { type: "text", text: "Hello " },
  { type: "text", text: "world" },
];

describe("toTranscriptEntry", () => {
  it("omits reasoning and consolidates a tool call with its result", () => {
    const entry = toTranscriptEntry("m1", "assistant", parts, "2026-12-12T10:30:00Z");
    expect(entry.text).toBe("Hello world");
    expect(entry).not.toHaveProperty("reasoning");
    expect(entry.activity).toHaveLength(1);
    expect(entry.activity[0]).toMatchObject({
      name: "inspect_record",
      status: "success",
    });
  });

  it("marks a failed tool result as not ok", () => {
    const entry = toTranscriptEntry(
      "m2",
      "assistant",
      [{ type: "tool_result", name: "x", summary: "failed", ok: false }],
      "",
    );
    expect(entry.activity[0].status).toBe("error");
    expect(entry.text).toBe("");
  });

  it("handles an empty part list without throwing", () => {
    const entry = toTranscriptEntry("m3", "user", [], "");
    expect(entry.text).toBe("");

    expect(entry.activity).toEqual([]);
    expect(entry.links).toEqual([]);
    expect(entry.documents).toEqual([]);
    expect(entry.approvals).toEqual([]);
  });

  it("collects typed document and approval references", () => {
    const entry = toTranscriptEntry(
      "m5",
      "assistant",
      [
        {
          type: "document_ref",
          doc_type: "sales_invoice",
          id: "inv-1",
          version: 2,
          title: "INV-0001",
        },
        {
          type: "approval_ref",
          approval_id: "ap-1",
          action_key: "sales.invoice.issue",
          summary: "Issues INV-0001",
          status: "pending",
          record_type: "sales_invoice",
          record_id: "inv-1",
          record_version: 2,
        },
      ],
      "",
    );
    expect(entry.documents).toEqual([
      { docType: "sales_invoice", id: "inv-1", version: 2, title: "INV-0001" },
    ]);
    expect(entry.approvals).toEqual([
      {
        approvalId: "ap-1",
        actionKey: "sales.invoice.issue",
        summary: "Issues INV-0001",
        status: "pending",
        recordType: "sales_invoice",
        recordId: "inv-1",
        recordVersion: 2,
      },
    ]);
    expect(entry.text).toBe("");
  });

  it("renders untrusted text as text, never HTML", () => {
    const entry = toTranscriptEntry(
      "m6",
      "assistant",
      [
        {
          type: "document_ref",
          doc_type: "sales_invoice",
          id: "inv-1",
          title: '<script>alert("x")</script>',
        },
      ],
      "",
    );
    expect(entry.documents[0].title).toBe('<script>alert("x")</script>');
  });

  it("collects document deep links separately from activity", () => {
    const entry = toTranscriptEntry(
      "m4",
      "assistant",
      [
        {
          type: "deep_link",
          label: "QT-0001",
          href: "/sales/q-1?confirmIssue=1",
        },
        { type: "deep_link", href: "/sales/q-1?confirmIssue=1", label: "Duplicate" },
        { type: "deep_link", href: "//example.org", label: "External" },
        { type: "deep_link", href: "/\\example.org", label: "External" },
      ],
      "",
    );
    expect(entry.links).toEqual([
      { label: "QT-0001", href: "/sales/q-1?confirmIssue=1" },
    ]);
    expect(entry.text).toBe("");
  });
});

describe("entryKey", () => {
  it("is stable and distinguishes suffixes", () => {
    expect(entryKey("abc")).toBe("abc");
    expect(entryKey("abc", "draft")).toBe("abc:draft");
    expect(entryKey("abc")).not.toBe(entryKey("abc", "draft"));
  });
});

describe("timeLabel", () => {
  it("returns an empty label for an invalid or absent timestamp", () => {
    expect(timeLabel("")).toBe("");
    expect(timeLabel("not-a-date")).toBe("");
  });

  it("formats a valid timestamp", () => {
    expect(timeLabel("2026-12-12T10:30:00Z")).not.toBe("");
  });
});
