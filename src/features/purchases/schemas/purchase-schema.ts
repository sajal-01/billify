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
import type { CommercialDetailsDto_Deserialize } from "@/types/generated/bindings";

const DATE_REGEX = /^\d{4}-\d{2}-\d{2}$/;
const WHOLE_NUMBER_REGEX = /^\d+$/;

function isValidIsoDate(raw: string): boolean {
  const match = DATE_REGEX.exec(raw);
  if (!match) return false;
  const year = parseInt(raw.slice(0, 4), 10);
  const month = parseInt(raw.slice(5, 7), 10);
  const day = parseInt(raw.slice(8, 10), 10);
  const parsed = new Date(Date.UTC(year, month - 1, day));
  return (
    parsed.getUTCFullYear() === year &&
    parsed.getUTCMonth() === month - 1 &&
    parsed.getUTCDate() === day
  );
}

const optionalDate = (message = "Use a valid date (YYYY-MM-DD).") =>
  z
    .string()
    .trim()
    .refine((v) => v === "" || isValidIsoDate(v), message);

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

export const freightPaidByOptions = ["", "vendor", "buyer"] as const;

export const purchaseLineFormSchema = salesLineFormSchema
  .extend({
    itc_eligibility: z.enum(itcEligibilities),
    itc_reason: z.string().trim(),
    vendor_part_code: z
      .string()
      .trim()
      .max(64, "Vendor part code must be 64 characters or fewer."),
    required_by_date: optionalDate(),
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
    /** Optional godown; empty lets the backend resolve the default godown. */
    warehouse_id: z.string().trim().optional().or(z.literal("")),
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
    delivery_location: z.string().trim().max(200),
    expected_delivery_date: optionalDate(),
    vendor_quote_ref: z.string().trim().max(64),
    vendor_quote_date: optionalDate(),
    indent_no: z.string().trim().max(64),
    cost_centre: z.string().trim().max(120),
    advance_percent: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || percentStringToBps(v) !== null,
        "Advance % must be between 0 and 100.",
      ),
    net_days: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || WHOLE_NUMBER_REGEX.test(v),
        "Net days must be a whole number (0 or more).",
      ),
    freight_paid_by: z.enum(freightPaidByOptions),
    packing_terms: z.string().trim().max(500),
    insurance_terms: z.string().trim().max(500),
    quality_requirements: z.string().trim().max(1000),
    test_certificate_required: z.boolean(),
    approved_by: z.string().trim().max(120),
    approved_on: optionalDate(),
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
    if (
      doc.doc_type === "purchase_order" &&
      doc.expected_delivery_date &&
      isValidIsoDate(doc.expected_delivery_date) &&
      isValidIsoDate(doc.bill_date) &&
      doc.expected_delivery_date < doc.bill_date
    ) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["expected_delivery_date"],
        message: "Expected delivery date cannot be earlier than the PO date.",
      });
    }
  });

export type PurchaseLineFormValues = z.infer<typeof purchaseLineFormSchema>;
export type PurchaseBillFormValues = z.infer<typeof purchaseBillFormSchema>;

function nullableTrimmed(value: string | undefined): string | null {
  const trimmed = (value ?? "").trim();
  return trimmed ? trimmed : null;
}

/**
 * Pure form -> DTO mapping for the purchase-order procurement fields.
 * Kept free of React and IPC so the shape and the decimal-string rules can be
 * unit-tested. Money and percentages cross IPC as decimal strings.
 */
export function purchaseOrderCommercialDetails(
  data: PurchaseBillFormValues,
  workflowStatus = "draft",
): CommercialDetailsDto_Deserialize {
  const netDaysRaw = data.net_days.trim();
  const details: CommercialDetailsDto_Deserialize = {
    workflow_status: workflowStatus,
    advance_requested: "",
    advance_requested_percent: "",
    early_pay_discount_percent: "",
    revision: 0,
    lock_quoted_prices: false,
    consignment_value: "0.00",
    advance_percent: data.advance_percent.trim(),
    net_days: netDaysRaw ? parseInt(netDaysRaw, 10) : null,
    test_certificate_required: data.test_certificate_required,
    delivery_location: nullableTrimmed(data.delivery_location),
    expected_delivery_date: nullableTrimmed(data.expected_delivery_date),
    vendor_quote_ref: nullableTrimmed(data.vendor_quote_ref),
    vendor_quote_date: nullableTrimmed(data.vendor_quote_date),
    indent_no: nullableTrimmed(data.indent_no),
    cost_centre: nullableTrimmed(data.cost_centre),
    freight_paid_by: nullableTrimmed(data.freight_paid_by),
    packing_terms: nullableTrimmed(data.packing_terms),
    insurance_terms: nullableTrimmed(data.insurance_terms),
    quality_requirements: nullableTrimmed(data.quality_requirements),
    po_lines: [],
  };
  const approvedBy = data.approved_by.trim();
  if (approvedBy) details.approved_by = approvedBy;
  const approvedOn = data.approved_on.trim();
  if (approvedOn) details.approved_on = approvedOn;
  return details;
}
