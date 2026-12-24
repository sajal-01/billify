// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { Download, FileText, Printer, ShieldCheck } from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { IpcError } from "@/lib/ipc";
import { formatDate, formatINR } from "@/lib/format";
import type { PurchaseBillDto } from "@/types/generated/bindings";
import {
  useExportRcmSelfInvoiceJson,
  useGenerateRcmSelfInvoice,
  useRcmSelfInvoice,
} from "@/features/purchases/api/purchases-api";
import { useBusinessSettings } from "@/features/setup/api/setup-api";

const FIELD_LABELS: Record<string, string> = {
  purchase_bill_id: "Vendor bill",
  supply_type: "Supply type",
  origin_country_code: "Origin country",
  supplier_address1: "Supplier address",
  supplier_city: "Supplier city",
  supplier_pincode: "Supplier PIN",
  supplier_state_code: "Supplier state",
  recipient_address1: "Recipient address",
  recipient_city: "Recipient city",
  recipient_pincode: "Recipient PIN",
  recipient_state_code: "Recipient state",
  recipient_gstin: "Recipient GSTIN",
  place_of_supply_state_code: "Place of supply",
  hsn_sac_snapshot: "HSN/SAC",
};

function errorMessage(error: unknown): string {
  if (error instanceof IpcError) {
    const fields = error.fields
      ? Object.entries(error.fields)
          .map(([key, value]) => `${FIELD_LABELS[key] ?? key}: ${value}`)
          .join(" ")
      : "";
    return fields ? `${error.message} ${fields}` : error.message;
  }
  return error instanceof Error ? error.message : "The action failed.";
}

export function RcmSelfInvoicePanel({ bill }: { bill: PurchaseBillDto }) {
  const eligible =
    bill.status === "posted" &&
    bill.doc_type === "purchase_bill" &&
    bill.is_reverse_charge &&
    bill.supplier_registration_type === "unregistered" &&
    !bill.vendor_gstin_snapshot;
  const existing = useRcmSelfInvoice(bill.id, eligible);
  const settings = useBusinessSettings({
    businessId: bill.business_id,
    financialYearId: bill.financial_year_id,
  });
  const exportApplicable = settings.data?.profile.einvoice_applicable === true;
  const generate = useGenerateRcmSelfInvoice();
  const exportJson = useExportRcmSelfInvoiceJson();

  const [confirmOpen, setConfirmOpen] = useState(false);
  const [viewOpen, setViewOpen] = useState(false);
  const [supplyType, setSupplyType] = useState<"RCMDOM" | "RCMIMP">("RCMDOM");
  const [originCountry, setOriginCountry] = useState("");
  const [message, setMessage] = useState<string | null>(null);

  if (!eligible) return null;
  if (existing.isPending) {
    return <p className="text-sm text-muted-foreground">Checking RCM self-invoice…</p>;
  }
  if (existing.isError) {
    return (
      <p role="alert" className="text-sm text-destructive">
        {errorMessage(existing.error)}
      </p>
    );
  }

  const invoice = existing.data ?? null;

  const onGenerate = () => {
    setMessage(null);
    generate.mutate(
      {
        purchase_bill_id: bill.id,
        supply_type: supplyType,
        origin_country_code:
          supplyType === "RCMIMP" ? originCountry.trim().toUpperCase() : null,
      },
      {
        onSuccess: (created) => {
          setConfirmOpen(false);
          setMessage(`Self-invoice ${created.doc_number} issued.`);
        },
      },
    );
  };

  const onExport = () => {
    if (!invoice) return;
    setMessage(null);
    exportJson.mutate(
      {
        self_invoice_id: invoice.id,
        business_id: invoice.business_id,
        financial_year_id: invoice.financial_year_id,
      },
      {
        onSuccess: (saved) =>
          setMessage(
            saved
              ? "RCM self-invoice JSON saved."
              : "Save cancelled; no file was written.",
          ),
      },
    );
  };

  return (
    <section
      aria-label="RCM self-invoice"
      className="rounded-xl border border-border bg-card p-4"
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className="flex items-center gap-2 text-sm font-semibold">
            <ShieldCheck className="size-4" aria-hidden="true" />
            Reverse-charge self-invoice
          </h2>
          <p className="mt-1 max-w-2xl text-xs text-muted-foreground">
            A recipient-generated compliance document for this unregistered
            reverse-charge supplier. It has its own number series and does not
            post to the ledger, stock or ITC again.
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          {invoice ? (
            <>
              <span className="self-center text-sm font-medium">
                {invoice.doc_number} · {formatDate(invoice.doc_date)}
              </span>
              <Button
                type="button"
                variant="outline"
                className="min-h-11"
                onClick={() => {
                  setMessage(null);
                  setViewOpen(true);
                }}
              >
                <FileText className="size-4" aria-hidden="true" /> View / print
              </Button>
              {exportApplicable ? (
                <Button
                  aria-busy={exportJson.isPending}
                  type="button"
                  className="min-h-11"
                  disabled={exportJson.isPending}
                  onClick={onExport}
                >
                  <Download className="size-4" aria-hidden="true" />
                  {exportJson.isPending ? "Saving…" : "Save RCM JSON"}
                </Button>
              ) : (
                <span className="max-w-56 self-center text-xs text-muted-foreground">
                  Enable e-invoicing in Settings to export IRP JSON.
                </span>
              )}
            </>
          ) : (
            <Button
              type="button"
              className="min-h-11"
              onClick={() => {
                setMessage(null);
                setConfirmOpen(true);
              }}
            >
              <FileText className="size-4" aria-hidden="true" /> Generate
              self-invoice
            </Button>
          )}
        </div>
      </div>

      {(message || generate.isError || exportJson.isError) && (
        <p
          role={generate.isError || exportJson.isError ? "alert" : "status"}
          aria-live="polite"
          className={`mt-3 text-sm ${
            generate.isError || exportJson.isError
              ? "text-destructive"
              : "text-muted-foreground"
          }`}
        >
          {generate.isError
            ? errorMessage(generate.error)
            : exportJson.isError
              ? errorMessage(exportJson.error)
              : message}
        </p>
      )}

      <Dialog open={confirmOpen} onOpenChange={setConfirmOpen}>
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>Generate RCM self-invoice</DialogTitle>
            <DialogDescription>
              This issues an immutable, separately numbered document from{" "}
              {bill.doc_number ?? bill.vendor_invoice_no}. The vendor bill stays
              the accounting document.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-4">
            <fieldset className="space-y-2">
              <legend className="text-sm font-medium">Supply type</legend>
              <label className="flex items-start gap-2 text-sm">
                <input
                  type="radio"
                  name="rcm-supply-type"
                  value="RCMDOM"
                  checked={supplyType === "RCMDOM"}
                  onChange={() => setSupplyType("RCMDOM")}
                  className="mt-1"
                />
                <span>
                  <span className="font-medium">RCMDOM</span> — domestic
                  reverse charge from an unregistered supplier.
                </span>
              </label>
              <label className="flex items-start gap-2 text-sm">
                <input
                  type="radio"
                  name="rcm-supply-type"
                  value="RCMIMP"
                  checked={supplyType === "RCMIMP"}
                  onChange={() => setSupplyType("RCMIMP")}
                  className="mt-1"
                />
                <span>
                  <span className="font-medium">RCMIMP</span> — import of
                  service, IGST only.
                </span>
              </label>
            </fieldset>
            {supplyType === "RCMIMP" && (
              <label className="block space-y-1 text-sm">
                <span className="font-medium">Origin country (ISO 2-letter)</span>
                <input
                  value={originCountry}
                  onChange={(event) => setOriginCountry(event.target.value)}
                  maxLength={2}
                  autoComplete="off"
                  className="min-h-11 w-full rounded-lg border border-border bg-background px-3 uppercase"
                  placeholder="DE"
                  aria-describedby="rcm-origin-help"
                />
                <span id="rcm-origin-help" className="block text-xs text-muted-foreground">
                  NIC requires a country outside India for RCMIMP.
                </span>
              </label>
            )}
            <div className="flex justify-end gap-2">
              <Button
                type="button"
                variant="outline"
                className="min-h-11"
                onClick={() => setConfirmOpen(false)}
              >
                Cancel
              </Button>
              <Button
                type="button"
                className="min-h-11"
                disabled={generate.isPending}
                onClick={onGenerate}
              >
                {generate.isPending ? "Issuing…" : "Issue self-invoice"}
              </Button>
            </div>
          </div>
        </DialogContent>
      </Dialog>

      {invoice && (
        <Dialog open={viewOpen} onOpenChange={setViewOpen}>
          <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-3xl">
            <DialogHeader className="no-print">
              <DialogTitle>RCM self-invoice {invoice.doc_number}</DialogTitle>
              <DialogDescription>
                Immutable compliance snapshot. Print it with the button below.
              </DialogDescription>
            </DialogHeader>
            <div className="mb-3 flex justify-end no-print">
              <Button
                type="button"
                variant="outline"
                className="min-h-11"
                onClick={() => window.print()}
              >
                <Printer className="size-4" aria-hidden="true" /> Print
              </Button>
            </div>
            <article className="invoice-print-sheet space-y-4 rounded-lg border border-slate-300 bg-white p-6 text-sm text-slate-900">
              <header className="flex flex-wrap items-start justify-between gap-4 border-b border-slate-300 pb-3">
                <div>
                  <p className="text-xs uppercase tracking-wide text-slate-500">
                    Self-invoice under reverse charge ({invoice.supply_type})
                  </p>
                  <h3 className="text-lg font-semibold">{invoice.recipient_name}</h3>
                  <p>{invoice.recipient_address1}</p>
                  <p>
                    {[invoice.recipient_city, invoice.recipient_state_code, invoice.recipient_pincode]
                      .filter(Boolean)
                      .join(" ")}
                  </p>
                  <p>GSTIN: {invoice.recipient_gstin}</p>
                </div>
                <div className="text-right">
                  <p className="font-semibold">{invoice.doc_number}</p>
                  <p>Date: {formatDate(invoice.doc_date)}</p>
                  <p>Against bill: {invoice.source_vendor_invoice_no}</p>
                  <p>Supplier: {invoice.supplier_name} (URP)</p>
                </div>
              </header>

              <table data-slot="table" className="w-full border-collapse text-left text-xs">
                <thead>
                  <tr className="border-b border-slate-300">
                    <th className="py-1">#</th>
                    <th className="py-1">Description</th>
                    <th className="py-1">HSN/SAC</th>
                    <th className="py-1 text-right">Qty</th>
                    <th className="py-1 text-right">Taxable</th>
                    <th className="py-1 text-right">GST</th>
                    <th className="py-1 text-right">Total</th>
                  </tr>
                </thead>
                <tbody>
                  {invoice.lines.map((line) => (
                    <tr key={line.id} className="border-b border-slate-200">
                      <td className="py-1">{line.line_no}</td>
                      <td className="py-1">{line.item_name_snapshot}</td>
                      <td className="py-1">{line.hsn_sac_snapshot}</td>
                      <td className="py-1 text-right">{line.quantity}</td>
                      <td className="py-1 text-right">{formatINR(line.taxable_value)}</td>
                      <td className="py-1 text-right">
                        {(line.gst_rate_bps / 100).toFixed(2)}%
                      </td>
                      <td className="py-1 text-right">{formatINR(line.line_total)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>

              <dl className="ms-auto grid max-w-xs grid-cols-2 gap-1 text-xs">
                <dt>Taxable value</dt>
                <dd className="text-right">{formatINR(invoice.total_taxable)}</dd>
                {invoice.supply_type === "RCMDOM" && (
                  <>
                    <dt>CGST</dt>
                    <dd className="text-right">{formatINR(invoice.total_cgst)}</dd>
                    <dt>SGST</dt>
                    <dd className="text-right">{formatINR(invoice.total_sgst)}</dd>
                  </>
                )}
                {invoice.supply_type === "RCMIMP" && (
                  <>
                    <dt>IGST</dt>
                    <dd className="text-right">{formatINR(invoice.total_igst)}</dd>
                  </>
                )}
                <dt>Round off</dt>
                <dd className="text-right">{formatINR(invoice.round_off)}</dd>
                <dt className="font-semibold">Total</dt>
                <dd className="text-right font-semibold">{formatINR(invoice.grand_total)}</dd>
              </dl>
              <p className="text-xs text-slate-600">{invoice.amount_in_words}</p>
            </article>
          </DialogContent>
        </Dialog>
      )}
    </section>
  );
}
