// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { Link } from "react-router";
import { formatDate, formatINR } from "@/lib/format";
import type { QueryScope } from "@/lib/ipc/query-keys";
import { usePartyLedger } from "@/features/payments/api/payments-api";
import { LedgerStatementPrintDialog } from "@/features/payments/components/LedgerStatementPrintDialog";
import { RecordReceiptDialog } from "@/features/payments/components/RecordReceiptDialog";

interface PartyLedgerPanelProps {
  partyId: string;
  scope: QueryScope | null;
}

export function PartyLedgerPanel({ partyId, scope }: PartyLedgerPanelProps) {
  const [fromDate, setFromDate] = useState("");
  const [toDate, setToDate] = useState("");
  const [receiptOpen, setReceiptOpen] = useState(false);
  const [dialogPaymentType, setDialogPaymentType] = useState<
    "receipt" | "payment"
  >("receipt");
  const [printOpen, setPrintOpen] = useState(false);

  const ledgerQuery = usePartyLedger(scope, {
    party_id: partyId,
    from_date: fromDate.trim() || null,
    to_date: toDate.trim() || null,
  });

  if (ledgerQuery.isPending) {
    return <p role="status">Loading party ledger…</p>;
  }
  if (ledgerQuery.isError || !ledgerQuery.data) {
    return (
      <div role="alert" className="diagnostic">
        <p className="m-0">Unable to load party ledger statement.</p>
      </div>
    );
  }

  const ledger = ledgerQuery.data;

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div className="flex flex-wrap gap-3">
          <div>
            <label htmlFor="ledger_from" className="block text-xs font-medium">
              From date
            </label>
            <input
              id="ledger_from"
              type="date"
              value={fromDate}
              onChange={(e) => setFromDate(e.target.value)}
              className="mt-1 min-h-11 rounded-md border border-input bg-background px-3 py-2 text-sm"
            />
          </div>
          <div>
            <label htmlFor="ledger_to" className="block text-xs font-medium">
              To date
            </label>
            <input
              id="ledger_to"
              type="date"
              value={toDate}
              onChange={(e) => setToDate(e.target.value)}
              className="mt-1 min-h-11 rounded-md border border-input bg-background px-3 py-2 text-sm"
            />
          </div>
        </div>

        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() => {
              setDialogPaymentType("receipt");
              setReceiptOpen(true);
            }}
            className="min-h-11 min-w-11 bg-primary text-primary-foreground"
          >
            Record receipt
          </button>
          <button
            type="button"
            onClick={() => {
              setDialogPaymentType("payment");
              setReceiptOpen(true);
            }}
            className="min-h-11 min-w-11"
          >
            Record vendor payment
          </button>
          <button
            type="button"
            onClick={() => setPrintOpen(true)}
            className="min-h-11 min-w-11"
          >
            Print / PDF statement
          </button>
        </div>
      </div>

      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-5">
        <div className="diagnostic m-0">
          <div className="text-xs text-muted-foreground">Opening balance</div>
          <div
            className={`mt-1 text-base font-semibold ${
              ledger.period_opening_balance_type.toLowerCase() === "cr"
                ? "text-success"
                : "text-destructive"
            }`}
          >
            {formatINR(ledger.period_opening_balance)}{" "}
            {ledger.period_opening_balance_type.toUpperCase()}
          </div>
        </div>
        <div className="diagnostic m-0">
          <div className="text-xs text-muted-foreground">Total debits</div>
          <div className="mt-1 text-base font-semibold text-destructive">
            {formatINR(ledger.total_debits)}
          </div>
        </div>
        <div className="diagnostic m-0">
          <div className="text-xs text-muted-foreground">Total credits</div>
          <div className="mt-1 text-base font-semibold text-success">
            {formatINR(ledger.total_credits)}
          </div>
        </div>
        <div className="diagnostic m-0">
          <div className="text-xs text-muted-foreground">Closing balance</div>
          <div
            className={`mt-1 text-base font-semibold ${
              ledger.closing_balance_type.toLowerCase() === "cr"
                ? "text-success"
                : "text-destructive"
            }`}
          >
            {formatINR(ledger.closing_balance)}{" "}
            {ledger.closing_balance_type.toUpperCase()}
          </div>
        </div>
        <div className="diagnostic m-0">
          <div className="text-xs text-muted-foreground">Unallocated advance</div>
          <div
            className={`mt-1 text-base font-semibold ${
              ledger.unallocated_advance !== "0.00" ? "text-success" : ""
            }`}
          >
            {formatINR(ledger.unallocated_advance)}
          </div>
        </div>
      </div>

      <div className="overflow-x-auto rounded-lg border border-border">
        <table className="w-full text-left text-sm">
          <thead className="border-b bg-muted">
            <tr>
              <th className="p-2">Date</th>
              <th className="p-2">Doc No.</th>
              <th className="p-2">Particulars</th>
              <th className="p-2 text-right">Debit</th>
              <th className="p-2 text-right">Credit</th>
              <th className="p-2 text-right">Running Balance</th>
            </tr>
          </thead>
          <tbody>
            <tr className="border-b font-medium">
              <td className="p-2">
                {ledger.from_date ? formatDate(ledger.from_date) : "Opening"}
              </td>
              <td className="p-2">—</td>
              <td className="p-2">Opening Balance</td>
              <td className="p-2 text-right">—</td>
              <td className="p-2 text-right">—</td>
              <td className="p-2 text-right">
                {formatINR(ledger.period_opening_balance)}{" "}
                {ledger.period_opening_balance_type.toUpperCase()}
              </td>
            </tr>
            {ledger.lines.map((line) => {
              const isInvoiceLink =
                line.entry_kind === "sales_invoice" ||
                line.entry_kind === "credit_note" ||
                line.entry_kind === "debit_note";
              const isPurchaseLink =
                line.entry_kind === "purchase_bill" ||
                line.entry_kind === "purchase_return";
              return (
                <tr key={line.id} className="border-b">
                  <td className="p-2">{formatDate(line.date)}</td>
                  <td className="p-2 font-mono">
                    {isInvoiceLink ? (
                      <Link
                        to={`/sales/${line.reference_id}`}
                        className="text-primary underline"
                      >
                        {line.doc_number}
                      </Link>
                    ) : isPurchaseLink ? (
                      <Link
                        to={`/purchases/${line.reference_id}`}
                        className="text-primary underline"
                      >
                        {line.doc_number}
                      </Link>
                    ) : (
                      line.doc_number
                    )}
                  </td>
                  <td className="p-2">{line.description}</td>
                  <td
                    className={`p-2 text-right font-medium ${
                      line.debit === "0.00" ? "text-muted-foreground" : "text-destructive"
                    }`}
                  >
                    {line.debit === "0.00" ? "—" : formatINR(line.debit)}
                  </td>
                  <td
                    className={`p-2 text-right font-medium ${
                      line.credit === "0.00" ? "text-muted-foreground" : "text-success"
                    }`}
                  >
                    {line.credit === "0.00" ? "—" : formatINR(line.credit)}
                  </td>
                  <td
                    className={`p-2 text-right font-semibold ${
                      line.running_balance_type.toLowerCase() === "cr"
                        ? "text-success"
                        : "text-destructive"
                    }`}
                  >
                    {formatINR(line.running_balance)}{" "}
                    {line.running_balance_type.toUpperCase()}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>

      <RecordReceiptDialog
        open={receiptOpen}
        onOpenChange={setReceiptOpen}
        scope={scope}
        defaultPartyId={partyId}
        defaultPaymentType={dialogPaymentType}
      />

      <LedgerStatementPrintDialog
        open={printOpen}
        onOpenChange={setPrintOpen}
        ledger={ledger}
        scope={scope}
      />
    </div>
  );
}
