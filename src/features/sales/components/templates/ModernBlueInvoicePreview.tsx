// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import {
  formatBusinessAddress,
  formatStateWithCode,
} from "@/features/sales/pdf/invoice-doc-def";
import { resolveAccentPalette } from "@/features/sales/pdf/template-model";

import {
  LogoSlot,
  SignatureSlot,
  type TemplateLayoutProps,
} from "@/features/sales/components/templates/TemplateSharedParts";

import type { SalesInvoiceDto } from "@/types/generated/bindings";

import type { InvoicePreviewLayoutProps } from "../printLayoutTypes";

export function ModernBlueInvoicePreview({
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
  editMode = false,
  onLogoFileChange,
  onLogoModeChange,
  onSignatureFileChange,
  onSignatureModeChange,
}: InvoicePreviewLayoutProps) {
  const pal = resolveAccentPalette(accentColor ?? "#0B74E5");
  const businessAddress = formatBusinessAddress(business);
  const posText = formatStateWithCode(
    invoice.place_of_supply_state_code,
    stateNames,
  );

  return (
    <div className="overflow-hidden rounded-lg border border-blue-200 bg-white text-slate-900">
      <div
        className="p-5"
        style={{ backgroundColor: pal.accent, color: pal.textOnAccent }}
      >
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
              <div className="text-[11px] font-semibold tracking-wide uppercase">
                {docTitle} · {copyBadge}
              </div>
              <h2 className="m-0 text-lg font-bold">{payeeName}</h2>
              {businessAddress && <div>{businessAddress}</div>}
              <div className="pt-0.5 font-medium">
                GSTIN {invoice.supplier_gstin ?? business.gstin ?? "Unregistered"}
                {business.pan ? ` · PAN ${business.pan}` : ""}
              </div>
              {(business.phone || business.email) && (
                <div>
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
            <div className="text-[11px] font-semibold tracking-wide uppercase">
              Billed To
            </div>
            <div className="text-sm font-bold">
              {invoice.party_name_snapshot}
            </div>
            {invoice.party_billing_address_snapshot && (
              <div>{invoice.party_billing_address_snapshot}</div>
            )}
            <div>GSTIN {invoice.party_gstin_snapshot ?? "Unregistered"}</div>
            <div>Place of Supply: {posText}</div>
          </div>
        </div>

        <div className="mt-4 grid grid-cols-2 gap-3 border-t border-white/25 pt-3 text-xs sm:grid-cols-4">
          <div>
            <div>Invoice #</div>
            <div className="font-bold">{invoice.doc_number ?? "DRAFT"}</div>
          </div>
          <div>
            <div>Invoice Date</div>
            <div className="font-bold">{formatDate(invoice.doc_date)}</div>
          </div>
          <div>
            <div>Due Date</div>
            <div className="font-bold">
              {invoice.due_date ? formatDate(invoice.due_date) : "—"}
            </div>
          </div>
          <div>
            <div>Place of Supply</div>
            <div className="font-bold">{posText}</div>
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
            <tr
              className="text-slate-900"
              style={{ backgroundColor: pal.headerBg }}
            >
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
                  <div className="font-semibold">{line.item_name_snapshot}</div>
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
                <div
                  className="font-bold tracking-wide uppercase"
                  style={{ color: pal.accent }}
                >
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
                <div
                  className="font-bold tracking-wide uppercase"
                  style={{ color: pal.accent }}
                >
                  Terms and Conditions
                </div>
                <p className="m-0 mt-0.5 text-slate-600">
                  {business.invoice_terms}
                </p>
              </div>
            )}
            {invoice.notes && (
              <div>
                <div
                  className="font-bold tracking-wide uppercase"
                  style={{ color: pal.accent }}
                >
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
              <div className="flex justify-between border-t border-slate-200 pt-1 font-semibold">
                <span>Grand Total</span>
                <span>{formatINR(invoice.grand_total)}</span>
              </div>
              {invoice.settled_amount !== "0.00" && (
                <div className="flex justify-between text-slate-600">
                  <span>Received / Adjusted</span>
                  <span>{formatINR(invoice.settled_amount)}</span>
                </div>
              )}
            </div>

            <div
              className="flex items-center justify-between rounded px-3 py-2 text-sm font-bold"
              style={{
                backgroundColor: pal.accent,
                color: pal.textOnAccent,
              }}
            >
              <span>Balance Due</span>
              <span>{formatINR(invoice.balance_due)}</span>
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
                <tr style={{ backgroundColor: pal.headerBg }}>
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

export default function Layout({
  rawSalesInvoice,
  doc,
  ...props
}: TemplateLayoutProps & { rawSalesInvoice?: SalesInvoiceDto }) {
  if (!rawSalesInvoice) throw new Error("This layout requires a sales invoice");
  return (
    <ModernBlueInvoicePreview
      {...props}
      invoice={rawSalesInvoice}
      payeeName={doc.issuerName}
    />
  );
}
