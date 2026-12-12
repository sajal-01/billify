// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { SortableTableHeading } from "@/components/ui/sortable-table-heading";
import { exactReportDecimal, useReportSort } from "../hooks/use-report-sort";
import { formatINR } from "@/lib/format";
import type { QueryScope } from "@/lib/ipc/query-keys";
import { useTrialBalance } from "@/features/reports/api/reports-api";

export type PeriodProps = {
  scope: QueryScope | null;
  financialYearId: string | null;
  dateFrom: string;
  dateTo: string;
};

const sortableColumns = [
  ["code", "Code"],
  ["name", "Account"],
  ["account_type", "Type"],
  ["total_debit", "Total Debit", true],
  ["total_credit", "Total Credit", true],
  ["net_debit", "Net Debit", true],
  ["net_credit", "Net Credit", true],
] as const;

export function TrialBalanceTab({
  scope,
  financialYearId,
  dateFrom,
  dateTo,
}: PeriodProps) {
  const sort = useReportSort<(typeof sortableColumns)[number][0]>();
  const query = useTrialBalance(scope, {
    financial_year_id: financialYearId,
    date_from: dateFrom.trim() || null,
    date_to: dateTo.trim() || null,
  });

  const data = query.data;
  const selection = useTableSelection(
    Array.isArray(data?.rows) ? data.rows : [],
    (row) => row.account_id,
  );

  if (query.isPending) {
    return <p role="status">Loading trial balance…</p>;
  }
  if (query.isError) {
    return (
      <div role="alert" className="diagnostic">
        <p>Unable to load trial balance.</p>
        <button
          type="button"
          onClick={() => {
            void query.refetch();
          }}
        >
          Retry
        </button>
      </div>
    );
  }

  if (!data || !Array.isArray(data.rows)) {
    return (
      <p role="status" className="diagnostic text-sm text-muted-foreground">
        No trial balance data available.
      </p>
    );
  }

  const rows = sort.rows(data.rows, (row, key) =>
    key === "code" || key === "name" || key === "account_type"
      ? row[key]
      : exactReportDecimal(row[key]),
  );

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="m-0 text-base font-semibold">Trial Balance</h2>
        <span
          className={`rounded-md border px-2.5 py-1 text-xs font-semibold ${
            data.is_balanced
              ? "border-success text-success"
              : "border-destructive text-destructive"
          }`}
        >
          {data.is_balanced ? "Balanced (Dr = Cr)" : "Unbalanced"}
        </span>
      </div>

      <div tabIndex={0} className="table-scroll overflow-x-auto rounded-md border border-border">
        <table className="w-full text-left text-xs sm:text-sm">
          <thead className="border-b bg-muted">
            <tr>
              <TableSelectAll selection={selection} />
              {sortableColumns.map(([key, label, numeric]) => (
                <SortableTableHeading
                  key={key}
                  className={numeric ? "text-right" : undefined}
                  {...sort.header(key)}
                >
                  {label}
                </SortableTableHeading>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => (
              <tr key={row.account_id} className="border-b">
                <TableSelectRow
                  selection={selection}
                  rowId={row.account_id}
                  label={`${row.code} ${row.name}`}
                />
                <td className="p-2 font-mono">{row.code}</td>
                <td className="p-2 font-medium">{row.name}</td>
                <td className="p-2 text-muted-foreground capitalize">
                  {row.account_type}
                </td>
                <td
                  className={`p-2 text-right font-mono ${
                    row.total_debit === "0.00"
                      ? "text-muted-foreground"
                      : "text-destructive"
                  }`}
                >
                  {formatINR(row.total_debit)}
                </td>
                <td
                  className={`p-2 text-right font-mono ${
                    row.total_credit === "0.00"
                      ? "text-muted-foreground"
                      : "text-success"
                  }`}
                >
                  {formatINR(row.total_credit)}
                </td>
                <td
                  className={`p-2 text-right font-mono ${
                    row.net_debit === "0.00"
                      ? "text-muted-foreground"
                      : "font-medium text-destructive"
                  }`}
                >
                  {row.net_debit === "0.00" ? "—" : formatINR(row.net_debit)}
                </td>
                <td
                  className={`p-2 text-right font-mono ${
                    row.net_credit === "0.00"
                      ? "text-muted-foreground"
                      : "font-medium text-success"
                  }`}
                >
                  {row.net_credit === "0.00" ? "—" : formatINR(row.net_credit)}
                </td>
              </tr>
            ))}
          </tbody>
          <tfoot className="bg-muted font-semibold">
            <tr>
              <td />
              <td colSpan={3} className="p-2">
                Totals
              </td>
              <td className="p-2 text-right font-mono text-destructive">
                {formatINR(data.total_debits)}
              </td>
              <td className="p-2 text-right font-mono text-success">
                {formatINR(data.total_credits)}
              </td>
              <td className="p-2 text-right font-mono text-destructive">
                {formatINR(data.total_net_debits)}
              </td>
              <td className="p-2 text-right font-mono text-success">
                {formatINR(data.total_net_credits)}
              </td>
            </tr>
          </tfoot>
        </table>
      </div>
    </div>
  );
}
