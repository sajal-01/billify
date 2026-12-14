// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { z } from "zod";
import { validatePhoneValue } from "@/lib/phone";

const GSTIN_ALPHABET = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const PAN_REGEX = /^[A-Z]{5}[0-9]{4}[A-Z]$/;
const DATE_REGEX = /^\d{4}-\d{2}-\d{2}$/;
const PINCODE_REGEX = /^\d{6}$/;
const IFSC_REGEX = /^[A-Z]{4}0[A-Z0-9]{6}$/;

export function isValidGstinChecksum(gstin: string): boolean {
  if (gstin.length !== 15) return false;
  let sum = 0;
  for (let i = 0; i < 14; i++) {
    const cp = GSTIN_ALPHABET.indexOf(gstin[i] ?? "");
    if (cp < 0) return false;
    const factor = i % 2 === 0 ? 1 : 2;
    const product = cp * factor;
    sum += Math.floor(product / 36) + (product % 36);
  }
  const check = (36 - (sum % 36)) % 36;
  return gstin[14] === GSTIN_ALPHABET[check];
}

export function isValidGstin(raw: string): boolean {
  const gstin = raw.trim().toUpperCase();
  if (gstin.length !== 15) return false;
  const stateNum = Number(gstin.slice(0, 2));
  if (
    !Number.isInteger(stateNum) ||
    !((stateNum >= 1 && stateNum <= 38) || stateNum === 97 || stateNum === 99)
  ) {
    return false;
  }
  if (!PAN_REGEX.test(gstin.slice(2, 12))) return false;
  if (gstin[12] === "0" || !GSTIN_ALPHABET.includes(gstin[12] ?? "")) {
    return false;
  }
  if (gstin[13] !== "Z") return false;
  return isValidGstinChecksum(gstin);
}

export const registrationTypes = [
  "regular",
  "composition",
  "unregistered",
] as const;

const optionalTrimmed = z.string().trim().optional().or(z.literal(""));

export const businessProfileBaseSchema = z.object({
  legal_name: z.string().trim().min(1, "Legal name is required."),
  trade_name: optionalTrimmed,
  registration_type: z.enum(registrationTypes),
  gstin: optionalTrimmed,
  pan: optionalTrimmed,
  address_line1: optionalTrimmed,
  address_line2: optionalTrimmed,
  city: optionalTrimmed,
  state_code: z
    .string()
    .trim()
    .regex(/^\d{2}$/, "Select a valid GST state."),
  pincode: optionalTrimmed,
  phone: optionalTrimmed,
  email: optionalTrimmed,
  bank_name: optionalTrimmed,
  bank_account_no: optionalTrimmed,
  bank_ifsc: optionalTrimmed,
  bank_branch: optionalTrimmed,
  bank_upi_id: optionalTrimmed,
  invoice_terms: optionalTrimmed,
  invoice_footer: optionalTrimmed,
  einvoice_applicable: z.boolean(),
  turnover_10cr_or_more: z.boolean(),
  hsn_min_digits: z
    .number()
    .int()
    .min(4, "HSN/SAC minimum is 4 digits.")
    .max(8, "HSN/SAC maximum is 8 digits."),
});

function applyBusinessRefinements(
  data: z.infer<typeof businessProfileBaseSchema>,
  ctx: z.RefinementCtx,
) {
  const gstin = (data.gstin ?? "").trim().toUpperCase();
  const pan = (data.pan ?? "").trim().toUpperCase();
  const pincode = (data.pincode ?? "").trim();
  const email = (data.email ?? "").trim();
  const ifsc = (data.bank_ifsc ?? "").trim().toUpperCase();

  if (
    (data.registration_type === "regular" ||
      data.registration_type === "composition") &&
    !gstin
  ) {
    ctx.addIssue({
      code: z.ZodIssueCode.custom,
      path: ["gstin"],
      message: "GSTIN is required for regular and composition registrations.",
    });
  }
  if (data.registration_type === "unregistered" && gstin) {
    ctx.addIssue({
      code: z.ZodIssueCode.custom,
      path: ["gstin"],
      message: "Unregistered businesses cannot have a GSTIN.",
    });
  }
  if (gstin) {
    if (!isValidGstin(gstin)) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["gstin"],
        message: "Enter a valid 15-character GSTIN.",
      });
    } else if (data.state_code && gstin.slice(0, 2) !== data.state_code) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["gstin"],
        message: "GSTIN state code does not match selected state.",
      });
    }
  }
  if (pan) {
    if (!PAN_REGEX.test(pan)) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["pan"],
        message: "PAN must be 10 characters (AAAAA9999A).",
      });
    } else if (gstin && isValidGstin(gstin) && gstin.slice(2, 12) !== pan) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["pan"],
        message: "PAN does not match the PAN embedded in GSTIN.",
      });
    }
  }
  if (pincode && !PINCODE_REGEX.test(pincode)) {
    ctx.addIssue({
      code: z.ZodIssueCode.custom,
      path: ["pincode"],
      message: "Pincode must be 6 digits.",
    });
  }
  if (email && (/\s/.test(email) || !email.includes("@") || !email.includes("."))) {
    ctx.addIssue({
      code: z.ZodIssueCode.custom,
      path: ["email"],
      message: "Enter a valid email address.",
    });
  }
  if (ifsc && !IFSC_REGEX.test(ifsc)) {
    ctx.addIssue({
      code: z.ZodIssueCode.custom,
      path: ["bank_ifsc"],
      message: "Enter a valid 11-character IFSC.",
    });
  }
  const phoneErr = validatePhoneValue(data.phone);
  if (phoneErr) {
    ctx.addIssue({
      code: z.ZodIssueCode.custom,
      path: ["phone"],
      message: phoneErr,
    });
  }
}

export const businessProfileSchema = businessProfileBaseSchema.superRefine(
  applyBusinessRefinements,
);

const prefixField = z
  .string()
  .trim()
  .min(1, "Prefix is required.")
  .max(16, "Prefix cannot exceed 16 characters.");

export const setupWizardSchema = businessProfileBaseSchema
  .extend({
    fy_label: z
      .string()
      .trim()
      .min(7, "Financial year label must be at least 7 characters (e.g. 2026-27)."),
    fy_start_date: z
      .string()
      .trim()
      .regex(DATE_REGEX, "Use YYYY-MM-DD format."),
    fy_end_date: z
      .string()
      .trim()
      .regex(DATE_REGEX, "Use YYYY-MM-DD format."),
    sales_invoice_prefix: prefixField,
    credit_note_prefix: prefixField,
    debit_note_prefix: prefixField,
    quotation_prefix: prefixField,
    purchase_invoice_prefix: prefixField,
    receipt_prefix: prefixField,
    payment_prefix: prefixField,
  })
  .superRefine((data, ctx) => {
    applyBusinessRefinements(data, ctx);
    if (
      DATE_REGEX.test(data.fy_start_date) &&
      DATE_REGEX.test(data.fy_end_date) &&
      data.fy_start_date >= data.fy_end_date
    ) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["fy_end_date"],
        message: "End date must be after start date.",
      });
    }
  });

export type SetupWizardValues = z.infer<typeof setupWizardSchema>;
export type BusinessProfileValues = z.infer<typeof businessProfileSchema>;
