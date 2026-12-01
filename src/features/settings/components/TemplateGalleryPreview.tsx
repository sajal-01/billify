// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  resolveAccentPalette,
  type InvoiceDesignTemplate,
} from "@/features/sales/pdf/template-model";

interface MiniTemplateThumbnailProps {
  templateId: InvoiceDesignTemplate;
  accentColor: string;
}

export function MiniTemplateThumbnail({
  templateId,
  accentColor,
}: MiniTemplateThumbnailProps) {
  const pal = resolveAccentPalette(accentColor);

  switch (templateId) {
    case "tax_gst_bill":
      return (
        <div
          aria-hidden="true"
          className="rounded border-2 bg-white p-2 text-[8px] text-slate-800"
          style={{ borderColor: pal.accent }}
        >
          <div
            className="border-b pb-0.5 text-center font-bold tracking-wide"
            style={{ borderColor: pal.accent, color: pal.accent }}
          >
            TAX INVOICE
          </div>
          <div className="py-0.5 text-center font-semibold">Company Name · GSTIN</div>
          <div
            className="grid grid-cols-3 border-y text-[7px]"
            style={{ borderColor: pal.accent }}
          >
            <span className="border-r px-1 py-0.5" style={{ borderColor: pal.accent }}>
              Bill to
            </span>
            <span className="border-r px-1 py-0.5" style={{ borderColor: pal.accent }}>
              Place of Supply
            </span>
            <span className="px-1 py-0.5">Inv # / Dated</span>
          </div>
          <div className="mt-1 border-b pb-0.5 font-semibold" style={{ borderColor: pal.accent }}>
            Description | HSN | Qty | Units | Rate | Amt
          </div>
          <div className="mt-1 flex justify-between text-[7px]">
            <span>Amount in words · PAN</span>
            <span className="font-bold">Signatory</span>
          </div>
        </div>
      );

    case "tax_invoice_format":
      return (
        <div
          aria-hidden="true"
          className="rounded border border-slate-700 bg-white text-[8px] text-slate-800"
        >
          <div
            className="grid grid-cols-4 border-b border-slate-700"
            style={{ backgroundColor: pal.headerBg }}
          >
            <span className="col-span-3 p-1 text-center font-bold" style={{ color: pal.accent }}>
              Tax Invoice
            </span>
            <span className="border-l border-slate-700 p-1 text-center font-semibold">
              LOGO
            </span>
          </div>
          <div className="grid grid-cols-2 border-b border-slate-700 text-[7px]">
            <div className="border-r border-slate-700 p-1">Company / GSTIN</div>
            <div className="p-1">Inv # / Vehicle / E-Way Bill</div>
          </div>
          <div
            className="px-1 py-0.5 font-semibold"
            style={{ backgroundColor: pal.headerBg }}
          >
            SL NO | ITEM | HSN | QTY | UNIT | PRICE | AMT
          </div>
          <div className="flex justify-between px-1 py-1 text-[7px]">
            <span>Words &amp; Declaration</span>
            <span
              className="rounded px-1 font-bold"
              style={{ backgroundColor: pal.accent, color: pal.textOnAccent }}
            >
              TOTAL
            </span>
          </div>
        </div>
      );

    case "construction_work":
      return (
        <div
          aria-hidden="true"
          className="rounded border border-slate-200 bg-white p-2 text-[8px] text-slate-800"
        >
          <div className="flex items-start justify-between">
            <div>
              <div className="font-bold" style={{ color: pal.accent }}>
                Construction Work Invoice
              </div>
              <div className="text-[7px] text-slate-500">Invoice # · Date · Due</div>
            </div>
            <span className="rounded border border-dashed border-slate-300 px-1.5 py-1 text-[7px]">
              LOGO
            </span>
          </div>
          <div className="mt-1.5 grid grid-cols-2 gap-1.5">
            <div className="rounded p-1" style={{ backgroundColor: pal.softBg }}>
              Billed by
            </div>
            <div className="rounded p-1" style={{ backgroundColor: pal.softBg }}>
              Billed to
            </div>
          </div>
          <div
            className="mt-1.5 rounded px-1.5 py-0.5 font-semibold"
            style={{ backgroundColor: pal.accent, color: pal.textOnAccent }}
          >
            # | Item &amp; Description | Tax % | Rate | Qty | AMOUNT
          </div>
          <div className="mt-1 flex items-center justify-between text-[7px]">
            <span className="rounded px-1 py-0.5" style={{ backgroundColor: pal.softBg }}>
              Bank Details
            </span>
            <span className="italic">Signature · Signatory</span>
          </div>
        </div>
      );

    case "proforma_invoice":
      return (
        <div
          aria-hidden="true"
          className="rounded border border-slate-200 bg-white p-2 text-[8px] text-slate-800"
        >
          <div className="flex items-center justify-between">
            <span className="font-bold" style={{ color: pal.accent }}>
              Proforma Invoice
            </span>
            <span className="rounded bg-slate-100 px-1 text-[7px]">LOGO</span>
          </div>
          <div className="mt-1 grid grid-cols-2 gap-1 text-[7px]">
            <span className="rounded bg-slate-100 p-1">Billed by</span>
            <span className="rounded bg-slate-100 p-1">Billed to</span>
          </div>
          <div
            className="mt-1 rounded px-1.5 py-0.5 font-semibold"
            style={{ backgroundColor: pal.accent, color: pal.textOnAccent }}
          >
            Item | HSN | Qty | GST | Taxable | Tax | Amt
          </div>
          <div className="mt-1 flex justify-between text-[7px]">
            <span>Bank &amp; UPI QR</span>
            <span style={{ color: pal.accent }}>Total · EarlyPay</span>
          </div>
        </div>
      );

    case "quotation":
      return (
        <div
          aria-hidden="true"
          className="rounded border border-slate-200 bg-white p-2 text-[8px] text-slate-800"
        >
          <div className="flex items-center justify-between">
            <span className="font-bold" style={{ color: pal.accent }}>
              Quotation
            </span>
            <span className="rounded bg-slate-100 px-1 text-[7px]">LOGO</span>
          </div>
          <div className="mt-1 grid grid-cols-2 gap-1 text-[7px]">
            <span className="rounded p-1" style={{ backgroundColor: pal.softBg }}>
              Quotation by
            </span>
            <span className="rounded p-1" style={{ backgroundColor: pal.softBg }}>
              Quotation to
            </span>
          </div>
          <div
            className="mt-1 rounded px-1.5 py-0.5 font-semibold"
            style={{ backgroundColor: pal.accent, color: pal.textOnAccent }}
          >
            Item # / Description | Qty. | Rate | Amount
          </div>
          <div className="mt-1 flex justify-between text-[7px]">
            <span>Terms &amp; Notes</span>
            <span className="font-bold">Total · Signature</span>
          </div>
        </div>
      );

    case "delivery_challan":
      return (
        <div
          aria-hidden="true"
          className="rounded border border-slate-200 bg-white p-2 text-[8px] text-slate-800"
        >
          <div className="flex items-start justify-between">
            <div>
              <div className="font-bold text-slate-900">Delivery Challan</div>
              <div className="text-[7px] text-slate-500">
                Delivery # · Date · E-Comm / E-Way
              </div>
            </div>
            <span className="rounded px-1 text-[7px]" style={{ color: pal.accent }}>
              LOGO
            </span>
          </div>
          <div className="mt-1 grid grid-cols-2 gap-1 text-[7px]">
            <span className="rounded p-1" style={{ backgroundColor: pal.softBg }}>
              Challan by
            </span>
            <span className="rounded p-1" style={{ backgroundColor: pal.softBg }}>
              Challan to
            </span>
          </div>
          <div
            className="mt-1 rounded px-1.5 py-0.5 font-semibold"
            style={{ backgroundColor: pal.accent, color: pal.textOnAccent }}
          >
            1 | Product &amp; Details | Qty | Price/Unit | Total
          </div>
          <div className="mt-1 flex justify-between text-[7px]">
            <span>Bank/UPI QR (Togglable)</span>
            <span>Signatory</span>
          </div>
        </div>
      );

    case "purchase_order":
      return (
        <div
          aria-hidden="true"
          className="rounded border border-slate-200 bg-white p-2 text-[8px] text-slate-800"
        >
          <div className="flex items-center justify-between">
            <span className="font-bold" style={{ color: pal.accent }}>
              Format Of Purchase Order
            </span>
            <span className="rounded border border-dashed border-slate-300 px-1 text-[7px]">
              LOGO
            </span>
          </div>
          <div className="mt-1 grid grid-cols-2 gap-1 text-[7px]">
            <span className="rounded p-1" style={{ backgroundColor: pal.softBg }}>
              Order by
            </span>
            <span className="rounded p-1" style={{ backgroundColor: pal.softBg }}>
              Order to
            </span>
          </div>
          <div
            className="mt-1 rounded px-1.5 py-0.5 font-semibold"
            style={{ backgroundColor: pal.accent, color: pal.textOnAccent }}
          >
            # | Item Name &amp; Description | Tax % | Rate | Qty | AMOUNT
          </div>
          <div className="mt-1 flex justify-between text-[7px]">
            <span>Bank Details · Terms</span>
            <span className="font-bold">Total · Signatory</span>
          </div>
        </div>
      );

    case "modern_blue":
      return (
        <div
          aria-hidden="true"
          className="overflow-hidden rounded border bg-white text-[8px] text-slate-700"
          style={{ borderColor: pal.borderAccent }}
        >
          <div
            className="px-2 py-1"
            style={{ backgroundColor: pal.accent, color: pal.textOnAccent }}
          >
            <div className="flex justify-between font-bold">
              <span>COMPANY LOGO</span>
              <span>BILLED TO</span>
            </div>
          </div>
          <div className="p-1.5">
            <div
              className="rounded px-1.5 py-0.5 font-semibold"
              style={{ backgroundColor: pal.headerBg }}
            >
              ITEM · HSN · QTY · GST · AMOUNT
            </div>
            <div className="mt-1 flex items-center justify-between">
              <span>Bank &amp; UPI QR</span>
              <span
                className="rounded px-1.5 py-0.5 font-semibold"
                style={{ backgroundColor: pal.accent, color: pal.textOnAccent }}
              >
                Total Due
              </span>
            </div>
          </div>
        </div>
      );

    case "classic":
    default:
      return (
        <div
          aria-hidden="true"
          className="rounded border border-slate-200 bg-white p-2 text-[8px] text-slate-700"
        >
          <div className="flex justify-between">
            <span className="font-bold" style={{ color: pal.accent }}>
              TAX INVOICE
            </span>
            <span className="text-slate-400">ORIGINAL FOR RECIPIENT</span>
          </div>
          <div className="mt-1 grid grid-cols-3 gap-1 border-b border-slate-200 pb-0.5 text-[7px]">
            <span>Customer</span>
            <span>Billing</span>
            <span>Shipping</span>
          </div>
          <div className="mt-1 border-y border-slate-300 py-0.5 font-semibold">
            # · Item · Rate · Qty · Tax · Amount
          </div>
          <div className="mt-1 flex items-center justify-between text-[7px]">
            <span>UPI QR &amp; Bank Details</span>
            <span className="font-semibold">Signatory</span>
          </div>
        </div>
      );
  }
}
