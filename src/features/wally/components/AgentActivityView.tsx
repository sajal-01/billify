// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
import { useAgentActivity, useAgentRuns } from "../api/wally-api";

/** Agent Activity view: runs, approvals, outcomes, failures, filter, export. */
export function AgentActivityView() {
  const { t } = useTranslation();
  const activity = useAgentActivity(100);
  const runs = useAgentRuns(null);
  const [filter, setFilter] = useState("all");

  const items = useMemo(() => {
    const all = activity.data ?? [];
    return filter === "all" ? all : all.filter((item) => item.kind === filter);
  }, [activity.data, filter]);

  const exportJson = () => {
    const blob = new Blob([JSON.stringify(items, null, 2)], {
      type: "application/json",
    });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = "billify-agent-activity.json";
    anchor.click();
    URL.revokeObjectURL(url);
  };

  const cancelRun = async (id: string) => {
    await unwrapCommand(commands.agentRunCancel(id, "user"));
    await runs.refetch();
  };

  const resumeRun = async (id: string) => {
    await unwrapCommand(commands.agentRunResume(id));
    await runs.refetch();
  };

  const nextStep = async (id: string) => {
    await unwrapCommand(commands.agentRunNext(id, null));
    await runs.refetch();
    await activity.refetch();
  };

  return (
    <div className="mx-auto flex w-full max-w-4xl flex-col gap-5 p-5">
      <header className="flex flex-wrap items-center justify-between gap-2">
        <h1 className="m-0 text-lg font-semibold">{t("wally.activity.title")}</h1>
        <div className="flex items-center gap-2">
          <Select value={filter} onValueChange={(value) => setFilter(value ?? "all")}>
            <SelectTrigger className="h-8 w-44 text-xs" aria-label={t("wally.activity.filter")}>
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="all">{t("wally.activity.all")}</SelectItem>
              <SelectItem value="agent_executions">{t("wally.activity.executions")}</SelectItem>
              <SelectItem value="agent_approvals">{t("wally.activity.approvals")}</SelectItem>
              <SelectItem value="agent_runs">{t("wally.activity.runs")}</SelectItem>
            </SelectContent>
          </Select>
          <Button variant="outline" size="sm" onClick={exportJson}>
            {t("wally.activity.export")}
          </Button>
        </div>
      </header>

      <section aria-labelledby="runs-heading" className="flex flex-col gap-2">
        <h2 id="runs-heading" className="m-0 text-sm font-semibold">
          {t("wally.activity.runsHeading")}
        </h2>
        {(runs.data ?? []).length === 0 ? (
          <p className="m-0 text-sm text-muted-foreground">
            {t("wally.activity.noRuns")}
          </p>
        ) : (
          <ul className="m-0 flex list-none flex-col gap-2 p-0">
            {(runs.data ?? []).map((run) => (
              <li key={run.id} className="flex flex-col gap-2 rounded-lg border bg-card p-3 text-sm">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-medium">{run.goal}</span>
                  <span className="rounded-full bg-muted px-2 py-0.5 text-[10px] capitalize">
                    {run.status}
                  </span>
                  <span className="text-[11px] text-muted-foreground">
                    {run.steps.filter((step) => step.status === "completed").length}/
                    {run.steps.length}
                  </span>
                </div>
                <ol className="m-0 flex list-none flex-col gap-1 p-0 ps-3 text-xs text-muted-foreground">
                  {run.steps.map((step) => (
                    <li key={step.id}>
                      {step.seq + 1}. {step.title} — {step.status}
                    </li>
                  ))}
                </ol>
                <div className="flex flex-wrap gap-2">
                  {run.status === "running" || run.status === "planned" ? (
                    <>
                      <Button size="sm" variant="outline" onClick={() => void nextStep(run.id)}>
                        {t("wally.activity.runNext")}
                      </Button>
                      <Button size="sm" variant="outline" onClick={() => void cancelRun(run.id)}>
                        {t("wally.activity.cancelRun")}
                      </Button>
                    </>
                  ) : run.status === "cancelled" || run.status === "failed" ? (
                    <Button size="sm" variant="outline" onClick={() => void resumeRun(run.id)}>
                      {t("wally.activity.resumeRun")}
                    </Button>
                  ) : null}
                </div>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section aria-labelledby="activity-heading" className="flex flex-col gap-2">
        <h2 id="activity-heading" className="m-0 text-sm font-semibold">
          {t("wally.activity.logHeading")}
        </h2>
        {activity.isPending ? (
          <p role="status" className="text-sm text-muted-foreground">
            {t("wally.loadingChats")}
          </p>
        ) : items.length === 0 ? (
          <p className="m-0 text-sm text-muted-foreground">
            {t("wally.activity.empty")}
          </p>
        ) : (
          <ul className="m-0 flex list-none flex-col gap-1 p-0 text-sm">
            {items.map((item) => (
              <li
                key={item.id}
                className="flex flex-wrap items-center gap-2 rounded-md border px-3 py-2"
              >
                <span className="rounded-full bg-muted px-2 py-0.5 text-[10px] uppercase text-muted-foreground">
                  {item.kind}
                </span>
                <span className="font-medium">{item.action_key}</span>
                <span className="min-w-0 flex-1 truncate text-muted-foreground">
                  {item.summary}
                </span>
                <span className="text-[11px] capitalize">{item.status}</span>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}

