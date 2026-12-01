// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { ReactNode } from "react";
import type { UseFormRegisterReturn } from "react-hook-form";
import { formatINR } from "@/lib/format";

export interface DocumentLineSummary {
  item_id?: string;
  item_name?: string;
  hsn_sac?: string;
  discount_kind?: "none" | "percent" | "amount";
}

export interface DocumentLineErrors {
  item_id?: { message?: string };
  quantity?: { message?: string };
  unit_price?: { message?: string };
}

export interface DocumentLinePreviewTotal {
  line_total: string;
}

export interface DocumentLineItemsSectionProps {
  fields: ReadonlyArray<{ id: string }>;
  lines: ReadonlyArray<DocumentLineSummary | undefined>;
  lineErrors?: { readonly [idx: number]: DocumentLineErrors | undefined };
  previewLines?: ReadonlyArray<DocumentLinePreviewTotal>;
  discountLabel?: string;
  invoiceDiscountPctProps: UseFormRegisterReturn;
  onApplyInvoiceDiscount: () => void;
  onAddLine: () => void;
  onRemoveLine: (idx: number) => void;
  onPickItem: (idx: number) => void;
  registerQuantity: (idx: number) => UseFormRegisterReturn;
  onQtyRef: (idx: number, el: HTMLInputElement | null) => void;
  registerUnitPrice: (idx: number) => UseFormRegisterReturn;
  registerDiscountKind: (idx: number) => UseFormRegisterReturn;
  registerDiscountValue: (idx: number) => UseFormRegisterReturn;
  registerTreatment: (idx: number) => UseFormRegisterReturn;
  registerTaxInclusive: (idx: number) => UseFormRegisterReturn;
  renderLineExtra?: (idx: number) => ReactNode;
}

export function DocumentLineItemsSection({
  fields,
  lines,
  lineErrors,
  previewLines,
  discountLabel = "Invoice discount %",
  invoiceDiscountPctProps,
  onApplyInvoiceDiscount,
  onAddLine,
  onRemoveLine,
  onPickItem,
  registerQuantity,
  onQtyRef,
  registerUnitPrice,
  registerDiscountKind,
  registerDiscountValue,
  registerTreatment,
  registerTaxInclusive,
  renderLineExtra,
}: DocumentLineItemsSectionProps) {
  return (
    <div className="diagnostic space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="m-0">Line items</h2>
        <div className="flex flex-wrap items-center gap-2">
          <div className="flex items-center gap-1">
            <label
              htmlFor="invoice_discount_pct"
              className="text-xs font-medium"
            >
              {discountLabel}
            </label>
            <input
              id="invoice_discount_pct"
              type="text"
              placeholder="0"
              className="min-h-11 w-20 rounded border border-input bg-background px-2 py-1 text-sm"
              {...invoiceDiscountPctProps}
            />
            <button
              type="button"
              onClick={onApplyInvoiceDiscount}
              className="min-h-11 text-xs"
            >
              Apply to lines
            </button>
          </div>
          <button
            type="button"
            onClick={onAddLine}
            className="min-h-11 bg-secondary text-secondary-foreground text-sm"
          >
            + Add line (Ctrl+Enter)
          </button>
        </div>
      </div>

      <div className="space-y-3">
        {fields.map((field, idx) => {
          const lineVal = lines[idx];
          const previewLine = previewLines?.[idx];
          const lineErr = lineErrors?.[idx];
          const qtyReg = registerQuantity(idx);
          return (
            <div
              key={field.id}
              className="space-y-2 rounded-md border border-border p-3"
            >
              <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-12">
                <div className="lg:col-span-3">
                  <span className="block text-xs font-medium">
                    Item #{idx + 1} *
                  </span>
                  <button
                    type="button"
                    onClick={() => onPickItem(idx)}
                    className="mt-1 flex min-h-11 w-full items-center justify-between rounded border border-input bg-background px-2 py-1 text-left text-sm"
                  >
                    <span className="truncate">
                      {lineVal?.item_name || "Select item…"}
                    </span>
                    {lineVal?.hsn_sac && (
                      <span className="ml-1 font-mono text-xs text-muted-foreground">
                        {lineVal.hsn_sac}
                      </span>
                    )}
                  </button>
                  {lineErr?.item_id && (
                    <p role="alert" className="mt-1 text-xs text-destructive">
                      {lineErr.item_id.message}
                    </p>
                  )}
                </div>

                <div className="lg:col-span-1">
                  <label
                    htmlFor={`line_qty_${idx}`}
                    className="block text-xs font-medium"
                  >
                    Qty *
                  </label>
                  <input
                    id={`line_qty_${idx}`}
                    type="text"
                    inputMode="decimal"
                    placeholder="1"
                    className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
                    {...qtyReg}
                    ref={(el) => {
                      qtyReg.ref(el);
                      onQtyRef(idx, el);
                    }}
                  />
                  {lineErr?.quantity && (
                    <p role="alert" className="mt-1 text-xs text-destructive">
                      {lineErr.quantity.message}
                    </p>
                  )}
                </div>

                <div className="lg:col-span-2">
                  <label
                    htmlFor={`line_price_${idx}`}
                    className="block text-xs font-medium"
                  >
                    Rate (₹) *
                  </label>
                  <input
                    id={`line_price_${idx}`}
                    type="text"
                    inputMode="decimal"
                    placeholder="0.00"
                    className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
                    {...registerUnitPrice(idx)}
                  />
                  {lineErr?.unit_price && (
                    <p role="alert" className="mt-1 text-xs text-destructive">
                      {lineErr.unit_price.message}
                    </p>
                  )}
                </div>

                <div className="lg:col-span-2">
                  <label
                    htmlFor={`line_disc_kind_${idx}`}
                    className="block text-xs font-medium"
                  >
                    Discount
                  </label>
                  <div className="mt-1 flex gap-1">
                    <select
                      id={`line_disc_kind_${idx}`}
                      className="min-h-11 rounded border border-input bg-background px-1 text-xs"
                      {...registerDiscountKind(idx)}
                    >
                      <option value="none">None</option>
                      <option value="percent">%</option>
                      <option value="amount">₹</option>
                    </select>
                    {lineVal?.discount_kind !== "none" && (
                      <input
                        aria-label={`Line ${idx + 1} discount value`}
                        type="text"
                        inputMode="decimal"
                        placeholder="0"
                        className="min-h-11 w-full rounded border border-input bg-background px-2 py-1 text-sm"
                        {...registerDiscountValue(idx)}
                      />
                    )}
                  </div>
                </div>

                <div className="lg:col-span-2">
                  <label
                    htmlFor={`line_treat_${idx}`}
                    className="block text-xs font-medium"
                  >
                    Tax &amp; Inclusive
                  </label>
                  <div className="mt-1 flex items-center gap-2">
                    <select
                      id={`line_treat_${idx}`}
                      className="min-h-11 flex-1 rounded border border-input bg-background px-1 text-xs"
                      {...registerTreatment(idx)}
                    >
                      <option value="taxable">Taxable</option>
                      <option value="exempt">Exempt</option>
                      <option value="nil_rated">Nil rated</option>
                      <option value="zero_rated">Zero rated</option>
                      <option value="non_gst">Non-GST</option>
                    </select>
                    <label className="flex min-h-11 items-center gap-1 text-xs">
                      <input
                        type="checkbox"
                        {...registerTaxInclusive(idx)}
                      />
                      Incl.
                    </label>
                  </div>
                </div>

                <div className="flex items-end justify-between gap-2 lg:col-span-2">
                  <div className="text-right text-xs">
                    <div className="text-muted-foreground">Line total</div>
                    <div className="font-semibold">
                      {previewLine ? formatINR(previewLine.line_total) : "—"}
                    </div>
                  </div>
                  <button
                    type="button"
                    disabled={fields.length <= 1}
                    onClick={() => onRemoveLine(idx)}
                    aria-label={`Remove line ${idx + 1}`}
                    className="min-h-11 min-w-11 text-xs text-destructive"
                  >
                    Delete
                  </button>
                </div>
              </div>
              {renderLineExtra?.(idx)}
            </div>
          );
        })}
      </div>
    </div>
  );
}
