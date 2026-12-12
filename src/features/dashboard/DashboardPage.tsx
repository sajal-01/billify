// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { ArrowDown, ArrowUp, HardDrive, RefreshCw } from "lucide-react";
import { useId, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { PageActions } from "@/components/common/PageActions";
import { Button, buttonVariants } from "@/components/ui/button";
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
    </section>
  );
}

const EXAMPLE_BACKUP_ANCHOR = Date.parse("2026-12-03T12:00:00Z");
const EXAMPLE_BACKUP_LOG = [
  {
    daysAgo: 0,
    kind: "Manual · encrypted",
    size: "2.8 MB",
    details: "Full SQLite snapshot · age/scrypt-17 · SHA-256 integrity trailer",
  },
  {
    daysAgo: 1,
    kind: "Automatic rolling",
    size: "2.6 MB",
    details: "Full SQLite snapshot · plain bundle · SHA-256 · schema v11",
  },
  {
    daysAgo: 3,
    kind: "Manual · encrypted",
    size: "2.7 MB",
    details: "Full SQLite snapshot · age/scrypt-17 · schema v11",
  },
  {
    daysAgo: 7,
    kind: "Automatic rolling",
    size: "2.4 MB",
    details: "Full SQLite snapshot · plain bundle · schema v11",
  },
];

export function DashboardBackupStatus({
  embedded = false,
}: { embedded?: boolean } = {}) {
  const { t, i18n } = useTranslation();
  const query = useBackupStatus();
  const headingId = useId();
  return (
    <section
      aria-labelledby={headingId}
      className={
        embedded
          ? "min-w-0 space-y-2"
          : "diagnostic my-0 flex min-w-0 flex-col gap-2 p-3"
      }
    >
      <div className="flex flex-col items-start gap-2">
        <h2 id={headingId} className="m-0 text-base font-semibold">
          {t("backup.statusTitle")}
        </h2>
        <Link
          to="/settings?section=data-backup"
          className={buttonVariants({ variant: "outline" })}
        >
          <HardDrive aria-hidden="true" className="size-4" />
          {t("navigation.dataBackup")}
        </Link>
      </div>
      {query.isPending ? (
        <p role="status">{t("backup.loading")}</p>
      ) : query.data ? (
        <BackupStatusSummary status={query.data} />
      ) : (
        <p role="status">{t("backup.loadError")}</p>
      )}
      <section aria-label="Recent backup activity" className="mt-3 space-y-2">
        <h3 className="m-0 text-sm font-semibold">Recent backup activity</h3>
        <p className="m-0 text-xs text-muted-foreground">
          Example history entries; only the last-verified time above is live.
        </p>
        <ol className="m-0 grid list-none gap-2 p-0">
          {EXAMPLE_BACKUP_LOG.map((backup, index) => {
            const parsedAnchor = query.data?.last_backup_at
              ? new Date(query.data.last_backup_at).getTime()
              : Number.NaN;
            const anchor = Number.isFinite(parsedAnchor)
              ? parsedAnchor
              : EXAMPLE_BACKUP_ANCHOR;
            const timestamp = new Date(anchor - backup.daysAgo * 86_400_000);
            const formattedTime = Number.isFinite(timestamp.getTime())
              ? new Intl.DateTimeFormat(i18n.resolvedLanguage, {
                  dateStyle: "medium",
                  timeStyle: "short",
                }).format(timestamp)
              : "Example timestamp";
            return (
              <li
                key={`${backup.daysAgo}-${backup.kind}`}
                className="rounded-md border border-border/70 p-2 text-xs"
              >
                <div className="flex flex-wrap justify-between gap-x-3 gap-y-1">
                  <strong>{backup.kind}</strong>
                  <time dateTime={timestamp.toISOString()}>
                    {formattedTime}
                  </time>
                </div>
                <p className="mt-1 mb-0">
                  <strong>Size:</strong> {backup.size} · {backup.details}
                </p>
                <span className="sr-only">Example entry {index + 1}</span>
              </li>
            );
          })}
        </ol>
      </section>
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
