// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { ChevronRight, CircleAlert, CircleCheck, Search } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import type { TranscriptEntry } from "../lib/transcript";

/**
 * Assistant activity for one turn.
 *
 * Reasoning and any narrated actions live behind a disclosure so the answer
 * stays the primary content. The title shimmers only while streaming.
 */
export function WallyTrace({
  entry,
  streaming,
}: {
  entry: TranscriptEntry;
  streaming: boolean;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const hasReasoning = entry.reasoning.trim().length > 0;
  const hasActivity = entry.activity.length > 0;
  if (!hasReasoning && !hasActivity) return null;

  const label = streaming
    ? t("wally.trace.working")
    : hasActivity
      ? t("wally.trace.steps", { count: entry.activity.length })
      : t("wally.trace.reasoning");

  return (
    <div className="flex min-w-0 flex-col gap-1">
      <Button
        variant="ghost"
        size="sm"
        className="h-7 w-fit gap-1 rounded-md px-1.5 text-xs font-normal text-muted-foreground transition-none hover:bg-transparent hover:text-muted-foreground aria-expanded:bg-transparent dark:hover:bg-transparent"
        aria-expanded={open}
        onClick={() => setOpen((value) => !value)}
      >
        <ChevronRight
          aria-hidden="true"
          className={cn("size-3.5 transition-transform", open && "rotate-90")}
        />
        <span
          className={cn("truncate", streaming && "shimmer text-foreground/80")}
        >
          {label}
        </span>
      </Button>
      {open && (
        <div className="ms-2 flex min-w-0 flex-col gap-2 border-s ps-3 text-xs text-muted-foreground">
          {hasReasoning && (
            <div className="flex flex-col gap-1">
              <span className="font-medium">{t("wally.trace.reasoning")}</span>
              <p className="whitespace-pre-wrap break-words">{entry.reasoning}</p>
            </div>
          )}
          {entry.activity.map((step, index) => (
            <div
              key={`${step.name}-${index}`}
              className="flex items-start gap-1.5"
            >
              {step.name === "inspect_record" ? (
                <Search aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
              ) : step.ok ? (
                <CircleCheck
                  aria-hidden="true"
                  className="mt-0.5 size-3.5 shrink-0"
                />
              ) : (
                <CircleAlert
                  aria-hidden="true"
                  className="mt-0.5 size-3.5 shrink-0 text-destructive"
                />
              )}
              <span className="min-w-0 break-words">{step.summary}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
