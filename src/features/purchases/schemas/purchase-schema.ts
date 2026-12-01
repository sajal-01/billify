// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { z } from "zod";
import {
  bpsToPercentString,
  discountKinds,
  percentStringToBps,
  salesLineFormSchema,
  taxTreatments,
} from "@/features/sales/schemas/sales-schema";

const DATE_REGEX = /^\d{4}-\d{2}-\d{2}$/;

export { bpsToPercentString, discountKinds, percentStringToBps, taxTreatments };

export const purchaseDocTypes = [
  "purchase_bill",
  "purchase_order",
  "purchase_return",
] as const;

export const supplierRegistrationTypes = [
  "regular",
  "composition",
  "unregistered",
] as const;

export const itcEligibilities = [
  "eligible",
  "ineligible",
  "blocked_17_5",
] as const;

export const purchaseLineFormSchema = salesLineFormSchema
  .extend({
    itc_eligibility: z.enum(itcEligibilities),
    itc_reason: z.string().trim(),
  })
  .superRefine((line, ctx) => {
    if (
      (line.itc_eligibility === "blocked_17_5" ||
        line.itc_eligibility === "ineligible") &&
      !line.itc_reason.trim()
    ) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["itc_reason"],
        message:
          line.itc_eligibility === "blocked_17_5"
            ? "Specify Section 17(5) blocked-credit reason."
            : "Specify reason for ineligible ITC.",
      });
    }
  });

export const purchaseBillFormSchema = z
  .object({
    doc_type: z.enum(purchaseDocTypes),
    linked_bill_id: z.string().trim(),
    return_reason: z.string().trim(),
    vendor_invoice_no: z
      .string()
      .trim()
      .max(64, "Vendor invoice number must be 64 characters or fewer."),
    vendor_invoice_date: z
      .string()
      .trim()
      .regex(DATE_REGEX, "Use YYYY-MM-DD format."),
    bill_date: z
      .string()
      .trim()
      .regex(DATE_REGEX, "Use YYYY-MM-DD format."),
    due_date: z
      .string()
      .trim()
      .refine((v) => v === "" || DATE_REGEX.test(v), "Use YYYY-MM-DD format."),
    vendor_id: z.string().trim().min(1, "Select a vendor."),
    supplier_registration_type: z.enum(supplierRegistrationTypes),
    place_of_supply_state_code: z
      .string()
      .trim()
      .regex(/^\d{2}$/, "Select place of supply state."),
    is_reverse_charge: z.boolean(),
    round_off_enabled: z.boolean(),
    bill_discount_pct: z.string().trim(),
    notes: z.string().trim().max(2000),
    lines: z
      .array(purchaseLineFormSchema)
      .min(1, "Add at least one line item."),
  })
  .superRefine((doc, ctx) => {
    if (doc.doc_type !== "purchase_order" && !doc.vendor_invoice_no.trim()) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["vendor_invoice_no"],
        message: "Enter the supplier's invoice / debit note number.",
      });
    }
    if (doc.doc_type === "purchase_return" && !doc.linked_bill_id.trim()) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["linked_bill_id"],
        message: "Purchase return must link to the original purchase bill.",
      });
    }
  });

export type PurchaseLineFormValues = z.infer<typeof purchaseLineFormSchema>;
export type PurchaseBillFormValues = z.infer<typeof purchaseBillFormSchema>;
