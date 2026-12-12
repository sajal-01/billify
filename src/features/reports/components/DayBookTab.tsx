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
import { ArrowDown, ArrowUp } from "lucide-react";
import { SortableTableHeading } from "@/components/ui/sortable-table-heading";
import type { DayBookEntryDto } from "@/types/generated/bindings";
import { exactReportDecimal, useReportSort } from "../hooks/use-report-sort";
import { formatDate, formatINR } from "@/lib/format";
import { useDayBook } from "@/features/reports/api/reports-api";
import type { PeriodProps } from "@/features/reports/components/TrialBalanceTab";

const pageSize = 50;

export function DayBookTab({
  scope,
  financialYearId,
  dateFrom,
  dateTo,
}: PeriodProps) {
  const sort = useReportSort<"entry_date">({
    key: "entry_date",
    direction: "desc",
  });
  const dateSort = sort.header("entry_date");
  const DateArrow = dateSort.direction === "asc" ? ArrowUp : ArrowDown;
  const [sourceType, setSourceType] = useState("");
  const { offset, setOffset } = useReportOffset([
    scope?.businessId, scope?.financialYearId, financialYearId, dateFrom, dateTo, sourceType,
  ]);
  const query = useDayBook(scope, {
    financial_year_id: financialYearId,
    date_from: dateFrom.trim() || null,
    date_to: dateTo.trim() || null,
    source_doc_type: sourceType || null,
    limit: pageSize,
    offset,
  });
  const entries = sort.rows(
    query.data?.entries ?? [],
    (entry) => entry.entry_date,
  );

  return (
    <div className="space-y-3">
      <div className="diagnostic flex flex-wrap items-end justify-between gap-3">
        <div>
          <label
            htmlFor="daybook_source_filter"
            className="block text-xs font-medium"
          >
            Document Type Filter
          </label>
          <select
            id="daybook_source_filter"
            value={sourceType}
            onChange={(e) => setSourceType(e.target.value)}
            className="mt-1 min-h-11 rounded-md border border-input bg-background px-3 py-2 text-sm"
          >
            <option value="">All entries</option>
            <option value="sales_invoice">Sales invoice</option>
            <option value="sales_invoice_cancel">Sales invoice cancel</option>
            <option value="credit_note">Credit note</option>
            <option value="debit_note">Debit note</option>
            <option value="purchase_bill">Purchase bill</option>
            <option value="purchase_return">Purchase return</option>
            <option value="receipt">Receipt</option>
            <option value="payment">Payment</option>
            <option value="opening_stock">Opening stock</option>
            <option value="adjustment">Stock adjustment</option>
            <option value="production_output">Production completion</option>
            <option value="production_reversal">Production reversal</option>
          </select>
        </div>

        {query.data && (
          <div className="text-xs sm:text-sm">
            Entries: <strong>{query.data.total}</strong> · Total Debits/Credits:{" "}
            <strong className="font-mono">
              {formatINR(query.data.total_debits)}
            </strong>
          </div>
        )}
      </div>

      {query.isPending ? (
        <p role="status">Loading day book…</p>
      ) : query.isError ? (
        <div role="alert" className="diagnostic">
          <p>Unable to load day book.</p>
          <button
            type="button"
            onClick={() => {
              void query.refetch();
            }}
          >
            Retry
          </button>
        </div>
      ) : query.data.entries.length === 0 ? (
        <p className="diagnostic text-sm text-muted-foreground">
          No journal entries found for the selected filters.
        </p>
      ) : (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center gap-x-3 text-sm">
            <button
              type="button"
              onClick={dateSort.onSort}
              className="table-sort-trigger inline-flex min-h-11 items-center gap-1 rounded text-sm font-medium hover:bg-transparent"
            >
              Date
              <DateArrow className="size-3.5" aria-hidden="true" />
              <span className="sr-only">
                :{" "}
                {dateSort.direction === "asc" ? "oldest first" : "newest first"}
              </span>
            </button>
            {query.data.total > query.data.entries.length && (
              <span className="text-xs text-muted-foreground">
                Sorting applies to this page only.
              </span>
            )}
          </div>
          {entries.map((entry) => (
            <article
              key={entry.id}
              className="rounded-md border border-border bg-card p-3"
            >
              <div className="flex flex-wrap items-center justify-between gap-2 border-b border-border pb-2 text-xs sm:text-sm">
                <div>
                  <span className="font-semibold">
                    {formatDate(entry.entry_date)}
                  </span>{" "}
                  ·{" "}
                  <span className="font-mono text-xs text-muted-foreground">
                    {entry.source_doc_type}
                  </span>{" "}
                  — <span>{entry.narration}</span>
                </div>
                <div className="flex items-center gap-2">
                  <span
                    className={`rounded border px-2 py-0.5 text-xs ${
                      entry.status === "reversed"
                        ? "border-destructive text-destructive"
                        : "border-success text-success"
                    }`}
                  >
                    {entry.status}
                  </span>
                  <span className="font-mono font-semibold">
                    {formatINR(entry.total_amount)}
                  </span>
                </div>
              </div>
              <DayBookJournalLines entry={entry} />
            </article>
          ))}
        </div>
      )}
      {query.isSuccess && (
        <TablePagination
          total={query.data.total}
          offset={offset}
          pageSize={pageSize}
          onPageChange={setOffset}
          disabled={query.isFetching}
        />
      )}
    </div>
  );
}

const journalColumns = [
  ["line_no", "Line"],
  ["account_code", "Code"],
  ["account_name", "Account"],
  ["description", "Description"],
  ["debit", "Debit", true],
  ["credit", "Credit", true],
] as const;

function DayBookJournalLines({ entry }: { entry: DayBookEntryDto }) {
  const sort = useReportSort<(typeof journalColumns)[number][0]>({
    key: "line_no",
    direction: "asc",
  });
  const lines = sort.rows(entry.lines, (line, key) => {
    if (key === "line_no") return BigInt(line.line_no);
    if (key === "debit" || key === "credit")
      return exactReportDecimal(line[key]);
    return line[key];
  });

  const selection = useTableSelection(lines, (line) => line.line_id);

  return (
    <div tabIndex={0} className="table-scroll mt-2 overflow-x-auto">
      <table className="w-full text-left text-xs">
        <caption className="sr-only">Journal lines: {entry.narration}</caption>
        <thead className="border-b bg-muted">
          <tr>
            <TableSelectAll selection={selection} />
            {journalColumns.map(([key, label, numeric]) => (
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
          {lines.map((line) => (
            <tr key={line.line_id} className="border-b last:border-b-0">
              <TableSelectRow
                selection={selection}
                rowId={line.line_id}
                label={`Journal line ${line.line_no}: ${line.account_name}`}
              />
              <td className="p-2 tabular-nums">{line.line_no}</td>
              <td className="p-2 font-mono">{line.account_code}</td>
              <td className="p-2 font-medium">
                {line.account_name}
                {line.party_name ? ` (${line.party_name})` : ""}
              </td>
              <td className="p-2 text-muted-foreground">{line.description}</td>
              <td className="p-2 text-right font-mono font-medium text-destructive">
                {line.debit === "0.00" ? "" : `Dr ${formatINR(line.debit)}`}
              </td>
              <td className="p-2 text-right font-mono font-medium text-success">
                {line.credit === "0.00" ? "" : `Cr ${formatINR(line.credit)}`}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
