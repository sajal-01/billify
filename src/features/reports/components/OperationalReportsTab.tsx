// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { reportsKeys } from "@/features/reports/api/query-keys";
import type { PeriodProps } from "@/features/reports/components/TrialBalanceTab";
import { formatINR } from "@/lib/format";
import { unwrapCommand } from "@/lib/ipc";
import type { QueryScope } from "@/lib/ipc/query-keys";
import { commands, type ReportKind } from "@/types/generated/bindings";

const gstWorksheets = [
  "gst",
  "hsn",
  "b2b",
  "b2cl",
  "b2cs",
  "cdnr",
  "cdnur",
  "gstr3b",
] as const;
const kinds = [
  "sales",
  "purchases",
  ...gstWorksheets,
  "party_sales",
  "item_sales",
  "receivables",
  "payables",
  "stock",
  "profit",
  "production",
] as const satisfies readonly ReportKind[];
type ViewKind = (typeof kinds)[number];

type ReportFilters = {
  kind: ViewKind;
  financial_year_id: string | null;
  date_from: string | null;
  date_to: string | null;
};

export function OperationalReportsTab({
  scope,
  financialYearId,
  dateFrom,
  dateTo,
}: PeriodProps) {
  const { t } = useTranslation();
  const selectId = useId();
  const [kind, setKind] = useState<ViewKind>("sales");
  const filters: ReportFilters = {
    kind,
    financial_year_id: financialYearId,
    date_from: dateFrom || null,
    date_to: dateTo || null,
  };
  const invalidRange = dateFrom && dateTo && dateFrom > dateTo;

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-2">
        <label htmlFor={selectId} className="font-medium">
          {t("reports.operational.select")}
        </label>
        <select
          id={selectId}
          value={kind}
          onChange={(event) => setKind(event.target.value as ViewKind)}
          className="min-h-11 max-w-full rounded-md border border-input bg-background px-2"
        >
          {kinds.map((view) => (
            <option key={view} value={view}>
              {t(`reports.operational.views.${view}`)}
            </option>
          ))}
        </select>
      </div>
      {!scope ? (
        <p role="status">{t("reports.operational.noScope")}</p>
      ) : invalidRange ? (
        <p role="alert">{t("reports.operational.invalidRange")}</p>
      ) : (
        <OperationalReportView
          key={JSON.stringify([
            scope.businessId,
            scope.financialYearId,
            filters,
          ])}
          scope={scope}
          filters={filters}
        />
      )}
    </div>
  );
}

function OperationalReportView({
  scope,
  filters,
}: {
  scope: QueryScope;
  filters: ReportFilters;
}) {
  const { t } = useTranslation();
  const headingId = useId();
  const [page, setPage] = useState(0);
  const input = { ...filters, page };
  const query = useQuery({
    queryKey: reportsKeys.list(scope, input),
    queryFn: () => unwrapCommand(commands.getOperationalReport(input)),
  });
  const reportExport = useMutation({
    mutationFn: (excel: boolean) =>
      unwrapCommand(
        commands.exportOperationalReport({ ...filters, page: 0 }, excel),
      ),
  });
  const { data } = query;
  const canExport =
    !query.isError && !!data?.rows.length && !reportExport.isPending;
  const workingView = gstWorksheets.some((kind) => kind === filters.kind);

  return (
    <section aria-labelledby={headingId} className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 id={headingId} className="m-0 text-base font-semibold">
          {t(`reports.operational.views.${filters.kind}`)}
        </h2>
        <div className="flex flex-wrap gap-2">
          <Button
            variant="outline"
            disabled={!canExport}
            onClick={() => reportExport.mutate(false)}
          >
            {t("reports.operational.exportCsv")}
          </Button>
          <Button
            variant="outline"
            disabled={!canExport}
            onClick={() => reportExport.mutate(true)}
          >
            {t("reports.operational.exportExcel")}
          </Button>
        </div>
      </div>
      {workingView && (
        <p className="text-muted-foreground">
          {t("reports.operational.working")}
        </p>
      )}
      {filters.kind === "profit" && (
        <p className="text-muted-foreground">
          {t("reports.operational.profitNote")}
        </p>
      )}
      {reportExport.isPending && (
        <p role="status">{t("reports.operational.exporting")}</p>
      )}
      {reportExport.isSuccess && (
        <p role="status" className="break-all">
          {t("reports.operational.exported")}{" "}
          <span className="font-mono">{reportExport.data}</span>
        </p>
      )}
      {reportExport.isError && (
        <p role="alert">
          {t("reports.operational.exportError")} {reportExport.error.message}
        </p>
      )}
      {query.isPending ? (
        <p role="status">{t("reports.operational.loading")}</p>
      ) : query.isError ? (
        <div role="alert" className="space-y-2">
          <p>
            {t("reports.operational.error")} {query.error.message}
          </p>
          <Button variant="outline" onClick={() => void query.refetch()}>
            {t("reports.operational.retry")}
          </Button>
        </div>
      ) : !data?.rows.length ? (
        <p role="status">{t("reports.operational.empty")}</p>
      ) : (
        <div
          className="max-w-full overflow-x-auto rounded-md border focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
          tabIndex={0}
          role="region"
          aria-labelledby={headingId}
        >
          <table
            className="w-full min-w-max text-left text-sm whitespace-nowrap"
            aria-labelledby={headingId}
          >
            <thead className="bg-muted">
              <tr>
                {data.columns.map((column, index) => (
                  <th
                    key={index}
                    scope="col"
                    className={`p-2 ${column.money ? "text-right" : ""}`}
                  >
                    {column.label}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {data.rows.map((row, rowIndex) => (
                <tr key={rowIndex} className="border-t">
                  {data.columns.map((column, columnIndex) => {
                    const value = row[columnIndex];
                    return (
                      <td
                        key={columnIndex}
                        className={`p-2 ${column.money ? "text-right tabular-nums" : ""}`}
                      >
                        {value
                          ? column.money
                            ? formatINR(value)
                            : value
                          : "—"}
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {(page > 0 || data?.has_more) && (
        <div className="flex flex-wrap items-center gap-2">
          <Button
            variant="outline"
            disabled={page === 0}
            onClick={() => setPage(page - 1)}
          >
            {t("reports.operational.previous")}
          </Button>
          <span role="status">
            {t("reports.operational.page", { page: page + 1 })}
          </span>
          <Button
            variant="outline"
            disabled={query.isPending || query.isError || !data?.has_more}
            onClick={() => setPage(page + 1)}
          >
            {t("reports.operational.next")}
          </Button>
        </div>
      )}
    </section>
  );
}
