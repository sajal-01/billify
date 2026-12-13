// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { RefreshCw } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { appQueryKeys, getDbHealth } from "@/lib/ipc";
import { cn } from "@/lib/utils";

const daysShown = 60;
const dayMs = 86_400_000;
const historyKey = [...appQueryKeys.health(), "daily-history"] as const;
const dayOf = (time: number) => Math.floor(time / dayMs);
const dayFormat = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeZone: "UTC",
});
const checkFormat = new Intl.DateTimeFormat(undefined, {
  dateStyle: "medium",
  timeStyle: "short",
});
type Check = { healthy: boolean; timestamp: number };

const states = {
  passed: { label: "Passed", color: "bg-success" },
  failed: { label: "Failed", color: "bg-destructive" },
  missing: { label: "Not checked", color: "bg-muted-foreground/30" },
};

export function DatabaseHealth() {
  const client = useQueryClient();
  const [openedAt] = useState(() => Date.now());
  const health = useQuery({
    queryKey: historyKey,
    gcTime: Infinity,
    queryFn: async () => {
      const { healthy } = await getDbHealth();
      const timestamp = Date.now();
      const today = dayOf(timestamp);
      const previous = client.getQueryData<Check[]>(historyKey) ?? [];
      return [
        ...previous.filter((check) => {
          const day = dayOf(check.timestamp);
          return day < today && day > today - daysShown;
        }),
        { healthy, timestamp },
      ];
    },
  });
  const latest = health.data?.[health.data.length - 1];
  const today = dayOf(Math.max(openedAt, latest?.timestamp ?? openedAt));
  const checks = new Map(
    health.data
      ?.filter(
        (check) =>
          dayOf(check.timestamp) <= today &&
          dayOf(check.timestamp) > today - daysShown,
      )
      .map((check) => [dayOf(check.timestamp), check]),
  );
  const days = Array.from(
    { length: daysShown },
    (_, index) => today - daysShown + 1 + index,
  );
  const passed = [...checks.values()].filter((check) => check.healthy).length;
  const status = health.isError
    ? "Unavailable"
    : latest
      ? latest.healthy
        ? "Healthy"
        : "Check failed"
      : "Checking…";

  return (
    <section
      className="diagnostic my-0 flex min-w-0 flex-col gap-3"
      aria-label="Database health"
    >
      <div className="flex flex-wrap items-center justify-between gap-x-5 gap-y-2">
        <div className="flex flex-wrap items-center gap-2">
          <span
            aria-hidden="true"
            className={cn(
              "size-2.5 rounded-full",
              health.isError
                ? "bg-warning"
                : latest
                  ? states[latest.healthy ? "passed" : "failed"].color
                  : states.missing.color,
            )}
          />
          <h2 className="m-0 text-base font-semibold">Database health</h2>
          <Badge
            variant={
              health.isError || latest?.healthy === false
                ? "destructive"
                : "secondary"
            }
            role="status"
          >
            {status}
          </Badge>
          <Badge variant="outline">SQLite quick check</Badge>
        </div>
        <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
          <span className="text-sm text-muted-foreground tabular-nums">
            Pass rate:{" "}
            {checks.size
              ? `${Math.round((passed / checks.size) * 100)}% (${passed}/${checks.size})`
              : "—"}
          </span>
          <Button
            variant="outline"
            size="sm"
            disabled={health.isFetching}
            onClick={() => void health.refetch()}
          >
            <RefreshCw data-icon="inline-start" aria-hidden="true" />
            {health.isFetching ? "Refreshing…" : "Refresh"}
          </Button>
        </div>
      </div>
      {health.isError && (
        <p role="alert" className="m-0 text-sm text-destructive">
          Unable to check database health.
        </p>
      )}
      <TooltipProvider>
        <div
          role="group"
          aria-label="Database health by day, oldest to newest"
          className="flex h-7 w-full max-w-5xl gap-px sm:gap-0.5"
        >
          {days.map((day) => {
            const check = checks.get(day);
            const { label, color } =
              states[check ? (check.healthy ? "passed" : "failed") : "missing"];
            const date = dayFormat.format(day * dayMs);
            return (
              <Tooltip key={day}>
                <TooltipTrigger
                  render={<span />}
                  role="img"
                  tabIndex={check ? 0 : -1}
                  aria-label={`${date}: ${label}`}
                  className={cn(
                    "min-w-0 flex-1 rounded-xs focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring",
                    color,
                  )}
                />
                <TooltipContent>
                  {check
                    ? checkFormat.format(check.timestamp)
                    : `${date} (UTC)`}
                  : {label}
                </TooltipContent>
              </Tooltip>
            );
          })}
        </div>
      </TooltipProvider>
      <div className="flex flex-wrap gap-x-4 gap-y-1 text-xs text-muted-foreground">
        {Object.values(states).map(({ label, color }) => (
          <span key={label} className="inline-flex items-center gap-1.5">
            <span
              aria-hidden="true"
              className={cn("h-3 w-1.5 rounded-xs", color)}
            />
            {label}
          </span>
        ))}
      </div>
      <p className="m-0 text-xs text-muted-foreground">
        Last {daysShown} days (UTC). Only the latest check per day in this
        session is shown.
      </p>
    </section>
  );
}
