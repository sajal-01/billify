// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { ArrowDown, ArrowUp, RefreshCw } from "lucide-react";
import { useId, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { PageActions } from "@/components/common/PageActions";
import { Button } from "@/components/ui/button";
import { formatDate, formatINR } from "@/lib/format";
import { unwrapCommand } from "@/lib/ipc";
import { createFeatureQueryKeys, type QueryScope } from "@/lib/ipc/query-keys";
import { useUIStore } from "@/stores/ui-store";
import { commands } from "@/types/generated/bindings";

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
    </section>
  );
}

function DashboardOverview({ scope }: { scope: QueryScope }) {
  const { t } = useTranslation();
  const trendId = useId();
  const invoicesId = useId();
  const [dateAscending, setDateAscending] = useState(false);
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
        <PageActions>
          <Button variant="outline" onClick={() => void query.refetch()}>
            <RefreshCw aria-hidden="true" className="size-4" />
            {t("dashboard.retry")}
          </Button>
        </PageActions>
      </div>
    );
  }

  const DateArrow = dateAscending ? ArrowUp : ArrowDown;
  const { data } = query;
  const recentInvoices = [...data.recent_invoices].sort((a, b) =>
    dateAscending ? a.date.localeCompare(b.date) : b.date.localeCompare(a.date),
  );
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
        {kpis.map(({ label, value }, index) => {
          const chartColor = `var(--chart-${(index % 4) + 1})`;
          return (
            <div
              key={label}
              className="rounded-md border border-l-4 bg-card p-3 transition-colors"
              style={{
                borderLeftColor: chartColor,
                backgroundColor: `color-mix(in srgb, ${chartColor} 7%, var(--card))`,
              }}
            >
              <dt className="text-sm" style={{ color: chartColor }}>
                {label}
              </dt>
              <dd className="wrap-break-words m-0 mt-1 text-lg font-semibold tabular-nums">
                {value}
              </dd>
            </div>
          );
        })}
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
              {data.trend.map(({ month, sales, height }, index) => (
                <li key={month} className="min-w-fit flex-1 px-2">
                  <div
                    aria-hidden="true"
                    className="mb-2 grid h-24 grid-rows-2"
                  >
                    <div className="flex min-h-0 items-end justify-center border-b">
                      {!sales.startsWith("-") && (
                        <div
                          className="w-6 rounded-t transition-[height,background-color]"
                          style={{
                            height: `${percent.test(height) ? height : "0"}%`,
                            backgroundColor: `var(--chart-${(index % 4) + 1})`,
                          }}
                        />
                      )}
                    </div>
                    <div className="flex min-h-0 items-start justify-center">
                      {sales.startsWith("-") && (
                        <div
                          className="w-6 rounded-b transition-[height,background-color]"
                          style={{
                            height: `${percent.test(height) ? height : "0"}%`,
                            backgroundColor: "var(--chart-5)",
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
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 id={invoicesId} className="m-0 text-base font-semibold">
            {t("dashboard.recentInvoices")}
          </h2>
          {recentInvoices.length > 0 && (
            <button
              type="button"
              onClick={() => setDateAscending((ascending) => !ascending)}
              className="table-sort-trigger inline-flex min-h-11 items-center gap-1 rounded-sm text-sm font-medium hover:bg-transparent"
            >
              {t("dashboard.invoiceSort", { defaultValue: "Date" })}
              <DateArrow aria-hidden="true" className="size-3.5" />
              <span className="sr-only">
                {dateAscending
                  ? t("dashboard.invoiceSortAsc", {
                      defaultValue: ": oldest first",
                    })
                  : t("dashboard.invoiceSortDesc", {
                      defaultValue: ": newest first",
                    })}
              </span>
            </button>
          )}
        </div>
        {recentInvoices.length === 0 ? (
          <p className="mt-2 text-sm text-muted-foreground">
            {t("dashboard.noInvoices")}
          </p>
        ) : (
          <ul className="m-0 list-none divide-y p-0" role="list">
            {recentInvoices.map((invoice) => (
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
