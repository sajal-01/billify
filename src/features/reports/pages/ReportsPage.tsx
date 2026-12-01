// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useRef, useState, type MouseEvent } from "react";
import { useTranslation } from "react-i18next";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useReveal } from "@/lib/animation";
import { useUIStore } from "@/stores/ui-store";
import { TrialBalanceTab } from "@/features/reports/components/TrialBalanceTab";
import { AccountLedgerTab } from "@/features/reports/components/AccountLedgerTab";
import { DayBookTab } from "@/features/reports/components/DayBookTab";
import { StatementsTab } from "@/features/reports/components/StatementsTab";
import { ReconciliationTab } from "@/features/reports/components/ReconciliationTab";
import { ChartOfAccountsTab } from "@/features/reports/components/ChartOfAccountsTab";
import { OperationalReportsTab } from "@/features/reports/components/OperationalReportsTab";

type ReportsTabValue =
  | "trial-balance"
  | "ledger"
  | "day-book"
  | "statements"
  | "reconciliation"
  | "coa"
  | "operational";

function openDatePicker(event: MouseEvent<HTMLInputElement>) {
  const input = event.currentTarget;
  if (typeof input.showPicker !== "function") return;
  try {
    input.showPicker();
    event.preventDefault();
  } catch {
    // Preserve the browser's native interaction if it disallows showPicker().
  }
}

export function ReportsPage() {
  const { t } = useTranslation();
  const pageRef = useRef<HTMLElement | null>(null);
  useReveal(pageRef, "pageEnter", ".reports-reveal");

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [tab, setTab] = useState<ReportsTabValue>("trial-balance");
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [scopeToFy, setScopeToFy] = useState(true);

  const periodProps = {
    scope,
    financialYearId: scopeToFy ? financialYearId : null,
    dateFrom,
    dateTo,
  };

  return (
    <section
      ref={pageRef}
      aria-label={t("reports.title")}
      className="reports-reveal space-y-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="m-0">{t("reports.title")}</h1>
          <p className="m-0 text-sm text-muted-foreground">
            {t("reports.subtitle")}
          </p>
        </div>

        <div className="flex flex-wrap items-end gap-2">
          <label className="flex min-h-11 items-center gap-2 text-xs font-medium">
            <input
              type="checkbox"
              checked={scopeToFy}
              onChange={(e) => setScopeToFy(e.target.checked)}
            />
            {t("reports.filters.activeFyOnly")}
          </label>
          <div>
            <label
              htmlFor="rep_date_from"
              className="block text-xs font-medium"
            >
              {t("reports.filters.from")}
            </label>
            <input
              id="rep_date_from"
              type="date"
              value={dateFrom}
              onClick={openDatePicker}
              onChange={(e) => setDateFrom(e.target.value)}
              className="mt-0.5 min-h-11 rounded-md border border-input bg-background px-2 py-1 text-xs"
            />
          </div>
          <div>
            <label htmlFor="rep_date_to" className="block text-xs font-medium">
              {t("reports.filters.to")}
            </label>
            <input
              id="rep_date_to"
              type="date"
              value={dateTo}
              onClick={openDatePicker}
              onChange={(e) => setDateTo(e.target.value)}
              className="mt-0.5 min-h-11 rounded-md border border-input bg-background px-2 py-1 text-xs"
            />
          </div>
        </div>
      </div>

      <Tabs value={tab} onValueChange={(v) => setTab(v as ReportsTabValue)}>
        <TabsList>
          <TabsTrigger value="trial-balance">
            Trial Balance
          </TabsTrigger>
          <TabsTrigger value="ledger">
            Account Ledger
          </TabsTrigger>
          <TabsTrigger value="day-book">
            Day Book
          </TabsTrigger>
          <TabsTrigger value="statements">
            P&amp;L &amp; Balance Sheet
          </TabsTrigger>
          <TabsTrigger value="reconciliation">
            Reconciliation
          </TabsTrigger>
          <TabsTrigger value="coa">
            Chart of Accounts
          </TabsTrigger>
          <TabsTrigger value="operational">
            {t("reports.operational.tab")}
          </TabsTrigger>
        </TabsList>

        <TabsContent value="trial-balance" className="mt-3">
          <TrialBalanceTab {...periodProps} />
        </TabsContent>
        <TabsContent value="ledger" className="mt-3">
          <AccountLedgerTab {...periodProps} />
        </TabsContent>
        <TabsContent value="day-book" className="mt-3">
          <DayBookTab {...periodProps} />
        </TabsContent>
        <TabsContent value="statements" className="mt-3">
          <StatementsTab {...periodProps} />
        </TabsContent>
        <TabsContent value="reconciliation" className="mt-3">
          <ReconciliationTab scope={scope} />
        </TabsContent>
        <TabsContent value="coa" className="mt-3">
          <ChartOfAccountsTab scope={scope} />
        </TabsContent>
        <TabsContent value="operational" className="mt-3">
          <OperationalReportsTab {...periodProps} />
        </TabsContent>
      </Tabs>
    </section>
  );
}
