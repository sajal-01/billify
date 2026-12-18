// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useRef } from "react";
import { unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
import { useUIStore } from "@/stores/ui-store";

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(
    d.getDate(),
  ).padStart(2, "0")}`;
}

/**
 * B14 ORD-05: recurring invoice schedules create **draft** sales invoices when
 * the app opens (or the active business/year changes). The backend is
 * idempotent per schedule and date and never issues, posts or moves stock.
 * Failures stay silent; the schedule's last_error is shown on the Expenses
 * page.
 */
export function useRecurringInvoicesOnOpen() {
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const lastScopeRef = useRef<string | null>(null);

  useEffect(() => {
    if (!businessId || !financialYearId) return;
    const key = `${businessId}:${financialYearId}`;
    if (lastScopeRef.current === key) return;
    lastScopeRef.current = key;
    void unwrapCommand(
      commands.generateDueRecurringInvoices(todayISO(), "user"),
    ).catch(() => {
      // Draft generation is best-effort on open; the schedule records errors.
    });
  }, [businessId, financialYearId]);
}
