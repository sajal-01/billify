// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import {
  formatBusinessAddress,
  formatStateWithCode,
} from "@/features/sales/pdf/invoice-doc-def";

import { lazy, Suspense } from "react";
import type { InvoicePreviewLayoutProps } from "./printLayoutTypes";

export function ThermalReceiptPreview({
  invoice,
  business,
  stateNames,
  payeeName,
  docTitle,
  copyBadge,
  safeLogo,
  qrImgSrc,
  safeSignature,
}: InvoicePreviewLayoutProps) {
  const businessAddress = formatBusinessAddress(business);
  const posText = formatStateWithCode(
    invoice.place_of_supply_state_code,
    stateNames,
  );

  return (
    <div className="space-y-2 break-words text-[11px] leading-tight text-slate-900">
      <div className="border-b border-dashed border-slate-300 pb-2 text-center">
        {safeLogo && (
          <img
            src={safeLogo}
            alt={`${payeeName} logo`}
            className="mx-auto mb-1 h-10 w-10 object-contain"
          />
        )}
        <div className="text-sm font-bold">{payeeName}</div>
        {businessAddress && (
          <div className="text-[10px] text-slate-600">{businessAddress}</div>
        )}
        <div className="font-semibold">
          GSTIN: {invoice.supplier_gstin ?? business.gstin ?? "Unregistered"}
        </div>
        {(business.phone || business.email) && (
          <div className="text-[10px] text-slate-600">
            {[
              business.phone ? `Ph: ${business.phone}` : null,
              business.email ? `Email: ${business.email}` : null,
            ]
              .filter(Boolean)
              .join(" · ")}
          </div>
        )}
      </div>

      <div className="border-b border-dashed border-slate-300 pb-2 text-center">
        <div className="font-bold uppercase tracking-wide">{docTitle}</div>
        <div className="text-[10px] font-medium text-slate-600">
          {copyBadge}
        </div>
        <div className="mt-1 font-semibold">
          No: {invoice.doc_number ?? "DRAFT (Unissued)"}
        </div>
        <div className="text-[10px]">
          Date: {formatDate(invoice.doc_date)}
          {invoice.due_date ? ` · Due: ${formatDate(invoice.due_date)}` : ""}
        </div>
        <div className="text-[10px]">
          Reverse Charge: {invoice.is_reverse_charge ? "Yes" : "No"}
        </div>
        {invoice.linked_invoice_id && (
          <div className="text-[10px]">
            Orig: {invoice.linked_invoice_number ?? invoice.linked_invoice_id}
          </div>
        )}
      </div>

      <div className="border-b border-dashed border-slate-300 pb-2 text-[10px]">
        <div className="font-semibold">To: {invoice.party_name_snapshot}</div>
        {invoice.party_billing_address_snapshot && (
          <div className="text-slate-600">
            {invoice.party_billing_address_snapshot}
          </div>
        )}
        <div>
          GSTIN: {invoice.party_gstin_snapshot ?? "Unregistered"} · POS:{" "}
          {posText}
        </div>
      </div>

      <table className="w-full table-fixed border-collapse text-left text-[10px]">
        <thead>
          <tr className="border-b border-slate-300 text-slate-600">
            <th className="w-[54%] py-1 pr-1">Item</th>
            <th className="w-[20%] py-1 text-right">Qty</th>
            <th className="w-[26%] py-1 text-right">Total</th>
          </tr>
        </thead>
        <tbody>
          {invoice.lines.map((line) => (
            <tr key={line.id} className="border-b border-slate-200 align-top">
              <td className="py-1 pr-1">
                <div className="font-semibold">{line.item_name_snapshot}</div>
                <div className="text-[9px] text-slate-500">
                  HSN {line.hsn_sac_snapshot || "—"} ·{" "}
                  {formatINR(line.unit_price)} ·{" "}
                  {formatBpsRate(line.gst_rate_bps)}
                </div>
              </td>
              <td className="py-1 text-right">
                <div>{formatQuantity(line.quantity)}</div>
                <div className="text-[9px] text-slate-500">
                  {line.unit_code_snapshot}
                </div>
              </td>
              <td className="py-1 text-right font-semibold">
                {formatINR(line.line_total)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>

      <div className="space-y-1 border-b border-dashed border-slate-300 pb-2 text-[10px]">
        <div className="flex justify-between">
          <span>Taxable Value</span>
          <span>{formatINR(invoice.total_taxable)}</span>
        </div>
        <div className="flex justify-between">
          <span>CGST + SGST</span>
          <span>
            {formatINR(invoice.total_cgst)} + {formatINR(invoice.total_sgst)}
          </span>
        </div>
        {(invoice.total_igst !== "0.00" || invoice.total_cess !== "0.00") && (
          <div className="flex justify-between">
            <span>IGST / Cess</span>
            <span>
              {formatINR(invoice.total_igst)} / {formatINR(invoice.total_cess)}
            </span>
          </div>
        )}
        <div className="flex justify-between">
          <span>Round-off</span>
          <span>{formatINR(invoice.round_off)}</span>
        </div>
        <div className="flex justify-between border-t border-slate-300 pt-1 text-xs font-bold">
          <span>Grand Total</span>
          <span>{formatINR(invoice.grand_total)}</span>
        </div>
        <div className="pt-0.5 text-[10px] font-medium">
          {invoice.amount_in_words}
        </div>
      </div>

      {invoice.hsn_summary.length > 0 && (
        <div className="space-y-0.5 border-b border-dashed border-slate-300 pb-2 text-[9px]">
          <div className="font-semibold uppercase text-slate-600">
            Tax Summary by HSN / SAC
          </div>
          {invoice.hsn_summary.map((row) => (
            <div
              key={`${row.hsn_sac}-${row.gst_rate_bps}-${row.cess_bps}`}
              className="flex justify-between gap-2"
            >
              <span className="font-mono">
                {row.hsn_sac || "—"} ({formatBpsRate(row.gst_rate_bps)})
              </span>
              <span className="text-right">
                {formatINR(row.taxable_value)} + Tax {formatINR(row.total_tax)}
              </span>
            </div>
          ))}
        </div>
      )}

      {qrImgSrc && (
        <div className="pt-1 text-center">
          <img
            src={qrImgSrc}
            alt="UPI Payment QR code"
            className="mx-auto h-20 w-20 border border-slate-200"
          />
          {business.bank_upi_id && (
            <div className="mt-0.5 text-[10px] font-medium">
              UPI: {business.bank_upi_id}
            </div>
          )}
        </div>
      )}

      {business.invoice_terms && (
        <div className="text-[9px] text-slate-600">
          {business.invoice_terms}
        </div>
      )}
      <div className="pt-1 text-center text-[10px] font-medium">
        {safeSignature && (
          <img
            src={safeSignature}
            alt="Authorized signature"
            className="mx-auto mb-1 max-h-8 max-w-24 object-contain"
          />
        )}
        For {payeeName} — Authorized Signatory
      </div>
      {business.invoice_footer && (
        <div className="text-center text-[9px] text-slate-500">
          {business.invoice_footer}
        </div>
      )}
    </div>
  );
}

export type {
  InvoicePreviewLayoutProps,
  DynamicDocumentTemplateRendererProps,
} from "./printLayoutTypes";
export { DynamicDocumentTemplateRenderer } from "./PrintLayoutRenderer";

const LazyClassicInvoicePreview = lazy(() =>
  import("./templates/ClassicInvoicePreview").then((module) => ({
    default: module.ClassicInvoicePreview,
  })),
);
export function ClassicInvoicePreview(props: InvoicePreviewLayoutProps) {
  return (
    <Suspense fallback={null}>
      <LazyClassicInvoicePreview {...props} />
    </Suspense>
  );
}

const LazyModernBlueInvoicePreview = lazy(() =>
  import("./templates/ModernBlueInvoicePreview").then((module) => ({
    default: module.ModernBlueInvoicePreview,
  })),
);
export function ModernBlueInvoicePreview(props: InvoicePreviewLayoutProps) {
  return (
    <Suspense fallback={null}>
      <LazyModernBlueInvoicePreview {...props} />
    </Suspense>
  );
}
