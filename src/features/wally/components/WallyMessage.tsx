// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Link } from "react-router";
import { CircleCheck, CircleHelp, FileText, Link2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemMedia,
  ItemTitle,
} from "@/components/ui/item";
import {
  Trace,
  TraceCollapsible,
  TraceCollapsibleContent,
  TraceCollapsibleTrigger,
  TraceIcon,
  TraceLine,
  TraceTitle,
} from "@/components/ui/trace";
import { cn } from "@/lib/utils";
import type { DocumentRef, TranscriptEntry } from "../lib/transcript";
import { timeLabel } from "../lib/transcript";
import { WallyTrace } from "./WallyTrace";

function CitedAnswer({
  text,
  links,
}: {
  text: string;
  links: TranscriptEntry["links"];
}) {
  const byLabel = new Map(
    links
      .filter(({ label }) => label && label !== "Open document")
      .map((link) => [link.label, link]),
  );
  if (!byLabel.size) return text;
  const labels = [...byLabel.keys()].sort((a, b) => b.length - a.length);
  const pattern = new RegExp(
    `(${labels.map((label) => label.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})`,
    "g",
  );
  return text.split(pattern).map((fragment, index) => {
    const source = byLabel.get(fragment);
    return source ? (
      <Link
        key={index}
        to={source.href}
        className="rounded-sm font-medium text-primary underline decoration-dotted underline-offset-2 focus-visible:outline-2 focus-visible:outline-ring"
      >
        {fragment}
      </Link>
    ) : (
      fragment
    );
  });
}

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
          "flex max-w-[85%] min-w-0 flex-col gap-1.5",
          isUser && "items-end",
        )}
      >
        {!isUser && <WallyTrace entry={entry} streaming={streaming} />}
        {entry.text && (
          <div
            className={cn(
              "min-w-0 rounded-xl px-3 py-2 text-sm leading-relaxed",
              isUser
                ? "bg-primary text-primary-foreground"
                : "bg-muted text-foreground",
            )}
          >
            <p className="m-0 wrap-break-word whitespace-pre-wrap">
              {isUser ? (
                entry.text
              ) : (
                <CitedAnswer text={entry.text} links={entry.links} />
              )}
            </p>
          </div>
        )}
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
                  <FileText
                    aria-hidden="true"
                    className="size-3.5 shrink-0 text-muted-foreground"
                  />
                  <span className="flex min-w-0 flex-col">
                    <span className="truncate font-medium">{doc.title}</span>
                    <span className="text-[10px] text-muted-foreground uppercase">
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
                <Item
                  key={approval.approvalId}
                  size="sm"
                  variant="outline"
                  role="group"
                  aria-label={t("wally.approvals.title")}
                  className="min-w-0 rounded-xl bg-card"
                >
                  <ItemMedia variant="icon">
                    {state === "approved" || state === "consumed" ? (
                      <CircleCheck aria-hidden="true" />
                    ) : (
                      <CircleHelp aria-hidden="true" />
                    )}
                  </ItemMedia>
                  <ItemContent className="min-w-0 basis-40">
                    <ItemTitle>
                      {pending
                        ? t("wally.approvals.title")
                        : t(`wally.approvals.states.${state}`, {
                            defaultValue: state,
                          })}
                    </ItemTitle>
                    <ItemDescription className="line-clamp-none wrap-anywhere">
                      {summary}
                    </ItemDescription>
                    {stale && (
                      <p
                        role="status"
                        className="m-0 text-xs text-muted-foreground"
                      >
                        {t("wally.approvals.stale")}
                      </p>
                    )}
                  </ItemContent>
                  <ItemActions className="ms-auto flex-wrap justify-end">
                    {pending && (
                      <>
                        <Button
                          size="sm"
                          variant="outline"
                          onClick={() => onReject?.(approval.approvalId)}
                          disabled={
                            !onReject || busyApprovalId === approval.approvalId
                          }
                        >
                          {t("wally.approvals.reject")}
                        </Button>
                        <Button
                          size="sm"
                          onClick={() => onApprove?.(approval.approvalId)}
                          disabled={
                            !onApprove ||
                            stale ||
                            busyApprovalId === approval.approvalId
                          }
                        >
                          {t("wally.approvals.approve")}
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
                  </ItemActions>
                </Item>
              );
            })}
          </div>
        )}
        {!isUser && entry.links.length > 0 && (
          <Trace>
            <TraceCollapsible>
              <TraceCollapsibleTrigger>
                <TraceLine>
                  <TraceIcon>
                    <Link2 />
                  </TraceIcon>
                  <TraceTitle>Sources ({entry.links.length})</TraceTitle>
                </TraceLine>
              </TraceCollapsibleTrigger>
              <TraceCollapsibleContent>
                <Trace>
                  {entry.links.map((link) => (
                    <Link key={link.href} to={link.href}>
                      <TraceLine>
                        <TraceIcon>
                          <FileText />
                        </TraceIcon>
                        <TraceTitle>Open {link.label}</TraceTitle>
                      </TraceLine>
                    </Link>
                  ))}
                </Trace>
              </TraceCollapsibleContent>
            </TraceCollapsible>
          </Trace>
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
