// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  ArrowDown,
  ArrowUp,
  FileCheck2,
  RefreshCw,
  Wrench,
} from "lucide-react";
import { useId, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { PageActions } from "@/components/common/PageActions";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
} from "@/components/ui/card";
import {
  Trace,
  TraceCollapsible,
  TraceCollapsibleContent,
  TraceCollapsibleTrigger,
  TraceIcon,
  TraceLine,
  TraceTitle,
} from "@/components/ui/trace";
import { useWallyRecentActivity } from "@/features/wally/api/wally-api";
import { formatDate, formatINR } from "@/lib/format";
import { unwrapCommand } from "@/lib/ipc";
import { createFeatureQueryKeys, type QueryScope } from "@/lib/ipc/query-keys";
import { useUIStore } from "@/stores/ui-store";
import { commands, type RecentInvoice } from "@/types/generated/bindings";

const dashboardKeys = createFeatureQueryKeys("dashboard");
const percent = /^(?:0|[1-9]\d?|100)$/;

export function DashboardPage() {
  const { t } = useTranslation();
  const businessId = useUIStore((state) => state.activeBusinessId);
  const financialYearId = useUIStore((state) => state.activeFinancialYearId);

  return (
    <section className="@container flex min-w-0 flex-col gap-4">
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
    {
      label: t("dashboard.salesMonth"),
      value: formatINR(data.sales_month),
      detail: t("dashboard.kpi.month"),
    },
    {
      label: t("dashboard.salesFy"),
      value: formatINR(data.sales_fy),
      detail: t("dashboard.kpi.year"),
    },
    {
      label: t("dashboard.receivables"),
      value: formatINR(data.receivables),
      detail: t("dashboard.kpi.receivables"),
    },
    {
      label: t("dashboard.payables"),
      value: formatINR(data.payables),
      detail: t("dashboard.kpi.payables"),
    },
    {
      label: t("dashboard.lowStock"),
      value: data.low_stock,
      detail: t("dashboard.kpi.stock"),
    },
    {
      label: t("dashboard.eligibleItc"),
      value: formatINR(data.eligible_itc),
      detail: t("dashboard.kpi.itc"),
    },
    {
      label: t("dashboard.productionInProgress"),
      value: data.production_in_progress,
      detail: t("dashboard.kpi.production"),
    },
    {
      label: t("dashboard.ledgerProfit"),
      value: formatINR(data.ledger_profit),
      detail: t("dashboard.kpi.profit"),
    },
  ];

  return (
    <>
      <p className="text-sm text-muted-foreground">
        {t("dashboard.asOf", { date: formatDate(data.as_of) })}
      </p>
      <div className="grid gap-3 @sm:grid-cols-2 @min-[59rem]:grid-cols-4">
        {kpis.map(({ label, value, detail }) => (
          <Card
            key={label}
            className="min-w-0 rounded-2xl [--card-spacing:--spacing(5)]"
          >
            <CardHeader className="gap-2">
              <CardDescription>{label}</CardDescription>
              <p className="m-0 text-2xl font-semibold tracking-tight wrap-break-word tabular-nums @lg:text-3xl">
                {value}
              </p>
            </CardHeader>
            <CardContent className="mt-auto pt-1">
              <CardDescription>{detail}</CardDescription>
            </CardContent>
          </Card>
        ))}
      </div>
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
      <div className="grid items-start gap-4 @min-[48rem]:grid-cols-[minmax(0,3fr)_minmax(15rem,2fr)]">
        <section
          aria-labelledby={invoicesId}
          className="min-w-0 rounded-xl border bg-card p-4"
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
        <DashboardActivity invoices={data.recent_invoices} />
      </div>
    </>
  );
}

function DashboardActivity({ invoices }: { invoices: RecentInvoice[] }) {
  const { t } = useTranslation();
  const headingId = useId();
  const { data, isPending, isError } = useWallyRecentActivity(5);
  const rows = [
    ...(Array.isArray(data) ? data : []).map((entry) => ({
      key: `wally:${entry.id}`,
      summary: entry.summary,
      detail: entry.conversation_title,
      date: entry.created_at,
      href: `/wally?${new URLSearchParams({ chat: entry.conversation_id })}`,
      icon: Wrench,
    })),
    ...invoices.map((invoice) => ({
      key: `invoice:${invoice.id}`,
      summary: t("dashboard.activity.postedInvoice", {
        number: invoice.number,
      }),
      detail: `${invoice.party} · ${formatINR(invoice.total)}`,
      date: invoice.date,
      href: `/sales/${encodeURIComponent(invoice.id)}`,
      icon: FileCheck2,
    })),
  ]
    .sort((a, b) => b.date.localeCompare(a.date))
    .slice(0, 5);

  return (
    <section
      id="recent-activity"
      aria-labelledby={headingId}
      className="min-w-0 rounded-xl border bg-card p-4"
    >
      <h2 id={headingId} className="m-0 mb-3 text-base font-semibold">
        {t("dashboard.activity.title")}
      </h2>
      {isError && (
        <p role="status" className="text-sm text-muted-foreground">
          {t("dashboard.activity.error")}
        </p>
      )}
      {rows.length === 0 && isPending ? (
        <p role="status" className="text-sm text-muted-foreground">
          {t("dashboard.activity.loading")}
        </p>
      ) : rows.length === 0 && !isError ? (
        <p className="text-sm text-muted-foreground">
          {t("dashboard.activity.empty")}
        </p>
      ) : rows.length > 0 ? (
        <Trace role="list">
          {rows.map(({ key, summary, detail, date, href, icon: Icon }) => (
            <div key={key} role="listitem" className="min-w-0">
              <TraceCollapsible>
                <TraceCollapsibleTrigger>
                  <TraceLine>
                    <TraceIcon>
                      <Icon />
                    </TraceIcon>
                    <TraceTitle>{summary}</TraceTitle>
                  </TraceLine>
                </TraceCollapsibleTrigger>
                <TraceCollapsibleContent>
                  <div className="flex flex-col gap-1 text-xs">
                    <p className="m-0">{summary}</p>
                    <time dateTime={date}>{formatDate(date.slice(0, 10))}</time>
                    <Link className="w-fit text-primary underline" to={href}>
                      {detail}
                    </Link>
                  </div>
                </TraceCollapsibleContent>
              </TraceCollapsible>
            </div>
          ))}
        </Trace>
      ) : null}
    </section>
  );
}
