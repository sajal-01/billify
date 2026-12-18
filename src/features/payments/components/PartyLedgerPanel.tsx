// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  TableSelectAll,
  TableSelectRow,
  useTableSelection,
} from "@/components/common/TableSelection";
import { Banknote, Printer, Receipt, Share2 } from "lucide-react";
import { PageActions } from "@/components/common/PageActions";
import { DateRangePicker } from "@/components/ui/date-range-picker";
import { Button } from "@/components/ui/button";
import { useState } from "react";
import { Link } from "react-router";
import { formatDate, formatINR } from "@/lib/format";
import type { QueryScope } from "@/lib/ipc/query-keys";
import { SortableTableHeading } from "@/components/ui/sortable-table-heading";
import { exactPaymentAmount, usePaymentTableSort } from "@/features/payments/hooks/use-payment-table-sort";
import { usePartyLedger } from "@/features/payments/api/payments-api";
import { ShareDocumentDialog } from "@/features/sharing/components/ShareDocumentDialog";
import { usePartyDetail } from "@/features/parties/api/parties-api";
import { useBusinessSettings } from "@/features/setup/api/setup-api";
import { documentShareMessage } from "@/features/reminders/reminder-templates";
import { useProjects } from "@/features/sales/api/sales-api";
import { LedgerStatementPrintDialog } from "@/features/payments/components/LedgerStatementPrintDialog";
import { RecordReceiptDialog } from "@/features/payments/components/RecordReceiptDialog";

const ledgerColumns = [
  ["date", "Date"],
  ["doc_number", "Doc No."],
  ["description", "Particulars"],
  ["debit", "Debit", true],
  ["credit", "Credit", true],
] as const;

interface PartyLedgerPanelProps {
  partyId: string;
  scope: QueryScope | null;
}

export function PartyLedgerPanel({ partyId, scope }: PartyLedgerPanelProps) {
  const sort = usePaymentTableSort<(typeof ledgerColumns)[number][0]>("date");
  const [fromDate, setFromDate] = useState("");
  const [toDate, setToDate] = useState("");
  const [projectId, setProjectId] = useState("");
  const [receiptOpen, setReceiptOpen] = useState(false);
  const [dialogPaymentType, setDialogPaymentType] = useState<
    "receipt" | "payment"
  >("receipt");
  const [printOpen, setPrintOpen] = useState(false);
  const [shareOpen, setShareOpen] = useState(false);
  const partyQuery = usePartyDetail(scope, partyId);
  const businessQuery = useBusinessSettings(scope);

  const ledgerQuery = usePartyLedger(scope, {
    party_id: partyId,
    from_date: fromDate.trim() || null,
    to_date: toDate.trim() || null,
    project_id: projectId.trim() || null,
  });
  const projectsQuery = useProjects(scope, partyId);

  const selection = useTableSelection(ledgerQuery.data?.lines ?? [], (line) => line.id);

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
  const lines = sort.rows(ledger.lines, (line, key) =>
    key === "debit" || key === "credit" ? exactPaymentAmount(line[key]) : line[key],
  );

  return (
    <div className="space-y-4">
      <PageActions>
        <Button
          type="button"
          onClick={() => {
            setDialogPaymentType("receipt");
            setReceiptOpen(true);
          }}
          variant="success"
          className="min-h-11 min-w-11"
        >
          <Receipt aria-hidden="true" className="size-4" />
          Record receipt
        </Button>
        <Button
          type="button"
          onClick={() => {
            setDialogPaymentType("payment");
            setReceiptOpen(true);
          }}
          variant="success"
          className="min-h-11 min-w-11"
        >
          <Banknote aria-hidden="true" className="size-4" />
          Record vendor payment
        </Button>
        <Button
          type="button"
          onClick={() => setPrintOpen(true)}
          variant="outline"
          className="min-h-11 min-w-11"
        >
          <Printer aria-hidden="true" className="size-4" />
          Print / PDF statement
        </Button>
        <Button
          type="button"
          onClick={() => setShareOpen(true)}
          variant="outline"
          className="min-h-11 min-w-11"
        >
          <Share2 aria-hidden="true" className="size-4" />
          Share statement
        </Button>
      </PageActions>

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

      <DateRangePicker
        from={fromDate}
        to={toDate}
        fromLabel="From date"
        toLabel="To date"
        onChange={(from, to) => {
          setFromDate(from);
          setToDate(to);
        }}
      />

      <div>
        <label htmlFor="ledger_project_filter" className="block text-sm font-medium">
          Project
        </label>
        <select
          id="ledger_project_filter"
          value={projectId}
          onChange={(event) => setProjectId(event.target.value)}
          className="mt-1 min-h-11 rounded-md border border-input bg-background px-3 py-2"
        >
          <option value="">All projects</option>
          {(Array.isArray(projectsQuery.data) ? projectsQuery.data : []).map((project) => (
            <option key={project.id} value={project.id}>
              {project.name}
            </option>
          ))}
        </select>
        {projectId && (
          <p className="mt-1 text-xs text-muted-foreground">
            Project view filters invoices tagged to the project and receipts
            allocated to them. The opening balance remains the party&apos;s
            overall opening balance.
          </p>
        )}
      </div>

      <div tabIndex={0} className="table-scroll overflow-x-auto rounded-lg border border-border">
        <table className="w-full text-left text-sm">
          <caption className="caption-bottom p-2 text-xs text-muted-foreground">
            Running balances reflect chronological posting order.
          </caption>
          <thead className="border-b bg-muted">
            <tr>
              <TableSelectAll selection={selection} />
              {ledgerColumns.map(([key, label, numeric]) => (
                <SortableTableHeading key={key} className={numeric ? "text-right" : undefined} {...sort.header(key)}>
                  {label}
                </SortableTableHeading>
              ))}
              <th className="p-2 text-right">Running Balance</th>
            </tr>
          </thead>
          <tbody>
            <tr className="border-b font-medium">
              <td />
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
            {lines.map((line) => {
              const isInvoiceLink =
                line.entry_kind === "sales_invoice" ||
                line.entry_kind === "credit_note" ||
                line.entry_kind === "debit_note";
              const isPurchaseLink =
                line.entry_kind === "purchase_bill" ||
                line.entry_kind === "purchase_return";
              return (
                <tr key={line.id} className="border-b">
                  <TableSelectRow
                    selection={selection}
                    rowId={line.id}
                    label={line.doc_number || line.description}
                  />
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

      <ShareDocumentDialog
        open={shareOpen}
        onOpenChange={setShareOpen}
        scope={scope}
        document={{ kind: "ledger", ledger }}
        partyName={ledger.party_name}
        partyPhone={partyQuery.data?.phone ?? null}
        partyEmail={partyQuery.data?.email ?? null}
        initialMessage={documentShareMessage({
          documentLabel: "ledger statement",
          documentNumber: null,
          partyName: ledger.party_name,
          amount: `${formatINR(ledger.closing_balance)} ${ledger.closing_balance_type === "cr" ? "(Cr)" : "(Dr)"}`,
          businessName:
            businessQuery.data?.profile.trade_name?.trim() ||
            businessQuery.data?.profile.legal_name ||
            "Business",
          language: "en",
        })}
        subject={`Ledger statement - ${ledger.party_name}`}
      />
    </div>
  );
}
