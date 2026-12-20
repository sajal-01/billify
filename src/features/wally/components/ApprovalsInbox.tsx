// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Check, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import {
  useAgentApprovals,
  useApproveAgentApproval,
  useRejectAgentApproval,
} from "../api/wally-api";

/** Approvals inbox: every agent approval, newest first. */
export function ApprovalsInbox() {
  const { t } = useTranslation();
  const approvals = useAgentApprovals(null, null);
  const approve = useApproveAgentApproval();
  const reject = useRejectAgentApproval();
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const pending = (approvals.data ?? []).filter(
    (approval) => approval.state === "pending" && !approval.stale,
  );

  const approveAll = async () => {
    setError(null);
    try {
      for (const approval of pending) {
        await approve.mutateAsync(approval.id);
      }
      await approvals.refetch();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : t("wally.approvals.failed"));
    }
  };

  const decide = async (id: string, ok: boolean) => {
    setBusy(id);
    setError(null);
    try {
      if (ok) await approve.mutateAsync(id);
      else await reject.mutateAsync(id);
      await approvals.refetch();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : t("wally.approvals.failed"));
    } finally {
      setBusy(null);
    }
  };

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-4 p-5">
      <header className="flex items-center justify-between gap-2">
        <h1 className="m-0 text-lg font-semibold">{t("wally.approvals.inboxTitle")}</h1>
        <div className="flex items-center gap-2">
          {pending.length > 0 && (
            <Button size="sm" onClick={() => void approveAll()}>
              {t("wally.approvals.approveAll", { count: pending.length })}
            </Button>
          )}
          <Button variant="outline" size="sm" onClick={() => void approvals.refetch()}>
            {t("wally.retry")}
          </Button>
        </div>
      </header>
      {error && (
        <p role="alert" className="m-0 text-sm text-destructive">
          {error}
        </p>
      )}
      {approvals.isPending ? (
        <p role="status" className="text-sm text-muted-foreground">
          {t("wally.loadingChats")}
        </p>
      ) : (approvals.data ?? []).length === 0 ? (
        <p className="text-sm text-muted-foreground">{t("wally.approvals.empty")}</p>
      ) : (
        <ul className="m-0 flex list-none flex-col gap-2 p-0">
          {(approvals.data ?? []).map((approval) => {
            const pending = approval.state === "pending";
            return (
              <li
                key={approval.id}
                className="flex flex-col gap-2 rounded-lg border bg-card p-3 text-sm"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-medium">{approval.effect_text}</span>
                  <span
                    className={cn(
                      "rounded-full px-2 py-0.5 text-[10px] font-medium capitalize",
                      pending
                        ? "bg-amber-100 text-amber-900"
                        : approval.state === "consumed" || approval.state === "approved"
                          ? "bg-emerald-100 text-emerald-900"
                          : "bg-muted text-muted-foreground",
                    )}
                  >
                    {approval.state}
                  </span>
                  <span className="text-[11px] text-muted-foreground">
                    {approval.action_key}
                  </span>
                </div>
                {approval.stale && (
                  <p
                    role="status"
                    className="m-0 rounded bg-amber-100 px-2 py-1 text-xs text-amber-900"
                  >
                    {t("wally.approvals.stale")}
                  </p>
                )}
                <p className="m-0 text-[11px] text-muted-foreground">
                  {t("wally.approvals.expires", { at: approval.expires_at })}
                </p>
                {pending && (
                  <div className="flex gap-2">
                    <Button
                      size="sm"
                      disabled={approval.stale || busy === approval.id}
                      onClick={() => void decide(approval.id, true)}
                    >
                      <Check aria-hidden="true" />
                      {t("wally.approvals.approve")}
                    </Button>
                    <Button
                      size="sm"
                      variant="outline"
                      disabled={busy === approval.id}
                      onClick={() => void decide(approval.id, false)}
                    >
                      <X aria-hidden="true" />
                      {t("wally.approvals.reject")}
                    </Button>
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
