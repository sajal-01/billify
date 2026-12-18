// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Link } from "react-router";
import { Check, FileText, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import type { DocumentRef, TranscriptEntry } from "../lib/transcript";
import { timeLabel } from "../lib/transcript";
import { WallyTrace } from "./WallyTrace";

export type ApprovalState = {
  id: string;
  action_key: string;
  state: string;
  effect_text: string;
  stale: boolean;
  record_type: string | null;
  record_id: string | null;
  record_version: number | null;
};

/**
 * One transcript row.
 *
 * No avatar gutter: the bubble alignment and colour carry the speaker, which
 * keeps the conversation dense enough to read on a narrow sheet.
 */
export function WallyMessage({
  entry,
  streaming,
  onOpenDocument,
  activeDocumentKey,
  approvals,
  onApprove,
  onReject,
  busyApprovalId,
}: {
  entry: TranscriptEntry;
  streaming: boolean;
  onOpenDocument?: (document: DocumentRef) => void;
  activeDocumentKey?: string | null;
  approvals?: Record<string, ApprovalState>;
  onApprove?: (id: string) => void;
  onReject?: (id: string) => void;
  busyApprovalId?: string | null;
}) {
  const { t } = useTranslation();
  const isUser = entry.role === "user";
  return (
    <div
      className={cn(
        "flex w-full min-w-0 px-1 text-sm",
        isUser && "justify-end",
      )}
    >
      <div
        className={cn(
          "flex min-w-0 max-w-[85%] flex-col gap-1.5",
          isUser && "items-end",
        )}
      >
        {/* Reasoning and activity sit above the answer so the disclosure
            controls never push the message body around. */}
        {!isUser && <WallyTrace entry={entry} streaming={streaming} />}
        <div
          className={cn(
            "min-w-0 rounded-xl px-3 py-2 text-sm leading-relaxed",
            isUser
              ? "bg-primary text-primary-foreground"
              : "bg-muted text-foreground",
          )}
        >
          {entry.text ? (
            <p className="m-0 whitespace-pre-wrap break-words">{entry.text}</p>
          ) : streaming ? (
            <span className="shimmer text-muted-foreground">
              Wally is thinking…
            </span>
          ) : null}
        </div>
        {!isUser && entry.documents.length > 0 && (
          <div className="flex flex-wrap gap-2">
            {entry.documents.map((doc) => {
              const key = `${doc.docType}:${doc.id}`;
              const active = activeDocumentKey === key;
              return (
                <button
                  key={`${key}:${doc.version ?? ""}`}
                  type="button"
                  onClick={() => onOpenDocument?.(doc)}
                  aria-pressed={active}
                  className={cn(
                    "flex min-h-9 max-w-full items-center gap-2 rounded-md border bg-background px-2.5 py-1 text-left text-xs hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none",
                    active && "border-primary ring-1 ring-primary",
                  )}
                >
                  <FileText aria-hidden="true" className="size-3.5 shrink-0 text-muted-foreground" />
                  <span className="flex min-w-0 flex-col">
                    <span className="truncate font-medium">{doc.title}</span>
                    <span className="text-[10px] uppercase text-muted-foreground">
                      {doc.docType.replace(/_/g, " ")}
                    </span>
                  </span>
                </button>
              );
            })}
          </div>
        )}
        {!isUser && entry.approvals.length > 0 && (
          <div className="flex w-full min-w-0 flex-col gap-2">
            {entry.approvals.map((approval) => {
              const live = approvals?.[approval.approvalId];
              const state = live?.state ?? approval.status;
              const summary = live?.effect_text ?? approval.summary;
              const stale = live?.stale ?? false;
              const recordType = live?.record_type ?? approval.recordType;
              const recordId = live?.record_id ?? approval.recordId;
              const recordVersion =
                live?.record_version ?? approval.recordVersion;
              const pending = state === "pending";
              return (
                <div
                  key={approval.approvalId}
                  className="flex min-w-0 flex-col gap-2 rounded-lg border bg-card p-2.5 text-xs"
                >
                  <div className="flex items-center gap-2">
                    <span className="font-semibold">
                      {t("wally.approvals.title")}
                    </span>
                    <span
                      className={cn(
                        "rounded-full px-2 py-0.5 text-[10px] font-medium capitalize",
                        pending
                          ? "bg-amber-100 text-amber-900"
                          : state === "consumed" || state === "approved"
                            ? "bg-emerald-100 text-emerald-900"
                            : "bg-muted text-muted-foreground",
                      )}
                    >
                      {state}
                    </span>
                  </div>
                  <p className="m-0 break-words">{summary}</p>
                  {stale && (
                    <p
                      role="status"
                      className="m-0 rounded bg-amber-100 px-2 py-1 text-[11px] text-amber-900"
                    >
                      {t("wally.approvals.stale")}
                    </p>
                  )}
                  <div className="flex flex-wrap items-center gap-2">
                    {pending && (
                      <>
                        <Button
                          size="sm"
                          onClick={() => onApprove?.(approval.approvalId)}
                          disabled={busyApprovalId === approval.approvalId}
                        >
                          <Check aria-hidden="true" />
                          {t("wally.approvals.approve")}
                        </Button>
                        <Button
                          size="sm"
                          variant="outline"
                          onClick={() => onReject?.(approval.approvalId)}
                          disabled={busyApprovalId === approval.approvalId}
                        >
                          <X aria-hidden="true" />
                          {t("wally.approvals.reject")}
                        </Button>
                      </>
                    )}
                    {recordType && recordId && onOpenDocument && (
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() =>
                          onOpenDocument({
                            docType: recordType,
                            id: recordId,
                            version: recordVersion ?? undefined,
                            title: summary,
                          })
                        }
                      >
                        {t("wally.approvals.review")}
                      </Button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
        {!isUser && entry.links.length > 0 && (
          <div className="flex flex-wrap gap-2">
            {entry.links.map((link) => (
              <Link
                key={`${link.href}:${link.label}`}
                to={link.href}
                className="inline-flex min-h-9 items-center rounded-md border border-border bg-background px-2 py-1 text-xs font-medium text-primary underline underline-offset-2 hover:bg-muted"
              >
                Open {link.label}
              </Link>
            ))}
          </div>
        )}
        {entry.createdAt && (
          <span className="px-1 text-[11px] text-muted-foreground tabular-nums">
            {timeLabel(entry.createdAt)}
          </span>
        )}
      </div>
    </div>
  );
}
