// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { ReactNode } from "react";
import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import type { StatementAccountRowDto } from "@/types/generated/bindings";
import { SortableTableHeading } from "@/components/ui/sortable-table-heading";
import { exactReportDecimal, useReportSort } from "../hooks/use-report-sort";
import { formatINR } from "@/lib/format";
import {
  useBalanceSheet,
  useProfitAndLoss,
} from "@/features/reports/api/reports-api";
import type { PeriodProps } from "@/features/reports/components/TrialBalanceTab";

type StatementSortKey = "code" | "name" | "amount";

function StatementTable({
  title,
  rows,
  emptyMessage,
  total,
  children,
}: {
  title: string;
  rows: StatementAccountRowDto[];
  emptyMessage?: string;
  total: string;
  children?: ReactNode;
}) {
  const sort = useReportSort<StatementSortKey>();
  const selection = useTableSelection(rows, (row) => row.account_id);
  const sortedRows = sort.rows(rows, (row, key) =>
    key === "amount" ? exactReportDecimal(row[key]) : row[key],
  );

  return (
    <div>
      <h3 className="m-0 mb-1 text-xs font-semibold text-muted-foreground uppercase">
        {title}
      </h3>
      <div tabIndex={0} className="table-scroll overflow-x-auto rounded-md border border-border">
        <table className="w-full border-collapse text-xs sm:text-sm" aria-label={title}>
          <thead className="border-b border-border bg-muted">
            <tr>
              <TableSelectAll selection={selection} className="border border-border" />
              <SortableTableHeading className="border border-border" {...sort.header("code")}>Code</SortableTableHeading>
              <SortableTableHeading className="border border-border" {...sort.header("name")}>Account</SortableTableHeading>
              <SortableTableHeading className="border border-border text-right" {...sort.header("amount")}>
                Amount
              </SortableTableHeading>
            </tr>
          </thead>
          <tbody>
            {sortedRows.map((row) => (
              <tr key={row.account_id} className="border-b border-border">
                <TableSelectRow
                  selection={selection}
                  rowId={row.account_id}
                  className="border border-border"
                  label={`${row.code} ${row.name}`}
                />
                <td className="border border-border px-2 py-1 font-mono">{row.code}</td>
                <td className="border border-border px-2 py-1">{row.name}</td>
                <td className="border border-border px-2 py-1 text-right font-mono">{formatINR(row.amount)}</td>
              </tr>
            ))}
            {rows.length === 0 && emptyMessage && (
              <tr>
                <td colSpan={4} className="border border-border px-2 py-1 text-muted-foreground">{emptyMessage}</td>
              </tr>
            )}
            {children}
          </tbody>
          <tfoot className="border-t border-border">
            <tr className="font-semibold">
              <td className="border border-border" />
              <th scope="row" colSpan={2} className="border border-border px-2 py-1.5 text-left">Total {title}</th>
              <td className="border border-border px-2 py-1.5 text-right font-mono">{formatINR(total)}</td>
            </tr>
          </tfoot>
        </table>
      </div>
    </div>
  );
}

export function StatementsTab({
  scope,
  financialYearId,
  dateFrom,
  dateTo,
}: PeriodProps) {
  const pnlQuery = useProfitAndLoss(scope, {
    financial_year_id: financialYearId,
    date_from: dateFrom.trim() || null,
    date_to: dateTo.trim() || null,
  });
  const bsQuery = useBalanceSheet(scope, {
    financial_year_id: financialYearId,
    as_of_date: dateTo.trim() || null,
  });

  if (pnlQuery.isPending || bsQuery.isPending) {
    return <p role="status">Loading financial statements…</p>;
  }
  if (pnlQuery.isError || bsQuery.isError) {
    return (
      <div role="alert" className="diagnostic">
        <p>Unable to load financial statements.</p>
        <button
          type="button"
          onClick={() => {
            void pnlQuery.refetch();
            void bsQuery.refetch();
          }}
        >
          Retry
        </button>
      </div>
    );
  }

  const pnl = pnlQuery.data;
  const bs = bsQuery.data;
  return (
    <div className="grid gap-4 lg:grid-cols-2">
      <section aria-label="Profit and Loss" className="diagnostic min-w-0 space-y-3">
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-base font-semibold">Profit &amp; Loss</h2>
          <span
            className={`rounded border px-2 py-0.5 text-xs font-semibold ${
              pnl.is_profit
                ? "border-success text-success"
                : "border-destructive text-destructive"
            }`}
          >
            {pnl.is_profit ? "Net Profit" : "Net Loss"}:{" "}
            {formatINR(pnl.net_profit)}
          </span>
        </div>

        <StatementTable
          title="Income"
          rows={pnl.income_rows}
          emptyMessage="No income posted."
          total={pnl.total_income}
        />
        <StatementTable
          title="Expenses"
          rows={pnl.expense_rows}
          emptyMessage="No expenses posted."
          total={pnl.total_expenses}
        />
      </section>

      <section aria-label="Balance Sheet" className="diagnostic min-w-0 space-y-3">
        <div className="flex items-center justify-between">
          <h2 className="m-0 text-base font-semibold">Balance Sheet</h2>
          <span
            className={`rounded border px-2 py-0.5 text-xs font-semibold ${
              bs.is_balanced
                ? "border-success text-success"
                : "border-destructive text-destructive"
            }`}
          >
            {bs.is_balanced ? "Assets = L + E" : "Mismatch"}
          </span>
        </div>

        <StatementTable
          title="Assets"
          rows={bs.asset_rows}
          emptyMessage="No asset balances."
          total={bs.total_assets}
        />
        <StatementTable
          title="Liabilities & Equity"
          rows={[...bs.liability_rows, ...bs.equity_rows]}
          total={bs.total_liabilities_and_equity}
        >
          <tr className="border-b border-border">
            <td className="border border-border" />
            <td className="border border-border px-2 py-1 font-mono">—</td>
            <td className="border border-border px-2 py-1">Current Period Net Profit / Loss</td>
            <td className="border border-border px-2 py-1 text-right font-mono">
              {formatINR(bs.current_period_net_profit)}
            </td>
          </tr>
        </StatementTable>
      </section>
    </div>
  );
}
