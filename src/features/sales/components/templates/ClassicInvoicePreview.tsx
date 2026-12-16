// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import {
  formatBusinessAddress,
  formatStateWithCode,
  sumQuantitiesExact,
} from "@/features/sales/pdf/invoice-doc-def";
import { resolveAccentPalette } from "@/features/sales/pdf/template-model";
import {
  EditableText,
  LogoSlot,
  SignatureSlot,
  type TemplateLayoutProps,
} from "@/features/sales/components/templates/TemplateSharedParts";

import type { SalesInvoiceDto } from "@/types/generated/bindings";

import type { InvoicePreviewLayoutProps } from "../printLayoutTypes";

export function ClassicInvoicePreview({
  invoice,
  business,
  stateNames,
  payeeName,
  docTitle,
  copyBadge,
  safeLogo,
  qrImgSrc,
  accentColor,
  safeSignature = null,
  logoMode = "default",
  signatureMode = "default",
  meta,
  editMode = false,
  onTitleChange,
  onMetaChange,
  onLogoFileChange,
  onLogoModeChange,
  onSignatureFileChange,
  onSignatureModeChange,
}: InvoicePreviewLayoutProps) {
  const pal = resolveAccentPalette(accentColor ?? "#1D4ED8");
  const businessAddress = formatBusinessAddress(business);
  const posText = formatStateWithCode(
    invoice.place_of_supply_state_code,
    stateNames,
  );
  const billStateText = formatStateWithCode(
    invoice.party_billing_state_code_snapshot,
    stateNames,
  );
  const totalQty = sumQuantitiesExact(invoice.lines.map((l) => l.quantity));

  return (
    <div className="space-y-4 text-slate-900">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="flex items-start gap-3">
          {editMode ? (
            <LogoSlot
              safeLogo={safeLogo}
              logoMode={logoMode}
              issuerName={payeeName}
              editMode
              onFileChange={onLogoFileChange}
              onModeChange={onLogoModeChange}
            />
          ) : (
            safeLogo && (
              <img
                src={safeLogo}
                alt={`${payeeName} logo`}
                className="h-12 w-12 object-contain"
              />
            )
          )}
          <div className="space-y-0.5">
            <h2 className="m-0 text-xl font-bold text-slate-900">
              {meta?.issuer_name || payeeName}
            </h2>
            <div className="text-xs font-semibold text-slate-800">
              GSTIN {invoice.supplier_gstin ?? business.gstin ?? "Unregistered"}
              {business.pan ? `   PAN ${business.pan}` : ""}
            </div>
            {(meta?.issuer_address || businessAddress) && (
              <div className="text-xs text-slate-600">
                {meta?.issuer_address || businessAddress}
              </div>
            )}
            {(business.phone || business.email) && (
              <div className="text-xs text-slate-800">
                {[
                  business.phone ? `Mobile ${business.phone}` : null,
                  business.email ? `Email ${business.email}` : null,
                ]
                  .filter(Boolean)
                  .join("   ")}
              </div>
            )}
          </div>
        </div>
        <div className="text-right">
          <div
            className="text-lg font-bold tracking-wide uppercase"
            style={{ color: pal.accent }}
          >
            <EditableText
              editMode={editMode}
              ariaLabel="Document title"
              value={docTitle}
              onChange={onTitleChange}
            />
          </div>
          <div className="mt-1 text-[11px] font-semibold tracking-wide text-slate-600 uppercase">
            {copyBadge}
          </div>
        </div>
      </div>

      <div className="grid gap-2 text-xs sm:grid-cols-3">
        <div>
          <span className="font-semibold">Invoice #: </span>
          <span className="font-bold">
            {invoice.doc_number ?? "DRAFT (Unissued)"}
          </span>
        </div>
        <div>
          <span className="font-semibold">Invoice Date: </span>
          <span className="font-bold">{formatDate(invoice.doc_date)}</span>
        </div>
        <div>
          <span className="font-semibold">Due Date: </span>
          <span className="font-bold">
            {invoice.due_date ? formatDate(invoice.due_date) : "—"}
          </span>
        </div>
      </div>

      {(invoice.linked_invoice_id ||
        invoice.note_reason ||
        invoice.is_reverse_charge) && (
        <div className="text-xs text-slate-600">
          Reverse Charge: {invoice.is_reverse_charge ? "Yes" : "No"}
          {invoice.linked_invoice_id &&
            ` · Orig. Invoice: ${invoice.linked_invoice_number ?? invoice.linked_invoice_id}${
              invoice.linked_invoice_date
                ? ` (${formatDate(invoice.linked_invoice_date)})`
                : ""
            }`}
          {invoice.note_reason && ` · Reason: ${invoice.note_reason}`}
        </div>
      )}

      <div className="grid gap-4 text-xs sm:grid-cols-3">
        <div>
          <div className="mb-0.5 text-slate-500">Customer Details:</div>
          <div className="font-bold">{invoice.party_name_snapshot}</div>
          <div className="font-semibold">
            GSTIN: {invoice.party_gstin_snapshot ?? "Unregistered"}
          </div>
          <div className="text-slate-600">State: {billStateText}</div>
        </div>
        <div>
          <div className="mb-0.5 text-slate-500">Billing address:</div>
          <div>{invoice.party_billing_address_snapshot?.trim() || "—"}</div>
        </div>
        <div>
          <div className="mb-0.5 text-slate-500">Shipping address:</div>
          <div>
            {invoice.party_shipping_address_snapshot?.trim() ||
              invoice.party_billing_address_snapshot?.trim() ||
              "Same as Billing Address"}
          </div>
        </div>
      </div>

      <div className="text-xs">
        <span className="text-slate-600">Place of Supply: </span>
        <span className="font-semibold">{posText}</span>
      </div>

      <table className="w-full border-collapse text-left text-xs">
        <thead>
          <tr className="border-y border-slate-300 text-slate-800">
            <th className="py-2 pr-2">#</th>
            <th className="py-2 pr-2">Item</th>
            <th className="py-2 pr-2 text-right">Rate / Item</th>
            <th className="py-2 pr-2 text-right">Qty</th>
            <th className="py-2 pr-2 text-right">Taxable Value</th>
            <th className="py-2 pr-2 text-right">Tax Amount</th>
            <th className="py-2 text-right">Amount</th>
          </tr>
        </thead>
        <tbody>
          {invoice.lines.map((line) => (
            <tr key={line.id} className="border-b border-slate-200 align-top">
              <td className="py-2 pr-2">{line.line_no}</td>
              <td className="py-2 pr-2">
                <div className="font-semibold">
                  {line.item_name_snapshot}
                  {line.item_sku_snapshot ? ` (${line.item_sku_snapshot})` : ""}
                </div>
                {(line.batch_no || line.serial_no || line.expiry_date) && (
                  <div className="text-[11px] text-slate-500">
                    {[
                      line.batch_no ? `Batch: ${line.batch_no}` : null,
                      line.serial_no ? `Serial: ${line.serial_no}` : null,
                      line.expiry_date ? `Expiry: ${line.expiry_date}` : null,
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  </div>
                )}
                <div className="text-[11px] text-slate-500">
                  HSN: {line.hsn_sac_snapshot || "—"}
                  {line.discount_amount !== "0.00"
                    ? ` · Disc: ${formatINR(line.discount_amount)}`
                    : ""}
                </div>
              </td>
              <td className="py-2 pr-2 text-right">
                {formatINR(line.unit_price)}
              </td>
              <td className="py-2 pr-2 text-right">
                {formatQuantity(line.quantity)} {line.unit_code_snapshot}
              </td>
              <td className="py-2 pr-2 text-right">
                {formatINR(line.taxable_value)}
              </td>
              <td className="py-2 pr-2 text-right">
                {formatINR(line.total_tax)} ({formatBpsRate(line.gst_rate_bps)})
              </td>
              <td className="py-2 text-right font-semibold">
                {formatINR(line.line_total)}
              </td>
            </tr>
          ))}
        </tbody>
      </table>

      <div className="flex justify-end">
        <div className="w-full max-w-xs space-y-1 text-xs">
          <div className="flex justify-between">
            <span className="font-semibold">Taxable Amount</span>
            <span>{formatINR(invoice.total_taxable)}</span>
          </div>
          <div className="flex justify-between text-slate-600">
            <span>CGST / SGST / IGST</span>
            <span>
              {formatINR(invoice.total_cgst)} / {formatINR(invoice.total_sgst)}{" "}
              / {formatINR(invoice.total_igst)}
            </span>
          </div>
          {invoice.total_cess !== "0.00" && (
            <div className="flex justify-between text-slate-600">
              <span>Cess</span>
              <span>{formatINR(invoice.total_cess)}</span>
            </div>
          )}
          <div className="flex justify-between text-slate-600">
            <span>Round-off</span>
            <span>{formatINR(invoice.round_off)}</span>
          </div>
          <div className="flex items-baseline justify-between pt-1 text-base font-bold">
            <span>Total</span>
            <span>{formatINR(invoice.grand_total)}</span>
          </div>
        </div>
      </div>

      <div className="flex flex-wrap items-start justify-between gap-2 border-y border-slate-300 py-2 text-xs">
        <div className="text-slate-700">
          Total Items / Qty : {invoice.lines.length} / {totalQty}
        </div>
        <div className="text-right">
          <div>Total amount (in words): {invoice.amount_in_words}</div>
          <div className="mt-0.5 font-bold">
            Amount Payable: {formatINR(invoice.grand_total)}
          </div>
        </div>
      </div>

      <div className="grid gap-4 pt-1 text-xs sm:grid-cols-12">
        <div className="sm:col-span-3">
          {qrImgSrc && (
            <div>
              <div className="mb-1.5 font-bold">Pay using UPI:</div>
              <img
                src={qrImgSrc}
                alt="UPI Payment QR code"
                className="h-24 w-24 border border-slate-200"
              />
            </div>
          )}
        </div>
        <div className="space-y-1 sm:col-span-6">
          {(business.bank_name ||
            business.bank_account_no ||
            business.bank_ifsc ||
            business.bank_branch ||
            business.bank_upi_id) && (
            <>
              <div className="font-bold">Bank Details:</div>
              {business.bank_name && (
                <div>
                  <span className="text-slate-600">Bank: </span>
                  <span className="font-semibold">{business.bank_name}</span>
                </div>
              )}
              {business.bank_account_no && (
                <div>
                  <span className="text-slate-600">Account #: </span>
                  <span className="font-semibold">
                    {business.bank_account_no}
                  </span>
                </div>
              )}
              {business.bank_ifsc && (
                <div>
                  <span className="text-slate-600">IFSC: </span>
                  <span className="font-semibold">{business.bank_ifsc}</span>
                </div>
              )}
              {business.bank_branch && (
                <div>
                  <span className="text-slate-600">Branch: </span>
                  <span className="font-semibold">{business.bank_branch}</span>
                </div>
              )}
              {business.bank_upi_id && (
                <div>
                  <span className="text-slate-600">UPI: </span>
                  <span className="font-semibold">{business.bank_upi_id}</span>
                </div>
              )}
            </>
          )}
          {(meta?.terms_text ?? business.invoice_terms) && (
            <div className="pt-2 text-[11px] text-slate-600">
              <span className="font-semibold text-slate-800">Terms: </span>
              <EditableText
                editMode={editMode}
                ariaLabel="Terms and Conditions"
                multiline
                value={meta?.terms_text ?? business.invoice_terms ?? ""}
                onChange={(v) => onMetaChange?.({ terms_text: v })}
              />
            </div>
          )}
          {(meta?.additional_notes ?? invoice.notes) && (
            <div className="text-[11px] text-slate-600">
              <span className="font-semibold text-slate-800">Notes: </span>
              <EditableText
                editMode={editMode}
                ariaLabel="Additional notes"
                multiline
                value={meta?.additional_notes ?? invoice.notes ?? ""}
                onChange={(v) => onMetaChange?.({ additional_notes: v })}
              />
            </div>
          )}
        </div>
        <div className="flex flex-col items-end justify-between sm:col-span-3">
          <SignatureSlot
            safeSignature={safeSignature}
            signatureMode={signatureMode}
            issuerName={payeeName}
            label="Authorized Signatory"
            editMode={editMode}
            onFileChange={onSignatureFileChange}
            onModeChange={onSignatureModeChange}
          />
        </div>
      </div>

      {invoice.hsn_summary.length > 0 && (
        <div className="pt-2">
          <div className="mb-1 text-[11px] font-semibold uppercase text-slate-600">
            Tax Summary by HSN / SAC
          </div>
          <table className="w-full border-collapse text-left text-[11px]">
            <thead>
              <tr className="border-y border-slate-300 bg-slate-50">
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
                  <td className="p-1 text-right">{formatINR(row.cgst)}</td>
                  <td className="p-1 text-right">{formatINR(row.sgst)}</td>
                  <td className="p-1 text-right">{formatINR(row.igst)}</td>
                  <td className="p-1 text-right font-semibold">
                    {formatINR(row.total_tax)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {business.invoice_footer && (
        <div className="border-t border-slate-200 pt-2 text-center text-[11px] text-slate-500">
          {business.invoice_footer}
        </div>
      )}
    </div>
  );
}

export default function Layout({
  rawSalesInvoice,
  doc,
  ...props
}: TemplateLayoutProps & { rawSalesInvoice?: SalesInvoiceDto }) {
  if (!rawSalesInvoice) throw new Error("This layout requires a sales invoice");
  return (
    <ClassicInvoicePreview
      {...props}
      invoice={rawSalesInvoice}
      payeeName={doc.issuerName}
    />
  );
}
