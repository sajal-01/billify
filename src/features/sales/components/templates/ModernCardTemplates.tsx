// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import { formatStateWithCode } from "@/features/sales/pdf/invoice-doc-def";
import { computeEarlyPayExact } from "@/features/sales/pdf/template-model";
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
export function DeliveryChallanTemplate(props: TemplateLayoutProps) {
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
          <div className="grid max-w-md grid-cols-2 gap-x-4 gap-y-1 text-xs">
            <span className="text-slate-500">Delivery #</span>
            <span className="font-semibold text-slate-900">
              {doc.docNumber ?? "DRAFT"}
            </span>
            <span className="text-slate-500">Delivery Date</span>
            <span className="font-semibold text-slate-900">
              {formatDate(doc.docDate)}
            </span>
            {(doc.dueDate || editMode) && (
              <>
                <span className="text-slate-500">Payment due Date</span>
                <span className="font-semibold text-slate-900">
                  {doc.dueDate ? formatDate(doc.dueDate) : "—"}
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

      {/* Challan by / Challan to cards */}
      <div className="grid gap-4 sm:grid-cols-2">
        <div
          className="space-y-1 rounded-xl p-4"
          style={{ backgroundColor: palette.softBg }}
        >
          <div className="text-xs font-semibold" style={{ color: palette.accent }}>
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
            <span className="font-mono">{doc.issuerGstin || "Unregistered"}</span>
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
          <div className="text-xs font-semibold" style={{ color: palette.accent }}>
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
            <span className="font-mono">{doc.buyerGstin || "Unregistered"}</span>
          </div>
          {doc.buyerPan && (
            <div className="text-[11px] text-slate-700">
              <span className="mr-4 font-medium text-slate-500">PAN</span>
              <span className="font-mono">{doc.buyerPan}</span>
            </div>
          )}
        </div>
      </div>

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
                  </div>
                  <div className="text-[10px] text-slate-500">
                    HSN: {line.hsn_sac || "—"} · GST:{" "}
                    {formatBpsRate(line.gst_rate_bps)}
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
                      Maximum of 1 lakh can be transferred via upi in a single day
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
    </div>
  );
}

/**
 * 2. Invoice Template for Construction Work & 4. Purchase Order Template
 * Shared structural engine parameterized by role & labels.
 */
export function WorkAndOrderTemplate(
  props: TemplateLayoutProps & { variant: "construction_work" | "purchase_order" },
) {
  const {
    variant,
    doc,
    business,
    palette,
    safeLogo,
    safeSignature,
    logoMode,
    signatureMode,
    meta,
    editMode,
    docTitle,
    onTitleChange,
    onMetaChange,
    onLogoFileChange,
    onLogoModeChange,
    onSignatureFileChange,
    onSignatureModeChange,
  } = props;

  const isPo = variant === "purchase_order";
  const fromLabel = isPo ? "Order by" : "Billed by";
  const toLabel = isPo ? "Order to" : "Billed to";
  const numLabel = isPo ? "Purchase Order No#" : "Invoice #";
  const dateLabel = isPo ? "Purchase Order Date" : "Invoice Date";
  const accountHolder = meta.bank_account_holder || doc.issuerName;
  const terms = meta.terms_text || business.invoice_terms || "";
  const extraNotes = meta.additional_notes || doc.notes || "";

  return (
    <div className="space-y-5 bg-white p-4 text-xs text-slate-900 sm:p-6">
      {/* Header + Right Dashed Logo Box */}
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-[230px] flex-1 space-y-1.5">
          <h2 className="m-0 text-xl font-bold sm:text-2xl" style={{ color: palette.accent }}>
            <EditableText
              editMode={editMode}
              ariaLabel="Template title"
              value={docTitle}
              onChange={onTitleChange}
            />
          </h2>
          <div className="text-xs text-slate-600">
            <EditableText
              editMode={editMode}
              ariaLabel="Business address"
              value={meta.issuer_address || doc.issuerAddress}
              onChange={(v) => onMetaChange?.({ issuer_address: v })}
              fallback=""
            />
          </div>
          <div className="grid max-w-sm grid-cols-2 gap-y-1 pt-1 text-xs">
            <span className="text-slate-500">{numLabel}</span>
            <span className="font-bold text-slate-900">
              {doc.docNumber ?? "DRAFT"}
            </span>
            <span className="text-slate-500">{dateLabel}</span>
            <span className="font-bold text-slate-900">
              {formatDate(doc.docDate)}
            </span>
            {doc.dueDate && (
              <>
                <span className="text-slate-500">Due Date</span>
                <span className="font-bold text-slate-900">
                  {formatDate(doc.dueDate)}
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
          boxStyle="dashed"
          onFileChange={onLogoFileChange}
          onModeChange={onLogoModeChange}
        />
      </div>

      {/* Party Cards */}
      <div className="grid gap-4 sm:grid-cols-2">
        <div
          className="space-y-1 rounded-xl p-4"
          style={{ backgroundColor: palette.softBg }}
        >
          <div className="font-semibold" style={{ color: palette.accent }}>
            {fromLabel}
          </div>
          <div className="text-sm font-bold text-slate-950">
            <EditableText
              editMode={editMode}
              ariaLabel={`${fromLabel} name`}
              value={meta.issuer_name || doc.issuerName}
              onChange={(v) => onMetaChange?.({ issuer_name: v })}
            />
          </div>
          <div className="whitespace-pre-line text-slate-600">
            <EditableText
              editMode={editMode}
              ariaLabel={`${fromLabel} address`}
              multiline
              value={meta.issuer_address || doc.issuerAddress}
              onChange={(v) => onMetaChange?.({ issuer_address: v })}
            />
          </div>
          <div className="grid grid-cols-3 gap-y-0.5 pt-1 text-[11px]">
            <span className="text-slate-500">Email</span>
            <span className="col-span-2">
              {meta.issuer_email || doc.issuerEmail || "—"}
            </span>
            <span className="text-slate-500">Phone</span>
            <span className="col-span-2">
              {meta.issuer_phone || doc.issuerPhone || "—"}
            </span>
            <span className="text-slate-500">GSTIN</span>
            <span className="col-span-2 font-mono">
              {doc.issuerGstin || "Unregistered"}
            </span>
            {doc.issuerPan && (
              <>
                <span className="text-slate-500">PAN</span>
                <span className="col-span-2 font-mono">{doc.issuerPan}</span>
              </>
            )}
          </div>
        </div>

        <div
          className="space-y-1 rounded-xl p-4"
          style={{ backgroundColor: palette.softBg }}
        >
          <div className="font-semibold" style={{ color: palette.accent }}>
            {toLabel}
          </div>
          <div className="text-sm font-bold text-slate-950">
            <EditableText
              editMode={editMode}
              ariaLabel={`${toLabel} name`}
              value={meta.buyer_name || doc.buyerName}
              onChange={(v) => onMetaChange?.({ buyer_name: v })}
            />
          </div>
          <div className="whitespace-pre-line text-slate-600">
            <EditableText
              editMode={editMode}
              ariaLabel={`${toLabel} address`}
              multiline
              value={meta.buyer_billing_address || doc.buyerBillingAddress || ""}
              onChange={(v) => onMetaChange?.({ buyer_billing_address: v })}
            />
          </div>
          <div className="grid grid-cols-3 gap-y-0.5 pt-1 text-[11px]">
            <span className="text-slate-500">Email</span>
            <span className="col-span-2">
              <EditableText
                editMode={editMode}
                ariaLabel={`${toLabel} email`}
                value={meta.buyer_email}
                onChange={(v) => onMetaChange?.({ buyer_email: v })}
              />
            </span>
            <span className="text-slate-500">Phone</span>
            <span className="col-span-2">
              <EditableText
                editMode={editMode}
                ariaLabel={`${toLabel} phone`}
                value={meta.buyer_phone}
                onChange={(v) => onMetaChange?.({ buyer_phone: v })}
              />
            </span>
            <span className="text-slate-500">GSTIN</span>
            <span className="col-span-2 font-mono">
              {doc.buyerGstin || "Unregistered"}
            </span>
            {doc.buyerPan && (
              <>
                <span className="text-slate-500">PAN</span>
                <span className="col-span-2 font-mono">{doc.buyerPan}</span>
              </>
            )}
          </div>
        </div>
      </div>

      {/* Rounded Accent Items Table */}
      <ResponsiveTableWrap>
        <table className="w-full min-w-[540px] border-collapse text-left text-xs">
          <thead>
            <tr
              style={{
                backgroundColor: palette.accent,
                color: palette.textOnAccent,
              }}
            >
              <th className="w-[7%] rounded-l-md px-3 py-2.5 font-semibold">
                #
              </th>
              <th className="w-[41%] px-3 py-2.5 font-semibold">
                Item Name &amp; Description
              </th>
              <th className="w-[12%] px-2.5 py-2.5 text-center font-semibold">
                GST %
              </th>
              <th className="w-[14%] px-2.5 py-2.5 text-right font-semibold">
                Rate
              </th>
              <th className="w-[10%] px-2.5 py-2.5 text-center font-semibold">
                Qty
              </th>
              <th className="w-[16%] rounded-r-md px-3 py-2.5 text-right font-semibold">
                AMOUNT
              </th>
            </tr>
          </thead>
          <tbody>
            {doc.lines.map((line) => (
              <tr key={line.id} className="border-b border-slate-100">
                <td className="px-3 py-2.5 text-slate-600">
                  {String(line.line_no).padStart(2, "0")}
                </td>
                <td className="px-3 py-2.5">
                  <div className="font-semibold text-slate-900">
                    {line.name}
                  </div>
                  {(meta.line_notes[line.id] || line.hsn_sac || editMode) && (
                    <div className="text-[10px] text-slate-500">
                      {line.hsn_sac ? `HSN/SAC ${line.hsn_sac} ` : ""}
                      <EditableText
                        editMode={editMode}
                        ariaLabel={`Description for ${line.name}`}
                        placeholder="Work scope / description…"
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
                <td className="px-2.5 py-2.5 text-center">
                  {formatBpsRate(line.gst_rate_bps)}
                </td>
                <td className="px-2.5 py-2.5 text-right">
                  {formatINR(line.unit_price)}
                </td>
                <td className="px-2.5 py-2.5 text-center">
                  {formatQuantity(line.quantity)} {line.unit_code}
                </td>
                <td className="px-3 py-2.5 text-right font-semibold">
                  {formatINR(line.line_total)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </ResponsiveTableWrap>

      {/* Bank Details Card vs Totals & Signature */}
      <div className="grid gap-6 md:grid-cols-12">
        <div className="md:col-span-6">
          {!meta.hide_bank_details && (
            <div
              className="rounded-xl p-4"
              style={{ backgroundColor: palette.softBg }}
            >
              <div
                className="mb-2 text-xs font-bold"
                style={{ color: palette.accent }}
              >
                Bank Account Details
              </div>
              <div className="grid grid-cols-2 gap-y-1 text-[11px]">
                <span className="text-slate-500">Account Name</span>
                <span className="font-semibold">{accountHolder}</span>
                <span className="text-slate-500">Bank Name</span>
                <span className="font-semibold">
                  {business.bank_name || "—"}
                </span>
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
              </div>
            </div>
          )}
        </div>

        <div className="space-y-4 md:col-span-6">
          <div className="space-y-1.5 text-xs">
            <div className="flex justify-between text-slate-600">
              <span>Sub Total</span>
              <span>{formatINR(doc.totalGross)}</span>
            </div>
            {doc.totalDiscount !== "0.00" && (
              <div className="flex justify-between text-emerald-700">
                <span>Discount</span>
                <span>-{formatINR(doc.totalDiscount)}</span>
              </div>
            )}
            <div className="flex justify-between text-slate-600">
              <span>Taxable Amount</span>
              <span>{formatINR(doc.totalTaxable)}</span>
            </div>
            <div className="flex justify-between text-slate-600">
              <span>Total Tax (GST)</span>
              <span>{formatINR(doc.totalTax)}</span>
            </div>
            <div className="flex justify-between border-t-2 border-slate-900 pt-2 text-base font-bold text-slate-950">
              <span>Total (INR)</span>
              <span>{formatINR(doc.grandTotal)}</span>
            </div>
          </div>

          <SignatureSlot
            safeSignature={safeSignature}
            signatureMode={signatureMode}
            issuerName={doc.issuerName}
            editMode={editMode}
            onFileChange={onSignatureFileChange}
            onModeChange={onSignatureModeChange}
          />
        </div>
      </div>

      {/* Terms and Additional Notes */}
      {(terms || editMode) && (
        <div className="space-y-1 pt-2">
          <div className="text-xs font-bold" style={{ color: palette.accent }}>
            Terms and Conditions
          </div>
          <EditableText
            editMode={editMode}
            ariaLabel="Terms and Conditions"
            multiline
            rows={2}
            value={terms}
            onChange={(v) => onMetaChange?.({ terms_text: v })}
            className="whitespace-pre-line text-slate-700"
            fallback="—"
          />
        </div>
      )}
      {(extraNotes || editMode) && (
        <div className="space-y-1">
          <div className="text-xs font-bold" style={{ color: palette.accent }}>
            Additional Notes
          </div>
          <EditableText
            editMode={editMode}
            ariaLabel="Additional Notes"
            multiline
            rows={2}
            value={extraNotes}
            onChange={(v) => onMetaChange?.({ additional_notes: v })}
            className="whitespace-pre-line text-slate-700"
            fallback="—"
          />
        </div>
      )}
    </div>
  );
}

/**
 * 3. Proforma Invoice Template (EarlyPay + Place/Country of Supply)
 */
export function ProformaInvoiceTemplate(props: TemplateLayoutProps) {
  const {
    doc,
    business,
    stateNames,
    palette,
    safeLogo,
    safeSignature,
    logoMode,
    signatureMode,
    qrImgSrc,
    meta,
    editMode,
    docTitle,
    onTitleChange,
    onMetaChange,
    onLogoFileChange,
    onLogoModeChange,
    onSignatureFileChange,
    onSignatureModeChange,
  } = props;

  const posText = formatStateWithCode(doc.placeOfSupplyStateCode, stateNames);
  const country = meta.country_of_supply || "India";
  const accountHolder = meta.bank_account_holder || doc.issuerName;
  const terms = meta.terms_text || business.invoice_terms || "";
  const extraNotes = meta.additional_notes || doc.notes || "";
  const enquiryEmail = meta.enquiry_email || doc.issuerEmail;
  const enquiryPhone = meta.enquiry_phone || doc.issuerPhone;
  const earlyPay = computeEarlyPayExact(
    doc.grandTotal,
    meta.early_pay_discount_pct,
  );

  return (
    <div className="space-y-4 bg-white p-4 text-xs text-slate-900 sm:p-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="space-y-1.5">
          <h2 className="m-0 text-2xl font-bold" style={{ color: palette.accent }}>
            <EditableText
              editMode={editMode}
              ariaLabel="Proforma title"
              value={docTitle}
              onChange={onTitleChange}
            />
          </h2>
          <div className="grid max-w-xs grid-cols-2 gap-y-0.5 text-xs">
            <span className="text-slate-500">Invoice#</span>
            <span className="font-bold">{doc.docNumber ?? "DRAFT"}</span>
            <span className="text-slate-500">Invoice Date</span>
            <span className="font-bold">{formatDate(doc.docDate)}</span>
            {doc.dueDate && (
              <>
                <span className="text-slate-500">Due Date</span>
                <span className="font-bold">{formatDate(doc.dueDate)}</span>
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

      {/* Billed by / Billed to cards */}
      <div className="grid gap-4 sm:grid-cols-2">
        <div className="space-y-0.5 rounded-lg bg-slate-50 p-3.5">
          <div className="font-bold" style={{ color: palette.accent }}>
            Billed by
          </div>
          <div className="font-bold text-slate-950">{doc.issuerName}</div>
          {doc.issuerAddress && (
            <div className="text-slate-600">{doc.issuerAddress}</div>
          )}
          <div className="pt-1 text-[11px]">
            <span className="font-semibold">GSTIN</span>{" "}
            <span className="font-mono">{doc.issuerGstin || "Unregistered"}</span>
          </div>
          {doc.issuerPan && (
            <div className="text-[11px]">
              <span className="font-semibold">PAN</span>{" "}
              <span className="font-mono">{doc.issuerPan}</span>
            </div>
          )}
        </div>
        <div className="space-y-0.5 rounded-lg bg-slate-50 p-3.5">
          <div className="font-bold" style={{ color: palette.accent }}>
            Billed to
          </div>
          <div className="font-bold text-slate-950">{doc.buyerName}</div>
          {doc.buyerBillingAddress && (
            <div className="text-slate-600">{doc.buyerBillingAddress}</div>
          )}
          <div className="pt-1 text-[11px]">
            <span className="font-semibold">GSTIN</span>{" "}
            <span className="font-mono">{doc.buyerGstin || "Unregistered"}</span>
          </div>
          {doc.buyerPan && (
            <div className="text-[11px]">
              <span className="font-semibold">PAN</span>{" "}
              <span className="font-mono">{doc.buyerPan}</span>
            </div>
          )}
        </div>
      </div>

      {/* Supply strip */}
      <div className="flex flex-wrap items-center justify-around gap-3 text-[11px]">
        <div>
          <span className="text-slate-500">Place of Supply </span>
          <span className="font-bold">{posText}</span>
        </div>
        <div>
          <span className="text-slate-500">Country of Supply </span>
          <EditableText
            editMode={editMode}
            ariaLabel="Country of Supply"
            value={country}
            onChange={(v) => onMetaChange?.({ country_of_supply: v })}
            className="font-bold"
          />
        </div>
      </div>

      {/* 8-Column Table */}
      <ResponsiveTableWrap>
        <table className="w-full min-w-[600px] border-collapse text-left text-[11px]">
          <thead>
            <tr
              style={{
                backgroundColor: palette.accent,
                color: palette.textOnAccent,
              }}
            >
              <th className="rounded-l-md px-2.5 py-2 font-semibold">
                Item #/Item description
              </th>
              <th className="px-2 py-2 text-center font-semibold">HSN</th>
              <th className="px-2 py-2 text-center font-semibold">Qty.</th>
              <th className="px-2 py-2 text-center font-semibold">GST</th>
              <th className="px-2 py-2 text-right font-semibold">
                Taxable Amount
              </th>
              {doc.isInterState ? (
                <th className="px-2 py-2 text-right font-semibold">IGST</th>
              ) : (
                <>
                  <th className="px-2 py-2 text-right font-semibold">SGST</th>
                  <th className="px-2 py-2 text-right font-semibold">CGST</th>
                </>
              )}
              <th className="rounded-r-md px-2.5 py-2 text-right font-semibold">
                Amount
              </th>
            </tr>
          </thead>
          <tbody>
            {doc.lines.map((line, i) => (
              <tr
                key={line.id}
                style={{
                  backgroundColor: i % 2 === 1 ? palette.softBg : "#FFFFFF",
                }}
              >
                <td className="px-2.5 py-2 font-medium">
                  {line.line_no}. {line.name}
                </td>
                <td className="px-2 py-2 text-center font-mono">
                  {line.hsn_sac || "—"}
                </td>
                <td className="px-2 py-2 text-center">
                  {formatQuantity(line.quantity)}
                </td>
                <td className="px-2 py-2 text-center">
                  {formatBpsRate(line.gst_rate_bps)}
                </td>
                <td className="px-2 py-2 text-right">
                  {formatINR(line.taxable_value)}
                </td>
                {doc.isInterState ? (
                  <td className="px-2 py-2 text-right">
                    {formatINR(line.igst)}
                  </td>
                ) : (
                  <>
                    <td className="px-2 py-2 text-right">
                      {formatINR(line.sgst)}
                    </td>
                    <td className="px-2 py-2 text-right">
                      {formatINR(line.cgst)}
                    </td>
                  </>
                )}
                <td className="px-2.5 py-2 text-right font-semibold">
                  {formatINR(line.line_total)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </ResponsiveTableWrap>

      {/* Bottom Split */}
      <div className="grid gap-6 md:grid-cols-12">
        <div className="space-y-4 md:col-span-7">
          {!meta.hide_bank_details && (
            <div>
              <div
                className="mb-2 text-xs font-bold"
                style={{ color: palette.accent }}
              >
                Bank &amp; Payment Details
              </div>
              <div className="flex flex-wrap items-start gap-4">
                <div className="grid min-w-[200px] flex-1 grid-cols-2 gap-y-1 text-[11px]">
                  <span className="text-slate-500">Account Holder Name</span>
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
                  <span className="text-slate-500">Bank</span>
                  <span className="font-semibold">
                    {business.bank_name || "—"}
                  </span>
                  <span className="text-slate-500">UPI</span>
                  <span className="font-mono font-semibold">
                    {business.bank_upi_id || "—"}
                  </span>
                </div>
                {!meta.hide_upi_details && qrImgSrc && (
                  <div className="text-center">
                    <div className="mb-1 text-[10px] text-slate-600">
                      UPI - Scan to Pay
                    </div>
                    <img
                      src={qrImgSrc}
                      alt="UPI Payment QR code"
                      className="h-24 w-24 border border-slate-200 p-0.5"
                    />
                  </div>
                )}
              </div>
            </div>
          )}

          {(terms || editMode) && (
            <div>
              <div
                className="mb-1 text-xs font-bold"
                style={{ color: palette.accent }}
              >
                Terms and Conditions
              </div>
              <EditableText
                editMode={editMode}
                ariaLabel="Terms"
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
            <div>
              <div
                className="mb-1 text-xs font-bold"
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

          {(enquiryEmail || enquiryPhone) && (
            <div className="pt-2 text-[11px] text-slate-700">
              For any enquiries,{" "}
              {enquiryEmail && (
                <>
                  email us on <strong>{enquiryEmail}</strong>
                </>
              )}
              {enquiryEmail && enquiryPhone && " or "}
              {enquiryPhone && (
                <>
                  call us on <strong>{enquiryPhone}</strong>
                </>
              )}
            </div>
          )}
        </div>

        <div className="space-y-3 md:col-span-5">
          <div className="space-y-1.5 text-xs">
            <div className="flex justify-between">
              <span>Sub Total</span>
              <span className="font-semibold">{formatINR(doc.totalGross)}</span>
            </div>
            {doc.totalDiscount !== "0.00" && (
              <div className="flex justify-between text-emerald-600">
                <span>Discount</span>
                <span>-{formatINR(doc.totalDiscount)}</span>
              </div>
            )}
            <div className="flex justify-between">
              <span>Taxable Amount</span>
              <span className="font-semibold">
                {formatINR(doc.totalTaxable)}
              </span>
            </div>
            {doc.isInterState ? (
              <div className="flex justify-between">
                <span>IGST</span>
                <span>{formatINR(doc.totalIgst)}</span>
              </div>
            ) : (
              <>
                <div className="flex justify-between">
                  <span>CGST</span>
                  <span>{formatINR(doc.totalCgst)}</span>
                </div>
                <div className="flex justify-between">
                  <span>SGST</span>
                  <span>{formatINR(doc.totalSgst)}</span>
                </div>
              </>
            )}
            <div className="flex justify-between border-t border-slate-200 pt-2 text-lg font-bold">
              <span>Total</span>
              <span>{formatINR(doc.grandTotal)}</span>
            </div>
            <div className="pt-1">
              <div className="text-[10px] text-slate-500">
                Invoice Total (in words)
              </div>
              <div className="text-xs font-semibold">{doc.amountInWords}</div>
            </div>

            {(earlyPay || editMode) && (
              <div className="mt-2 space-y-1 border-t border-slate-200 pt-2">
                {editMode && (
                  <div className="no-print grid grid-cols-2 gap-2 pb-1">
                    <EditableText
                      editMode
                      ariaLabel="EarlyPay discount %"
                      placeholder="EarlyPay %"
                      value={meta.early_pay_discount_pct}
                      onChange={(v) =>
                        onMetaChange?.({ early_pay_discount_pct: v })
                      }
                    />
                    <EditableText
                      editMode
                      ariaLabel="EarlyPay cutoff note"
                      placeholder="if paid before…"
                      value={meta.early_pay_cutoff}
                      onChange={(v) =>
                        onMetaChange?.({ early_pay_cutoff: v })
                      }
                    />
                  </div>
                )}
                {earlyPay && (
                  <>
                    <div className="flex items-start justify-between">
                      <div>
                        <div style={{ color: palette.accent }}>
                          EarlyPay Discount ({meta.early_pay_discount_pct}%)
                        </div>
                        {meta.early_pay_cutoff && (
                          <div className="text-[9px] text-slate-500">
                            {meta.early_pay_cutoff}
                          </div>
                        )}
                      </div>
                      <span
                        className="font-semibold"
                        style={{ color: palette.accent }}
                      >
                        -{formatINR(earlyPay.discountAmount)}
                      </span>
                    </div>
                    <div className="flex justify-between font-bold">
                      <span>EarlyPay Amount</span>
                      <span>{formatINR(earlyPay.payableAmount)}</span>
                    </div>
                  </>
                )}
              </div>
            )}
          </div>

          {(safeSignature || editMode) && (
            <SignatureSlot
              safeSignature={safeSignature}
              signatureMode={signatureMode}
              issuerName={doc.issuerName}
              showCompanyPrefix={false}
              editMode={editMode}
              onFileChange={onSignatureFileChange}
              onModeChange={onSignatureModeChange}
            />
          )}
        </div>
      </div>
    </div>
  );
}

/**
 * 5. Quotation Template
 */
export function QuotationTemplate(props: TemplateLayoutProps) {
  const {
    doc,
    business,
    stateNames,
    palette,
    safeLogo,
    safeSignature,
    logoMode,
    signatureMode,
    meta,
    editMode,
    docTitle,
    onTitleChange,
    onMetaChange,
    onLogoFileChange,
    onLogoModeChange,
    onSignatureFileChange,
    onSignatureModeChange,
  } = props;

  const posText = formatStateWithCode(doc.placeOfSupplyStateCode, stateNames);
  const country = meta.country_of_supply || "India";
  const terms = meta.terms_text || business.invoice_terms || "";
  const extraNotes = meta.additional_notes || doc.notes || "";
  const enquiryEmail = meta.enquiry_email || doc.issuerEmail;
  const enquiryPhone = meta.enquiry_phone || doc.issuerPhone;

  return (
    <div className="space-y-4 bg-white p-4 text-xs text-slate-900 sm:p-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="space-y-1.5">
          <h2 className="m-0 text-2xl font-bold" style={{ color: palette.accent }}>
            <EditableText
              editMode={editMode}
              ariaLabel="Quotation title"
              value={docTitle}
              onChange={onTitleChange}
            />
          </h2>
          <div className="grid max-w-xs grid-cols-2 gap-y-0.5 text-xs">
            <span className="text-slate-500">Quotation#</span>
            <span className="font-bold">{doc.docNumber ?? "DRAFT"}</span>
            <span className="text-slate-500">Quotation Date</span>
            <span className="font-bold">{formatDate(doc.docDate)}</span>
            {doc.dueDate && (
              <>
                <span className="text-slate-500">Valid Until</span>
                <span className="font-bold">{formatDate(doc.dueDate)}</span>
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

      {/* Quotation by / Quotation to */}
      <div className="grid gap-4 sm:grid-cols-2">
        <div
          className="space-y-1 rounded-lg p-3.5"
          style={{ backgroundColor: palette.softBg }}
        >
          <div className="font-bold" style={{ color: palette.accent }}>
            Quotation by
          </div>
          <div className="font-bold text-slate-950">{doc.issuerName}</div>
          {doc.issuerAddress && (
            <div className="text-slate-600">{doc.issuerAddress}</div>
          )}
          {doc.issuerPan && (
            <div className="pt-1 text-[11px]">
              <span className="font-semibold">PAN</span>{" "}
              <span className="font-mono">{doc.issuerPan}</span>
            </div>
          )}
          {doc.issuerGstin && (
            <div className="text-[11px]">
              <span className="font-semibold">GSTIN</span>{" "}
              <span className="font-mono">{doc.issuerGstin}</span>
            </div>
          )}
        </div>
        <div
          className="space-y-1 rounded-lg p-3.5"
          style={{ backgroundColor: palette.softBg }}
        >
          <div className="font-bold" style={{ color: palette.accent }}>
            Quotation to
          </div>
          <div className="font-bold text-slate-950">{doc.buyerName}</div>
          {doc.buyerBillingAddress && (
            <div className="text-slate-600">{doc.buyerBillingAddress}</div>
          )}
          {doc.buyerPan && (
            <div className="pt-1 text-[11px]">
              <span className="font-semibold">PAN</span>{" "}
              <span className="font-mono">{doc.buyerPan}</span>
            </div>
          )}
          {doc.buyerGstin && (
            <div className="text-[11px]">
              <span className="font-semibold">GSTIN</span>{" "}
              <span className="font-mono">{doc.buyerGstin}</span>
            </div>
          )}
        </div>
      </div>

      {/* Supply info */}
      <div className="flex flex-wrap items-center justify-around gap-3 text-[11px]">
        <div>
          <span className="text-slate-500">Place of Supply </span>
          <span className="font-bold">{posText}</span>
        </div>
        <div>
          <span className="text-slate-500">Country of Supply </span>
          <EditableText
            editMode={editMode}
            ariaLabel="Country of Supply"
            value={country}
            onChange={(v) => onMetaChange?.({ country_of_supply: v })}
            className="font-bold"
          />
        </div>
      </div>

      {/* Clean 4-column table */}
      <ResponsiveTableWrap>
        <table className="w-full min-w-[480px] border-collapse text-left text-xs">
          <thead>
            <tr
              style={{
                backgroundColor: palette.accent,
                color: palette.textOnAccent,
              }}
            >
              <th className="w-[54%] rounded-l-md px-3 py-2.5 font-semibold">
                Item #/Item description
              </th>
              <th className="w-[12%] px-3 py-2.5 text-center font-semibold">
                Qty.
              </th>
              <th className="w-[17%] px-3 py-2.5 text-right font-semibold">
                Rate
              </th>
              <th className="w-[17%] rounded-r-md px-3 py-2.5 text-right font-semibold">
                Amount
              </th>
            </tr>
          </thead>
          <tbody>
            {doc.lines.map((line, i) => (
              <tr
                key={line.id}
                style={{
                  backgroundColor: i % 2 === 1 ? palette.softBg : "#FFFFFF",
                }}
              >
                <td className="px-3 py-2.5">
                  <div className="font-medium text-slate-900">
                    {line.line_no}. {line.name}
                  </div>
                  <div className="text-[10px] text-slate-500">
                    HSN/SAC: {line.hsn_sac || "—"} · Tax:{" "}
                    {formatBpsRate(line.gst_rate_bps)}
                  </div>
                </td>
                <td className="px-3 py-2.5 text-center">
                  {formatQuantity(line.quantity)}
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

      {/* Bottom split */}
      <div className="grid gap-6 md:grid-cols-12">
        <div className="space-y-4 md:col-span-7">
          {(terms || editMode) && (
            <div>
              <div
                className="mb-1 text-xs font-bold"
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
            <div>
              <div
                className="mb-1 text-xs font-bold"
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
          {(enquiryEmail || enquiryPhone) && (
            <div className="pt-2 text-[11px] text-slate-700">
              For any enquiries,{" "}
              {enquiryEmail && (
                <>
                  email us on <strong>{enquiryEmail}</strong>
                </>
              )}
              {enquiryEmail && enquiryPhone && " or "}
              {enquiryPhone && (
                <>
                  call us on <strong>{enquiryPhone}</strong>
                </>
              )}
            </div>
          )}
        </div>

        <div className="flex flex-col justify-between space-y-4 md:col-span-5">
          <div className="space-y-1.5 text-xs">
            <div className="flex justify-between">
              <span>Sub Total</span>
              <span className="font-semibold">{formatINR(doc.totalGross)}</span>
            </div>
            {doc.totalDiscount !== "0.00" && (
              <div className="flex justify-between text-emerald-600">
                <span>Discount</span>
                <span>-{formatINR(doc.totalDiscount)}</span>
              </div>
            )}
            {doc.totalTax !== "0.00" && (
              <div className="flex justify-between text-slate-600">
                <span>GST</span>
                <span>{formatINR(doc.totalTax)}</span>
              </div>
            )}
            <div className="flex justify-between border-t border-slate-200 pt-2 text-lg font-bold">
              <span>Total</span>
              <span>{formatINR(doc.grandTotal)}</span>
            </div>
            <div className="pt-1">
              <div className="text-[10px] text-slate-500">
                Quotation Total (in words)
              </div>
              <div className="text-xs font-semibold">{doc.amountInWords}</div>
            </div>
          </div>

          <div className="flex justify-end pt-2">
            <SignatureSlot
              safeSignature={safeSignature}
              signatureMode={signatureMode}
              issuerName={doc.issuerName}
              label="Authorized Signature"
              showCompanyPrefix={false}
              editMode={editMode}
              onFileChange={onSignatureFileChange}
              onModeChange={onSignatureModeChange}
            />
          </div>
        </div>
      </div>
    </div>
  );
}
