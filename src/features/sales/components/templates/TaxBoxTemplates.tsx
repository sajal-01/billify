// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import {
  formatStateWithCode,
  sumQuantitiesExact,
} from "@/features/sales/pdf/invoice-doc-def";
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
export function TaxGstBillTemplate({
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
  const borderCol = palette.accent;
  const effectiveGstRate =
    doc.lines.length > 0 ? doc.lines[0]?.gst_rate_bps ?? 0 : 0;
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
              {(meta.issuer_address || doc.issuerAddress) ? ", " : ""}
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
                value={meta.buyer_billing_address || doc.buyerBillingAddress || ""}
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
            {doc.isInterState ? (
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
            {doc.totalCess !== "0.00" && (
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
              value={meta.cheque_favor_note}
              onChange={(v) => onMetaChange?.({ cheque_favor_note: v })}
              fallback={`Please make cheques in favor of "${doc.issuerName}"`}
            />
          </div>
          {(meta.terms_text || business.invoice_terms) && (
            <div className="text-[11px] text-slate-600">
              {meta.terms_text || business.invoice_terms}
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

/**
 * 7. Tax Invoice Format (Structured dispatch & e-way transport box grid)
 */
export function TaxInvoiceFormatTemplate({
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
  const totalQty = sumQuantitiesExact(doc.lines.map((l) => l.quantity));
  const avgRate =
    doc.lines.length > 0 ? formatBpsRate(doc.lines[0]?.gst_rate_bps ?? 0) : "0%";
  const stateLabel =
    formatStateWithCode(doc.placeOfSupplyStateCode, stateNames) || "";

  const dispatchPairs: Array<[string, keyof typeof meta, string, string]> = [
    ["Invoice No:", "reference_no", doc.docNumber ?? "DRAFT", "Date:"],
    ["Due Date:", "destination", doc.dueDate ? formatDate(doc.dueDate) : "—", "Destination:"],
    ["Suppliers Ref:", "supplier_ref", meta.supplier_ref, "Order No:"],
    ["Reference No:", "reference_no", meta.reference_no, "Vehicle No:"],
    ["E-way Bill No:", "eway_bill_no", meta.eway_bill_no, "Driver M.No:"],
    ["Transporter Name:", "transporter_name", meta.transporter_name, "Mode of payment:"],
  ];

  const rightFields: Array<{
    leftLabel: string;
    leftVal: string;
    leftKey?: keyof typeof meta;
    rightLabel: string;
    rightVal: string;
    rightKey?: keyof typeof meta;
  }> = [
    {
      leftLabel: "Invoice No:",
      leftVal: doc.docNumber ?? "DRAFT",
      rightLabel: "Date:",
      rightVal: formatDate(doc.docDate),
    },
    {
      leftLabel: "Due Date:",
      leftVal: doc.dueDate ? formatDate(doc.dueDate) : "—",
      rightLabel: "Destination:",
      rightVal: meta.destination,
      rightKey: "destination",
    },
    {
      leftLabel: "Suppliers Ref:",
      leftVal: meta.supplier_ref,
      leftKey: "supplier_ref",
      rightLabel: "Order No:",
      rightVal: meta.order_no,
      rightKey: "order_no",
    },
    {
      leftLabel: "Reference No:",
      leftVal: meta.reference_no,
      leftKey: "reference_no",
      rightLabel: "Vehicle No:",
      rightVal: meta.vehicle_no,
      rightKey: "vehicle_no",
    },
    {
      leftLabel: "E-way Bill No:",
      leftVal: meta.eway_bill_no,
      leftKey: "eway_bill_no",
      rightLabel: "Driver M.No:",
      rightVal: meta.driver_mobile,
      rightKey: "driver_mobile",
    },
    {
      leftLabel: "Transporter Name:",
      leftVal: meta.transporter_name,
      leftKey: "transporter_name",
      rightLabel: "Mode of payment:",
      rightVal: meta.payment_mode,
      rightKey: "payment_mode",
    },
  ];
  void dispatchPairs;

  return (
    <div className="border border-slate-800 bg-white text-[11px] leading-tight text-slate-900">
      {/* Header Row: Tax Invoice Banner + LOGO box */}
      <div className="grid grid-cols-1 border-b border-slate-800 sm:grid-cols-12">
        <div
          className="flex items-center justify-center p-3 sm:col-span-9 sm:border-r sm:border-slate-800"
          style={{ backgroundColor: palette.headerBg }}
        >
          <EditableText
            editMode={editMode}
            ariaLabel="Tax invoice title"
            value={docTitle}
            onChange={onTitleChange}
            className="text-2xl font-bold tracking-tight"
            inputClassName="text-center text-xl font-bold"
          />
        </div>
        <div
          className="sm:col-span-3"
          style={{ backgroundColor: palette.headerBg }}
        >
          <LogoSlot
            safeLogo={safeLogo}
            logoMode={logoMode}
            issuerName={doc.issuerName}
            editMode={editMode}
            boxStyle="squareBox"
            onFileChange={onLogoFileChange}
            onModeChange={onLogoModeChange}
          />
        </div>
      </div>

      {/* Company + 12-field dispatch grid */}
      <div className="grid grid-cols-1 border-b border-slate-800 lg:grid-cols-12">
        <div className="space-y-1 p-2.5 lg:col-span-5 lg:border-r lg:border-slate-800">
          <div className="text-xs font-bold uppercase">
            <EditableText
              editMode={editMode}
              ariaLabel="Company name"
              value={meta.issuer_name || doc.issuerName}
              onChange={(v) => onMetaChange?.({ issuer_name: v })}
            />
          </div>
          <div className="text-[11px] font-semibold">
            <EditableText
              editMode={editMode}
              ariaLabel="Street address"
              value={meta.issuer_address || doc.issuerAddress}
              onChange={(v) => onMetaChange?.({ issuer_address: v })}
              fallback="ADDRESS"
            />
          </div>
          <div>
            STATE, POS: <span className="font-medium">{stateLabel}</span>
          </div>
          <div>
            GSTIN NO:{" "}
            <span className="font-mono font-semibold">
              {meta.issuer_gstin || doc.issuerGstin || "—"}
            </span>
          </div>
          <div>
            EMAIL ADDRESS:{" "}
            <EditableText
              editMode={editMode}
              ariaLabel="Company email"
              value={meta.issuer_email || doc.issuerEmail || ""}
              onChange={(v) => onMetaChange?.({ issuer_email: v })}
              fallback="—"
            />
          </div>
          <div>
            PHONE NO:{" "}
            <EditableText
              editMode={editMode}
              ariaLabel="Company phone"
              value={meta.issuer_phone || doc.issuerPhone || ""}
              onChange={(v) => onMetaChange?.({ issuer_phone: v })}
              fallback="—"
            />
          </div>
        </div>

        <div className="lg:col-span-7">
          <div className="grid h-full grid-cols-2 sm:grid-cols-4">
            {rightFields.map((row) => (
              <div key={row.leftLabel} className="contents">
                <div className="border-b border-r border-slate-800 px-2 py-1 font-medium">
                  <span className="block text-[10px] text-slate-600">
                    {row.leftLabel}
                  </span>
                  {row.leftKey ? (
                    <EditableText
                      editMode={editMode}
                      ariaLabel={row.leftLabel}
                      value={row.leftVal}
                      onChange={(v) =>
                        onMetaChange?.({ [row.leftKey!]: v })
                      }
                      className="font-semibold"
                      fallback=""
                    />
                  ) : (
                    <span className="font-semibold">{row.leftVal}</span>
                  )}
                </div>
                <div className="border-b border-slate-800 px-2 py-1 font-medium sm:border-r last:border-r-0">
                  <span className="block text-[10px] text-slate-600">
                    {row.rightLabel}
                  </span>
                  {row.rightKey ? (
                    <EditableText
                      editMode={editMode}
                      ariaLabel={row.rightLabel}
                      value={row.rightVal}
                      onChange={(v) =>
                        onMetaChange?.({ [row.rightKey!]: v })
                      }
                      className="font-semibold"
                      fallback=""
                    />
                  ) : (
                    <span className="font-semibold">{row.rightVal}</span>
                  )}
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>

      {/* Buyer Details & Terms Split */}
      <div className="grid grid-cols-1 border-b border-slate-800 lg:grid-cols-12">
        <div className="space-y-0.5 p-2.5 lg:col-span-5 lg:border-r lg:border-slate-800">
          <div className="text-[11px] font-semibold uppercase text-slate-700">
            BUYER DETAILS
          </div>
          <div className="text-xs font-bold">
            <EditableText
              editMode={editMode}
              ariaLabel="Buyer name"
              value={meta.buyer_name || doc.buyerName}
              onChange={(v) => onMetaChange?.({ buyer_name: v })}
            />
          </div>
          <div className="whitespace-pre-line text-[11px]">
            <EditableText
              editMode={editMode}
              ariaLabel="Buyer billing address"
              multiline
              value={meta.buyer_billing_address || doc.buyerBillingAddress || ""}
              onChange={(v) => onMetaChange?.({ buyer_billing_address: v })}
              fallback="—"
            />
          </div>
          <div>
            GSTIN NO:{" "}
            <span className="font-mono font-semibold">
              {meta.buyer_gstin || doc.buyerGstin || "Unregistered"}
            </span>
          </div>
          <div>
            EMAIL ADDRESS:{" "}
            <EditableText
              editMode={editMode}
              ariaLabel="Buyer email"
              value={meta.buyer_email}
              onChange={(v) => onMetaChange?.({ buyer_email: v })}
              fallback="—"
            />
          </div>
        </div>

        <div className="flex flex-col justify-between lg:col-span-7">
          <div
            className="flex-1 p-2.5"
            style={{ backgroundColor: palette.headerBg }}
          >
            <div className="mb-1 text-[11px] font-bold uppercase">
              TERMS AND CONDITIONS:
            </div>
            <EditableText
              editMode={editMode}
              ariaLabel="Terms and conditions"
              multiline
              rows={3}
              value={meta.terms_text || business.invoice_terms || ""}
              onChange={(v) => onMetaChange?.({ terms_text: v })}
              className="whitespace-pre-line text-[11px]"
              fallback="Standard terms apply."
            />
          </div>
          <div className="border-t border-slate-800 px-2.5 py-1.5 font-semibold">
            PHONE NO:{" "}
            <EditableText
              editMode={editMode}
              ariaLabel="Buyer phone number"
              value={meta.buyer_phone}
              onChange={(v) => onMetaChange?.({ buyer_phone: v })}
              fallback="—"
            />
          </div>
        </div>
      </div>

      {/* Main Items Table with alternating rows */}
      <ResponsiveTableWrap>
        <table className="w-full min-w-[620px] border-collapse text-center text-[11px]">
          <thead>
            <tr
              className="border-b border-slate-800 font-bold"
              style={{ backgroundColor: palette.headerBg }}
            >
              <th className="w-[8%] border-r border-slate-800 px-1.5 py-1.5">
                SL NO
              </th>
              <th className="w-[32%] border-r border-slate-800 px-2 py-1.5 text-left">
                ITEM / DESCRIPTION
              </th>
              <th className="w-[12%] border-r border-slate-800 px-1.5 py-1.5">
                HSN
              </th>
              <th className="w-[10%] border-r border-slate-800 px-1.5 py-1.5">
                QUANTITY
              </th>
              <th className="w-[10%] border-r border-slate-800 px-1.5 py-1.5">
                UNIT
              </th>
              <th className="w-[14%] border-r border-slate-800 px-1.5 py-1.5">
                PRICE/UNIT
              </th>
              <th className="w-[14%] px-2 py-1.5">AMOUNT</th>
            </tr>
          </thead>
          <tbody>
            {doc.lines.map((line, i) => (
              <tr
                key={line.id}
                className="border-b border-slate-800"
                style={{
                  backgroundColor: i % 2 === 1 ? palette.headerBg : "#FFFFFF",
                }}
              >
                <td className="border-r border-slate-800 px-1.5 py-1.5">
                  {line.line_no}
                </td>
                <td className="border-r border-slate-800 px-2 py-1.5 text-left font-medium">
                  {line.name}
                  {(meta.line_notes[line.id] || editMode) && (
                    <div className="text-[10px] text-slate-600">
                      <EditableText
                        editMode={editMode}
                        ariaLabel={`Item note for ${line.name}`}
                        placeholder="Details…"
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
                <td className="border-r border-slate-800 px-1.5 py-1.5 font-mono">
                  {line.hsn_sac || "—"}
                </td>
                <td className="border-r border-slate-800 px-1.5 py-1.5">
                  {formatQuantity(line.quantity)}
                </td>
                <td className="border-r border-slate-800 px-1.5 py-1.5">
                  {line.unit_code}
                </td>
                <td className="border-r border-slate-800 px-1.5 py-1.5">
                  {formatINR(line.unit_price)}
                </td>
                <td className="px-2 py-1.5 text-right font-medium">
                  {formatINR(line.taxable_value)}
                </td>
              </tr>
            ))}

            {/* Total Qty & Sub Total junction bar */}
            <tr className="border-b border-slate-800">
              <td colSpan={2} className="border-r border-slate-800 p-1.5" />
              <td
                className="border-r border-slate-800 px-2 py-1.5 font-bold"
                style={{
                  backgroundColor: palette.accent,
                  color: palette.textOnAccent,
                }}
              >
                TOTAL QTY
              </td>
              <td
                className="border-r border-slate-800 px-2 py-1.5 font-bold"
                style={{ backgroundColor: palette.headerBg }}
              >
                {totalQty}
              </td>
              <td className="border-r border-slate-800 p-1.5" />
              <td
                className="border-r border-slate-800 px-2 py-1.5 font-bold"
                style={{
                  backgroundColor: palette.accent,
                  color: palette.textOnAccent,
                }}
              >
                Sub Total
              </td>
              <td
                className="px-2 py-1.5 text-right font-bold"
                style={{ backgroundColor: palette.headerBg }}
              >
                {formatINR(doc.totalTaxable)}
              </td>
            </tr>
          </tbody>
        </table>
      </ResponsiveTableWrap>

      {/* Bottom Words + Declaration vs Tax Summary + Grand Total */}
      <div className="grid grid-cols-1 border-b border-slate-800 md:grid-cols-12">
        <div className="flex flex-col justify-between md:col-span-6 md:border-r md:border-slate-800">
          <div className="border-b border-slate-800 p-2">
            <div className="text-[10px] font-semibold text-slate-600">
              TAX AMOUNT IN WORDS:
            </div>
            <div className="mt-0.5 text-[11px] font-semibold">
              {formatINR(doc.totalTax)}
            </div>
          </div>
          <div className="border-b border-slate-800 p-2">
            <div className="text-[10px] font-semibold text-slate-600">
              TOTAL AMOUNT IN WORDS:
            </div>
            <div className="mt-0.5 text-[11px] font-bold uppercase">
              {doc.amountInWords}
            </div>
          </div>
          <div className="p-2">
            <div className="text-[10px] font-bold underline">DECLARATION:</div>
            <div className="mt-0.5 text-[10px]">
              <EditableText
                editMode={editMode}
                ariaLabel="Declaration"
                multiline
                rows={2}
                value={meta.declaration_text}
                onChange={(v) => onMetaChange?.({ declaration_text: v })}
              />
            </div>
          </div>
        </div>

        <div className="flex flex-col justify-between md:col-span-6">
          <div className="grid grid-cols-2 border-b border-slate-800 p-2 text-center">
            <div className="border-r border-slate-200 pr-2">
              <div className="text-[10px] text-slate-600">TAX RATE(%)</div>
              <div className="mt-2 text-sm font-bold">{avgRate}</div>
            </div>
            <div className="space-y-1 pl-2 text-right">
              {doc.isInterState ? (
                <div className="flex justify-between">
                  <span>OUTPUT IGST</span>
                  <span>{formatINR(doc.totalIgst)}</span>
                </div>
              ) : (
                <>
                  <div className="flex justify-between">
                    <span>OUTPUT CGST</span>
                    <span>{formatINR(doc.totalCgst)}</span>
                  </div>
                  <div className="flex justify-between">
                    <span>OUTPUT SGST</span>
                    <span>{formatINR(doc.totalSgst)}</span>
                  </div>
                </>
              )}
              {doc.totalCess !== "0.00" && (
                <div className="flex justify-between">
                  <span>CESS</span>
                  <span>{formatINR(doc.totalCess)}</span>
                </div>
              )}
              <div className="flex justify-between border-t border-slate-200 pt-1 font-semibold">
                <span>TOTAL AMOUNT</span>
                <span>{formatINR(doc.grandTotal)}</span>
              </div>
              <div className="flex justify-between">
                <span>ROUND OFF</span>
                <span>{formatINR(doc.roundOff)}</span>
              </div>
            </div>
          </div>

          <div className="grid grid-cols-2 items-stretch">
            <div
              className="flex items-center justify-center px-3 py-2 text-xs font-bold"
              style={{
                backgroundColor: palette.accent,
                color: palette.textOnAccent,
              }}
            >
              TOTAL
            </div>
            <div
              className="flex items-center justify-end px-3 py-2 text-sm font-bold"
              style={{ backgroundColor: palette.headerBg }}
            >
              {formatINR(doc.grandTotal)}
            </div>
          </div>

          {(safeSignature || editMode) && (
            <div className="border-t border-slate-800 p-2">
              <SignatureSlot
                safeSignature={safeSignature}
                signatureMode={signatureMode}
                issuerName={doc.issuerName}
                editMode={editMode}
                onFileChange={onSignatureFileChange}
                onModeChange={onSignatureModeChange}
              />
            </div>
          )}
        </div>
      </div>

      <div className="py-1 text-center text-[10px] font-medium text-slate-700">
        {business.invoice_footer || "This is a Computer Generated Invoice"}
      </div>
    </div>
  );
}
