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

/**
 * 7. Tax Invoice Format (Structured dispatch & e-way transport box grid)
 */
export default function TaxInvoiceFormatTemplate({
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
    doc.lines.length > 0
      ? formatBpsRate(doc.lines[0]?.gst_rate_bps ?? 0)
      : "0%";
  const stateLabel =
    formatStateWithCode(doc.placeOfSupplyStateCode, stateNames) || "";

  const transport = doc.transport;
  const dispatchItems = [
    { label: "Due Date:", value: doc.dueDate ? formatDate(doc.dueDate) : "" },
    { label: "Destination:", value: transport?.destination || meta.destination },
    { label: "Suppliers Ref:", value: transport?.supplier_ref || meta.supplier_ref },
    { label: "Order No:", value: doc.customerPoNo || meta.order_no },
    { label: "Reference No:", value: transport?.other_ref || meta.reference_no },
    { label: "Vehicle No:", value: transport?.vehicle_no || meta.vehicle_no },
    { label: "E-way Bill No:", value: transport?.eway_bill_no || meta.eway_bill_no },
    { label: "Driver M.No:", value: transport?.driver_mobile || meta.driver_mobile },
    {
      label: "Transporter Name:",
      value: transport?.transporter_name || meta.transporter_name,
    },
    { label: "Mode of payment:", value: doc.paymentMode || meta.payment_mode },
  ].filter((item) => item.value.trim());

  const dispatchPairs: Array<{ label: string; value: string }> = [];
  for (let index = 0; index < dispatchItems.length; index += 2) {
    dispatchPairs.push(dispatchItems[index]!);
    if (dispatchItems[index + 1]) dispatchPairs.push(dispatchItems[index + 1]!);
  }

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
    ...Array.from({ length: Math.ceil(dispatchPairs.length / 2) }, (_, index) => {
      const left = dispatchPairs[index * 2]!;
      const right = dispatchPairs[index * 2 + 1];
      return {
        leftLabel: left.label,
        leftVal: left.value,
        rightLabel: right?.label ?? "",
        rightVal: right?.value ?? "",
      };
    }),
  ];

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
                      onChange={(v) => onMetaChange?.({ [row.leftKey!]: v })}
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
                      onChange={(v) => onMetaChange?.({ [row.rightKey!]: v })}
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
              value={
                meta.buyer_billing_address || doc.buyerBillingAddress || ""
              }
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
                  {(line.batch_no || line.serial_no || line.expiry_date) && (
                    <div className="text-[10px] font-normal text-slate-600">
                      {[
                        line.batch_no ? `Batch: ${line.batch_no}` : null,
                        line.serial_no ? `Serial: ${line.serial_no}` : null,
                        line.expiry_date ? `Expiry: ${line.expiry_date}` : null,
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </div>
                  )}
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
