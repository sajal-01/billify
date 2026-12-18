// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { PageHeader } from "@/components/common/PageHeader";
import { DateRangePicker } from "@/components/ui/date-range-picker";
import { useRef, useState } from "react";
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
import { Gstr2bImsTab } from "@/features/reports/components/Gstr2bImsTab";
import { Gstr1Gstr3bTab } from "@/features/reports/components/Gstr1Gstr3bTab";
import { ProfitabilityMsmeTab } from "@/features/reports/components/ProfitabilityMsmeTab";
import { OperationsReportsPanel } from "@/features/operations/pages/ExpensesPage";
import { useBusinessSettings } from "@/features/setup/api/setup-api";

type ReportsTabValue =
  | "trial-balance"
  | "ledger"
  | "day-book"
  | "statements"
  | "reconciliation"
  | "coa"
  | "operational"
  | "gstr2b"
  | "gstr13b"
  | "profitability"
  | "operations";

export function ReportsPage() {
  const { t } = useTranslation();
  const pageRef = useRef<HTMLElement | null>(null);
  useReveal(pageRef, "pageEnter", ".reports-reveal");

  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;
  const settingsQuery = useBusinessSettings(scope);
  const businessGstin = settingsQuery.data?.profile.gstin ?? null;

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
      <PageHeader title={t("reports.title")} description={t("reports.subtitle")} />

      <div className="flex flex-wrap items-center justify-start gap-x-3 gap-y-2">
        <label className="flex min-h-11 items-center justify-start gap-2 text-xs font-medium">
          <input
            type="checkbox"
            checked={scopeToFy}
            onChange={(e) => setScopeToFy(e.target.checked)}
          />
          {t("reports.filters.activeFyOnly")}
        </label>
        <DateRangePicker
          from={dateFrom}
          to={dateTo}
          fromLabel={t("reports.filters.from")}
          toLabel={t("reports.filters.to")}
          onChange={(from, to) => {
            setDateFrom(from);
            setDateTo(to);
          }}
        />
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
          <TabsTrigger value="gstr2b">
            {t("reports.gstr2b.tab")}
          </TabsTrigger>
          <TabsTrigger value="gstr13b">
            {t("reports.gstr13b.tab")}
          </TabsTrigger>
          <TabsTrigger value="profitability">
            {t("reports.profitability.tab")}
          </TabsTrigger>
          <TabsTrigger value="operations">
            {t("operations.tab")}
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
        <TabsContent value="gstr2b" className="mt-3">
          <Gstr2bImsTab
            businessGstin={businessGstin}
            financialYearId={financialYearId ?? null}
          />
        </TabsContent>
        <TabsContent value="gstr13b" className="mt-3">
          <Gstr1Gstr3bTab
            businessId={businessId ?? null}
            financialYearId={financialYearId ?? null}
          />
        </TabsContent>
        <TabsContent value="profitability" className="mt-3">
          <ProfitabilityMsmeTab
            financialYearId={financialYearId ?? null}
            dateFrom={dateFrom}
            dateTo={dateTo}
          />
        </TabsContent>
        <TabsContent value="operations" className="mt-3">
          <OperationsReportsPanel />
        </TabsContent>
      </Tabs>
    </section>
  );
}
