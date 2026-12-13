// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Fragment } from "react";
import { formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import type { ConstructionInvoiceDto } from "@/types/generated/bindings";

import {
  EditableText,
  ResponsiveTableWrap,
  SignatureSlot,
  type TemplateLayoutProps,
} from "@/features/sales/components/templates/TemplateSharedParts";

function sumMoney(values: string[]): string {
  const total = values.reduce((acc, value) => {
    if (!/^\d+(\.\d{1,2})?$/.test(value.trim())) return acc;
    const [whole = "0", frac = ""] = value.trim().split(".");
    return acc + BigInt(whole) * 100n + BigInt(frac.padEnd(2, "0").slice(0, 2));
  }, 0n);
  return `${total / 100n}.${(total % 100n).toString().padStart(2, "0")}`;
}

export function OrderDetails({
  fromLabel,
  toLabel,
  construction,
  ...props
}: TemplateLayoutProps & {
  fromLabel: string;
  toLabel: string;
  construction?: ConstructionInvoiceDto | null;
}) {
  const {
    doc,
    business,
    palette,
    safeSignature,
    signatureMode,
    meta,
    editMode,
    onMetaChange,
    onSignatureFileChange,
    onSignatureModeChange,
  } = props;

  const accountHolder = meta.bank_account_holder || doc.issuerName;
  const terms = meta.terms_text || business.invoice_terms || "";
  const extraNotes = meta.additional_notes || doc.notes || "";

  return (
    <>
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
              value={
                meta.buyer_billing_address || doc.buyerBillingAddress || ""
              }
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
      {construction ? (
        <ConstructionItemsTable
          doc={doc}
          meta={meta}
          palette={palette}
          construction={construction}
        />
      ) : (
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
      )}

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
    </>
  );
}

function ConstructionItemsTable({
  doc,
  meta,
  palette,
  construction,
}: {
  doc: TemplateLayoutProps["doc"];
  meta: TemplateLayoutProps["meta"];
  palette: TemplateLayoutProps["palette"];
  construction: ConstructionInvoiceDto;
}) {
  const detailByLine = new Map(
    construction.lines.map((detail) => [detail.line_no, detail]),
  );
  const usageByLine = new Map(
    doc.lines.map((line) => {
      const detail = detailByLine.get(line.line_no);
      return [line.line_no, detail?.unit_code || line.unit_code];
    }),
  );
  const groupedIds = new Set(construction.groups.map((group) => group.id));
  const ungrouped = doc.lines.filter((line) => {
    const groupId = detailByLine.get(line.line_no)?.group_id;
    return !groupId || !groupedIds.has(groupId);
  });

  const renderLine = (line: TemplateLayoutProps["doc"]["lines"][number]) => {
    const detail = detailByLine.get(line.line_no);
    return (
      <tr key={line.id} className="border-b border-slate-100">
        <td className="px-2 py-2 text-slate-600">
          {String(line.line_no).padStart(2, "0")}
        </td>
        <td className="px-2 py-2">
          <div className="font-semibold text-slate-900">{line.name}</div>
          <div className="text-[10px] text-slate-500">
            {detail?.boq_item_no ? `BOQ ${detail.boq_item_no} · ` : ""}
            {meta.line_notes[line.id] || ""}
          </div>
        </td>
        <td className="px-2 py-2 text-center">
          {detail?.contract_qty ? formatQuantity(detail.contract_qty) : "—"}
        </td>
        <td className="px-2 py-2 text-center">
          {detail?.previous_qty ? formatQuantity(detail.previous_qty) : "—"}
        </td>
        <td className="px-2 py-2 text-center">
          {formatQuantity(detail?.this_bill_qty ?? line.quantity)}
        </td>
        <td className="px-2 py-2 text-center">
          {detail?.cumulative_qty ? formatQuantity(detail.cumulative_qty) : "—"}
        </td>
        <td className="px-2 py-2 text-center">
          {formatQuantity(line.quantity)} {usageByLine.get(line.line_no)}
        </td>
        <td className="px-2 py-2 text-right">{formatINR(line.unit_price)}</td>
        <td className="px-2 py-2 text-right font-semibold">
          {formatINR(line.line_total)}
        </td>
      </tr>
    );
  };

  return (
    <ResponsiveTableWrap>
      <table className="w-full min-w-[720px] border-collapse text-left text-xs">
        <thead>
          <tr
            style={{
              backgroundColor: palette.accent,
              color: palette.textOnAccent,
            }}
          >
            <th className="px-2 py-2.5 font-semibold">#</th>
            <th className="px-2 py-2.5 font-semibold">Item &amp; scope</th>
            <th className="px-2 py-2.5 text-center font-semibold">Contract</th>
            <th className="px-2 py-2.5 text-center font-semibold">Previous</th>
            <th className="px-2 py-2.5 text-center font-semibold">This bill</th>
            <th className="px-2 py-2.5 text-center font-semibold">Cumulative</th>
            <th className="px-2 py-2.5 text-center font-semibold">Qty</th>
            <th className="px-2 py-2.5 text-right font-semibold">Rate</th>
            <th className="px-2 py-2.5 text-right font-semibold">Amount</th>
          </tr>
        </thead>
        <tbody>
          {construction.groups.map((group) => {
            const groupLines = doc.lines.filter(
              (line) => detailByLine.get(line.line_no)?.group_id === group.id,
            );
            if (groupLines.length === 0) return null;
            return (
              <Fragment key={group.id}>
                <tr style={{ backgroundColor: palette.softBg }}>
                  <td
                    colSpan={9}
                    className="px-2 py-1.5 font-bold"
                    style={{ color: palette.accent }}
                  >
                    {group.label}
                  </td>
                </tr>
                {groupLines.map(renderLine)}
                <tr className="border-b border-slate-200">
                  <td colSpan={8} className="px-2 py-1 text-right font-semibold">
                    {group.label} subtotal
                  </td>
                  <td className="px-2 py-1 text-right font-bold">
                    {formatINR(
                      sumMoney(groupLines.map((line) => line.line_total)),
                    )}
                  </td>
                </tr>
              </Fragment>
            );
          })}
          {ungrouped.length > 0 && (
            <Fragment>
              <tr style={{ backgroundColor: palette.softBg }}>
                <td
                  colSpan={9}
                  className="px-2 py-1.5 font-bold"
                  style={{ color: palette.accent }}
                >
                  Ungrouped
                </td>
              </tr>
              {ungrouped.map(renderLine)}
            </Fragment>
          )}
        </tbody>
      </table>
    </ResponsiveTableWrap>
  );
}
