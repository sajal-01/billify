// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { z } from "zod";

const QTY_REGEX = /^(0|[1-9]\d*)(\.\d{1,3})?$/;
const MONEY_REGEX = /^(0|[1-9]\d*)(\.\d{1,2})?$/;
const DATE_REGEX = /^\d{4}-\d{2}-\d{2}$/;
const GSTIN_REGEX = /^[0-9]{2}[A-Z]{5}[0-9]{4}[A-Z][0-9A-Z]Z[0-9A-Z]$/;

export const warehouseSchema = z.object({
  name: z
    .string()
    .trim()
    .min(1, "Godown name is required.")
    .max(80, "Godown name must be 80 characters or fewer."),
  code: z
    .string()
    .trim()
    .min(1, "Godown code is required.")
    .max(16, "Godown code must be 16 characters or fewer."),
  address: z.string().trim().optional().or(z.literal("")),
  gstin: z
    .string()
    .trim()
    .optional()
    .or(z.literal(""))
    .refine(
      (v) => !v || GSTIN_REGEX.test(v.trim().toUpperCase()),
      "Enter a valid 15-character GSTIN (e.g. 27AAPFU0939F1ZV).",
    ),
  negative_stock_policy: z.enum(["", "block", "warn", "allow"]),
  is_default: z.boolean(),
});

export type WarehouseFormValues = z.infer<typeof warehouseSchema>;

function isPositiveQuantity(v: string): boolean {
  const trimmed = v.trim();
  if (!QTY_REGEX.test(trimmed)) return false;
  return !/^0(\.0+)?$/.test(trimmed);
}

export const stockAdjustmentSchema = z.object({
  item_id: z.string().trim().min(1, "Select a stock-tracked item."),
  warehouse_id: z.string().trim().optional().or(z.literal("")),
  movement_date: z.string().trim().regex(DATE_REGEX, "Use YYYY-MM-DD format."),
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
  as_of_date: z.string().trim().regex(DATE_REGEX, "Use YYYY-MM-DD format."),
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

export const stockTransferLineSchema = z.object({
  item_id: z.string().trim().min(1, "Select a stock-tracked item."),
  quantity: z
    .string()
    .trim()
    .refine(
      isPositiveQuantity,
      "Enter a positive quantity (up to 3 decimal places).",
    ),
});

export const stockTransferSchema = z
  .object({
    transfer_date: z
      .string()
      .trim()
      .regex(DATE_REGEX, "Use YYYY-MM-DD format."),
    from_warehouse_id: z.string().trim().min(1, "Select the source godown."),
    to_warehouse_id: z.string().trim().min(1, "Select the destination godown."),
    notes: z
      .string()
      .trim()
      .max(500, "Notes must be 500 characters or fewer.")
      .optional()
      .or(z.literal("")),
    lines: z.array(stockTransferLineSchema).min(1, "Add at least one item."),
  })
  .refine(
    (data) =>
      data.from_warehouse_id.trim() !== data.to_warehouse_id.trim() ||
      data.from_warehouse_id.trim() === "",
    {
      path: ["to_warehouse_id"],
      message: "Choose a different destination godown.",
    },
  );

export type StockTransferFormValues = z.infer<typeof stockTransferSchema>;

export const ADJUSTMENT_REASON_PRESETS = [
  "Count correction",
  "Damaged goods",
  "Shrinkage / loss",
  "Sample / internal use",
  "Expired stock",
  "Other",
] as const;
