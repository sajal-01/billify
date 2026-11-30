// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { z } from "zod";

const DATE_REGEX = /^\d{4}-\d{2}-\d{2}$/;
const MONEY_REGEX = /^(0|[1-9]\d*)(\.\d{1,2})?$/;

export const paymentTypes = ["receipt", "payment"] as const;
export const paymentModes = [
  "cash",
  "bank",
  "upi",
  "cheque",
  "card",
  "other",
] as const;

/**
 * Pure integer string parser converting ungrouped rupee decimal strings to integer paise.
 */
export function decimalRupeesToPaise(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return 0;
  if (!MONEY_REGEX.test(trimmed)) return null;
  const [whole = "0", frac = ""] = trimmed.split(".");
  const padded = frac.padEnd(2, "0");
  return parseInt(whole, 10) * 100 + parseInt(padded, 10);
}

export function paiseToDecimalRupees(paise: number): string {
  const sign = paise < 0 ? "-" : "";
  const abs = Math.abs(paise);
  const whole = Math.floor(abs / 100);
  const rem = abs % 100;
  return `${sign}${whole}.${String(rem).padStart(2, "0")}`;
}

export const paymentAllocationRowSchema = z.object({
  invoice_id: z.string().trim().min(1),
  doc_number: z.string(),
  doc_date: z.string(),
  outstanding_amount: z.string(),
  selected: z.boolean(),
  cash_amount: z
    .string()
    .trim()
    .refine(
      (v) => v === "" || decimalRupeesToPaise(v) !== null,
      "Enter a valid cash amount.",
    ),
  tds_amount: z
    .string()
    .trim()
    .refine(
      (v) => v === "" || decimalRupeesToPaise(v) !== null,
      "Enter a valid TDS amount.",
    ),
  discount_allowed: z
    .string()
    .trim()
    .refine(
      (v) => v === "" || decimalRupeesToPaise(v) !== null,
      "Enter a valid discount amount.",
    ),
});

export const recordPaymentFormSchema = z
  .object({
    payment_type: z.enum(paymentTypes),
    party_id: z.string().trim().min(1, "Select a party."),
    payment_date: z.string().trim().regex(DATE_REGEX, "Use YYYY-MM-DD format."),
    mode: z.enum(paymentModes),
    amount: z
      .string()
      .trim()
      .refine((v) => {
        const paise = decimalRupeesToPaise(v);
        return v !== "" && paise !== null && paise > 0;
      }, "Payment amount must be greater than zero."),
    reference: z.string().trim().optional().or(z.literal("")),
    bank_account: z.string().trim().optional().or(z.literal("")),
    cheque_number: z.string().trim().optional().or(z.literal("")),
    cheque_date: z
      .string()
      .trim()
      .refine((v) => v === "" || DATE_REGEX.test(v), "Use YYYY-MM-DD format."),
    notes: z.string().trim().optional().or(z.literal("")),
    allocations: z.array(paymentAllocationRowSchema),
  })
  .superRefine((data, ctx) => {
    const totalPaymentPaise = decimalRupeesToPaise(data.amount) ?? 0;
    let allocatedCashPaise = 0;

    data.allocations.forEach((row, idx) => {
      if (!row.selected) return;
      const cash = decimalRupeesToPaise(row.cash_amount) ?? 0;
      const tds = decimalRupeesToPaise(row.tds_amount) ?? 0;
      const disc = decimalRupeesToPaise(row.discount_allowed) ?? 0;
      const due = decimalRupeesToPaise(row.outstanding_amount) ?? 0;

      if (cash + tds + disc <= 0) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["allocations", idx, "cash_amount"],
          message: "Allocated settlement must exceed 0.",
        });
      }
      if (cash + tds + disc > due) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["allocations", idx, "cash_amount"],
          message: "Allocation exceeds invoice outstanding due.",
        });
      }
      allocatedCashPaise += cash;
    });

    if (allocatedCashPaise > totalPaymentPaise) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["amount"],
        message: "Total cash allocated exceeds payment amount.",
      });
    }
  });

export type PaymentAllocationRowValues = z.infer<
  typeof paymentAllocationRowSchema
>;
export type RecordPaymentFormValues = z.infer<typeof recordPaymentFormSchema>;
