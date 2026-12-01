// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { formatDate, formatINR } from "@/lib/format";
import {
  useAccountLedger,
  useAccountsList,
} from "@/features/reports/api/reports-api";
import type { PeriodProps } from "@/features/reports/components/TrialBalanceTab";

export function AccountLedgerTab({
  scope,
  financialYearId,
  dateFrom,
  dateTo,
}: PeriodProps) {
  const accountsQuery = useAccountsList(scope, false);
  const accounts = accountsQuery.data ?? [];
  const [selectedAccountId, setSelectedAccountId] = useState("");
  const effectiveAccountId = selectedAccountId || accounts[0]?.id || "";

  const ledgerQuery = useAccountLedger(scope, {
    account_id: effectiveAccountId,
    financial_year_id: financialYearId,
    date_from: dateFrom.trim() || null,
    date_to: dateTo.trim() || null,
    limit: 200,
    offset: 0,
  });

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
        <div className="overflow-x-auto rounded-md border border-border">
          <table className="w-full text-left text-xs sm:text-sm">
            <thead className="border-b bg-muted">
              <tr>
                <th className="p-2">Date</th>
                <th className="p-2">Source</th>
                <th className="p-2">Narration / Line</th>
                <th className="p-2">Party</th>
                <th className="p-2 text-right">Debit</th>
                <th className="p-2 text-right">Credit</th>
                <th className="p-2 text-right">Balance</th>
              </tr>
            </thead>
            <tbody>
              {ledgerQuery.data.lines.map((line) => (
                <tr key={line.line_id} className="border-b">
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
                      line.debit === "0.00" ? "text-muted-foreground" : "text-destructive"
                    }`}
                  >
                    {line.debit === "0.00" ? "—" : formatINR(line.debit)}
                  </td>
                  <td
                    className={`p-2 text-right font-mono font-medium ${
                      line.credit === "0.00" ? "text-muted-foreground" : "text-success"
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
    </div>
  );
}
