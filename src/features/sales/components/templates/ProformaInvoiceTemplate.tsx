// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import { formatStateWithCode } from "@/features/sales/pdf/invoice-doc-def";
import {
  computeEarlyPayExact,
  formatPrintDateTime,
  formatProformaPurpose,
  isPositiveDecimalString,
  resolvePayNowAmount,
} from "@/features/sales/pdf/template-model";
import {
  EditableText,
  LogoSlot,
  ResponsiveTableWrap,
  SignatureSlot,
  type TemplateLayoutProps,
} from "@/features/sales/components/templates/TemplateSharedParts";

/**
 * 3. Proforma Invoice Template (EarlyPay + Place/Country of Supply)
 */
export default function ProformaInvoiceTemplate(props: TemplateLayoutProps) {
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
  const commercial = doc.commercial ?? null;
  const validUntil = commercial?.valid_until || doc.dueDate;
  const purpose = formatProformaPurpose(commercial?.purpose);
  const payNowAmount = resolvePayNowAmount(doc);
  const advanceIsAmount = isPositiveDecimalString(
    commercial?.advance_requested,
  );
  const advanceIsPercent = isPositiveDecimalString(
    commercial?.advance_requested_percent,
  );
  const earlyPayPct =
    meta.early_pay_discount_pct ||
    commercial?.early_pay_discount_percent ||
    "";
  const earlyPayCutoff =
    meta.early_pay_cutoff ||
    (commercial?.early_pay_within_days
      ? `if paid within ${commercial.early_pay_within_days} days`
      : "");
  const earlyPay = computeEarlyPayExact(doc.grandTotal, earlyPayPct);

  return (
    <div className="space-y-4 bg-white p-4 text-xs text-slate-900 sm:p-6">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="space-y-1.5">
          <h2
            className="m-0 text-2xl font-bold"
            style={{ color: palette.accent }}
          >
            <EditableText
              editMode={editMode}
              ariaLabel="Proforma title"
              value={docTitle}
              onChange={onTitleChange}
            />
          </h2>
          <div className="grid max-w-xs grid-cols-2 gap-y-0.5 text-xs">
            <span className="text-slate-500">Proforma#</span>
            <span className="font-bold">{doc.docNumber ?? "DRAFT"}</span>
            <span className="text-slate-500">Proforma Date</span>
            <span className="font-bold">{formatDate(doc.docDate)}</span>
            {validUntil && (
              <>
                <span className="text-slate-500">Valid until</span>
                <span className="font-bold">
                  {formatPrintDateTime(validUntil)}
                </span>
              </>
            )}
            {purpose && (
              <>
                <span className="text-slate-500">Purpose</span>
                <span className="font-bold">{purpose}</span>
              </>
            )}
            {(advanceIsAmount || advanceIsPercent) && (
              <>
                <span className="text-slate-500">Advance requested</span>
                <span className="font-bold">
                  {advanceIsAmount
                    ? formatINR(payNowAmount)
                    : `${commercial?.advance_requested_percent}%`}
                </span>
              </>
            )}
            {commercial?.advance_due_date && (
              <>
                <span className="text-slate-500">Advance due</span>
                <span className="font-bold">
                  {formatPrintDateTime(commercial.advance_due_date)}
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

      <div
        role="note"
        aria-label="Proforma invoice is not a tax invoice"
        className="rounded border-2 border-red-700 px-3 py-2 text-center text-sm font-bold uppercase tracking-wide text-red-700"
      >
        PROFORMA INVOICE — NOT A TAX INVOICE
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
            <span className="font-mono">
              {doc.issuerGstin || "Unregistered"}
            </span>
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
            <span className="font-mono">
              {doc.buyerGstin || "Unregistered"}
            </span>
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
                <div className="grid min-w-50 flex-1 grid-cols-2 gap-y-1 text-[11px]">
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
                  <span className="text-slate-500">Pay now</span>
                  <span className="font-bold">{formatINR(payNowAmount)}</span>
                </div>
                {!meta.hide_upi_details && qrImgSrc && (
                  <div className="text-center">
                    <div className="mb-1 text-[10px] text-slate-600">
                      UPI — Scan to pay {formatINR(payNowAmount)}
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
                      onChange={(v) => onMetaChange?.({ early_pay_cutoff: v })}
                    />
                  </div>
                )}
                {earlyPay && (
                  <>
                    <div className="flex items-start justify-between">
                      <div>
                        <div style={{ color: palette.accent }}>
                          EarlyPay Discount ({earlyPayPct}%)
                        </div>
                        {earlyPayCutoff && (
                          <div className="text-[9px] text-slate-500">
                            {earlyPayCutoff}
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
