// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { z } from "zod";
import { validatePhoneValue } from "@/lib/phone";
import { isValidGstin } from "@/features/setup/schemas/setup-schema";

const PAN_REGEX = /^[A-Z]{5}[0-9]{4}[A-Z]$/;
const PINCODE_REGEX = /^\d{6}$/;
const STATE_REGEX = /^\d{2}$/;
const MONEY_REGEX = /^(0|[1-9]\d*)(\.\d{1,2})?$/;

const optionalTrimmed = z.string().trim().optional().or(z.literal(""));

export const partyTypes = ["customer", "vendor", "both"] as const;
export const balanceTypes = ["dr", "cr"] as const;

export const partyFormSchema = z
  .object({
    name: z.string().trim().min(1, "Party name is required."),
    party_type: z.enum(partyTypes),
    gstin: optionalTrimmed,
    pan: optionalTrimmed,
    billing_address_line1: optionalTrimmed,
    billing_address_line2: optionalTrimmed,
    billing_city: optionalTrimmed,
    billing_state_code: optionalTrimmed,
    billing_pincode: optionalTrimmed,
    shipping_address_line1: optionalTrimmed,
    shipping_address_line2: optionalTrimmed,
    shipping_city: optionalTrimmed,
    shipping_state_code: optionalTrimmed,
    shipping_pincode: optionalTrimmed,
    phone: optionalTrimmed,
    email: optionalTrimmed,
    credit_days: z
      .number()
      .int()
      .min(0, "Credit days cannot be negative.")
      .optional(),
    /** Price list this party buys at; empty uses the default list. */
    price_list_id: z.string().trim().optional().or(z.literal("")),
    credit_limit: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || MONEY_REGEX.test(v),
        "Enter a valid decimal amount (e.g. 50000.00).",
      ),
    opening_balance: z
      .string()
      .trim()
      .refine(
        (v) => v === "" || MONEY_REGEX.test(v),
        "Enter a valid decimal amount (e.g. 1250.00).",
      ),
    opening_balance_type: z.enum(balanceTypes),
    /** Optional MSME classification. */
    msme_type: z.enum(["", "micro", "small", "medium"]).optional(),
    /** Optional Udyam registration number (trimmed, uppercase). */
    udyam_number: optionalTrimmed,
  })
  .superRefine((data, ctx) => {
    const gstin = (data.gstin ?? "").trim().toUpperCase();
    const pan = (data.pan ?? "").trim().toUpperCase();
    const billingState = (data.billing_state_code ?? "").trim();
    const shippingState = (data.shipping_state_code ?? "").trim();
    const billingPin = (data.billing_pincode ?? "").trim();
    const shippingPin = (data.shipping_pincode ?? "").trim();
    const email = (data.email ?? "").trim();

    if (gstin) {
      if (!isValidGstin(gstin)) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["gstin"],
          message: "Enter a valid 15-character GSTIN.",
        });
      } else if (billingState && gstin.slice(0, 2) !== billingState) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["billing_state_code"],
          message: "Billing state must match the GSTIN state code.",
        });
      }
    }

    if (billingState && !STATE_REGEX.test(billingState)) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["billing_state_code"],
        message: "Select a valid billing state.",
      });
    }
    if (shippingState && !STATE_REGEX.test(shippingState)) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["shipping_state_code"],
        message: "Select a valid shipping state.",
      });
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

    if (billingPin && !PINCODE_REGEX.test(billingPin)) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["billing_pincode"],
        message: "Billing pincode must be 6 digits.",
      });
    }
    if (shippingPin && !PINCODE_REGEX.test(shippingPin)) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["shipping_pincode"],
        message: "Shipping pincode must be 6 digits.",
      });
    }
    if (email && (/\s/.test(email) || !email.includes("@") || !email.includes("."))) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["email"],
        message: "Enter a valid email address.",
      });
    }
    const udyam = (data.udyam_number ?? "").trim().toUpperCase();
    if (udyam) {
      if (
        udyam.length < 5 ||
        udyam.length > 40 ||
        !/^[A-Z0-9-]+$/.test(udyam)
      ) {
        ctx.addIssue({
          code: z.ZodIssueCode.custom,
          path: ["udyam_number"],
          message: "Udyam number must be 5–40 letters, digits or hyphens.",
        });
      }
    }
    const phoneErr = validatePhoneValue(data.phone);
    if (phoneErr) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["phone"],
        message: phoneErr,
      });
    }
  });

export type PartyFormValues = z.infer<typeof partyFormSchema>;
