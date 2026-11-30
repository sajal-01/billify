// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo, useState } from "react";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import type { QueryScope } from "@/lib/ipc/query-keys";
import { useBusinessSettings, useStates } from "@/features/setup/api/setup-api";
import { useExportSalesInvoicePdf } from "@/features/sales/api/sales-api";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import {
  formatBusinessAddress,
  formatStateWithCode,
  resolveCopyBadge,
  resolveDocumentTitle,
  resolveSafeLogoDataUrl,
  type PdfCopyLabel,
  type PdfTemplateKind,
} from "@/features/sales/pdf/invoice-doc-def";
import { generateSalesInvoicePdfBytes } from "@/features/sales/pdf/pdf-generator";
import { buildUpiPaymentUri, generateUpiQrSvg } from "@/features/sales/pdf/upi-qr";
import type { SalesInvoiceDto } from "@/types/generated/bindings";

interface InvoicePrintPreviewDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  invoice: SalesInvoiceDto;
  scope: QueryScope | null;
}

export function InvoicePrintPreviewDialog({
  open,
  onOpenChange,
  invoice,
  scope,
}: InvoicePrintPreviewDialogProps) {
  const [template, setTemplate] = useState<PdfTemplateKind>("a4");
  const [copyLabel, setCopyLabel] = useState<PdfCopyLabel>("original");
  const [qrState, setQrState] = useState<{ uri: string; svg: string } | null>(
    null,
  );
  const [savedInfo, setSavedInfo] = useState<string | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);

  const settingsQuery = useBusinessSettings(scope);
  const statesQuery = useStates();
  const exportMutation = useExportSalesInvoicePdf();

  const business = settingsQuery.data?.profile;
  const stateNames = useMemo(() => {
    const map: Record<string, string> = {};
    for (const s of statesQuery.data ?? []) {
      map[s.code] = s.name;
    }
    return map;
  }, [statesQuery.data]);

  const payeeName =
    business?.trade_name?.trim() || business?.legal_name || "Supplier";
  const upiUri = useMemo(
    () =>
      buildUpiPaymentUri({
        upiId: business?.bank_upi_id,
        payeeName,
        amount: invoice.grand_total,
        docNumber: invoice.doc_number,
      }),
    [business?.bank_upi_id, payeeName, invoice.grand_total, invoice.doc_number],
  );

  useEffect(() => {
    if (!open || !upiUri) {
      return;
    }
    let active = true;
    void generateUpiQrSvg(upiUri)
      .then((svg) => {
        if (active) setQrState({ uri: upiUri, svg });
      })
      .catch(() => {
        if (active) setQrState(null);
      });
    return () => {
      active = false;
    };
  }, [open, upiUri]);

  const upiQrSvg =
    open && upiUri && qrState?.uri === upiUri ? qrState.svg : null;

  async function handleSavePdf() {
    if (!business) return;
    setSavedInfo(null);
    setExportError(null);
    try {
      const bytes = await generateSalesInvoicePdfBytes({
        invoice,
        business,
        stateNames,
        template,
        copyLabel,
      });
      const result = await exportMutation.mutateAsync({
        invoice_id: invoice.id,
        template,
        copy_label: copyLabel,
        pdf_bytes: Array.from(bytes),
      });
      setSavedInfo(
        `Saved ${result.file_name} (${result.size_bytes} bytes) to app exports folder: ${result.export_path}`,
      );
    } catch (err: unknown) {
      setExportError(
        err instanceof IpcError
          ? err.message
          : "Unable to generate or export invoice PDF.",
      );
    }
  }

  const safeLogo = resolveSafeLogoDataUrl(business?.logo_data_url);
  const docTitle = resolveDocumentTitle(invoice);
  const copyBadge = resolveCopyBadge(copyLabel, invoice);
  const qrImgSrc = upiQrSvg
    ? `data:image/svg+xml;charset=utf-8,${encodeURIComponent(upiQrSvg)}`
    : null;

  const sheetWidthClass =
    template === "thermal80"
      ? "mx-auto max-w-[320px] text-xs"
      : template === "a5"
        ? "mx-auto max-w-[580px] text-xs"
        : "mx-auto max-w-[820px] text-sm";

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-4xl">
        <DialogHeader className="no-print">
          <DialogTitle>Print & Export PDF</DialogTitle>
          <DialogDescription>
            Preview GST invoice output, print via system dialog, or save an
            offline PDF into the app exports folder.
          </DialogDescription>
        </DialogHeader>

        <div className="no-print flex flex-wrap items-end justify-between gap-3 border-b border-border pb-3">
          <div className="flex flex-wrap gap-3">
            <div>
              <label
                htmlFor="pdf_template"
                className="block text-xs font-medium"
              >
                Paper template
              </label>
              <select
                id="pdf_template"
                value={template}
                onChange={(e) => setTemplate(e.target.value as PdfTemplateKind)}
                className="mt-1 min-h-[44px] rounded-md border border-input bg-background px-3 py-2 text-sm"
              >
                <option value="a4">A4 Standard GST</option>
                <option value="a5">A5 Compact GST</option>
                <option value="thermal80">Thermal 80 mm Receipt</option>
              </select>
            </div>
            <div>
              <label htmlFor="pdf_copy" className="block text-xs font-medium">
                Copy label (Rule 48)
              </label>
              <select
                id="pdf_copy"
                value={copyLabel}
                onChange={(e) => setCopyLabel(e.target.value as PdfCopyLabel)}
                className="mt-1 min-h-[44px] rounded-md border border-input bg-background px-3 py-2 text-sm"
              >
                <option value="original">Original for Recipient</option>
                <option value="duplicate">Duplicate</option>
                <option value="triplicate">Triplicate for Supplier</option>
              </select>
            </div>
          </div>

          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              onClick={() => window.print()}
              className="min-h-[44px] min-w-[44px]"
            >
              Print invoice
            </button>
            <button
              type="button"
              disabled={!business || exportMutation.isPending}
              onClick={() => {
                void handleSavePdf();
              }}
              className="min-h-[44px] min-w-[44px] bg-primary text-primary-foreground"
            >
              {exportMutation.isPending ? "Generating PDF…" : "Save PDF"}
            </button>
          </div>
        </div>

        {savedInfo && (
          <p
            role="status"
            className="no-print rounded border border-success p-2 text-xs text-success"
          >
            {savedInfo}
          </p>
        )}
        {exportError && (
          <p
            role="alert"
            className="no-print rounded border border-destructive p-2 text-xs text-destructive"
          >
            {exportError}
          </p>
        )}

        <p className="no-print text-xs text-muted-foreground">
          PDFs save to the app-managed exports directory because native file-save
          dialogs remain deferred due to an upstream Linux GTK dependency
          conflict.
        </p>

        {!business ? (
          <p role="status">Loading business profile…</p>
        ) : (
          <div
            className={`invoice-print-sheet relative rounded-lg border border-border bg-white p-5 text-slate-900 ${sheetWidthClass}`}
            style={{
              fontFamily:
                '"Inter Variable", "Noto Sans", "Noto Sans Devanagari", sans-serif',
            }}
          >
            {invoice.status !== "issued" && (
              <div
                aria-hidden="true"
                className="pointer-events-none absolute inset-0 flex items-center justify-center"
              >
                <span className="rotate-[-28deg] text-5xl font-bold tracking-widest uppercase opacity-15">
                  {invoice.status === "cancelled" ? "CANCELLED" : "DRAFT"}
                </span>
              </div>
            )}

            <div className="flex flex-wrap items-start justify-between gap-4 border-b border-slate-200 pb-3">
              <div className="flex items-start gap-3">
                {safeLogo && (
                  <img
                    src={safeLogo}
                    alt={`${payeeName} logo`}
                    className="h-14 w-14 object-contain"
                  />
                )}
                <div>
                  <h2 className="m-0 text-base font-bold text-[#0F5E7A]">
                    {payeeName}
                  </h2>
                  {formatBusinessAddress(business) && (
                    <p className="m-0 text-xs text-slate-600">
                      {formatBusinessAddress(business)}
                    </p>
                  )}
                  <p className="m-0 text-xs font-medium">
                    GSTIN: {invoice.supplier_gstin ?? business.gstin ?? "Unregistered"}{" "}
                    | {formatStateWithCode(invoice.supplier_state_code, stateNames)}
                  </p>
                  {(business.phone || business.email) && (
                    <p className="m-0 text-xs text-slate-600">
                      {[
                        business.phone ? `Ph: ${business.phone}` : null,
                        business.email ? `Email: ${business.email}` : null,
                      ]
                        .filter(Boolean)
                        .join(" | ")}
                    </p>
                  )}
                </div>
              </div>

              <div className="text-right">
                <div className="text-base font-bold text-[#0F5E7A]">
                  {docTitle}
                </div>
                <div className="text-[11px] font-semibold uppercase text-slate-600">
                  {copyBadge}
                </div>
                <div className="mt-1 text-xs font-semibold">
                  No: {invoice.doc_number ?? "DRAFT (Unissued)"}
                </div>
                <div className="text-xs">
                  Date: {formatDate(invoice.doc_date)}
                  {invoice.due_date ? ` | Due: ${formatDate(invoice.due_date)}` : ""}
                </div>
                <div className="text-xs">
                  Reverse Charge: {invoice.is_reverse_charge ? "Yes" : "No"}
                </div>
                {invoice.linked_invoice_id && (
                  <div className="text-xs">
                    Orig. Invoice:{" "}
                    {invoice.linked_invoice_number ?? invoice.linked_invoice_id}
                    {invoice.linked_invoice_date
                      ? ` (${formatDate(invoice.linked_invoice_date)})`
                      : ""}
                  </div>
                )}
              </div>
            </div>

            <div className="mt-3 grid gap-3 border-b border-slate-200 pb-3 sm:grid-cols-2">
              <div>
                <div className="text-[11px] font-semibold uppercase text-slate-500">
                  Bill To
                </div>
                <div className="font-semibold">{invoice.party_name_snapshot}</div>
                {invoice.party_billing_address_snapshot && (
                  <div className="text-xs text-slate-600">
                    {invoice.party_billing_address_snapshot}
                  </div>
                )}
                <div className="text-xs">
                  GSTIN: {invoice.party_gstin_snapshot ?? "Unregistered"} |{" "}
                  {formatStateWithCode(
                    invoice.party_billing_state_code_snapshot,
                    stateNames,
                  )}
                </div>
              </div>
              <div>
                <div className="text-[11px] font-semibold uppercase text-slate-500">
                  Place of Supply / Delivery
                </div>
                <div className="text-xs">
                  {invoice.party_shipping_address_snapshot ??
                    "Same as Billing Address"}
                </div>
                <div className="text-xs font-medium">
                  Place of Supply:{" "}
                  {formatStateWithCode(
                    invoice.place_of_supply_state_code,
                    stateNames,
                  )}
                </div>
              </div>
            </div>

            <table className="mt-3 w-full border-collapse text-left text-xs">
              <thead>
                <tr className="border-b border-slate-300 bg-slate-100">
                  <th className="p-1.5">#</th>
                  <th className="p-1.5">Item</th>
                  <th className="p-1.5">HSN/SAC</th>
                  <th className="p-1.5 text-right">Qty</th>
                  <th className="p-1.5 text-right">Rate</th>
                  <th className="p-1.5 text-right">Taxable</th>
                  <th className="p-1.5 text-right">GST</th>
                  <th className="p-1.5 text-right">Total</th>
                </tr>
              </thead>
              <tbody>
                {invoice.lines.map((line) => (
                  <tr key={line.id} className="border-b border-slate-200">
                    <td className="p-1.5">{line.line_no}</td>
                    <td className="p-1.5">{line.item_name_snapshot}</td>
                    <td className="p-1.5 font-mono">
                      {line.hsn_sac_snapshot || "—"}
                    </td>
                    <td className="p-1.5 text-right">
                      {formatQuantity(line.quantity)} {line.unit_code_snapshot}
                    </td>
                    <td className="p-1.5 text-right">
                      {formatINR(line.unit_price)}
                    </td>
                    <td className="p-1.5 text-right">
                      {formatINR(line.taxable_value)}
                    </td>
                    <td className="p-1.5 text-right">
                      {formatINR(line.total_tax)} (
                      {formatBpsRate(line.gst_rate_bps)})
                    </td>
                    <td className="p-1.5 text-right font-semibold">
                      {formatINR(line.line_total)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>

            {invoice.hsn_summary.length > 0 && (
              <div className="mt-3">
                <div className="mb-1 text-[11px] font-semibold uppercase text-slate-600">
                  Tax Summary by HSN / SAC
                </div>
                <table className="w-full border-collapse text-left text-[11px]">
                  <thead>
                    <tr className="border-b border-slate-300 bg-slate-100">
                      <th className="p-1">HSN/SAC</th>
                      <th className="p-1 text-right">Taxable</th>
                      <th className="p-1 text-right">Rate</th>
                      <th className="p-1 text-right">CGST</th>
                      <th className="p-1 text-right">SGST/UT</th>
                      <th className="p-1 text-right">IGST</th>
                      <th className="p-1 text-right">Total Tax</th>
                    </tr>
                  </thead>
                  <tbody>
                    {invoice.hsn_summary.map((row) => (
                      <tr
                        key={`${row.hsn_sac}-${row.gst_rate_bps}-${row.cess_bps}`}
                        className="border-b border-slate-200"
                      >
                        <td className="p-1 font-mono">{row.hsn_sac || "—"}</td>
                        <td className="p-1 text-right">
                          {formatINR(row.taxable_value)}
                        </td>
                        <td className="p-1 text-right">
                          {formatBpsRate(row.gst_rate_bps)}
                        </td>
                        <td className="p-1 text-right">
                          {formatINR(row.cgst)}
                        </td>
                        <td className="p-1 text-right">
                          {formatINR(row.sgst)}
                        </td>
                        <td className="p-1 text-right">
                          {formatINR(row.igst)}
                        </td>
                        <td className="p-1 text-right font-semibold">
                          {formatINR(row.total_tax)}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}

            <div className="mt-4 grid gap-4 sm:grid-cols-2">
              <div className="space-y-2 text-xs">
                <div>
                  <span className="font-semibold text-slate-600">
                    Amount in words:{" "}
                  </span>
                  <span className="font-semibold">
                    {invoice.amount_in_words}
                  </span>
                </div>
                {(business.bank_name ||
                  business.bank_account_no ||
                  business.bank_ifsc ||
                  business.bank_upi_id) && (
                  <div className="rounded border border-slate-200 p-2">
                    <div className="font-semibold">Bank & Payment Details</div>
                    {business.bank_name && (
                      <div>
                        Bank: {business.bank_name}
                        {business.bank_branch ? ` (${business.bank_branch})` : ""}
                      </div>
                    )}
                    {(business.bank_account_no || business.bank_ifsc) && (
                      <div>
                        A/c: {business.bank_account_no ?? "—"} | IFSC:{" "}
                        {business.bank_ifsc ?? "—"}
                      </div>
                    )}
                    {business.bank_upi_id && (
                      <div className="font-semibold">
                        UPI: {business.bank_upi_id}
                      </div>
                    )}
                  </div>
                )}
                {business.invoice_terms && (
                  <div>
                    <div className="font-semibold">Terms & Conditions</div>
                    <p className="m-0 text-slate-600">{business.invoice_terms}</p>
                  </div>
                )}
              </div>

              <div className="space-y-2 text-xs">
                <div className="rounded border border-slate-200 p-2">
                  <div className="flex justify-between">
                    <span>Taxable Value</span>
                    <span>{formatINR(invoice.total_taxable)}</span>
                  </div>
                  <div className="flex justify-between">
                    <span>CGST / SGST / IGST</span>
                    <span>
                      {formatINR(invoice.total_cgst)} /{" "}
                      {formatINR(invoice.total_sgst)} /{" "}
                      {formatINR(invoice.total_igst)}
                    </span>
                  </div>
                  <div className="flex justify-between">
                    <span>Round-off</span>
                    <span>{formatINR(invoice.round_off)}</span>
                  </div>
                  <div className="mt-1 flex justify-between border-t border-slate-300 pt-1 text-sm font-bold">
                    <span>Grand Total</span>
                    <span>{formatINR(invoice.grand_total)}</span>
                  </div>
                </div>

                <div className="flex items-end justify-between gap-3 pt-2">
                  {qrImgSrc ? (
                    <div className="text-center">
                      <img
                        src={qrImgSrc}
                        alt="UPI Payment QR code"
                        className="h-20 w-20 border border-slate-200"
                      />
                      <div className="text-[10px] text-slate-600">
                        Scan to Pay (UPI)
                      </div>
                    </div>
                  ) : (
                    <div />
                  )}
                  <div className="text-right">
                    <div className="font-semibold">For {payeeName}</div>
                    <div className="mt-6 text-slate-500">
                      Authorized Signatory
                    </div>
                  </div>
                </div>
              </div>
            </div>

            {business.invoice_footer && (
              <div className="mt-3 border-t border-slate-200 pt-2 text-center text-[11px] text-slate-500">
                {business.invoice_footer}
              </div>
            )}
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
