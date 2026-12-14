// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { z } from "zod";

const QTY_REGEX = /^(0|[1-9]\d*)(\.\d{1,3})?$/;
const MONEY_REGEX = /^(0|[1-9]\d*)(\.\d{1,2})?$/;
const PCT_REGEX = /^(100(\.0{1,2})?|(\d{1,2})(\.\d{1,2})?)$/;
const DATE_REGEX = /^\d{4}-\d{2}-\d{2}$/;

export function isPositiveQty(v: string): boolean {
  const t = v.trim();
  if (!QTY_REGEX.test(t)) return false;
  return !/^0(\.0+)?$/.test(t);
}

export function isNonNegativeQty(v: string): boolean {
  return QTY_REGEX.test(v.trim());
}

/** Convert a validated percentage string ("0".."100", up to 2 decimals) into exact integer basis points (0..10000). */
export function percentStringToBps(pct: string): number {
  const trimmed = pct.trim();
  if (!trimmed) return 0;
  const [wholeStr, fracStr = ""] = trimmed.split(".");
  const whole = Number.parseInt(wholeStr ?? "0", 10);
  const f0 = Number.parseInt(fracStr[0] ?? "0", 10);
  const f1 = Number.parseInt(fracStr[1] ?? "0", 10);
  return whole * 100 + f0 * 10 + f1;
}

/** Convert integer basis points (0..10000) to percentage string ("5", "2.5", "12.34"). */
export function bpsToPercentString(bp: number): string {
  const whole = Math.floor(bp / 100);
  const rem = bp % 100;
  if (rem === 0) return String(whole);
  if (rem % 10 === 0) return `${whole}.${rem / 10}`;
  return `${whole}.${String(rem).padStart(2, "0")}`;
}

export const bomComponentSchema = z.object({
  component_item_id: z.string().trim().min(1, "Select a component item."),
  qty: z
    .string()
    .trim()
    .refine(
      isPositiveQty,
      "Quantity must be positive (up to 3 decimal places).",
    ),
  scrap_pct: z
    .string()
    .trim()
    .refine(
      (v) => v === "" || PCT_REGEX.test(v),
      "Scrap % must be between 0 and 100 (max 2 decimals).",
    ),
});

export const bomFormSchema = z
  .object({
    finished_item_id: z.string().trim().min(1, "Select a finished item."),
    notes: z.string().trim().optional().or(z.literal("")),
    components: z
      .array(bomComponentSchema)
      .min(1, "Add at least one component."),
  })
  .superRefine((data, ctx) => {
    const seen = new Set<string>();
    data.components.forEach((comp, idx) => {
      if (
        comp.component_item_id &&
        comp.component_item_id === data.finished_item_id
      ) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["components", idx, "component_item_id"],
          message: "Component cannot be the same as finished item.",
        });
      }
      if (comp.component_item_id) {
        if (seen.has(comp.component_item_id)) {
          ctx.addIssue({
            code: z.ZodIssueCode.custom,
            path: ["components", idx, "component_item_id"],
            message: "Duplicate component in BOM.",
          });
        }
        seen.add(comp.component_item_id);
      }
    });
  });

export const productionOrderSchema = z.object({
  finished_item_id: z.string().trim().min(1, "Select a finished item."),
  bom_id: z.string().trim().optional().or(z.literal("")),
  warehouse_id: z.string().trim().optional().or(z.literal("")),
  start_date: z
    .string()
    .trim()
    .regex(DATE_REGEX, "Use YYYY-MM-DD format."),
  planned_qty: z
    .string()
    .trim()
    .refine(
      isPositiveQty,
      "Planned quantity must be positive (up to 3 decimals).",
    ),
  labour_cost: z
    .string()
    .trim()
    .refine(
      (v) => v === "" || MONEY_REGEX.test(v),
      "Enter a valid INR amount (e.g. 0.00).",
    ),
  overhead_cost: z
    .string()
    .trim()
    .refine(
      (v) => v === "" || MONEY_REGEX.test(v),
      "Enter a valid INR amount (e.g. 0.00).",
    ),
  notes: z.string().trim().optional().or(z.literal("")),
});

export const completeProductionSchema = z.object({
  produced_qty: z
    .string()
    .trim()
    .refine(
      isPositiveQty,
      "Produced quantity must be positive (up to 3 decimals).",
    ),
  completion_date: z
    .string()
    .trim()
    .regex(DATE_REGEX, "Use YYYY-MM-DD format."),
  labour_cost: z
    .string()
    .trim()
    .refine((v) => v === "" || MONEY_REGEX.test(v), "Enter a valid INR amount."),
  overhead_cost: z
    .string()
    .trim()
    .refine((v) => v === "" || MONEY_REGEX.test(v), "Enter a valid INR amount."),
  wastage_qty: z
    .string()
    .trim()
    .optional()
    .or(z.literal(""))
    .refine(
      (v) => !v || isNonNegativeQty(v),
      "Enter a non-negative quantity (up to 3 decimals).",
    ),
  wastage_notes: z.string().trim().optional().or(z.literal("")),
});

export type BomFormValues = z.infer<typeof bomFormSchema>;
export type ProductionOrderFormValues = z.infer<typeof productionOrderSchema>;
export type CompleteProductionFormValues = z.infer<
  typeof completeProductionSchema
>;
