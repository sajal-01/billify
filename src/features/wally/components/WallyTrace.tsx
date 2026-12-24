// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { CircleAlert, CircleCheck, Loader, Wrench } from "lucide-react";
import { useTranslation } from "react-i18next";
import {
  Trace,
  TraceCollapsible,
  TraceCollapsibleContent,
  TraceCollapsibleTrigger,
  TraceIcon,
  TraceLine,
  TraceTitle,
} from "@/components/ui/trace";
import type { TranscriptEntry } from "../lib/transcript";

export function WallyTrace({
  entry,
  streaming,
}: {
  entry: TranscriptEntry;
  streaming: boolean;
}) {
  const { t } = useTranslation();
  if (!streaming && !entry.activity.length) return null;

  return (
    <Trace>
      {entry.activity.length ? (
        <TraceCollapsible>
          <TraceCollapsibleTrigger>
            <TraceLine status={streaming ? "running" : undefined}>
              <TraceIcon>
                <Wrench />
              </TraceIcon>
              <TraceTitle>
                {t("wally.trace.steps", { count: entry.activity.length })}
              </TraceTitle>
            </TraceLine>
          </TraceCollapsibleTrigger>
          <TraceCollapsibleContent>
            <Trace>
              {entry.activity.map((step, index) => (
                <TraceLine
                  key={`${step.name}-${index}`}
                  status={
                    step.status === "error"
                      ? "error"
                      : step.status === "running" && streaming
                        ? "running"
                        : undefined
                  }
                >
                  <TraceIcon>
                    {step.status === "error" ? (
                      <CircleAlert />
                    ) : step.status === "success" ? (
                      <CircleCheck />
                    ) : (
                      <Wrench />
                    )}
                  </TraceIcon>
                  <span className="min-w-0 text-xs wrap-break-word">
                    {step.summary}
                  </span>
                </TraceLine>
              ))}
            </Trace>
          </TraceCollapsibleContent>
        </TraceCollapsible>
      ) : (
        <TraceLine status="running" role="status">
          <TraceIcon>
            <Loader className="motion-safe:animate-spin" />
          </TraceIcon>
          <TraceTitle>{t("wally.trace.working")}</TraceTitle>
        </TraceLine>
      )}
    </Trace>
  );
}
