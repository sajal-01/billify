// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate, formatINR, formatQuantity } from "@/lib/format";
import { formatBpsRate } from "@/features/sales/pdf/indic-text";
import { formatStateWithCode } from "@/features/sales/pdf/invoice-doc-def";
import {
  formatDeliveryBasis,
  formatDocumentNumberWithRevision,
  formatGstBasis,
  formatPrintDateTime,
  isDocumentExpired,
} from "@/features/sales/pdf/template-model";

import {
  EditableText,
  LogoSlot,
  ResponsiveTableWrap,
  SignatureSlot,
  type TemplateLayoutProps,
} from "@/features/sales/components/templates/TemplateSharedParts";

/**
 * 5. Quotation Template
 */
export default function QuotationTemplate(props: TemplateLayoutProps) {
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
  const commercial = doc.commercial ?? null;
  const revision = doc.revision ?? commercial?.revision ?? 0;
  const validUntil = commercial?.valid_until || doc.dueDate;
  const expired = isDocumentExpired(doc);
  const quoteNumber = formatDocumentNumberWithRevision(
    doc.docNumber,
    revision,
  );
  const commercialTermRows: Array<[string, string]> = [
    ["Delivery time", commercial?.delivery_time?.trim() || ""],
    ["Delivery basis", formatDeliveryBasis(commercial?.delivery_basis)],
    ["Payment terms", commercial?.payment_terms_text?.trim() || ""],
    ["GST basis", formatGstBasis(commercial?.gst_basis)],
    ["Warranty", commercial?.warranty_text?.trim() || ""],
    ["Inclusions", commercial?.inclusions_text?.trim() || ""],
    ["Exclusions", commercial?.exclusions_text?.trim() || ""],
  ].filter((row): row is [string, string] => Boolean(row[1]));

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
              ariaLabel="Quotation title"
              value={docTitle}
              onChange={onTitleChange}
            />
          </h2>
          <div className="grid max-w-xs grid-cols-2 gap-y-0.5 text-xs">
            <span className="text-slate-500">Quotation#</span>
            <span className="font-bold">{quoteNumber}</span>
            <span className="text-slate-500">Quotation Date</span>
            <span className="font-bold">{formatDate(doc.docDate)}</span>
            {validUntil && (
              <>
                <span className="text-slate-500">Valid until</span>
                <span className="font-bold">
                  {formatPrintDateTime(validUntil)}
                </span>
              </>
            )}
            {expired && (
              <>
                <span className="text-slate-500">Status</span>
                <span className="font-bold text-red-700" role="status">
                  Expired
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

      {(commercial?.enquiry_ref ||
        commercial?.enquiry_date ||
        commercial?.kind_attention ||
        commercial?.subject ||
        commercial?.project_name) && (
        <div className="grid gap-x-4 gap-y-1 rounded-lg bg-slate-50 p-3 text-[11px] sm:grid-cols-2">
          {commercial?.enquiry_ref && (
            <div>
              <span className="text-slate-500">Enquiry ref </span>
              <span className="font-semibold">{commercial.enquiry_ref}</span>
              {commercial.enquiry_date && (
                <span className="text-slate-600">
                  {" "}
                  · {formatPrintDateTime(commercial.enquiry_date)}
                </span>
              )}
            </div>
          )}
          {commercial?.kind_attention && (
            <div>
              <span className="text-slate-500">Kind attention </span>
              <span className="font-semibold">
                {commercial.kind_attention}
              </span>
            </div>
          )}
          {commercial?.subject && (
            <div>
              <span className="text-slate-500">Subject </span>
              <span className="font-semibold">{commercial.subject}</span>
            </div>
          )}
          {commercial?.project_name && (
            <div>
              <span className="text-slate-500">Project / site </span>
              <span className="font-semibold">{commercial.project_name}</span>
            </div>
          )}
        </div>
      )}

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
                    {line.is_optional && (
                      <span className="ml-2 rounded bg-amber-100 px-1.5 py-0.5 text-[9px] font-bold uppercase tracking-wide text-amber-900">
                        Optional
                      </span>
                    )}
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
          {commercialTermRows.length > 0 && (
            <div>
              <div
                className="mb-1 text-xs font-bold"
                style={{ color: palette.accent }}
              >
                Commercial terms
              </div>
              <dl className="grid grid-cols-[minmax(90px,auto)_1fr] gap-x-3 gap-y-0.5 text-[11px]">
                {commercialTermRows.map(([label, value]) => (
                  <div key={label} className="contents">
                    <dt className="text-slate-500">{label}</dt>
                    <dd className="whitespace-pre-line text-slate-700">
                      {value}
                    </dd>
                  </div>
                ))}
              </dl>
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

          <div className="space-y-1 rounded border border-slate-300 p-3 text-[11px]">
            <div className="font-bold" style={{ color: palette.accent }}>
              Customer acceptance
            </div>
            <div>
              Name: <span className="font-semibold">{doc.buyerName}</span>
            </div>
            <div className="pt-4">Signature: ______________________________</div>
            <div className="pt-4">PO No.: ______________________________</div>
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
