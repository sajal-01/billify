// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { z } from "zod";

const MONEY_REGEX = /^(0|[1-9]\d*)(\.\d{1,2})?$/;
const HSN_REGEX = /^\d{4,8}$/;
const BARCODE_REGEX = /^[\x20-\x7E]{1,64}$/;
const UNIT_REGEX = /^[A-Z0-9]{2,8}$/;

export const itemFormSchema = z
  .object({
    name: z.string().trim().min(1, "Item name is required."),
    sku: z.string().trim().optional().or(z.literal("")),
    hsn_sac_id: z.string().trim().optional().or(z.literal("")),
    unit_code: z.string().trim().min(2, "Unit is required."),
    tax_rate_id: z.string().trim().optional().or(z.literal("")),
    sale_price: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || MONEY_REGEX.test(v),
        "Enter a valid decimal amount (e.g. 250.00).",
      ),
    purchase_price: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || MONEY_REGEX.test(v),
        "Enter a valid decimal amount (e.g. 180.00).",
      ),
    is_service: z.boolean(),
    track_stock: z.boolean(),
    reorder_level: z
      .number()
      .int()
      .min(0, "Reorder level cannot be negative.")
      .optional(),
    tax_inclusive: z.boolean(),
    category: z.string().trim().max(80, "Category is too long.").optional(),
    brand: z.string().trim().max(80, "Brand is too long.").optional(),
    mrp: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || MONEY_REGEX.test(v),
        "Enter a valid decimal amount (e.g. 599.00).",
      )
      .optional(),
    mrp_inclusive: z.boolean().optional(),
    alternate_units: z
      .array(
        z.object({
          unit_code: z.string().trim(),
          conversion_ratio_thousandths: z
            .number()
            .int()
            .positive("Conversion ratio must be greater than zero."),
        }),
      )
      .max(2, "An item supports at most two alternate units.")
      .optional(),
    barcodes: z
      .array(
        z.object({
          barcode: z
            .string()
            .trim()
            .regex(BARCODE_REGEX, "Barcode must be 1–64 characters."),
        }),
      )
      .optional(),
  })
  .superRefine((data, ctx) => {
    if (data.is_service && data.track_stock) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["track_stock"],
        message: "Services cannot track physical stock.",
      });
    }
    const seenUnits = new Set<string>();
    data.alternate_units?.forEach((alt, index) => {
      const code = alt.unit_code.trim().toUpperCase();
      if (!code) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["alternate_units", index, "unit_code"],
          message: "Select an alternate unit.",
        });
        return;
      }
      if (code === data.unit_code.trim().toUpperCase()) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["alternate_units", index, "unit_code"],
          message: "The base unit cannot also be an alternate.",
        });
      }
      if (seenUnits.has(code)) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["alternate_units", index, "unit_code"],
          message: "Duplicate alternate unit.",
        });
      }
      seenUnits.add(code);
    });
    const seenBarcodes = new Set<string>();
    data.barcodes?.forEach((entry, index) => {
      const code = entry.barcode.trim();
      if (seenBarcodes.has(code)) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["barcodes", index, "barcode"],
          message: "Duplicate barcode.",
        });
      }
      seenBarcodes.add(code);
    });
  });

export const hsnCreateSchema = z.object({
  code: z
    .string()
    .trim()
    .regex(HSN_REGEX, "HSN/SAC code must be 4 to 8 digits."),
  description: z.string().trim().min(1, "Description is required."),
  item_type: z.enum(["goods", "services"]),
  default_rate_id: z.string().trim().optional().or(z.literal("")),
});

export const unitCreateSchema = z.object({
  code: z
    .string()
    .trim()
    .transform((v) => v.toUpperCase())
    .refine(
      (v) => UNIT_REGEX.test(v),
      "Unit code must be 2–8 uppercase alphanumeric characters.",
    ),
  description: z.string().trim().min(1, "Unit description is required."),
});

export type ItemFormValues = z.infer<typeof itemFormSchema>;
export type HsnCreateValues = z.infer<typeof hsnCreateSchema>;
export type UnitCreateValues = z.infer<typeof unitCreateSchema>;
