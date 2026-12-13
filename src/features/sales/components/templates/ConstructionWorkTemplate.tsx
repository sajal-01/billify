// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate, formatINR } from "@/lib/format";

import {
  EditableText,
  LogoSlot,
  type TemplateLayoutProps,
} from "@/features/sales/components/templates/TemplateSharedParts";

import { OrderDetails } from "./OrderDetails";

export default function ConstructionWorkTemplate(props: TemplateLayoutProps) {
  const {
    doc,
    palette,
    safeLogo,
    logoMode,
    meta,
    editMode,
    docTitle,
    onTitleChange,
    onMetaChange,
    onLogoFileChange,
    onLogoModeChange,
  } = props;

  const fromLabel = "Billed by";
  const toLabel = "Billed to";
  const numLabel = "Invoice #";
  const dateLabel = "Invoice Date";
  const construction = doc.construction;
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

      {construction && (
        <div
          className="grid gap-3 rounded-xl p-4 sm:grid-cols-2 lg:grid-cols-4"
          style={{ backgroundColor: palette.softBg }}
          aria-label="Running bill summary"
        >
          <div>
            <div className="text-[10px] uppercase text-slate-500">Project</div>
            <div className="font-semibold">{construction.project_name}</div>
            <div className="text-[11px] text-slate-600">
              WO {construction.work_order_no} · {construction.bill_type}
              {construction.ra_no ? ` · RA Bill No. ${construction.ra_no}` : ""}
            </div>
            {(construction.bill_period_from || construction.bill_period_to) && (
              <div className="text-[11px] text-slate-600">
                Period {construction.bill_period_from ?? "—"} to{" "}
                {construction.bill_period_to ?? "—"}
              </div>
            )}
          </div>
          <div>
            <div className="text-[10px] uppercase text-slate-500">
              Contract value
            </div>
            <div className="font-semibold">
              {formatINR(construction.contract_value)}
            </div>
            {construction.approved_variations !== "0.00" && (
              <div className="text-[11px] text-slate-600">
                Variations {formatINR(construction.approved_variations)}
              </div>
            )}
          </div>
          <div>
            <div className="text-[10px] uppercase text-slate-500">
              Billed to date
            </div>
            <div className="font-semibold">
              {formatINR(construction.billed_to_date)}
            </div>
            <div className="text-[11px] text-slate-600">
              This bill {formatINR(doc.grandTotal)} · Balance{" "}
              {formatINR(construction.balance_to_bill)}
            </div>
          </div>
          <div>
            <div className="text-[10px] uppercase text-slate-500">Payable</div>
            <div className="font-semibold">
              {formatINR(construction.deductions.net_payable)}
            </div>
            <div className="text-[11px] text-slate-600">GST charged on gross</div>
          </div>
        </div>
      )}

      <OrderDetails
        {...props}
        fromLabel={fromLabel}
        toLabel={toLabel}
        construction={construction}
      />

      {construction && (
        <div className="grid gap-3 sm:grid-cols-2">
          <div
            className="rounded-xl p-4"
            style={{ backgroundColor: palette.softBg }}
            aria-label="Deductions"
          >
            <div
              className="mb-2 text-xs font-bold"
              style={{ color: palette.accent }}
            >
              Deductions (after tax)
            </div>
            <div className="grid grid-cols-2 gap-y-1 text-[11px]">
              <span className="text-slate-500">
                Retention ({construction.deductions.retention_percent}%)
              </span>
              <span className="text-right">
                {formatINR(construction.deductions.retention_amount)}
              </span>
              <span className="text-slate-500">Advance recovery</span>
              <span className="text-right">
                {formatINR(construction.deductions.advance_recovery_amount)}
              </span>
              <span className="text-slate-500">Other deduction</span>
              <span className="text-right">
                {formatINR(construction.deductions.other_deduction_amount)}
              </span>
              <span className="text-slate-500">
                Labour cess ({construction.deductions.labour_cess_percent}%)
              </span>
              <span className="text-right">
                {formatINR(construction.deductions.labour_cess_amount)}
              </span>
              <span className="font-semibold text-slate-700">
                Total deductions
              </span>
              <span className="text-right font-semibold">
                {formatINR(construction.deductions.total_deductions)}
              </span>
              <span className="text-slate-500">TDS (information)</span>
              <span className="text-right">
                {formatINR(construction.deductions.tds_info_amount)}
              </span>
            </div>
          </div>
          <div
            className="rounded-xl p-4"
            style={{ backgroundColor: palette.softBg }}
            aria-label="Net payable"
          >
            <div
              className="mb-2 text-xs font-bold"
              style={{ color: palette.accent }}
            >
              Net payable
            </div>
            <div className="text-xl font-bold">
              {formatINR(construction.deductions.net_payable)}
            </div>
            <div className="text-[11px] text-slate-600">
              {construction.deductions.net_payable_in_words}
            </div>
            <div className="mt-2 text-[11px] text-slate-600">
              GST is computed on the gross value of work. Retention, advance
              recovery and cess are settlement deductions, not reductions of
              taxable value. Confirm these treatments with your CA.
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
