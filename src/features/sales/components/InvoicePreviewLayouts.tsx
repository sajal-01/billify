// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import {
  formatBusinessAddress,
  formatStateWithCode,
  sumQuantitiesExact,
} from "@/features/sales/pdf/invoice-doc-def";
import {
  resolveAccentPalette,
  type InvoiceDesignTemplate,
  type PrintableDocumentModel,
  type PrintableTemplateMeta,
} from "@/features/sales/pdf/template-model";
import {
  EditableText,
  LogoSlot,
  SignatureSlot,
  type TemplateLayoutProps,
} from "@/features/sales/components/templates/TemplateSharedParts";
import {
  TaxGstBillTemplate,
  TaxInvoiceFormatTemplate,
} from "@/features/sales/components/templates/TaxBoxTemplates";
import {
  DeliveryChallanTemplate,
  ProformaInvoiceTemplate,
  QuotationTemplate,
  WorkAndOrderTemplate,
} from "@/features/sales/components/templates/ModernCardTemplates";
import type {
  BusinessProfileDto,
  SalesInvoiceDto,
  TemplateDesignSettingsDto,
} from "@/types/generated/bindings";

export interface InvoicePreviewLayoutProps {
  invoice: SalesInvoiceDto;
  business: BusinessProfileDto;
  stateNames: Record<string, string>;
  payeeName: string;
  docTitle: string;
  copyBadge: string;
  safeLogo: string | null;
  qrImgSrc: string | null;
  accentColor?: string | null;
  safeSignature?: string | null;
  logoMode?: "default" | "custom" | "hidden";
  signatureMode?: "default" | "custom" | "hidden";
  meta?: PrintableTemplateMeta;
  editMode?: boolean;
  onTitleChange?: (next: string) => void;
  onMetaChange?: (patch: Partial<PrintableTemplateMeta>) => void;
  onLogoFileChange?: (file: File) => void;
  onLogoModeChange?: (mode: "default" | "hidden") => void;
  onSignatureFileChange?: (file: File) => void;
  onSignatureModeChange?: (mode: "default" | "hidden") => void;
}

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
            <div
              className="text-xs font-bold tracking-wide uppercase"
              style={{ color: pal.accent }}
            >
              <EditableText
                editMode={editMode}
                ariaLabel="Document title"
                value={docTitle}
                onChange={onTitleChange}
              />
            </div>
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
        <div className="text-right text-[11px] font-semibold tracking-wide text-slate-600 uppercase">
          {copyBadge}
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

export function ModernBlueInvoicePreview({
  invoice,
  business,
  stateNames,
  payeeName,
  docTitle,
  copyBadge,
  safeLogo,
  qrImgSrc,
  safeSignature = null,
  logoMode = "default",
  signatureMode = "default",
  editMode = false,
  onLogoFileChange,
  onLogoModeChange,
  onSignatureFileChange,
  onSignatureModeChange,
}: InvoicePreviewLayoutProps) {
  const businessAddress = formatBusinessAddress(business);
  const posText = formatStateWithCode(
    invoice.place_of_supply_state_code,
    stateNames,
  );

  return (
    <div className="overflow-hidden rounded-lg border border-blue-200 bg-white text-slate-900">
      <div className="bg-[#0B74E5] p-5 text-white">
        <div className="grid gap-4 sm:grid-cols-12">
          <div className="flex items-start gap-3 sm:col-span-7">
            {editMode ? (
              <LogoSlot
                safeLogo={safeLogo}
                logoMode={logoMode}
                issuerName={payeeName}
                editMode={editMode}
                onFileChange={onLogoFileChange}
                onModeChange={onLogoModeChange}
              />
            ) : (
              safeLogo && (
                <div className="shrink-0 rounded bg-white p-1.5">
                  <img
                    src={safeLogo}
                    alt={`${payeeName} logo`}
                    className="h-12 w-12 object-contain"
                  />
                </div>
              )
            )}
            <div className="space-y-0.5 text-xs">
              <div className="text-[11px] font-semibold tracking-wide text-blue-100 uppercase">
                {docTitle} · {copyBadge}
              </div>
              <h2 className="m-0 text-lg font-bold text-white">{payeeName}</h2>
              {businessAddress && (
                <div className="text-blue-50">{businessAddress}</div>
              )}
              <div className="pt-0.5 font-medium">
                GSTIN {invoice.supplier_gstin ?? business.gstin ?? "Unregistered"}
                {business.pan ? ` · PAN ${business.pan}` : ""}
              </div>
              {(business.phone || business.email) && (
                <div className="text-blue-100">
                  {[
                    business.phone ? `Ph: ${business.phone}` : null,
                    business.email ? `Email: ${business.email}` : null,
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </div>
              )}
            </div>
          </div>

          <div className="space-y-0.5 text-xs sm:col-span-5">
            <div className="text-[11px] font-semibold tracking-wide text-blue-100 uppercase">
              Billed To
            </div>
            <div className="text-sm font-bold text-white">
              {invoice.party_name_snapshot}
            </div>
            {invoice.party_billing_address_snapshot && (
              <div className="text-blue-50">
                {invoice.party_billing_address_snapshot}
              </div>
            )}
            <div>
              GSTIN {invoice.party_gstin_snapshot ?? "Unregistered"}
            </div>
            <div className="text-blue-100">Place of Supply: {posText}</div>
          </div>
        </div>

        <div className="mt-4 grid grid-cols-2 gap-3 border-t border-white/25 pt-3 text-xs sm:grid-cols-4">
          <div>
            <div className="text-blue-100">Invoice #</div>
            <div className="font-bold">{invoice.doc_number ?? "DRAFT"}</div>
          </div>
          <div>
            <div className="text-blue-100">Invoice Date</div>
            <div className="font-bold">{formatDate(invoice.doc_date)}</div>
          </div>
          <div>
            <div className="text-blue-100">Due Date</div>
            <div className="font-bold">
              {invoice.due_date ? formatDate(invoice.due_date) : "—"}
            </div>
          </div>
          <div>
            <div className="text-blue-100">Due Amount</div>
            <div className="font-bold">{formatINR(invoice.grand_total)}</div>
          </div>
        </div>
      </div>

      <div className="space-y-4 p-5">
        {(invoice.linked_invoice_id ||
          invoice.note_reason ||
          invoice.is_reverse_charge) && (
          <div className="text-xs text-slate-600">
            Reverse Charge: {invoice.is_reverse_charge ? "Yes" : "No"}
            {invoice.linked_invoice_id &&
              ` · Orig. Invoice: ${invoice.linked_invoice_number ?? invoice.linked_invoice_id}`}
            {invoice.note_reason && ` · Reason: ${invoice.note_reason}`}
          </div>
        )}

        <table className="w-full border-collapse text-left text-xs">
          <thead>
            <tr className="bg-[#DBEAFE] text-slate-900">
              <th className="rounded-l-md p-2 text-center">#</th>
              <th className="p-2">ITEM NAME / DESCRIPTION</th>
              <th className="p-2 text-center">HSN</th>
              <th className="p-2 text-right">QTY.</th>
              <th className="p-2 text-right">GST RATE</th>
              <th className="p-2 text-right">TAX</th>
              <th className="rounded-r-md p-2 text-right">AMOUNT</th>
            </tr>
          </thead>
          <tbody>
            {invoice.lines.map((line) => (
              <tr key={line.id} className="border-b border-slate-200 align-top">
                <td className="p-2 text-center font-mono text-slate-500">
                  {String(line.line_no).padStart(2, "0")}
                </td>
                <td className="p-2">
                  <div className="font-semibold">
                    {line.item_name_snapshot}
                  </div>
                  <div className="text-[11px] text-slate-500">
                    Rate {formatINR(line.unit_price)}/{line.unit_code_snapshot}
                    {line.discount_amount !== "0.00"
                      ? ` · Disc ${formatINR(line.discount_amount)}`
                      : ""}
                  </div>
                </td>
                <td className="p-2 text-center font-mono">
                  {line.hsn_sac_snapshot || "—"}
                </td>
                <td className="p-2 text-right">
                  {formatQuantity(line.quantity)} {line.unit_code_snapshot}
                </td>
                <td className="p-2 text-right">
                  {formatBpsRate(line.gst_rate_bps)}
                </td>
                <td className="p-2 text-right">{formatINR(line.total_tax)}</td>
                <td className="p-2 text-right font-semibold">
                  {formatINR(line.line_total)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>

        <div className="grid gap-5 sm:grid-cols-12">
          <div className="space-y-3 text-xs sm:col-span-7">
            <div className="flex flex-wrap items-start justify-between gap-4">
              <div className="space-y-1">
                <div className="font-bold tracking-wide text-[#0B74E5] uppercase">
                  Bank and UPI Details
                </div>
                {business.bank_name && (
                  <div>
                    <span className="text-slate-500">Bank Name: </span>
                    <span className="font-semibold">{business.bank_name}</span>
                  </div>
                )}
                <div>
                  <span className="text-slate-500">Account Holder: </span>
                  <span className="font-semibold">{payeeName}</span>
                </div>
                {business.bank_account_no && (
                  <div>
                    <span className="text-slate-500">Account Number: </span>
                    <span className="font-semibold">
                      {business.bank_account_no}
                    </span>
                  </div>
                )}
                {business.bank_ifsc && (
                  <div>
                    <span className="text-slate-500">IFSC: </span>
                    <span className="font-semibold">{business.bank_ifsc}</span>
                  </div>
                )}
                {business.bank_upi_id && (
                  <div>
                    <span className="text-slate-500">UPI: </span>
                    <span className="font-semibold">
                      {business.bank_upi_id}
                    </span>
                  </div>
                )}
              </div>

              {qrImgSrc && (
                <div className="text-center">
                  <div className="mb-1 text-[11px] font-medium text-slate-600">
                    Scan to pay via UPI
                  </div>
                  <img
                    src={qrImgSrc}
                    alt="UPI Payment QR code"
                    className="h-20 w-20 border border-slate-200"
                  />
                </div>
              )}
            </div>

            {business.invoice_terms && (
              <div>
                <div className="font-bold tracking-wide text-[#0B74E5] uppercase">
                  Terms and Conditions
                </div>
                <p className="m-0 mt-0.5 text-slate-600">
                  {business.invoice_terms}
                </p>
              </div>
            )}
            {invoice.notes && (
              <div>
                <div className="font-bold tracking-wide text-[#0B74E5] uppercase">
                  Additional Notes
                </div>
                <p className="m-0 mt-0.5 text-slate-600">{invoice.notes}</p>
              </div>
            )}
          </div>

          <div className="space-y-2 text-xs sm:col-span-5">
            <div className="space-y-1">
              <div className="flex justify-between">
                <span className="text-slate-600">Sub Total</span>
                <span className="font-semibold">
                  {formatINR(invoice.total_gross)}
                </span>
              </div>
              <div className="flex justify-between">
                <span className="text-slate-600">Discount</span>
                <span>{formatINR(invoice.total_discount)}</span>
              </div>
              <div className="flex justify-between">
                <span className="text-slate-600">Taxable Amount</span>
                <span className="font-semibold">
                  {formatINR(invoice.total_taxable)}
                </span>
              </div>
              <div className="flex justify-between">
                <span className="text-slate-600">CGST / SGST / IGST</span>
                <span>
                  {formatINR(invoice.total_cgst)} /{" "}
                  {formatINR(invoice.total_sgst)} /{" "}
                  {formatINR(invoice.total_igst)}
                </span>
              </div>
              <div className="flex justify-between">
                <span className="text-slate-600">Round-off</span>
                <span>{formatINR(invoice.round_off)}</span>
              </div>
            </div>

            <div className="flex items-center justify-between rounded bg-[#0B74E5] px-3 py-2 text-sm font-bold text-white">
              <span>Total Due Amount</span>
              <span>{formatINR(invoice.grand_total)}</span>
            </div>

            <div>
              <div className="text-[10px] font-bold tracking-wide text-slate-500 uppercase">
                Invoice Total in Words
              </div>
              <div className="font-semibold">{invoice.amount_in_words}</div>
            </div>

            {editMode ? (
              <SignatureSlot
                safeSignature={safeSignature}
                signatureMode={signatureMode}
                issuerName={payeeName}
                label="Authorized Signatory"
                editMode={editMode}
                onFileChange={onSignatureFileChange}
                onModeChange={onSignatureModeChange}
              />
            ) : (
              <div className="pt-4 text-right text-slate-600">
                {safeSignature && (
                  <img
                    src={safeSignature}
                    alt="Authorized signature"
                    className="mb-1 ml-auto max-h-12 max-w-40 object-contain"
                  />
                )}
                For {payeeName} — Authorized Signatory
              </div>
            )}
          </div>
        </div>

        {invoice.hsn_summary.length > 0 && (
          <div className="pt-1">
            <div className="mb-1 text-[11px] font-semibold uppercase text-slate-600">
              Tax Summary by HSN / SAC
            </div>
            <table className="w-full border-collapse text-left text-[11px]">
              <thead>
                <tr className="bg-[#DBEAFE]">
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
    </div>
  );
}

export interface DynamicDocumentTemplateRendererProps {
  design: InvoiceDesignTemplate;
  doc: PrintableDocumentModel;
  business: BusinessProfileDto;
  templateSettings?: TemplateDesignSettingsDto | null;
  stateNames: Record<string, string>;
  docTitle: string;
  copyBadge: string;
  accentColor: string;
  safeLogo: string | null;
  safeSignature: string | null;
  logoMode: "default" | "custom" | "hidden";
  signatureMode: "default" | "custom" | "hidden";
  qrImgSrc: string | null;
  meta: PrintableTemplateMeta;
  editMode: boolean;
  rawSalesInvoice?: SalesInvoiceDto;
  onTitleChange?: (next: string) => void;
  onMetaChange?: (patch: Partial<PrintableTemplateMeta>) => void;
  onLogoFileChange?: (file: File) => void;
  onLogoModeChange?: (mode: "default" | "hidden") => void;
  onSignatureFileChange?: (file: File) => void;
  onSignatureModeChange?: (mode: "default" | "hidden") => void;
}

export function DynamicDocumentTemplateRenderer({
  design,
  doc,
  business,
  templateSettings,
  stateNames,
  docTitle,
  copyBadge,
  accentColor,
  safeLogo,
  safeSignature,
  logoMode,
  signatureMode,
  qrImgSrc,
  meta,
  editMode,
  rawSalesInvoice,
  onTitleChange,
  onMetaChange,
  onLogoFileChange,
  onLogoModeChange,
  onSignatureFileChange,
  onSignatureModeChange,
}: DynamicDocumentTemplateRendererProps) {
  const palette = resolveAccentPalette(accentColor);
  const sharedProps: TemplateLayoutProps = {
    doc,
    business,
    templateSettings,
    stateNames,
    design,
    docTitle,
    copyBadge,
    accentColor,
    palette,
    safeLogo,
    safeSignature,
    logoMode,
    signatureMode,
    qrImgSrc,
    meta,
    editMode,
    onTitleChange,
    onMetaChange,
    onLogoFileChange,
    onLogoModeChange,
    onSignatureFileChange,
    onSignatureModeChange,
  };

  switch (design) {
    case "tax_gst_bill":
      return <TaxGstBillTemplate {...sharedProps} />;
    case "tax_invoice_format":
      return <TaxInvoiceFormatTemplate {...sharedProps} />;
    case "construction_work":
      return <WorkAndOrderTemplate {...sharedProps} variant="construction_work" />;
    case "purchase_order":
      return <WorkAndOrderTemplate {...sharedProps} variant="purchase_order" />;
    case "proforma_invoice":
      return <ProformaInvoiceTemplate {...sharedProps} />;
    case "quotation":
      return <QuotationTemplate {...sharedProps} />;
    case "delivery_challan":
      return <DeliveryChallanTemplate {...sharedProps} />;
    case "modern_blue":
      if (rawSalesInvoice) {
        return (
          <ModernBlueInvoicePreview
            invoice={rawSalesInvoice}
            business={business}
            stateNames={stateNames}
            payeeName={doc.issuerName}
            docTitle={docTitle}
            copyBadge={copyBadge}
            safeLogo={safeLogo}
            qrImgSrc={qrImgSrc}
            accentColor={accentColor}
            safeSignature={safeSignature}
            logoMode={logoMode}
            signatureMode={signatureMode}
            meta={meta}
            editMode={editMode}
            onTitleChange={onTitleChange}
            onMetaChange={onMetaChange}
            onLogoFileChange={onLogoFileChange}
            onLogoModeChange={onLogoModeChange}
            onSignatureFileChange={onSignatureFileChange}
            onSignatureModeChange={onSignatureModeChange}
          />
        );
      }
      return <WorkAndOrderTemplate {...sharedProps} variant="construction_work" />;
    case "classic":
    default:
      if (rawSalesInvoice) {
        return (
          <ClassicInvoicePreview
            invoice={rawSalesInvoice}
            business={business}
            stateNames={stateNames}
            payeeName={doc.issuerName}
            docTitle={docTitle}
            copyBadge={copyBadge}
            safeLogo={safeLogo}
            qrImgSrc={qrImgSrc}
            accentColor={accentColor}
            safeSignature={safeSignature}
            logoMode={logoMode}
            signatureMode={signatureMode}
            meta={meta}
            editMode={editMode}
            onTitleChange={onTitleChange}
            onMetaChange={onMetaChange}
            onLogoFileChange={onLogoFileChange}
            onLogoModeChange={onLogoModeChange}
            onSignatureFileChange={onSignatureFileChange}
            onSignatureModeChange={onSignatureModeChange}
          />
        );
      }
      return <TaxGstBillTemplate {...sharedProps} />;
  }
}
