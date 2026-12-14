// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useTranslation } from "react-i18next";
import { cn } from "@/lib/utils";

function workflowChipClass(status: string): string {
  switch (status) {
    case "paid":
    case "accepted":
    case "delivered":
    case "approved":
    case "closed":
    case "received":
      return "border-success text-success";
    case "rejected":
    case "cancelled":
    case "expired":
    case "returned":
    case "superseded":
      return "border-destructive text-destructive";
    case "sent":
    case "converted":
    case "billed":
    case "partially_billed":
    case "partially_received":
      return "border-blue-600/40 text-blue-700 dark:border-blue-400/40 dark:text-blue-300";
    default:
      return "border-border text-muted-foreground";
  }
}

function humanStatus(status: string): string {
  return status.replace(/_/g, " ");
}

type WorkflowStatusBadgeProps = {
  /** Commercial lifecycle state (sent, paid, converted, …). */
  status?: string | null;
  /** Accounting state used when no commercial status exists. */
  fallbackStatus?: string | null;
  /** Show the secondary "Expired" chip. */
  expired?: boolean;
  className?: string;
};

/**
 * Renders the commercial workflow state with the same chip treatment used by
 * the registers, plus an optional "Expired" companion chip. The visible label
 * and aria-label both carry the human-readable status so it is announced.
 */
export function WorkflowStatusBadge({
  status,
  fallbackStatus,
  expired = false,
  className,
}: WorkflowStatusBadgeProps) {
  const { t } = useTranslation();
  const value = (status?.trim() || fallbackStatus?.trim() || "draft").toLowerCase();
  const label = t(`documentWorkflow.status.${value}`, {
    defaultValue: humanStatus(value),
  });

  return (
    <span className={cn("inline-flex flex-wrap items-center gap-1", className)}>
      <span
        aria-label={`Workflow status: ${label}`}
        title={`Workflow status: ${label}`}
        className={cn(
          "inline-block rounded border px-2 py-0.5 text-xs font-medium uppercase",
          workflowChipClass(value),
        )}
      >
        {label}
      </span>
      {expired && (
        <span
          aria-label="Expired"
          title="Expired"
          className="inline-block rounded border border-destructive px-2 py-0.5 text-xs font-medium text-destructive uppercase"
        >
          {t("documentWorkflow.status.expired")}
        </span>
      )}
    </span>
  );
}
