// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatINR } from "@/lib/format";
import {
  useBalanceSheet,
  useProfitAndLoss,
} from "@/features/reports/api/reports-api";
import type { PeriodProps } from "@/features/reports/components/TrialBalanceTab";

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
      <section aria-label="Profit and Loss" className="diagnostic space-y-3">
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

        <div>
          <h3 className="m-0 mb-1 text-xs font-semibold uppercase text-muted-foreground">
            Income
          </h3>
          <table className="w-full text-xs sm:text-sm">
            <tbody>
              {pnl.income_rows.length === 0 ? (
                <tr>
                  <td className="py-1 text-muted-foreground">
                    No income posted.
                  </td>
                </tr>
              ) : (
                pnl.income_rows.map((r) => (
                  <tr key={r.account_id} className="border-b">
                    <td className="py-1 pr-2 font-mono">{r.code}</td>
                    <td className="py-1 pr-2">{r.name}</td>
                    <td className="py-1 text-right font-mono">
                      {formatINR(r.amount)}
                    </td>
                  </tr>
                ))
              )}
              <tr className="font-semibold">
                <td colSpan={2} className="py-1.5">
                  Total Income
                </td>
                <td className="py-1.5 text-right font-mono">
                  {formatINR(pnl.total_income)}
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <div>
          <h3 className="m-0 mb-1 text-xs font-semibold uppercase text-muted-foreground">
            Expenses
          </h3>
          <table className="w-full text-xs sm:text-sm">
            <tbody>
              {pnl.expense_rows.length === 0 ? (
                <tr>
                  <td className="py-1 text-muted-foreground">
                    No expenses posted.
                  </td>
                </tr>
              ) : (
                pnl.expense_rows.map((r) => (
                  <tr key={r.account_id} className="border-b">
                    <td className="py-1 pr-2 font-mono">{r.code}</td>
                    <td className="py-1 pr-2">{r.name}</td>
                    <td className="py-1 text-right font-mono">
                      {formatINR(r.amount)}
                    </td>
                  </tr>
                ))
              )}
              <tr className="font-semibold">
                <td colSpan={2} className="py-1.5">
                  Total Expenses
                </td>
                <td className="py-1.5 text-right font-mono">
                  {formatINR(pnl.total_expenses)}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>

      <section aria-label="Balance Sheet" className="diagnostic space-y-3">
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

        <div>
          <h3 className="m-0 mb-1 text-xs font-semibold uppercase text-muted-foreground">
            Assets
          </h3>
          <table className="w-full text-xs sm:text-sm">
            <tbody>
              {bs.asset_rows.length === 0 ? (
                <tr>
                  <td className="py-1 text-muted-foreground">
                    No asset balances.
                  </td>
                </tr>
              ) : (
                bs.asset_rows.map((r) => (
                  <tr key={r.account_id} className="border-b">
                    <td className="py-1 pr-2 font-mono">{r.code}</td>
                    <td className="py-1 pr-2">{r.name}</td>
                    <td className="py-1 text-right font-mono">
                      {formatINR(r.amount)}
                    </td>
                  </tr>
                ))
              )}
              <tr className="font-semibold">
                <td colSpan={2} className="py-1.5">
                  Total Assets
                </td>
                <td className="py-1.5 text-right font-mono">
                  {formatINR(bs.total_assets)}
                </td>
              </tr>
            </tbody>
          </table>
        </div>

        <div>
          <h3 className="m-0 mb-1 text-xs font-semibold uppercase text-muted-foreground">
            Liabilities &amp; Equity
          </h3>
          <table className="w-full text-xs sm:text-sm">
            <tbody>
              {bs.liability_rows.map((r) => (
                <tr key={r.account_id} className="border-b">
                  <td className="py-1 pr-2 font-mono">{r.code}</td>
                  <td className="py-1 pr-2">{r.name}</td>
                  <td className="py-1 text-right font-mono">
                    {formatINR(r.amount)}
                  </td>
                </tr>
              ))}
              {bs.equity_rows.map((r) => (
                <tr key={r.account_id} className="border-b">
                  <td className="py-1 pr-2 font-mono">{r.code}</td>
                  <td className="py-1 pr-2">{r.name}</td>
                  <td className="py-1 text-right font-mono">
                    {formatINR(r.amount)}
                  </td>
                </tr>
              ))}
              <tr className="border-b">
                <td className="py-1 pr-2 font-mono">—</td>
                <td className="py-1 pr-2">Current Period Net Profit / Loss</td>
                <td className="py-1 text-right font-mono">
                  {formatINR(bs.current_period_net_profit)}
                </td>
              </tr>
              <tr className="font-semibold">
                <td colSpan={2} className="py-1.5">
                  Total Liabilities &amp; Equity
                </td>
                <td className="py-1.5 text-right font-mono">
                  {formatINR(bs.total_liabilities_and_equity)}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>
    </div>
  );
}
