// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import {
  formatDeliveryTermsSummary,
  formatPaymentTermsSummary,
  formatPrintDateTime,
} from "@/features/sales/pdf/template-model";

import {
  EditableText,
  LogoSlot,
  ResponsiveTableWrap,
  SignatureSlot,
  type TemplateLayoutProps,
} from "@/features/sales/components/templates/TemplateSharedParts";

export default function PurchaseOrderTemplate(props: TemplateLayoutProps) {
  const {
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

  const commercial = doc.commercial ?? null;
  const poLines = new Map(
    (commercial?.po_lines ?? []).map((line) => [line.line_no, line]),
  );
  const hasTracking = poLines.size > 0;
  const accountHolder = meta.bank_account_holder || doc.issuerName;
  const terms = meta.terms_text || business.invoice_terms || "";
  const extraNotes = meta.additional_notes || doc.notes || "";
  const expectedDelivery = commercial?.expected_delivery_date;
  const vendorQuote = [
    commercial?.vendor_quote_ref,
    commercial?.vendor_quote_date
      ? formatPrintDateTime(commercial.vendor_quote_date)
      : null,
  ]
    .filter(Boolean)
    .join(" · ");
  const paymentTerms = formatPaymentTermsSummary(commercial);
  const deliveryTerms = formatDeliveryTermsSummary(commercial);
  const approval = [
    commercial?.approved_by,
    commercial?.approved_on
      ? formatPrintDateTime(commercial.approved_on)
      : null,
  ]
    .filter(Boolean)
    .join(" · ");
  const detailRows: Array<[string, string]> = [
    ["Delivery location", commercial?.delivery_location?.trim() || ""],
    ["Vendor quote ref", vendorQuote],
    ["Indent no.", commercial?.indent_no?.trim() || ""],
    ["Cost centre / project", commercial?.cost_centre?.trim() || ""],
    ["Payment terms", paymentTerms],
    ["Delivery terms", deliveryTerms],
  ].filter((row): row is [string, string] => Boolean(row[1]));

  return (
    <div className="space-y-5 bg-white p-4 text-xs text-slate-900 sm:p-6">
      {/* Header + Right Dashed Logo Box */}
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="min-w-[230px] flex-1 space-y-1.5">
          <h2
            className="m-0 text-xl font-bold sm:text-2xl"
            style={{ color: palette.accent }}
          >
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
            <span className="text-slate-500">Purchase Order No#</span>
            <span className="font-bold text-slate-900">
              {doc.docNumber ?? "DRAFT"}
            </span>
            <span className="text-slate-500">Purchase Order Date</span>
            <span className="font-bold text-slate-900">
              {formatDate(doc.docDate)}
            </span>
            {expectedDelivery && (
              <>
                <span className="text-slate-500">Expected delivery</span>
                <span className="font-bold text-slate-900">
                  {formatPrintDateTime(expectedDelivery)}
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

      {/* Order by / Order to cards */}
      <div className="grid gap-4 sm:grid-cols-2">
        <div
          className="space-y-1 rounded-xl p-4"
          style={{ backgroundColor: palette.softBg }}
        >
          <div className="font-semibold" style={{ color: palette.accent }}>
            Order by
          </div>
          <div className="text-sm font-bold text-slate-950">
            <EditableText
              editMode={editMode}
              ariaLabel="Order by name"
              value={meta.issuer_name || doc.issuerName}
              onChange={(v) => onMetaChange?.({ issuer_name: v })}
            />
          </div>
          <div className="whitespace-pre-line text-slate-600">
            <EditableText
              editMode={editMode}
              ariaLabel="Order by address"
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
          </div>
        </div>

        <div
          className="space-y-1 rounded-xl p-4"
          style={{ backgroundColor: palette.softBg }}
        >
          <div className="font-semibold" style={{ color: palette.accent }}>
            Order to
          </div>
          <div className="text-sm font-bold text-slate-950">
            <EditableText
              editMode={editMode}
              ariaLabel="Order to name"
              value={meta.buyer_name || doc.buyerName}
              onChange={(v) => onMetaChange?.({ buyer_name: v })}
            />
          </div>
          <div className="whitespace-pre-line text-slate-600">
            <EditableText
              editMode={editMode}
              ariaLabel="Order to address"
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
                ariaLabel="Order to email"
                value={meta.buyer_email}
                onChange={(v) => onMetaChange?.({ buyer_email: v })}
              />
            </span>
            <span className="text-slate-500">Phone</span>
            <span className="col-span-2">
              <EditableText
                editMode={editMode}
                ariaLabel="Order to phone"
                value={meta.buyer_phone}
                onChange={(v) => onMetaChange?.({ buyer_phone: v })}
              />
            </span>
            <span className="text-slate-500">GSTIN</span>
            <span className="col-span-2 font-mono">
              {doc.buyerGstin || "Unregistered"}
            </span>
          </div>
        </div>
      </div>

      {/* Purchase order details */}
      {detailRows.length > 0 && (
        <dl className="grid gap-x-4 gap-y-1 rounded-xl border border-slate-200 p-3 text-[11px] sm:grid-cols-2">
          {detailRows.map(([label, value]) => (
            <div key={label} className="flex gap-2">
              <dt className="shrink-0 text-slate-500">{label}</dt>
              <dd className="font-semibold text-slate-800">{value}</dd>
            </div>
          ))}
        </dl>
      )}

      {/* Item table */}
      <ResponsiveTableWrap>
        <table className="w-full min-w-[620px] border-collapse text-left text-xs">
          <thead>
            <tr
              style={{
                backgroundColor: palette.accent,
                color: palette.textOnAccent,
              }}
            >
              <th className="w-[6%] rounded-l-md px-2.5 py-2.5 font-semibold">
                #
              </th>
              <th className="w-[34%] px-2.5 py-2.5 font-semibold">
                Item Name &amp; Description
              </th>
              <th className="w-[9%] px-2 py-2.5 text-center font-semibold">
                GST %
              </th>
              <th className="w-[12%] px-2 py-2.5 text-right font-semibold">
                Rate
              </th>
              <th className="w-[10%] px-2 py-2.5 text-center font-semibold">
                Qty
              </th>
              {hasTracking && (
                <>
                  <th className="w-[9%] px-2 py-2.5 text-center font-semibold">
                    Ordered
                  </th>
                  <th className="w-[9%] px-2 py-2.5 text-center font-semibold">
                    Received
                  </th>
                  <th className="w-[9%] px-2 py-2.5 text-center font-semibold">
                    Pending
                  </th>
                </>
              )}
              <th className="rounded-r-md px-2.5 py-2.5 text-right font-semibold">
                Amount
              </th>
            </tr>
          </thead>
          <tbody>
            {doc.lines.map((line) => {
              const tracking = poLines.get(line.line_no);
              return (
                <tr key={line.id} className="border-b border-slate-100">
                  <td className="px-2.5 py-2.5 text-slate-600">
                    {String(line.line_no).padStart(2, "0")}
                  </td>
                  <td className="px-2.5 py-2.5">
                    <div className="font-semibold text-slate-900">
                      {line.name}
                    </div>
                    <div className="text-[10px] text-slate-500">
                      {[
                        line.hsn_sac ? `HSN ${line.hsn_sac}` : null,
                        tracking?.vendor_part_code
                          ? `Vendor code ${tracking.vendor_part_code}`
                          : null,
                        tracking?.required_by_date
                          ? `Required by ${formatPrintDateTime(tracking.required_by_date)}`
                          : null,
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </div>
                  </td>
                  <td className="px-2 py-2.5 text-center">
                    {formatBpsRate(line.gst_rate_bps)}
                  </td>
                  <td className="px-2 py-2.5 text-right">
                    {formatINR(line.unit_price)}
                  </td>
                  <td className="px-2 py-2.5 text-center">
                    {formatQuantity(line.quantity)} {line.unit_code}
                  </td>
                  {hasTracking && (
                    <>
                      <td className="px-2 py-2.5 text-center">
                        {tracking ? formatQuantity(tracking.ordered_qty) : "—"}
                      </td>
                      <td className="px-2 py-2.5 text-center">
                        {tracking ? formatQuantity(tracking.received_qty) : "—"}
                      </td>
                      <td className="px-2 py-2.5 text-center font-semibold">
                        {tracking ? formatQuantity(tracking.pending_qty) : "—"}
                      </td>
                    </>
                  )}
                  <td className="px-2.5 py-2.5 text-right font-semibold">
                    {formatINR(line.line_total)}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </ResponsiveTableWrap>

      {(commercial?.quality_requirements || commercial?.test_certificate_required || approval) && (
        <div className="grid gap-4 text-[11px] sm:grid-cols-2">
          <div className="rounded-xl border border-slate-200 p-3">
            <div className="font-semibold" style={{ color: palette.accent }}>
              Quality requirements
            </div>
            <div className="whitespace-pre-line text-slate-700">
              {commercial?.quality_requirements || "—"}
            </div>
            {commercial?.test_certificate_required && (
              <div className="mt-1 font-semibold text-slate-800">
                Test certificate required with delivery
              </div>
            )}
          </div>
          <div className="rounded-xl border border-slate-200 p-3">
            <div className="font-semibold" style={{ color: palette.accent }}>
              Approval
            </div>
            <div className="text-slate-700">{approval || "—"}</div>
          </div>
        </div>
      )}

      {/* Bank card, totals and signature */}
      <div className="grid gap-6 md:grid-cols-12">
        <div className="space-y-4 md:col-span-6">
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
            <div className="pt-1 text-[10px] text-slate-500">
              {doc.amountInWords}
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
