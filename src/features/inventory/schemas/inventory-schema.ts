// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { z } from "zod";

const QTY_REGEX = /^(0|[1-9]\d*)(\.\d{1,3})?$/;
const MONEY_REGEX = /^(0|[1-9]\d*)(\.\d{1,2})?$/;
const DATE_REGEX = /^\d{4}-\d{2}-\d{2}$/;

function isPositiveQuantity(v: string): boolean {
  const trimmed = v.trim();
  if (!QTY_REGEX.test(trimmed)) return false;
  return !/^0(\.0+)?$/.test(trimmed);
}

export const stockAdjustmentSchema = z.object({
  item_id: z.string().trim().min(1, "Select a stock-tracked item."),
  warehouse_id: z.string().trim().optional().or(z.literal("")),
  movement_date: z
    .string()
    .trim()
    .regex(DATE_REGEX, "Use YYYY-MM-DD format."),
  direction: z.enum(["in", "out"]),
  quantity: z
    .string()
    .trim()
    .refine(
      isPositiveQuantity,
      "Enter a positive quantity (up to 3 decimal places).",
    ),
  unit_cost: z
    .string()
    .trim()
    .optional()
    .or(z.literal(""))
    .refine(
      (v) => !v || MONEY_REGEX.test(v),
      "Enter a valid decimal cost (e.g. 120.00).",
    ),
  reason: z.string().trim().min(1, "Adjustment reason is required."),
  batch_no: z.string().trim().optional().or(z.literal("")),
  serial_no: z.string().trim().optional().or(z.literal("")),
  expiry_date: z
    .string()
    .trim()
    .optional()
    .or(z.literal(""))
    .refine((v) => !v || DATE_REGEX.test(v), "Use YYYY-MM-DD format."),
});

export const openingStockSchema = z.object({
  item_id: z.string().trim().min(1, "Select a stock-tracked item."),
  warehouse_id: z.string().trim().optional().or(z.literal("")),
  as_of_date: z
    .string()
    .trim()
    .regex(DATE_REGEX, "Use YYYY-MM-DD format."),
  quantity: z
    .string()
    .trim()
    .refine(
      isPositiveQuantity,
      "Enter a positive opening quantity (up to 3 decimal places).",
    ),
  unit_cost: z
    .string()
    .trim()
    .optional()
    .or(z.literal(""))
    .refine(
      (v) => !v || MONEY_REGEX.test(v),
      "Enter a valid decimal cost (e.g. 120.00).",
    ),
  notes: z.string().trim().optional().or(z.literal("")),
  batch_no: z.string().trim().optional().or(z.literal("")),
  serial_no: z.string().trim().optional().or(z.literal("")),
  expiry_date: z
    .string()
    .trim()
    .optional()
    .or(z.literal(""))
    .refine((v) => !v || DATE_REGEX.test(v), "Use YYYY-MM-DD format."),
});

export type StockAdjustmentFormValues = z.infer<typeof stockAdjustmentSchema>;
export type OpeningStockFormValues = z.infer<typeof openingStockSchema>;

export const ADJUSTMENT_REASON_PRESETS = [
  "Count correction",
  "Damaged goods",
  "Shrinkage / loss",
  "Sample / internal use",
  "Expired stock",
  "Other",
] as const;
