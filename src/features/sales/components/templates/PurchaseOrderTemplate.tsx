// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { formatDate } from "@/lib/format";

import {
  EditableText,
  LogoSlot,
  type TemplateLayoutProps,
} from "@/features/sales/components/templates/TemplateSharedParts";

import { OrderDetails } from "./OrderDetails";

export default function PurchaseOrderTemplate(props: TemplateLayoutProps) {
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

  const fromLabel = "Order by";
  const toLabel = "Order to";
  const numLabel = "Purchase Order No#";
  const dateLabel = "Purchase Order Date";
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

      <OrderDetails {...props} fromLabel={fromLabel} toLabel={toLabel} />
    </div>
  );
}
