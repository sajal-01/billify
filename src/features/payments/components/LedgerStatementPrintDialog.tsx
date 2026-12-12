// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { FileDown, Printer } from "lucide-react";
import { useMemo, useState } from "react";
import { PageActions } from "@/components/common/PageActions";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { formatDate, formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import type { QueryScope } from "@/lib/ipc/query-keys";
import { useBusinessSettings, useStates } from "@/features/setup/api/setup-api";
import { useExportPartyLedgerPdf } from "@/features/payments/api/payments-api";
import { generatePartyLedgerPdfBytes } from "@/features/sales/pdf/pdf-generator";
import type { PartyLedgerDto } from "@/types/generated/bindings";

interface LedgerStatementPrintDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  ledger: PartyLedgerDto;
  scope: QueryScope | null;
}

export function LedgerStatementPrintDialog({
  open,
  onOpenChange,
  ledger,
  scope,
}: LedgerStatementPrintDialogProps) {
  const [savedInfo, setSavedInfo] = useState<string | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);

  const settingsQuery = useBusinessSettings(scope);
  const statesQuery = useStates();
  const exportMutation = useExportPartyLedgerPdf();

  const business = settingsQuery.data?.profile;
  const stateNames = useMemo(() => {
    const map: Record<string, string> = {};
    for (const s of statesQuery.data ?? []) {
      map[s.code] = s.name;
    }
    return map;
  }, [statesQuery.data]);

  async function handleSavePdf() {
    if (!business) return;
    setSavedInfo(null);
    setExportError(null);
    try {
      const bytes = await generatePartyLedgerPdfBytes({
        ledger,
        business,
        stateNames,
      });
      const result = await exportMutation.mutateAsync({
        party_id: ledger.party_id,
        pdf_bytes: Array.from(bytes),
      });
      setSavedInfo(
        `Saved ${result.file_name} (${result.size_bytes} bytes) to app exports folder: ${result.export_path}`,
      );
    } catch (err: unknown) {
      setExportError(
        err instanceof IpcError
          ? err.message
          : "Unable to export ledger PDF.",
      );
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-4xl">
        <DialogHeader className="no-print">
          <DialogTitle>Printable Party Ledger Statement</DialogTitle>
          <DialogDescription>
            Review, print, or save an offline A4 PDF statement for{" "}
            {ledger.party_name}.
          </DialogDescription>
        </DialogHeader>

        <PageActions className="no-print border-b border-border pb-3">
          <Button
            type="button"
            variant="outline"
            onClick={() => window.print()}
            className="min-h-11 min-w-11"
          >
            <Printer aria-hidden="true" className="size-4" />
            Print statement
          </Button>
          <Button
            type="button"
            variant="outline"
            disabled={!business || exportMutation.isPending}
            onClick={() => {
              void handleSavePdf();
            }}
            className="min-h-11 min-w-11"
          >
            <FileDown aria-hidden="true" className="size-4" />
            {exportMutation.isPending ? "Generating PDF…" : "Save Ledger PDF"}
          </Button>
        </PageActions>

        {savedInfo && (
          <p role="status" className="no-print rounded border border-success p-2 text-xs text-success">
            {savedInfo}
          </p>
        )}
        {exportError && (
          <p role="alert" className="no-print rounded border border-destructive p-2 text-xs text-destructive">
            {exportError}
          </p>
        )}

        <div className="invoice-print-sheet rounded-lg border border-border bg-white p-5 text-slate-900">
          <div className="flex flex-wrap justify-between gap-4 border-b border-slate-200 pb-3">
            <div>
              <h2 className="m-0 text-base font-bold text-[#0F5E7A]">
                {business?.trade_name ?? business?.legal_name ?? "Supplier"}
              </h2>
              <p className="m-0 text-xs">
                GSTIN: {business?.gstin ?? "Unregistered"}
              </p>
            </div>
            <div className="text-right">
              <div className="text-sm font-bold text-[#0F5E7A]">
                PARTY LEDGER STATEMENT
              </div>
              <div className="text-xs">
                Period: {ledger.from_date ? formatDate(ledger.from_date) : "Start"}{" "}
                – {ledger.to_date ? formatDate(ledger.to_date) : "Present"}
              </div>
            </div>
          </div>

          <div className="mt-3 flex flex-wrap justify-between gap-3 border-b border-slate-200 pb-3 text-xs">
            <div>
              <div className="font-semibold">{ledger.party_name}</div>
              <div>GSTIN: {ledger.party_gstin ?? "Unregistered"}</div>
            </div>
            <div className="text-right">
              <div>
                Open Invoices Due:{" "}
                <strong>{formatINR(ledger.open_invoices_due)}</strong>
              </div>
              <div>
                Unallocated Advance:{" "}
                <strong>{formatINR(ledger.unallocated_advance)}</strong>
              </div>
            </div>
          </div>

          <table className="mt-3 w-full border-collapse text-left text-xs">
            <thead>
              <tr className="border-b border-slate-300 bg-slate-100">
                <th className="p-1.5">Date</th>
                <th className="p-1.5">Doc No.</th>
                <th className="p-1.5">Particulars</th>
                <th className="p-1.5 text-right">Debit</th>
                <th className="p-1.5 text-right">Credit</th>
                <th className="p-1.5 text-right">Running Balance</th>
              </tr>
            </thead>
            <tbody>
              <tr className="border-b border-slate-200 font-medium">
                <td className="p-1.5">
                  {ledger.from_date ? formatDate(ledger.from_date) : "Opening"}
                </td>
                <td className="p-1.5">—</td>
                <td className="p-1.5">Opening Balance</td>
                <td className="p-1.5 text-right">—</td>
                <td className="p-1.5 text-right">—</td>
                <td className="p-1.5 text-right">
                  {formatINR(ledger.period_opening_balance)}{" "}
                  {ledger.period_opening_balance_type.toUpperCase()}
                </td>
              </tr>
              {ledger.lines.map((line) => (
                <tr key={line.id} className="border-b border-slate-200">
                  <td className="p-1.5">{formatDate(line.date)}</td>
                  <td className="p-1.5 font-mono">{line.doc_number}</td>
                  <td className="p-1.5">{line.description}</td>
                  <td
                    className={`p-1.5 text-right ${
                      line.debit === "0.00" ? "" : "font-medium text-red-700"
                    }`}
                  >
                    {line.debit === "0.00" ? "—" : formatINR(line.debit)}
                  </td>
                  <td
                    className={`p-1.5 text-right ${
                      line.credit === "0.00" ? "" : "font-medium text-emerald-700"
                    }`}
                  >
                    {line.credit === "0.00" ? "—" : formatINR(line.credit)}
                  </td>
                  <td className="p-1.5 text-right font-semibold">
                    {formatINR(line.running_balance)}{" "}
                    {line.running_balance_type.toUpperCase()}
                  </td>
                </tr>
              ))}
              <tr className="bg-slate-100 font-bold">
                <td className="p-1.5" colSpan={3}>
                  Closing Balance
                </td>
                <td className="p-1.5 text-right text-red-700">
                  {formatINR(ledger.total_debits)}
                </td>
                <td className="p-1.5 text-right text-emerald-700">
                  {formatINR(ledger.total_credits)}
                </td>
                <td className="p-1.5 text-right">
                  {formatINR(ledger.closing_balance)}{" "}
                  {ledger.closing_balance_type.toUpperCase()}
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </DialogContent>
    </Dialog>
  );
}
