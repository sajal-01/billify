// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { z } from "zod";
import { isValidGstin } from "@/features/setup/schemas/setup-schema";
import {
  CONSTRUCTION_BILL_TYPES,
  CONSTRUCTION_GROUP_KINDS,
  CONSTRUCTION_ROLE_PRESETS,
  exceedsContract,
} from "@/features/sales/lib/construction";

const DATE_REGEX = /^\d{4}-\d{2}-\d{2}$/;
const QTY_REGEX = /^(0|[1-9]\d*)(\.\d{1,3})?$/;
const MONEY_REGEX = /^(0|[1-9]\d*)(\.\d{1,2})?$/;
const PCT_REGEX = /^(0|[1-9]\d*)(\.\d{1,2})?$/;
const STATE_REGEX = /^\d{2}$/;

export const constructionBillTypes = CONSTRUCTION_BILL_TYPES;
export const constructionGroupKinds = CONSTRUCTION_GROUP_KINDS;
export const constructionRolePresets = CONSTRUCTION_ROLE_PRESETS.map(
  (preset) => preset.id,
);

export function emptyConstructionFormValues() {
  return {
    active: false,
    project_id: "",
    work_order_id: "",
    bill_type: "running" as const,
    bill_period_from: "",
    bill_period_to: "",
    role_preset: "" as const,
    retention_percent: "",
    advance_recovery_amount: "",
    other_deduction_amount: "",
    other_deduction_label: "",
    labour_cess_percent: "",
    tds_info_amount: "",
    lines: [] as Array<{
      group_id: string;
      boq_item_no: string;
      contract_qty: string;
      previous_qty: string;
      this_bill_qty: string;
      cumulative_qty: string;
      percent_complete: string;
      is_variation: boolean;
    }>,
    groups: [] as Array<{
      id: string;
      group_kind: (typeof constructionGroupKinds)[number];
      label: string;
      default_sac: string;
      default_rate: string;
      sort_order: number;
    }>,
  };
}

function exactGrossPaise(quantity: string, unitPrice: string): bigint {
  if (!QTY_REGEX.test(quantity.trim()) || !MONEY_REGEX.test(unitPrice.trim())) {
    return 0n;
  }
  const [qw = "0", qf = ""] = quantity.trim().split(".");
  const [pw = "0", pf = ""] = unitPrice.trim().split(".");
  const qty = BigInt(qw) * 1000n + BigInt(qf.padEnd(3, "0").slice(0, 3));
  const price = BigInt(pw) * 100n + BigInt(pf.padEnd(2, "0").slice(0, 2));
  return (qty * price) / 1000n;
}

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
  "sales_order",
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

export const supplyTypes = [
  "b2b",
  "b2c",
  "sez",
  "export",
  "deemed_export",
  "nil_rated",
] as const;

export const paymentModes = [
  "cash",
  "upi",
  "cheque",
  "neft_rtgs",
  "credit",
] as const;

export const discountKinds = ["none", "percent", "amount"] as const;

export const taxTreatments = [
  "taxable",
  "exempt",
  "nil_rated",
  "zero_rated",
  "non_gst",
] as const;

export const proformaPurposes = [
  "advance_request",
  "full_prepayment",
  "export_customs",
  "internal_approval",
  "credit_support",
] as const;

export const deliveryBases = [
  "ex_works",
  "for_destination",
  "freight_extra",
  "other",
] as const;

export const gstBases = ["extra", "inclusive"] as const;

export const challanPurposeValues = [
  "supply_invoice_to_follow",
  "job_work_out",
  "job_work_in",
  "stock_transfer",
  "on_approval",
  "sales_return",
  "other",
] as const;

export const consigneeTypes = ["party", "warehouse", "job_worker"] as const;

/** Document types that carry a commercial details row. */
export const commercialDocTypes = [
  "proforma_invoice",
  "quotation",
  "delivery_challan",
] as const;

const optionalDate = z
  .string()
  .trim()
  .refine((v) => v === "" || DATE_REGEX.test(v), "Use YYYY-MM-DD format.")
  .optional();

const optionalMoney = z
  .string()
  .trim()
  .refine(
    (v) => v === "" || MONEY_REGEX.test(v),
    "Enter a valid amount (e.g. 1000.00).",
  )
  .optional();

const optionalPercent = z
  .string()
  .trim()
  .refine(
    (v) => v === "" || percentStringToBps(v) !== null,
    "Enter a percentage between 0 and 100.",
  )
  .optional();

const optionalWeight = z
  .string()
  .trim()
  .refine(
    (v) => v === "" || MONEY_REGEX.test(v),
    "Enter a valid weight (max 2 decimals).",
  )
  .optional();

const optionalWholeNumber = z
  .string()
  .trim()
  .refine(
    (v) => v === "" || /^\d+$/.test(v),
    "Enter a whole number.",
  )
  .optional();

export const salesLineFormSchema = z
  .object({
    item_id: z.string().trim().min(1, "Select an item."),
    item_name: z.string(),
    hsn_sac: z.string(),
    unit_code: z.string(),
    unit_options: z
      .array(
        z.object({
          unit_code: z.string(),
          unit_description: z.string().optional(),
          conversion_ratio_thousandths: z.number().int().positive(),
        }),
      )
      .optional(),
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
    /** Scheme steps resolved by Rust, applied before the typed discount. */
    scheme_discount_steps: z
      .array(
        z.object({
          kind: z.enum(["percent_bps", "amount_paise"]),
          value: z.number().int().min(0),
        }),
      )
      .optional(),
    /**
     * True when the line was priced by `resolve_prices` rather than typed, so
     * Rust may re-resolve a list price at save time. Scratch only, never sent.
     */
    price_resolved: z.boolean().optional(),
    /** Why the line is priced as it is, echoed from `resolve_prices`. */
    price_source: z.string().trim().optional().or(z.literal("")),
    price_list_label: z.string().trim().optional().or(z.literal("")),
    scheme_label: z.string().trim().optional().or(z.literal("")),
    scheme_gst_unconfirmed: z.boolean().optional(),
    tax_inclusive: z.boolean(),
    treatment: z.enum(taxTreatments),
    is_service: z.boolean(),
    is_optional: z.boolean().optional(),
    packages: optionalWholeNumber,
    gross_weight: optionalWeight,
    net_weight: optionalWeight,
    /** Variant attributes shown beside the item name on a grid-entered line. */
    variant_label: z.string().trim().optional().or(z.literal("")),
    batch_no: z.string().trim().optional().or(z.literal("")),
    serial_no: z.string().trim().optional().or(z.literal("")),
    expiry_date: optionalDate,
    condition_note: z.string().trim().optional().or(z.literal("")),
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

export const transportModes = ["road", "rail", "air", "ship"] as const;
export const vehicleTypes = ["regular", "over_dimensional"] as const;
export const transportDocTypes = ["lr", "rr", "awb", "bl"] as const;

export const invoiceTransportFormSchema = z.object({
  transporter_name: z.string().trim().optional().or(z.literal("")),
  transporter_id: z.string().trim().optional().or(z.literal("")),
  transport_mode: z.enum(transportModes).or(z.literal("")),
  vehicle_no: z.string().trim().optional().or(z.literal("")),
  vehicle_type: z.enum(vehicleTypes).or(z.literal("")),
  driver_name: z.string().trim().optional().or(z.literal("")),
  driver_mobile: z.string().trim().optional().or(z.literal("")),
  transport_doc_type: z.enum(transportDocTypes).or(z.literal("")),
  transport_doc_no: z.string().trim().optional().or(z.literal("")),
  transport_doc_date: z
    .string()
    .trim()
    .refine((v) => v === "" || DATE_REGEX.test(v), "Use YYYY-MM-DD format."),
  dispatch_from: z.string().trim().optional().or(z.literal("")),
  destination: z.string().trim().optional().or(z.literal("")),
  eway_bill_no: z.string().trim().optional().or(z.literal("")),
  eway_bill_valid_until: z
    .string()
    .trim()
    .refine((v) => v === "" || DATE_REGEX.test(v), "Use YYYY-MM-DD format."),
  supplier_ref: z.string().trim().optional().or(z.literal("")),
  other_ref: z.string().trim().optional().or(z.literal("")),
  distance_km: z
    .string()
    .trim()
    .refine(
      (v) => v === "" || /^\d+$/.test(v),
      "Enter distance as a whole number of kilometres.",
    ),
});

export const constructionGroupFormSchema = z.object({
  id: z.string(),
  group_kind: z.enum(constructionGroupKinds),
  label: z.string().trim().min(1, "Every group needs a label."),
  default_sac: z.string().trim().optional().or(z.literal("")),
  default_rate: z
    .string()
    .trim()
    .refine(
      (v) => v === "" || MONEY_REGEX.test(v),
      "Enter a valid group rate (e.g. 100.00).",
    ),
  sort_order: z.number().int().min(0),
});

export const constructionLineFormSchema = z.object({
  group_id: z.string().optional().or(z.literal("")),
  boq_item_no: z.string().trim().optional().or(z.literal("")),
  contract_qty: z
    .string()
    .trim()
    .refine(
      (v) => v === "" || QTY_REGEX.test(v),
      "Contract quantity must be 0 or more (max 3 decimals).",
    )
    .optional()
    .or(z.literal("")),
  previous_qty: z.string().optional().or(z.literal("")),
  this_bill_qty: z
    .string()
    .trim()
    .refine(
      (v) => v === "" || QTY_REGEX.test(v),
      "This-bill quantity must be 0 or more (max 3 decimals).",
    )
    .optional()
    .or(z.literal("")),
  cumulative_qty: z.string().optional().or(z.literal("")),
  percent_complete: z.string().optional().or(z.literal("")),
  is_variation: z.boolean(),
});

export const constructionFormSchema = z
  .object({
    /** True only while the construction layout/mode is active. */
    active: z.boolean(),
    project_id: z.string().trim().optional().or(z.literal("")),
    work_order_id: z.string().trim().optional().or(z.literal("")),
    bill_type: z.enum(constructionBillTypes),
    bill_period_from: z
      .string()
      .trim()
      .refine((v) => v === "" || DATE_REGEX.test(v), "Use YYYY-MM-DD format."),
    bill_period_to: z
      .string()
      .trim()
      .refine((v) => v === "" || DATE_REGEX.test(v), "Use YYYY-MM-DD format."),
    role_preset: z.enum(constructionRolePresets).or(z.literal("")),
    retention_percent: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || percentStringToBps(v) !== null,
        "Retention % must be between 0 and 100.",
      ),
    advance_recovery_amount: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || MONEY_REGEX.test(v),
        "Enter a valid advance recovery amount.",
      ),
    other_deduction_amount: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || MONEY_REGEX.test(v),
        "Enter a valid deduction amount.",
      ),
    other_deduction_label: z.string().trim().optional().or(z.literal("")),
    labour_cess_percent: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || percentStringToBps(v) !== null,
        "Labour cess % must be between 0 and 100.",
      ),
    tds_info_amount: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || MONEY_REGEX.test(v),
        "Enter a valid TDS information amount.",
      ),
    groups: z.array(constructionGroupFormSchema),
    lines: z.array(constructionLineFormSchema),
  })
  .superRefine((data, ctx) => {
    if (!data.active) return;
    if (!data.project_id?.trim()) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["project_id"],
        message: "Select a project for this construction bill.",
      });
    }
    if (!data.work_order_id?.trim()) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["work_order_id"],
        message: "Select a work order for this construction bill.",
      });
    }
    if (
      data.bill_period_from &&
      data.bill_period_to &&
      DATE_REGEX.test(data.bill_period_from) &&
      DATE_REGEX.test(data.bill_period_to) &&
      data.bill_period_to < data.bill_period_from
    ) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["bill_period_to"],
        message: "Bill period end cannot be earlier than the start.",
      });
    }
  });

export const salesInvoiceFormSchema = z
  .object({
    doc_type: z.enum(salesDocTypes),
    salesman_id: z.string().trim().optional().or(z.literal("")),
    cost_centre_id: z.string().trim().optional().or(z.literal("")),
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
    /** Optional godown; empty lets the backend resolve the default godown. */
    warehouse_id: z.string().trim().optional().or(z.literal("")),
    party_id: z.string().trim().min(1, "Select a customer/party."),
    buyer_type: z.enum(buyerTypes),
    supply_type: z.enum(supplyTypes),
    buyer_gstin: z.string().trim().optional().or(z.literal("")),
    buyer_state_code: z.string().trim().optional().or(z.literal("")),
    place_of_supply_state_code: z
      .string()
      .trim()
      .regex(/^\d{2}$/, "Select a place of supply state."),
    place_of_supply_reason: z.string().trim().optional().or(z.literal("")),
    customer_po_no: z
      .string()
      .trim()
      .max(30, "Customer PO number must be 30 characters or fewer.")
      .optional()
      .or(z.literal("")),
    customer_po_date: z
      .string()
      .trim()
      .refine((v) => v === "" || DATE_REGEX.test(v), "Use YYYY-MM-DD format."),
    challan_ref: z.string().trim().optional().or(z.literal("")),
    payment_mode: z.enum(paymentModes).or(z.literal("")),
    received_now: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || MONEY_REGEX.test(v),
        "Enter a valid received amount (e.g. 1000.00).",
      ),
    declaration_text: z.string().trim().optional().or(z.literal("")),
    jurisdiction_text: z.string().trim().optional().or(z.literal("")),
    cheque_note: z.string().trim().optional().or(z.literal("")),
    transport: invoiceTransportFormSchema,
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
    // Commercial details for proforma / quotation / delivery challan.
    valid_until: optionalDate,
    purpose: z.enum(proformaPurposes).or(z.literal("")).optional(),
    reference_quotation_id: z.string().trim().optional().or(z.literal("")),
    reference_text: z.string().trim().optional().or(z.literal("")),
    advance_requested: optionalMoney,
    advance_requested_percent: optionalPercent,
    advance_due_date: optionalDate,
    early_pay_discount_percent: optionalPercent,
    early_pay_within_days: optionalWholeNumber,
    lock_quoted_prices: z.boolean().optional(),
    enquiry_ref: z.string().trim().optional().or(z.literal("")),
    enquiry_date: optionalDate,
    kind_attention: z.string().trim().optional().or(z.literal("")),
    subject: z.string().trim().optional().or(z.literal("")),
    project_name: z.string().trim().optional().or(z.literal("")),
    delivery_time: z.string().trim().optional().or(z.literal("")),
    delivery_basis: z.enum(deliveryBases).or(z.literal("")).optional(),
    payment_terms_text: z.string().trim().optional().or(z.literal("")),
    gst_basis: z.enum(gstBases).or(z.literal("")).optional(),
    warranty_text: z.string().trim().optional().or(z.literal("")),
    inclusions_text: z.string().trim().optional().or(z.literal("")),
    exclusions_text: z.string().trim().optional().or(z.literal("")),
    challan_purpose: z.enum(challanPurposeValues).or(z.literal("")).optional(),
    consignee_type: z.enum(consigneeTypes).or(z.literal("")).optional(),
    ship_from_address: z.string().trim().optional().or(z.literal("")),
    ship_to_address: z.string().trim().optional().or(z.literal("")),
    reference_doc: z.string().trim().optional().or(z.literal("")),
    expected_return_date: optionalDate,
    packages: optionalWholeNumber,
    gross_weight: optionalWeight,
    net_weight: optionalWeight,
    construction: constructionFormSchema,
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

    if (data.doc_type === "proforma_invoice") {
      if (!(data.valid_until ?? "").trim()) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["valid_until"],
          message: "Choose the date this proforma is valid until.",
        });
      }
      if (!data.purpose) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["purpose"],
          message: "Select the proforma purpose.",
        });
      }
      const advancePercent = (data.advance_requested_percent ?? "").trim();
      if (advancePercent && percentStringToBps(advancePercent) === null) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["advance_requested_percent"],
          message: "Advance percentage must be between 0 and 100.",
        });
      }
      const earlyPayPercent = (data.early_pay_discount_percent ?? "").trim();
      if (earlyPayPercent && percentStringToBps(earlyPayPercent) === null) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["early_pay_discount_percent"],
          message: "Early-pay discount must be between 0 and 100.",
        });
      }
    }

    if (data.doc_type === "quotation" && !(data.valid_until ?? "").trim()) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["valid_until"],
        message: "Choose the date this quotation is valid until.",
      });
    }

    if (data.doc_type === "delivery_challan") {
      if (!data.challan_purpose) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["challan_purpose"],
          message: "Select the challan purpose.",
        });
      }
      if (
        data.challan_purpose === "job_work_out" ||
        data.challan_purpose === "on_approval"
      ) {
        const expectedReturn = (data.expected_return_date ?? "").trim();
        if (!expectedReturn) {
          ctx.addIssue({
            code: z.ZodIssueCode.custom,
            path: ["expected_return_date"],
            message:
              "This purpose is returnable. Add the expected return date.",
          });
        } else if (!DATE_REGEX.test(expectedReturn)) {
          ctx.addIssue({
            code: z.ZodIssueCode.custom,
            path: ["expected_return_date"],
            message: "Use YYYY-MM-DD format for the expected return date.",
          });
        }
      }
      if (data.challan_purpose === "stock_transfer") {
        if (!(data.ship_from_address ?? "").trim()) {
          ctx.addIssue({
            code: z.ZodIssueCode.custom,
            path: ["ship_from_address"],
            message: "A stock transfer needs the dispatch (ship-from) address.",
          });
        }
        if (!(data.ship_to_address ?? "").trim()) {
          ctx.addIssue({
            code: z.ZodIssueCode.custom,
            path: ["ship_to_address"],
            message:
              "A stock transfer needs the destination (ship-to) address.",
          });
        }
      }
    }

    const buyerTypeMatches =
      data.supply_type === "b2b" || data.supply_type === "deemed_export"
        ? data.buyer_type === "registered"
        : data.supply_type === "b2c"
          ? data.buyer_type === "unregistered"
          : data.supply_type === "sez"
            ? data.buyer_type.startsWith("sez_")
            : data.supply_type === "export"
              ? data.buyer_type.startsWith("export_")
              : data.buyer_type === "registered" ||
                data.buyer_type === "unregistered";
    if (!buyerTypeMatches) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["supply_type"],
        message: "Supply type and buyer GST status do not match.",
      });
    }

    const buyerGstin = (data.buyer_gstin ?? "").trim().toUpperCase();
    if (
      (data.supply_type === "b2b" ||
        data.supply_type === "deemed_export") &&
      !isValidGstin(buyerGstin)
    ) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["buyer_gstin"],
        message: "A B2B or deemed-export invoice requires a valid buyer GSTIN.",
      });
    }

    if (data.supply_type === "b2c") {
      const grossPaise = data.lines.reduce(
        (total, line) => total + exactGrossPaise(line.quantity, line.unit_price),
        0n,
      );
      if (grossPaise >= 5_000_000n && !STATE_REGEX.test(data.buyer_state_code ?? "")) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["buyer_state_code"],
          message:
            "A B2C invoice of ₹50,000 or more requires the buyer's state and state code.",
        });
      }
    }

    const buyerState = (data.buyer_state_code ?? "").trim();
    if (
      buyerState &&
      STATE_REGEX.test(buyerState) &&
      data.place_of_supply_state_code !== buyerState &&
      !data.place_of_supply_reason?.trim()
    ) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["place_of_supply_reason"],
        message:
          "Explain why the place of supply differs from the buyer's billing state.",
      });
    }

    if (
      data.construction?.active &&
      data.construction.bill_type === "running"
    ) {
      data.construction.lines.forEach((line, index) => {
        const thisBill =
          line.this_bill_qty?.trim() || data.lines[index]?.quantity || "0";
        if (
          exceedsContract(
            line.previous_qty ?? "0",
            thisBill,
            line.contract_qty,
            line.is_variation,
          )
        ) {
          ctx.addIssue({
            code: z.ZodIssueCode.custom,
            path: ["construction", "lines", index, "this_bill_qty"],
            message:
              "Cumulative quantity exceeds the contract quantity. Flag the line as a variation or reduce the billed quantity.",
          });
        }
      });
    }

    const received = data.received_now.trim();
    if (received && received !== "0" && received !== "0.00") {
      if (!data.payment_mode || data.payment_mode === "credit") {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["payment_mode"],
          message:
            "Select a non-credit payment mode when an amount is received now.",
        });
      }
    }
  });

export type SalesLineFormValues = z.infer<typeof salesLineFormSchema>;
export type SalesInvoiceFormValues = z.infer<typeof salesInvoiceFormSchema>;
