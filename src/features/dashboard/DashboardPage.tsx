// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Button } from "@/components/ui/button";
import { formatDate, formatINR } from "@/lib/format";
import { unwrapCommand } from "@/lib/ipc";
import { createFeatureQueryKeys, type QueryScope } from "@/lib/ipc/query-keys";
import { useUIStore } from "@/stores/ui-store";
import { commands } from "@/types/generated/bindings";
import { useBackupStatus } from "@/features/settings/api/backup-api";
import { BackupStatusSummary } from "@/features/settings/components/BackupStatusSummary";

const dashboardKeys = createFeatureQueryKeys("dashboard");
const percent = /^(?:0|[1-9]\d?|100)$/;

export function DashboardPage() {
  const { t } = useTranslation();
  const businessId = useUIStore((state) => state.activeBusinessId);
  const financialYearId = useUIStore((state) => state.activeFinancialYearId);

  return (
    <section className="space-y-4">
      <h1>{t("navigation.dashboard")}</h1>
      {businessId && financialYearId ? (
        <DashboardOverview scope={{ businessId, financialYearId }} />
      ) : (
        <p role="status">{t("dashboard.noScope")}</p>
      )}
      <DashboardBackupStatus />
    </section>
  );
}

function DashboardBackupStatus() {
  const { t } = useTranslation();
  const query = useBackupStatus();
  const headingId = useId();
  return (
    <section
      aria-labelledby={headingId}
      className="space-y-2 rounded-md border bg-card p-3"
    >
      <h2 id={headingId} className="m-0 text-base font-semibold">
        {t("backup.statusTitle")}
      </h2>
      {query.isPending ? (
        <p role="status">{t("backup.loading")}</p>
      ) : query.data ? (
        <BackupStatusSummary status={query.data} />
      ) : (
        <p role="status">{t("backup.loadError")}</p>
      )}
      <Link
        to="/settings/data-backup"
        className="text-sm font-medium underline"
      >
        {t("navigation.dataBackup")}
      </Link>
    </section>
  );
}

function DashboardOverview({ scope }: { scope: QueryScope }) {
  const { t } = useTranslation();
  const trendId = useId();
  const invoicesId = useId();
  const query = useQuery({
    queryKey: dashboardKeys.scope(scope),
    queryFn: () => unwrapCommand(commands.getDashboard(scope.financialYearId)),
  });
  if (query.isPending) return <p role="status">{t("dashboard.loading")}</p>;
  if (query.isError) {
    return (
      <div role="alert" className="space-y-2">
        <p>
          {t("dashboard.error")} {query.error.message}
        </p>
        <Button variant="outline" onClick={() => void query.refetch()}>
          {t("dashboard.retry")}
        </Button>
      </div>
    );
  }

  const { data } = query;
  const kpis = [
    { label: t("dashboard.salesMonth"), value: formatINR(data.sales_month) },
    { label: t("dashboard.salesFy"), value: formatINR(data.sales_fy) },
    { label: t("dashboard.receivables"), value: formatINR(data.receivables) },
    { label: t("dashboard.payables"), value: formatINR(data.payables) },
    { label: t("dashboard.lowStock"), value: data.low_stock },
    { label: t("dashboard.eligibleItc"), value: formatINR(data.eligible_itc) },
    {
      label: t("dashboard.productionInProgress"),
      value: data.production_in_progress,
    },
    {
      label: t("dashboard.ledgerProfit"),
      value: formatINR(data.ledger_profit),
    },
  ];

  return (
    <>
      <p className="text-sm text-muted-foreground">
        {t("dashboard.asOf", { date: formatDate(data.as_of) })}
      </p>
      <dl className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        {kpis.map(({ label, value }) => (
          <div key={label} className="rounded-md border bg-card p-3">
            <dt className="text-sm text-muted-foreground">{label}</dt>
            <dd className="m-0 mt-1 text-lg font-semibold wrap-break-words tabular-nums">
              {value}
            </dd>
          </div>
        ))}
      </dl>
      <figure
        aria-labelledby={trendId}
        className="rounded-md border bg-card p-3"
      >
        <figcaption id={trendId} className="mb-2 font-semibold">
          {t("dashboard.trend")}
        </figcaption>
        {data.trend.length === 0 ? (
          <p className="text-sm text-muted-foreground">
            {t("dashboard.noTrend")}
          </p>
        ) : (
          <div
            className="overflow-x-auto"
            tabIndex={0}
            role="region"
            aria-labelledby={trendId}
          >
            <ul
              className="m-0 flex list-none gap-2 p-0 text-center text-xs"
              role="list"
            >
              {data.trend.map(({ month, sales, height }) => (
                <li key={month} className="min-w-fit flex-1 px-2">
                  <div
                    aria-hidden="true"
                    className="mb-2 grid h-24 grid-rows-2"
                  >
                    <div className="flex min-h-0 items-end justify-center border-b">
                      {!sales.startsWith("-") && (
                        <div
                          className="w-6 rounded-t bg-primary"
                          style={{
                            height: `${percent.test(height) ? height : "0"}%`,
                          }}
                        />
                      )}
                    </div>
                    <div className="flex min-h-0 items-start justify-center">
                      {sales.startsWith("-") && (
                        <div
                          className="w-6 rounded-b bg-destructive"
                          style={{
                            height: `${percent.test(height) ? height : "0"}%`,
                          }}
                        />
                      )}
                    </div>
                  </div>
                  <span className="block font-medium">{month}</span>
                  <span className="block whitespace-nowrap tabular-nums">
                    {formatINR(sales)}
                  </span>
                </li>
              ))}
            </ul>
          </div>
        )}
      </figure>
      <section
        aria-labelledby={invoicesId}
        className="rounded-md border bg-card p-3"
      >
        <h2 id={invoicesId} className="m-0 text-base font-semibold">
          {t("dashboard.recentInvoices")}
        </h2>
        {data.recent_invoices.length === 0 ? (
          <p className="mt-2 text-sm text-muted-foreground">
            {t("dashboard.noInvoices")}
          </p>
        ) : (
          <ul className="m-0 list-none divide-y p-0" role="list">
            {data.recent_invoices.map((invoice) => (
              <li key={invoice.id}>
                <Link
                  to={`/sales/${encodeURIComponent(invoice.id)}`}
                  className="flex min-h-11 flex-wrap items-center justify-between gap-x-3 gap-y-1 rounded py-2 text-sm hover:bg-muted focus-visible:outline-2 focus-visible:outline-ring"
                >
                  <span>
                    <span className="font-medium underline">
                      {invoice.number}
                    </span>{" "}
                    · {invoice.party}
                  </span>
                  <span>
                    <time dateTime={invoice.date}>
                      {formatDate(invoice.date)}
                    </time>{" "}
                    ·{" "}
                    <span className="tabular-nums">
                      {formatINR(invoice.total)}
                    </span>
                  </span>
                </Link>
              </li>
            ))}
          </ul>
        )}
      </section>
    </>
  );
}
