// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { useState } from "react";
import { TablePagination } from "@/components/common/TablePagination";
import { useReportOffset } from "../hooks/use-report-offset";
import { SortableTableHeading } from "@/components/ui/sortable-table-heading";
import { exactReportDecimal, useReportSort } from "../hooks/use-report-sort";
import { formatDate, formatINR } from "@/lib/format";
import {
  useAccountLedger,
  useAccountsList,
} from "@/features/reports/api/reports-api";
import type { PeriodProps } from "@/features/reports/components/TrialBalanceTab";

const pageSize = 200;

const sortableColumns = [
  ["entry_date", "Date"],
  ["source_doc_type", "Source"],
  ["narration", "Narration / Line"],
  ["party_name", "Party"],
  ["debit", "Debit", true],
  ["credit", "Credit", true],
] as const;

export function AccountLedgerTab({
  scope,
  financialYearId,
  dateFrom,
  dateTo,
}: PeriodProps) {
  const sort = useReportSort<(typeof sortableColumns)[number][0]>({
    key: "entry_date",
    direction: "asc",
  });
  const accountsQuery = useAccountsList(scope, false);
  const accounts = accountsQuery.data ?? [];
  const [selectedAccountId, setSelectedAccountId] = useState("");
  const effectiveAccountId = accounts.some(({ id }) => id === selectedAccountId)
    ? selectedAccountId
    : accounts[0]?.id ?? "";
  const { offset, setOffset } = useReportOffset([
    scope?.businessId, scope?.financialYearId, effectiveAccountId, financialYearId, dateFrom, dateTo,
  ]);

  const ledgerQuery = useAccountLedger(scope, {
    account_id: effectiveAccountId,
    financial_year_id: financialYearId,
    date_from: dateFrom.trim() || null,
    date_to: dateTo.trim() || null,
    limit: pageSize,
    offset,
  });

  const rows = sort.rows(ledgerQuery.data?.lines ?? [], (row, key) =>
    key === "debit" || key === "credit"
      ? exactReportDecimal(row[key])
      : row[key],
  );

  const selection = useTableSelection(rows, (line) => line.line_id);

  return (
    <div className="space-y-3">
      <div className="diagnostic flex flex-wrap items-end gap-3">
        <div className="min-w-[min(100%,16.25rem)] flex-1">
          <label
            htmlFor="acct_ledger_select"
            className="block text-xs font-medium"
          >
            Account
          </label>
          <select
            id="acct_ledger_select"
            value={effectiveAccountId}
            onChange={(e) => setSelectedAccountId(e.target.value)}
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 text-sm"
          >
            {accounts.map((acct) => (
              <option key={acct.id} value={acct.id}>
                {acct.code} — {acct.name} ({acct.account_type})
              </option>
            ))}
          </select>
        </div>

        {ledgerQuery.data && (
          <div className="flex flex-wrap gap-4 text-xs sm:text-sm">
            <div>
              <span className="text-muted-foreground">Opening: </span>
              <strong className="font-mono">
                {formatINR(ledgerQuery.data.opening_balance)}{" "}
                {ledgerQuery.data.opening_side}
              </strong>
            </div>
            <div>
              <span className="text-muted-foreground">Closing: </span>
              <strong className="font-mono">
                {formatINR(ledgerQuery.data.closing_balance)}{" "}
                {ledgerQuery.data.closing_side}
              </strong>
            </div>
          </div>
        )}
      </div>

      {ledgerQuery.isPending ? (
        <p role="status">Loading account ledger…</p>
      ) : ledgerQuery.isError ? (
        <div role="alert" className="diagnostic">
          <p>Unable to load account ledger.</p>
          <button
            type="button"
            onClick={() => {
              void ledgerQuery.refetch();
            }}
          >
            Retry
          </button>
        </div>
      ) : ledgerQuery.data.lines.length === 0 ? (
        <p className="diagnostic text-sm text-muted-foreground">
          No journal entries recorded for this account in the selected range.
        </p>
      ) : (
        <div tabIndex={0} className="table-scroll overflow-x-auto rounded-md border border-border">
          <table className="w-full text-left text-xs sm:text-sm">
            <caption className="caption-bottom p-2 text-xs text-muted-foreground">
              {ledgerQuery.data.total_rows > ledgerQuery.data.lines.length &&
                "Sorting applies to this page only. "}
              Balances reflect chronological posting order.
            </caption>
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
                <th className="p-2 text-right">Balance</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((line) => (
                <tr key={line.line_id} className="border-b">
                  <TableSelectRow
                    selection={selection}
                    rowId={line.line_id}
                    label={line.description || line.narration}
                  />
                  <td className="p-2 whitespace-nowrap">
                    {formatDate(line.entry_date)}
                  </td>
                  <td className="p-2 font-mono text-xs">
                    {line.source_doc_type}
                  </td>
                  <td className="p-2">
                    <div className="font-medium">{line.narration}</div>
                    {line.description && (
                      <div className="text-xs text-muted-foreground">
                        {line.description}
                      </div>
                    )}
                  </td>
                  <td className="p-2 text-muted-foreground">
                    {line.party_name ?? "—"}
                  </td>
                  <td
                    className={`p-2 text-right font-mono font-medium ${
                      line.debit === "0.00"
                        ? "text-muted-foreground"
                        : "text-destructive"
                    }`}
                  >
                    {line.debit === "0.00" ? "—" : formatINR(line.debit)}
                  </td>
                  <td
                    className={`p-2 text-right font-mono font-medium ${
                      line.credit === "0.00"
                        ? "text-muted-foreground"
                        : "text-success"
                    }`}
                  >
                    {line.credit === "0.00" ? "—" : formatINR(line.credit)}
                  </td>
                  <td
                    className={`p-2 text-right font-mono font-semibold ${
                      line.running_side.toLowerCase() === "cr"
                        ? "text-success"
                        : "text-destructive"
                    }`}
                  >
                    {formatINR(line.running_balance)} {line.running_side}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {ledgerQuery.isSuccess && (
        <TablePagination
          total={ledgerQuery.data.total_rows}
          offset={offset}
          pageSize={pageSize}
          onPageChange={setOffset}
          disabled={ledgerQuery.isFetching}
        />
      )}
    </div>
  );
}
