// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import { formatStateWithCode } from "@/features/sales/pdf/invoice-doc-def";
import { formatPrintDateTime } from "@/features/sales/pdf/template-model";
import {
  EditableText,
  LogoSlot,
  ResponsiveTableWrap,
  SignatureSlot,
  type TemplateLayoutProps,
} from "@/features/sales/components/templates/TemplateSharedParts";

function numFixed(raw: string): string {
  return formatINR(raw).replace(/^₹\s*/, "");
}

/**
 * 6. Tax GST Bill Template (Full bordered classic GST grid)
 */
export default function TaxGstBillTemplate({
  doc,
  business,
  stateNames,
  docTitle,
  palette,
  safeLogo,
  safeSignature,
  logoMode,
  signatureMode,
  meta,
  editMode,
  onTitleChange,
  onMetaChange,
  onLogoFileChange,
  onLogoModeChange,
  onSignatureFileChange,
  onSignatureModeChange,
}: TemplateLayoutProps) {
  const posText = formatStateWithCode(doc.placeOfSupplyStateCode, stateNames);
  const billOfSupply = doc.documentKind !== "tax_invoice";
  const borderCol = palette.accent;
  const effectiveGstRate =
    doc.lines.length > 0 ? (doc.lines[0]?.gst_rate_bps ?? 0) : 0;
  const halfRateText = doc.isInterState
    ? formatBpsRate(effectiveGstRate)
    : formatBpsRate(Math.floor(effectiveGstRate / 2));

  return (
    <div
      className="bg-white text-[12px] leading-snug text-slate-900"
      style={{ border: `2px solid ${borderCol}` }}
    >
      {/* Top title strip */}
      <div
        className="flex flex-wrap items-center justify-between gap-2 px-3 py-1.5 text-center"
        style={{ borderBottom: `1px solid ${borderCol}` }}
      >
        <div className="min-w-[60px]">
          {safeLogo && (
            <img
              src={safeLogo}
              alt={`${doc.issuerName} logo`}
              className="h-9 w-auto object-contain"
            />
          )}
        </div>
        <div className="flex-1 text-center">
          <EditableText
            editMode={editMode}
            ariaLabel="Document title"
            value={docTitle}
            onChange={onTitleChange}
            className="text-sm font-bold tracking-wider uppercase"
            inputClassName="text-center font-bold uppercase text-sm"
          />
        </div>
        <div className="min-w-[60px] text-right">
          {editMode && (
            <LogoSlot
              safeLogo={safeLogo}
              logoMode={logoMode}
              issuerName={doc.issuerName}
              editMode={editMode}
              onFileChange={onLogoFileChange}
              onModeChange={onLogoModeChange}
            />
          )}
        </div>
      </div>

      {/* Centered business block */}
      <div
        className="px-4 py-3 text-center"
        style={{ borderBottom: `1.5px solid ${borderCol}` }}
      >
        <h2 className="m-0 text-xl font-bold tracking-tight text-slate-950 sm:text-2xl">
          <EditableText
            editMode={editMode}
            ariaLabel="Company name"
            value={meta.issuer_name || doc.issuerName}
            onChange={(v) => onMetaChange?.({ issuer_name: v })}
          />
        </h2>
        <div className="mx-auto mt-1 max-w-xl text-xs text-slate-700">
          <EditableText
            editMode={editMode}
            ariaLabel="Company address"
            value={meta.issuer_address || doc.issuerAddress}
            onChange={(v) => onMetaChange?.({ issuer_address: v })}
            fallback=""
          />
          {(meta.issuer_phone || doc.issuerPhone) && (
            <span>
              {meta.issuer_address || doc.issuerAddress ? ", " : ""}
              CONTACT:- {meta.issuer_phone || doc.issuerPhone}
            </span>
          )}
        </div>
        <div className="mt-1 text-xs font-bold text-slate-900">
          GST No{" "}
          <EditableText
            editMode={editMode}
            ariaLabel="Supplier GSTIN"
            value={meta.issuer_gstin || doc.issuerGstin || ""}
            onChange={(v) => onMetaChange?.({ issuer_gstin: v })}
            fallback="Unregistered"
          />
        </div>
      </div>

      {/* Metadata 3-column grid */}
      <div
        className="grid grid-cols-1 md:grid-cols-12"
        style={{ borderBottom: `1.5px solid ${borderCol}` }}
      >
        <div
          className="flex flex-col justify-between p-2.5 md:col-span-5 md:border-r"
          style={{ borderColor: borderCol }}
        >
          <div>
            <div
              className="mb-1 border-b pb-0.5 text-[11px] font-semibold text-slate-700"
              style={{ borderColor: borderCol }}
            >
              Bill to
            </div>
            <div className="text-sm font-bold text-slate-950">
              <EditableText
                editMode={editMode}
                ariaLabel="Buyer name"
                value={meta.buyer_name || doc.buyerName}
                onChange={(v) => onMetaChange?.({ buyer_name: v })}
              />
            </div>
            <div className="mt-0.5 whitespace-pre-line text-xs text-slate-700">
              <EditableText
                editMode={editMode}
                ariaLabel="Buyer billing address"
                multiline
                value={
                  meta.buyer_billing_address || doc.buyerBillingAddress || ""
                }
                onChange={(v) => onMetaChange?.({ buyer_billing_address: v })}
                fallback="—"
              />
            </div>
          </div>
          <div
            className="mt-2 border-t pt-1 text-xs font-semibold text-slate-900"
            style={{ borderColor: borderCol }}
          >
            GST Tin No:-{" "}
            <EditableText
              editMode={editMode}
              ariaLabel="Buyer GSTIN"
              value={meta.buyer_gstin || doc.buyerGstin || ""}
              onChange={(v) => onMetaChange?.({ buyer_gstin: v })}
              fallback="Unregistered"
            />
          </div>
        </div>

        <div
          className="p-2.5 md:col-span-4 md:border-r"
          style={{ borderColor: borderCol }}
        >
          <div
            className="mb-1 border-b pb-0.5 text-[11px] font-semibold text-slate-700"
            style={{ borderColor: borderCol }}
          >
            Place of Supply
          </div>
          <div className="text-sm font-medium text-slate-900">
            {doc.buyerName}
          </div>
          <div className="mt-0.5 whitespace-pre-line text-xs text-slate-700">
            <EditableText
              editMode={editMode}
              ariaLabel="Shipping or delivery address"
              multiline
              value={
                meta.buyer_shipping_address ||
                doc.buyerShippingAddress ||
                doc.buyerBillingAddress ||
                posText
              }
              onChange={(v) => onMetaChange?.({ buyer_shipping_address: v })}
            />
          </div>
          <div className="mt-1 text-[11px] font-medium text-slate-600">
            State: {posText}
          </div>
          {(doc.customerPoNo || doc.challanRef || doc.paymentMode) && (
            <div className="mt-1 text-[10px] text-slate-600">
              {doc.customerPoNo ? `PO: ${doc.customerPoNo} ` : ""}
              {doc.challanRef ? `· Challan: ${doc.challanRef} ` : ""}
              {doc.paymentMode ? `· Payment: ${doc.paymentMode}` : ""}
            </div>
          )}
        </div>

        <div className="grid grid-cols-2 md:col-span-3">
          <div
            className="flex flex-col justify-between border-r p-2 text-center"
            style={{ borderColor: borderCol }}
          >
            <div
              className="border-b pb-1 text-[11px] font-semibold"
              style={{ borderColor: borderCol }}
            >
              INVOICE No
            </div>
            <div className="my-auto py-2 text-xs font-bold break-all">
              {doc.docNumber ?? "DRAFT"}
            </div>
          </div>
          <div className="flex flex-col justify-between p-2 text-center">
            <div
              className="border-b pb-1 text-[11px] font-semibold"
              style={{ borderColor: borderCol }}
            >
              Dated
            </div>
            <div className="my-auto py-2 text-xs font-bold">
              {formatDate(doc.docDate)}
            </div>
          </div>
        </div>
      </div>

      {/* Main item table */}
      <ResponsiveTableWrap>
        <table
          className="w-full min-w-[600px] border-collapse text-left text-xs"
          style={{ borderColor: borderCol }}
        >
          <thead>
            <tr
              style={{
                borderBottom: `1.5px solid ${borderCol}`,
                backgroundColor: palette.softBg,
              }}
            >
              <th
                className="w-[38%] border-r px-2.5 py-2 font-bold"
                style={{ borderColor: borderCol }}
              >
                Description of Service / Goods
              </th>
              <th
                className="w-[14%] border-r px-2 py-2 text-center font-bold"
                style={{ borderColor: borderCol }}
              >
                HSN CODE
              </th>
              <th
                className="w-[10%] border-r px-2 py-2 text-center font-bold"
                style={{ borderColor: borderCol }}
              >
                QTY
              </th>
              <th
                className="w-[12%] border-r px-2 py-2 text-center font-bold"
                style={{ borderColor: borderCol }}
              >
                Units
              </th>
              <th
                className="w-[13%] border-r px-2 py-2 text-center font-bold"
                style={{ borderColor: borderCol }}
              >
                RATE
              </th>
              <th className="w-[13%] px-2.5 py-2 text-right font-bold">
                Amount
              </th>
            </tr>
          </thead>
          <tbody>
            {doc.lines.map((line) => (
              <tr
                key={line.id}
                className="align-top"
                style={{ borderBottom: `1px solid ${palette.borderAccent}` }}
              >
                <td
                  className="border-r px-2.5 py-2"
                  style={{ borderColor: borderCol }}
                >
                  <div className="font-semibold text-slate-900">
                    {line.name}
                  </div>
                  {line.scheme_label && (
                    <div className="mt-0.5 text-[11px] text-slate-600">
                      Scheme: {line.scheme_label}
                    </div>
                  )}
                  {(line.batch_no || line.serial_no || line.expiry_date) && (
                    <div className="mt-0.5 text-[11px] text-slate-600">
                      {[
                        line.batch_no ? `Batch: ${line.batch_no}` : null,
                        line.serial_no ? `Serial: ${line.serial_no}` : null,
                        line.expiry_date
                          ? `Expiry: ${formatPrintDateTime(line.expiry_date)}`
                          : null,
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </div>
                  )}
                  {(line.description_note || editMode) && (
                    <div className="mt-0.5 text-[11px] text-slate-600">
                      <EditableText
                        editMode={editMode}
                        ariaLabel={`Description for ${line.name}`}
                        placeholder="Add line description…"
                        value={meta.line_notes[line.id] ?? ""}
                        onChange={(v) =>
                          onMetaChange?.({
                            line_notes: { ...meta.line_notes, [line.id]: v },
                          })
                        }
                        fallback=""
                      />
                    </div>
                  )}
                </td>
                <td
                  className="border-r px-2 py-2 text-center font-mono"
                  style={{ borderColor: borderCol }}
                >
                  {line.hsn_sac || "—"}
                </td>
                <td
                  className="border-r px-2 py-2 text-center"
                  style={{ borderColor: borderCol }}
                >
                  {formatQuantity(line.quantity)}
                </td>
                <td
                  className="border-r px-2 py-2 text-center"
                  style={{ borderColor: borderCol }}
                >
                  {line.unit_code}
                </td>
                <td
                  className="border-r px-2 py-2 text-center"
                  style={{ borderColor: borderCol }}
                >
                  {numFixed(line.unit_price)}
                </td>
                <td className="px-2.5 py-2 text-right font-medium">
                  {numFixed(line.gross)}
                </td>
              </tr>
            ))}

            {/* Subtotal / Discount / Taxable rows matching image */}
            <tr style={{ borderTop: `1.5px solid ${borderCol}` }}>
              <td
                className="border-r px-2.5 py-1.5 font-semibold"
                style={{ borderColor: borderCol }}
              >
                Total
              </td>
              <td className="border-r" style={{ borderColor: borderCol }} />
              <td className="border-r" style={{ borderColor: borderCol }} />
              <td className="border-r" style={{ borderColor: borderCol }} />
              <td className="border-r" style={{ borderColor: borderCol }} />
              <td
                className="border-t px-2.5 py-1.5 text-right font-semibold"
                style={{ borderColor: borderCol }}
              >
                {numFixed(doc.totalGross)}
              </td>
            </tr>
            {doc.totalDiscount !== "0.00" && (
              <tr style={{ borderTop: `1px solid ${borderCol}` }}>
                <td
                  className="border-r px-2.5 py-1.5"
                  style={{ borderColor: borderCol }}
                >
                  Less Discount
                </td>
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="px-2.5 py-1.5 text-right">
                  {numFixed(doc.totalDiscount)}
                </td>
              </tr>
            )}
            <tr style={{ borderTop: `1px solid ${borderCol}` }}>
              <td
                className="border-r px-2.5 py-1.5 font-semibold"
                style={{ borderColor: borderCol }}
              >
                Taxable Value
              </td>
              <td className="border-r" style={{ borderColor: borderCol }} />
              <td className="border-r" style={{ borderColor: borderCol }} />
              <td className="border-r" style={{ borderColor: borderCol }} />
              <td className="border-r" style={{ borderColor: borderCol }} />
              <td
                className="border-t px-2.5 py-1.5 text-right font-semibold"
                style={{ borderColor: borderCol }}
              >
                {numFixed(doc.totalTaxable)}
              </td>
            </tr>
            {billOfSupply ? (
              <tr style={{ borderTop: `1px solid ${borderCol}` }}>
                <td
                  colSpan={5}
                  className="border-r px-2.5 py-1.5 font-semibold"
                  style={{ borderColor: borderCol }}
                >
                  Tax not applicable — Bill of Supply
                </td>
                <td className="px-2.5 py-1.5 text-right">0.00</td>
              </tr>
            ) : doc.isInterState ? (
              <tr style={{ borderTop: `1px solid ${borderCol}` }}>
                <td
                  className="border-r px-2.5 py-1.5 font-semibold"
                  style={{ borderColor: borderCol }}
                >
                  ADD IGST {halfRateText}
                </td>
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td
                  className="border-r px-2 py-1.5 text-center"
                  style={{ borderColor: borderCol }}
                >
                  {halfRateText}
                </td>
                <td className="px-2.5 py-1.5 text-right">
                  {numFixed(doc.totalIgst)}
                </td>
              </tr>
            ) : (
              <>
                <tr style={{ borderTop: `1px solid ${borderCol}` }}>
                  <td
                    className="border-r px-2.5 py-1.5 font-semibold"
                    style={{ borderColor: borderCol }}
                  >
                    ADD CGST {halfRateText}
                  </td>
                  <td className="border-r" style={{ borderColor: borderCol }} />
                  <td className="border-r" style={{ borderColor: borderCol }} />
                  <td className="border-r" style={{ borderColor: borderCol }} />
                  <td
                    className="border-r px-2 py-1.5 text-center"
                    style={{ borderColor: borderCol }}
                  >
                    {halfRateText}
                  </td>
                  <td className="px-2.5 py-1.5 text-right">
                    {numFixed(doc.totalCgst)}
                  </td>
                </tr>
                <tr>
                  <td
                    className="border-r px-2.5 py-1.5 font-semibold"
                    style={{ borderColor: borderCol }}
                  >
                    ADD SGST {halfRateText}
                  </td>
                  <td className="border-r" style={{ borderColor: borderCol }} />
                  <td className="border-r" style={{ borderColor: borderCol }} />
                  <td className="border-r" style={{ borderColor: borderCol }} />
                  <td
                    className="border-r px-2 py-1.5 text-center"
                    style={{ borderColor: borderCol }}
                  >
                    {halfRateText}
                  </td>
                  <td className="px-2.5 py-1.5 text-right">
                    {numFixed(doc.totalSgst)}
                  </td>
                </tr>
              </>
            )}
            {!billOfSupply && doc.totalCess !== "0.00" && (
              <tr>
                <td
                  className="border-r px-2.5 py-1 font-semibold"
                  style={{ borderColor: borderCol }}
                >
                  ADD CESS
                </td>
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="px-2.5 py-1 text-right">
                  {numFixed(doc.totalCess)}
                </td>
              </tr>
            )}
            {doc.roundOff !== "0.00" && (
              <tr>
                <td
                  className="border-r px-2.5 py-1"
                  style={{ borderColor: borderCol }}
                >
                  Round Off
                </td>
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="border-r" style={{ borderColor: borderCol }} />
                <td className="px-2.5 py-1 text-right">
                  {numFixed(doc.roundOff)}
                </td>
              </tr>
            )}
          </tbody>
          <tfoot>
            <tr
              className="font-bold"
              style={{
                borderTop: `1.5px solid ${borderCol}`,
                borderBottom: `1.5px solid ${borderCol}`,
                backgroundColor: palette.softBg,
              }}
            >
              <td
                colSpan={5}
                className="border-r px-2.5 py-2 text-left"
                style={{ borderColor: borderCol }}
              >
                Total
              </td>
              <td className="px-2.5 py-2 text-right text-sm">
                {numFixed(doc.grandTotal)}
              </td>
            </tr>
          </tfoot>
        </table>
      </ResponsiveTableWrap>

      {/* Bottom Amount Words, PAN, Cheque Note & Signatory */}
      <div className="grid gap-4 p-3 sm:grid-cols-12">
        <div className="space-y-1.5 sm:col-span-8">
          <div className="text-[11px] text-slate-600">
            Amount Chargeable (in words)
          </div>
          <div className="text-xs font-bold text-slate-950">
            {doc.amountInWords}
          </div>
          {(meta.issuer_pan || doc.issuerPan) && (
            <div className="text-xs font-semibold">
              Company&apos;s PAN :{" "}
              <EditableText
                editMode={editMode}
                ariaLabel="Company PAN"
                value={meta.issuer_pan || doc.issuerPan || ""}
                onChange={(v) => onMetaChange?.({ issuer_pan: v })}
              />
            </div>
          )}
          <div className="pt-2 text-xs font-semibold">
            Note-{" "}
            <EditableText
              editMode={editMode}
              ariaLabel="Cheque or remittance note"
              placeholder={`Please make cheques in favor of "${doc.issuerName}"`}
              value={doc.chequeNote || meta.cheque_favor_note}
              onChange={(v) => onMetaChange?.({ cheque_favor_note: v })}
              fallback={`Please make cheques in favor of "${doc.issuerName}"`}
            />
          </div>
          {(doc.jurisdictionText || meta.terms_text || business.invoice_terms) && (
            <div className="text-[11px] text-slate-600">
              {doc.jurisdictionText || meta.terms_text || business.invoice_terms}
            </div>
          )}
          {(doc.declarationText || meta.declaration_text) && (
            <div className="text-[11px] text-slate-600">
              {doc.declarationText || meta.declaration_text}
            </div>
          )}
        </div>
        <div className="flex flex-col items-end justify-between sm:col-span-4">
          <SignatureSlot
            safeSignature={safeSignature}
            signatureMode={signatureMode}
            issuerName={doc.issuerName}
            label="Authorized Signatory"
            editMode={editMode}
            onFileChange={onSignatureFileChange}
            onModeChange={onSignatureModeChange}
          />
        </div>
      </div>
    </div>
  );
}
