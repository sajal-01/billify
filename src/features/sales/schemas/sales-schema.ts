// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { z } from "zod";

const DATE_REGEX = /^\d{4}-\d{2}-\d{2}$/;
const QTY_REGEX = /^(0|[1-9]\d*)(\.\d{1,3})?$/;
const MONEY_REGEX = /^(0|[1-9]\d*)(\.\d{1,2})?$/;
const PCT_REGEX = /^(0|[1-9]\d*)(\.\d{1,2})?$/;

/**
 * Pure integer string conversion from percentage text (e.g. "12.5" -> 1250 bps).
 * Uses decimal string splitting and integer arithmetic only.
 */
export function percentStringToBps(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return 0;
  if (!PCT_REGEX.test(trimmed)) return null;
  const [whole = "0", frac = ""] = trimmed.split(".");
  const padded = frac.padEnd(2, "0");
  const bps = parseInt(whole, 10) * 100 + parseInt(padded, 10);
  if (bps < 0 || bps > 10_000) return null;
  return bps;
}

export function bpsToPercentString(bps: number): string {
  const whole = Math.floor(bps / 100);
  const rem = bps % 100;
  return rem === 0 ? String(whole) : `${whole}.${String(rem).padStart(2, "0")}`;
}

export const salesDocTypes = [
  "sales_invoice",
  "proforma_invoice",
  "quotation",
  "delivery_challan",
  "credit_note",
  "debit_note",
] as const;

export const buyerTypes = [
  "registered",
  "unregistered",
  "export_with_payment",
  "export_without_payment",
  "sez_with_payment",
  "sez_without_payment",
] as const;

export const discountKinds = ["none", "percent", "amount"] as const;

export const taxTreatments = [
  "taxable",
  "exempt",
  "nil_rated",
  "zero_rated",
  "non_gst",
] as const;

export const salesLineFormSchema = z
  .object({
    item_id: z.string().trim().min(1, "Select an item."),
    item_name: z.string(),
    hsn_sac: z.string(),
    unit_code: z.string(),
    gst_rate_bps: z.number().int().min(0),
    cess_bps: z.number().int().min(0),
    quantity: z
      .string()
      .trim()
      .refine(
        (v) => QTY_REGEX.test(v) && /[1-9]/.test(v),
        "Quantity must be greater than 0 (max 3 decimals).",
      ),
    unit_price: z
      .string()
      .trim()
      .refine(
        (v) => MONEY_REGEX.test(v),
        "Enter a valid decimal price (e.g. 100.00).",
      ),
    discount_kind: z.enum(discountKinds),
    discount_value: z.string().trim(),
    tax_inclusive: z.boolean(),
    treatment: z.enum(taxTreatments),
  })
  .superRefine((line, ctx) => {
    if (line.discount_kind === "percent") {
      if (percentStringToBps(line.discount_value) === null) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["discount_value"],
          message: "Discount % must be between 0 and 100.",
        });
      }
    } else if (line.discount_kind === "amount") {
      if (!MONEY_REGEX.test(line.discount_value || "0")) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["discount_value"],
          message: "Enter a valid decimal discount amount.",
        });
      }
    }
  });

export const salesInvoiceFormSchema = z
  .object({
    doc_type: z.enum(salesDocTypes),
    linked_invoice_id: z.string().trim().optional().or(z.literal("")),
    note_reason: z.string().trim().optional().or(z.literal("")),
    doc_date: z
      .string()
      .trim()
      .regex(DATE_REGEX, "Use YYYY-MM-DD format."),
    due_date: z
      .string()
      .trim()
      .refine((v) => v === "" || DATE_REGEX.test(v), "Use YYYY-MM-DD format."),
    party_id: z.string().trim().min(1, "Select a customer/party."),
    buyer_type: z.enum(buyerTypes),
    place_of_supply_state_code: z
      .string()
      .trim()
      .regex(/^\d{2}$/, "Select a place of supply state."),
    is_reverse_charge: z.boolean(),
    round_off_enabled: z.boolean(),
    invoice_discount_pct: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || percentStringToBps(v) !== null,
        "Invoice discount % must be between 0 and 100.",
      ),
    notes: z.string().trim().optional().or(z.literal("")),
    lines: z
      .array(salesLineFormSchema)
      .min(1, "Add at least one line item."),
  })
  .superRefine((data, ctx) => {
    if (
      data.due_date &&
      DATE_REGEX.test(data.due_date) &&
      DATE_REGEX.test(data.doc_date) &&
      data.due_date < data.doc_date
    ) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["due_date"],
        message: "Due date cannot be earlier than document date.",
      });
    }
    if (
      (data.doc_type === "credit_note" || data.doc_type === "debit_note") &&
      !data.linked_invoice_id?.trim()
    ) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["linked_invoice_id"],
        message: "Select the original issued invoice.",
      });
    }
  });

export type SalesLineFormValues = z.infer<typeof salesLineFormSchema>;
export type SalesInvoiceFormValues = z.infer<typeof salesInvoiceFormSchema>;
