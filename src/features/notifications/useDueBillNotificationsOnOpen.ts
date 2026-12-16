// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useRef } from "react";
import { useQuery } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
import { formatDate, formatINR } from "@/lib/format";
import { useUIStore } from "@/stores/ui-store";
import {
  dueNotificationItem,
  useNotificationState,
} from "@/features/notifications/notification-state";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(
    d.getDate(),
  ).padStart(2, "0")}`;
}

/**
 * B09: computes bills falling due once when the app opens (or the active
 * business/year changes) and stores them in the in-memory notification feed.
 * No polling, no timers, no network — a single local query.
 */
export function useDueBillNotificationsOnOpen() {
  const activeBusinessId = useUIStore((s) => s.activeBusinessId);
  const activeFinancialYearId = useUIStore((s) => s.activeFinancialYearId);
  const language = useUIStore((s) => s.language);
  const setDueNotifications = useNotificationState((s) => s.setDueNotifications);
  const lastScopeRef = useRef<string | null>(null);

  const scopeKey =
    activeBusinessId && activeFinancialYearId
      ? `${activeBusinessId}:${activeFinancialYearId}`
      : null;

  const query = useQuery({
    queryKey: ["due-bill-notifications", scopeKey ?? "", todayISO()],
    queryFn: () =>
      unwrapCommand(
        commands.getDueBillNotifications({
          as_of_date: todayISO(),
          within_days: null,
        }),
      ),
    enabled: scopeKey !== null,
    staleTime: Infinity,
  });

  useEffect(() => {
    if (!scopeKey || !Array.isArray(query.data)) return;
    if (lastScopeRef.current === scopeKey) return;
    lastScopeRef.current = scopeKey;
    const items = query.data.map((row) =>
      dueNotificationItem({
        invoiceId: row.invoice_id,
        partyName: row.party_name,
        docNumber: row.doc_number ?? null,
        dueDate: formatDate(row.due_date),
        daysUntilDue: row.days_until_due,
        outstandingAmount: row.outstanding_amount,
        overdue: row.overdue,
        formattedAmount: formatINR(row.outstanding_amount),
        language: language === "hi" ? "hi" : "en",
      }),
    );
    setDueNotifications(items);
  }, [scopeKey, query.data, language, setDueNotifications]);
}
