// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import {
  formatChallanPurpose,
  formatConsigneeType,
  formatPrintDateTime,
  isPositiveDecimalString,
} from "@/features/sales/pdf/template-model";

import {
  EditableText,
  LogoSlot,
  ResponsiveTableWrap,
  SignatureSlot,
  type TemplateLayoutProps,
} from "@/features/sales/components/templates/TemplateSharedParts";

/**
 * 1. Delivery Challan & E-Way Bill Template
 */

function resolveChallanCopyLabel(raw: string): string {
  const upper = raw.trim().toUpperCase();
  if (upper.includes("DUPLICATE")) return "DUPLICATE FOR TRANSPORTER";
  if (upper.includes("TRIPLICATE")) return "TRIPLICATE FOR CONSIGNOR";
  return "ORIGINAL FOR CONSIGNEE";
}

export default function DeliveryChallanTemplate(props: TemplateLayoutProps) {
  const {
    doc,
    business,
    palette,
    safeLogo,
    safeSignature,
    logoMode,
    signatureMode,
    qrImgSrc,
    meta,
    editMode,
    copyBadge,
    docTitle,
    onTitleChange,
    onMetaChange,
    onLogoFileChange,
    onLogoModeChange,
    onSignatureFileChange,
    onSignatureModeChange,
  } = props;

  const accountHolder = meta.bank_account_holder || doc.issuerName;
  const terms = meta.terms_text || business.invoice_terms || "";
  const extraNotes = meta.additional_notes || doc.notes || "";
  const commercial = doc.commercial ?? null;
  const purpose = formatChallanPurpose(commercial?.challan_purpose);
  const consigneeType = formatConsigneeType(commercial?.consignee_type);
  const expectedReturn = commercial?.expected_return_date || doc.dueDate;
  const copyLabel = resolveChallanCopyLabel(copyBadge);
  const consignmentValue = isPositiveDecimalString(
    commercial?.consignment_value,
  )
    ? (commercial!.consignment_value as string)
    : doc.grandTotal;
  const hasReceiverAck = Boolean(
    commercial?.receiver_name?.trim() || commercial?.receiver_ack_at,
  );
  const hasShipAddresses = Boolean(
    commercial?.ship_from_address?.trim() ||
      commercial?.ship_to_address?.trim(),
  );
  const hasDispatchSummary = Boolean(
    purpose ||
      consigneeType ||
      commercial?.reference_doc ||
      commercial?.packages ||
      commercial?.gross_weight ||
      commercial?.net_weight,
  );

  return (
    <div className="space-y-4 rounded-xl bg-white p-4 text-xs text-slate-900 sm:p-6">
      {/* Header */}
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-[240px] flex-1 space-y-2">
          <h2 className="m-0 text-2xl font-bold text-slate-950">
            <EditableText
              editMode={editMode}
              ariaLabel="Delivery Challan title"
              value={docTitle}
              onChange={onTitleChange}
            />
          </h2>
          <div className="text-[11px] font-bold uppercase tracking-wide text-slate-700">
            {copyLabel}
          </div>
          <div className="grid max-w-md grid-cols-2 gap-x-4 gap-y-1 text-xs">
            <span className="text-slate-500">Delivery #</span>
            <span className="font-semibold text-slate-900">
              {doc.docNumber ?? "DRAFT"}
            </span>
            <span className="text-slate-500">Delivery Date</span>
            <span className="font-semibold text-slate-900">
              {formatDate(doc.docDate)}
            </span>
            {expectedReturn && (
              <>
                <span className="text-slate-500">Expected return</span>
                <span className="font-semibold text-slate-900">
                  {formatPrintDateTime(expectedReturn)}
                </span>
              </>
            )}
            {(meta.ecommerce_operator || editMode) && (
              <>
                <span className="text-slate-500">E-commerce Operator</span>
                <EditableText
                  editMode={editMode}
                  ariaLabel="E-commerce Operator"
                  placeholder="Optional operator & GSTIN"
                  value={meta.ecommerce_operator}
                  onChange={(v) => onMetaChange?.({ ecommerce_operator: v })}
                  className="font-semibold"
                  fallback=""
                />
              </>
            )}
            {(meta.eway_bill_no || editMode) && (
              <>
                <span className="text-slate-500">E-Way Bill No.</span>
                <EditableText
                  editMode={editMode}
                  ariaLabel="E-Way Bill Number"
                  placeholder="12-digit EWB"
                  value={meta.eway_bill_no}
                  onChange={(v) => onMetaChange?.({ eway_bill_no: v })}
                  className="font-mono font-semibold"
                  fallback=""
                />
              </>
            )}
            {(meta.vehicle_no || meta.transporter_name || editMode) && (
              <>
                <span className="text-slate-500">Vehicle / Transporter</span>
                <span className="font-medium">
                  {[meta.vehicle_no, meta.transporter_name]
                    .filter(Boolean)
                    .join(" · ") || "—"}
                </span>
              </>
            )}
          </div>
        </div>

        <LogoSlot
          safeLogo={safeLogo}
          logoMode={logoMode}
          issuerName={doc.issuerName}
          editMode={editMode}
          boxStyle="clean"
          onFileChange={onLogoFileChange}
          onModeChange={onLogoModeChange}
        />
      </div>

      {hasDispatchSummary && (
        <div className="grid gap-x-4 gap-y-1 rounded-xl border border-slate-200 p-3 text-[11px] sm:grid-cols-2">
          {purpose && (
            <div>
              <span className="text-slate-500">Purpose </span>
              <span className="font-bold text-slate-900">{purpose}</span>
            </div>
          )}
          {consigneeType && (
            <div>
              <span className="text-slate-500">Consignee type </span>
              <span className="font-semibold">{consigneeType}</span>
            </div>
          )}
          {commercial?.reference_doc && (
            <div>
              <span className="text-slate-500">Reference doc </span>
              <span className="font-semibold">{commercial.reference_doc}</span>
            </div>
          )}
          {Boolean(commercial?.packages) && (
            <div>
              <span className="text-slate-500">Packages </span>
              <span className="font-semibold">{commercial?.packages}</span>
            </div>
          )}
          {commercial?.gross_weight && (
            <div>
              <span className="text-slate-500">Gross weight </span>
              <span className="font-semibold">{commercial.gross_weight}</span>
            </div>
          )}
          {commercial?.net_weight && (
            <div>
              <span className="text-slate-500">Net weight </span>
              <span className="font-semibold">{commercial.net_weight}</span>
            </div>
          )}
        </div>
      )}

      {/* Challan by / Challan to cards */}
      <div className="grid gap-4 sm:grid-cols-2">
        <div
          className="space-y-1 rounded-xl p-4"
          style={{ backgroundColor: palette.softBg }}
        >
          <div
            className="text-xs font-semibold"
            style={{ color: palette.accent }}
          >
            Challan by
          </div>
          <div className="text-sm font-bold text-slate-950">
            <EditableText
              editMode={editMode}
              ariaLabel="Challan by name"
              value={meta.issuer_name || doc.issuerName}
              onChange={(v) => onMetaChange?.({ issuer_name: v })}
            />
          </div>
          <div className="whitespace-pre-line text-slate-600">
            <EditableText
              editMode={editMode}
              ariaLabel="Challan by address"
              multiline
              value={meta.issuer_address || doc.issuerAddress}
              onChange={(v) => onMetaChange?.({ issuer_address: v })}
            />
          </div>
          <div className="pt-1 text-[11px] text-slate-700">
            <span className="mr-2 font-medium text-slate-500">GSTIN</span>
            <span className="font-mono">
              {doc.issuerGstin || "Unregistered"}
            </span>
          </div>
          {doc.issuerPan && (
            <div className="text-[11px] text-slate-700">
              <span className="mr-4 font-medium text-slate-500">PAN</span>
              <span className="font-mono">{doc.issuerPan}</span>
            </div>
          )}
        </div>

        <div
          className="space-y-1 rounded-xl p-4"
          style={{ backgroundColor: palette.softBg }}
        >
          <div
            className="text-xs font-semibold"
            style={{ color: palette.accent }}
          >
            Challan to
          </div>
          <div className="text-sm font-bold text-slate-950">
            <EditableText
              editMode={editMode}
              ariaLabel="Challan to name"
              value={meta.buyer_name || doc.buyerName}
              onChange={(v) => onMetaChange?.({ buyer_name: v })}
            />
          </div>
          <div className="whitespace-pre-line text-slate-600">
            <EditableText
              editMode={editMode}
              ariaLabel="Challan to address"
              multiline
              value={
                meta.buyer_shipping_address ||
                doc.buyerShippingAddress ||
                doc.buyerBillingAddress ||
                ""
              }
              onChange={(v) => onMetaChange?.({ buyer_shipping_address: v })}
            />
          </div>
          <div className="pt-1 text-[11px] text-slate-700">
            <span className="mr-2 font-medium text-slate-500">GSTIN</span>
            <span className="font-mono">
              {doc.buyerGstin || "Unregistered"}
            </span>
          </div>
          {doc.buyerPan && (
            <div className="text-[11px] text-slate-700">
              <span className="mr-4 font-medium text-slate-500">PAN</span>
              <span className="font-mono">{doc.buyerPan}</span>
            </div>
          )}
        </div>
      </div>

      {hasShipAddresses && (
        <div className="grid gap-4 sm:grid-cols-2">
          <div className="rounded-lg border border-slate-200 p-3">
            <div
              className="text-[11px] font-semibold"
              style={{ color: palette.accent }}
            >
              Ship from
            </div>
            <div className="whitespace-pre-line text-[11px] text-slate-700">
              {commercial?.ship_from_address?.trim() ||
                doc.issuerAddress ||
                "—"}
            </div>
          </div>
          <div className="rounded-lg border border-slate-200 p-3">
            <div
              className="text-[11px] font-semibold"
              style={{ color: palette.accent }}
            >
              Ship to
            </div>
            <div className="whitespace-pre-line text-[11px] text-slate-700">
              {commercial?.ship_to_address?.trim() ||
                doc.buyerShippingAddress ||
                doc.buyerBillingAddress ||
                "—"}
            </div>
          </div>
        </div>
      )}

      {/* Accent Table */}
      <ResponsiveTableWrap>
        <table className="w-full min-w-[540px] border-collapse overflow-hidden rounded-lg border border-slate-200 text-left text-xs">
          <thead>
            <tr
              style={{
                backgroundColor: palette.accent,
                color: palette.textOnAccent,
              }}
            >
              <th className="w-[8%] px-3 py-2.5 font-semibold">#</th>
              <th className="w-[44%] px-3 py-2.5 font-semibold">
                Product Name &amp; Details
              </th>
              <th className="w-[16%] px-3 py-2.5 text-center font-semibold">
                Quantity
              </th>
              <th className="w-[16%] px-3 py-2.5 text-right font-semibold">
                Price per Unit
              </th>
              <th className="w-[16%] px-3 py-2.5 text-right font-semibold">
                Total Amount
              </th>
            </tr>
          </thead>
          <tbody>
            {doc.lines.map((line) => (
              <tr
                key={line.id}
                className="border-b border-slate-100 last:border-b-0"
              >
                <td className="px-3 py-2.5 text-slate-500">{line.line_no}</td>
                <td className="px-3 py-2.5">
                  <div className="font-semibold text-slate-900">
                    {line.name}
                    {line.is_optional && (
                      <span className="ml-2 rounded bg-amber-100 px-1.5 py-0.5 text-[9px] font-bold uppercase tracking-wide text-amber-900">
                        Optional
                      </span>
                    )}
                  </div>
                  <div className="text-[10px] text-slate-500">
                    {[
                      `HSN: ${line.hsn_sac || "—"}`,
                      `GST: ${formatBpsRate(line.gst_rate_bps)}`,
                      line.batch_no ? `Batch: ${line.batch_no}` : null,
                      line.serial_no ? `Serial: ${line.serial_no}` : null,
                      line.expiry_date
                        ? `Expiry: ${formatPrintDateTime(line.expiry_date)}`
                        : null,
                      line.condition_note
                        ? `Condition: ${line.condition_note}`
                        : null,
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  </div>
                </td>
                <td className="px-3 py-2.5 text-center">
                  {formatQuantity(line.quantity)} {line.unit_code}
                </td>
                <td className="px-3 py-2.5 text-right">
                  {formatINR(line.unit_price)}
                </td>
                <td className="px-3 py-2.5 text-right font-semibold">
                  {formatINR(line.line_total)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </ResponsiveTableWrap>

      <div className="rounded-xl bg-slate-50 p-3 text-[11px]">
        <div>
          <span className="text-slate-500">Consignment value </span>
          <span className="font-bold text-slate-900">
            {formatINR(consignmentValue)}
          </span>
        </div>
        <div className="text-slate-600">
          An e-way bill may be required when the consignment value exceeds
          ₹50,000. This is informational only.
        </div>
      </div>

      {/* Bank/UPI QR + Terms/Notes vs Totals + Signatory */}
      <div className="grid gap-6 md:grid-cols-12">
        <div className="space-y-4 md:col-span-7">
          {(!meta.hide_bank_details || !meta.hide_upi_details || editMode) && (
            <div
              className="rounded-xl p-4"
              style={{ backgroundColor: palette.softBg }}
            >
              <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
                <span
                  className="text-xs font-semibold"
                  style={{ color: palette.accent }}
                >
                  Bank and UPI details
                </span>
                {editMode && (
                <div className="no-print flex flex-wrap gap-3 text-[11px] text-slate-600">
                  <label className="flex items-center gap-1">
                    <input
                      type="checkbox"
                      checked={meta.hide_bank_details}
                      onChange={(e) =>
                        onMetaChange?.({ hide_bank_details: e.target.checked })
                      }
                    />
                    Hide Bank Details
                  </label>
                  <label className="flex items-center gap-1">
                    <input
                      type="checkbox"
                      checked={meta.hide_upi_details}
                      onChange={(e) =>
                        onMetaChange?.({ hide_upi_details: e.target.checked })
                      }
                    />
                    Hide UPI Details
                  </label>
                </div>
                )}
              </div>

              <div className="grid gap-4 sm:grid-cols-2">
                {!meta.hide_bank_details && (
                  <div className="grid grid-cols-2 gap-x-2 gap-y-1 text-[11px]">
                    <span className="text-slate-500">Bank Name</span>
                    <span className="font-semibold">
                      {business.bank_name || "—"}
                    </span>
                    <span className="text-slate-500">Account Holder</span>
                    <span className="font-semibold">{accountHolder}</span>
                    <span className="text-slate-500">Account Number</span>
                    <span className="font-mono font-semibold">
                      {business.bank_account_no || "—"}
                    </span>
                    <span className="text-slate-500">IFSC</span>
                    <span className="font-mono font-semibold">
                      {business.bank_ifsc || "—"}
                    </span>
                    <span className="text-slate-500">Account Type</span>
                    <span className="font-semibold">
                      {meta.bank_account_type || "Current"}
                    </span>
                    <span className="text-slate-500">UPI</span>
                    <span className="font-mono font-semibold">
                      {business.bank_upi_id || "—"}
                    </span>
                  </div>
                )}

                {!meta.hide_upi_details && qrImgSrc && (
                  <div className="flex flex-col items-center text-center">
                    <div className="mb-1 text-[11px] font-medium text-slate-700">
                      Scan to pay via UPI
                    </div>
                    <img
                      src={qrImgSrc}
                      alt="UPI Payment QR code"
                      className="h-24 w-24 rounded border border-slate-200 bg-white p-1"
                    />
                    <div className="mt-1 text-[10px] font-medium">
                      {business.bank_upi_id}
                    </div>
                    <div className="text-[9px] text-slate-500">
                      Maximum of 1 lakh can be transferred via upi in a single
                      day
                    </div>
                  </div>
                )}
              </div>
            </div>
          )}

          {(terms || editMode) && (
            <div
              className="rounded-xl p-4"
              style={{ backgroundColor: palette.softBg }}
            >
              <div
                className="mb-1 text-xs font-semibold"
                style={{ color: palette.accent }}
              >
                Terms and Conditions
              </div>
              <EditableText
                editMode={editMode}
                ariaLabel="Terms and Conditions"
                multiline
                rows={2}
                value={terms}
                onChange={(v) => onMetaChange?.({ terms_text: v })}
                className="whitespace-pre-line text-[11px] text-slate-700"
                fallback="—"
              />
            </div>
          )}

          {(extraNotes || editMode) && (
            <div
              className="rounded-xl p-4"
              style={{ backgroundColor: palette.softBg }}
            >
              <div
                className="mb-1 text-xs font-semibold"
                style={{ color: palette.accent }}
              >
                Additional Notes
              </div>
              <EditableText
                editMode={editMode}
                ariaLabel="Additional Notes"
                multiline
                rows={2}
                value={extraNotes}
                onChange={(v) => onMetaChange?.({ additional_notes: v })}
                className="whitespace-pre-line text-[11px] text-slate-700"
                fallback="—"
              />
            </div>
          )}
        </div>

        <div className="flex flex-col justify-between space-y-4 md:col-span-5">
          <div className="space-y-2 text-xs">
            <div className="flex justify-between">
              <span className="text-slate-600">Sub Total</span>
              <span className="font-medium">{formatINR(doc.totalGross)}</span>
            </div>
            {doc.totalDiscount !== "0.00" && (
              <div className="flex justify-between text-emerald-700">
                <span>Discount</span>
                <span>-{formatINR(doc.totalDiscount)}</span>
              </div>
            )}
            <div className="flex justify-between">
              <span className="text-slate-600">Taxable Amount</span>
              <span className="font-medium">{formatINR(doc.totalTaxable)}</span>
            </div>
            {doc.isInterState ? (
              <div className="flex justify-between">
                <span className="text-slate-600">IGST</span>
                <span>{formatINR(doc.totalIgst)}</span>
              </div>
            ) : (
              <>
                <div className="flex justify-between">
                  <span className="text-slate-600">CGST</span>
                  <span>{formatINR(doc.totalCgst)}</span>
                </div>
                <div className="flex justify-between">
                  <span className="text-slate-600">SGST</span>
                  <span>{formatINR(doc.totalSgst)}</span>
                </div>
              </>
            )}
            <div className="flex justify-between border-t border-slate-800 pt-2 text-base font-bold">
              <span>Total(INR)</span>
              <span>{formatINR(doc.grandTotal)}</span>
            </div>
            <div className="border-t border-slate-200 pt-2">
              <div className="text-[10px] text-slate-500">
                Invoice total in words
              </div>
              <div className="mt-0.5 text-xs font-semibold">
                {doc.amountInWords}
              </div>
            </div>
          </div>

          <SignatureSlot
            safeSignature={safeSignature}
            signatureMode={signatureMode}
            issuerName={doc.issuerName}
            borderedBox
            editMode={editMode}
            onFileChange={onSignatureFileChange}
            onModeChange={onSignatureModeChange}
          />
        </div>
      </div>

      {hasReceiverAck && (
        <div className="rounded-xl border border-slate-300 p-4">
          <div
            className="text-xs font-semibold"
            style={{ color: palette.accent }}
          >
            Receiver acknowledgement
          </div>
          <div className="mt-2 grid gap-x-4 gap-y-2 text-[11px] sm:grid-cols-2">
            <div>
              <span className="text-slate-500">Received in good condition by </span>
              <span className="font-semibold">
                {commercial?.receiver_name || "—"}
              </span>
            </div>
            <div>
              <span className="text-slate-500">Date / time </span>
              <span className="font-semibold">
                {commercial?.receiver_ack_at
                  ? formatPrintDateTime(commercial.receiver_ack_at)
                  : "—"}
              </span>
            </div>
            <div className="sm:col-span-2">
              <span className="text-slate-500">Remarks </span>
              <span className="text-slate-700">
                ____________________________________________
              </span>
            </div>
            <div className="sm:col-span-2 pt-4">
              <span className="text-slate-700">
                Received in good condition ______________________
              </span>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
