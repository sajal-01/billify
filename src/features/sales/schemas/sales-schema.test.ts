// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it } from "vitest";
import {
  emptyConstructionFormValues,
  salesInvoiceFormSchema,
} from "./sales-schema";

const line = {
  item_id: "item-1",
  item_name: "Router X",
  hsn_sac: "8471",
  unit_code: "NOS",
  gst_rate_bps: 1800,
  cess_bps: 0,
  quantity: "1",
  unit_price: "100.00",
  discount_kind: "none" as const,
  discount_value: "",
  tax_inclusive: false,
  treatment: "taxable" as const,
  is_service: false,
};

const base = {
  doc_type: "sales_invoice" as const,
  linked_invoice_id: "",
  note_reason: "",
  doc_date: "2026-01-02",
  due_date: "",
  party_id: "party-1",
  buyer_type: "registered" as const,
  supply_type: "b2b" as const,
  buyer_gstin: "27AAPFU0939F1ZV",
  buyer_state_code: "27",
  place_of_supply_state_code: "27",
  place_of_supply_reason: "",
  customer_po_no: "",
  customer_po_date: "",
  challan_ref: "",
  payment_mode: "" as const,
  received_now: "",
  declaration_text: "",
  jurisdiction_text: "",
  cheque_note: "",
  transport: {
    transporter_name: "",
    transporter_id: "",
    transport_mode: "" as const,
    vehicle_no: "",
    vehicle_type: "" as const,
    driver_name: "",
    driver_mobile: "",
    transport_doc_type: "" as const,
    transport_doc_no: "",
    transport_doc_date: "",
    dispatch_from: "",
    destination: "",
    eway_bill_no: "",
    eway_bill_valid_until: "",
    supplier_ref: "",
    other_ref: "",
    distance_km: "",
  },
  is_reverse_charge: false,
  round_off_enabled: false,
  invoice_discount_pct: "",
  notes: "",
  construction: emptyConstructionFormValues(),
  lines: [line],
};

function parse(overrides: Record<string, unknown>) {
  return salesInvoiceFormSchema.safeParse({ ...base, ...overrides });
}

function issuePaths(result: ReturnType<typeof parse>): string[] {
  return result.success
    ? []
    : result.error.issues.map((issue) => issue.path.join("."));
}

describe("P07 proforma commercial rules", () => {
  it("requires valid_until and purpose", () => {
    const result = parse({ doc_type: "proforma_invoice" });
    expect(result.success).toBe(false);
    expect(issuePaths(result)).toEqual(
      expect.arrayContaining(["valid_until", "purpose"]),
    );
  });

  it("accepts a proforma with a validity date and purpose", () => {
    const result = parse({
      doc_type: "proforma_invoice",
      valid_until: "2026-01-09",
      purpose: "advance_request",
    });
    expect(result.success).toBe(true);
  });

  it("rejects out-of-range advance and EarlyPay percentages", () => {
    const result = parse({
      doc_type: "proforma_invoice",
      valid_until: "2026-01-09",
      purpose: "full_prepayment",
      advance_requested_percent: "101",
      early_pay_discount_percent: "-1",
    });
    expect(result.success).toBe(false);
    expect(issuePaths(result)).toEqual(
      expect.arrayContaining([
        "advance_requested_percent",
        "early_pay_discount_percent",
      ]),
    );
  });
});

describe("P08 quotation commercial rules", () => {
  it("requires a validity date", () => {
    const result = parse({ doc_type: "quotation" });
    expect(result.success).toBe(false);
    expect(issuePaths(result)).toContain("valid_until");
  });

  it("accepts a quotation with optional commercial terms blank", () => {
    const result = parse({
      doc_type: "quotation",
      valid_until: "2026-01-17",
    });
    expect(result.success).toBe(true);
  });
});

describe("P09 delivery challan purpose rules", () => {
  it("requires a purpose", () => {
    const result = parse({ doc_type: "delivery_challan" });
    expect(result.success).toBe(false);
    expect(issuePaths(result)).toContain("challan_purpose");
  });

  it("accepts the other purpose without a return date", () => {
    const result = parse({
      doc_type: "delivery_challan",
      challan_purpose: "other",
    });
    expect(result.success).toBe(true);
  });

  it.each(["job_work_out", "on_approval"])(
    "requires a valid return date for %s",
    (challan_purpose) => {
      const missing = parse({
        doc_type: "delivery_challan",
        challan_purpose,
      });
      expect(missing.success).toBe(false);
      expect(issuePaths(missing)).toContain("expected_return_date");

      const invalid = parse({
        doc_type: "delivery_challan",
        challan_purpose,
        expected_return_date: "01/03/2026",
      });
      expect(invalid.success).toBe(false);
      expect(issuePaths(invalid)).toContain("expected_return_date");

      const valid = parse({
        doc_type: "delivery_challan",
        challan_purpose,
        expected_return_date: "2026-03-01",
      });
      expect(valid.success).toBe(true);
    },
  );

  it("requires ship-from and ship-to for a stock transfer", () => {
    const missing = parse({
      doc_type: "delivery_challan",
      challan_purpose: "stock_transfer",
    });
    expect(missing.success).toBe(false);
    expect(issuePaths(missing)).toEqual(
      expect.arrayContaining(["ship_from_address", "ship_to_address"]),
    );

    const valid = parse({
      doc_type: "delivery_challan",
      challan_purpose: "stock_transfer",
      ship_from_address: "Main warehouse, Pune",
      ship_to_address: "Branch warehouse, Nagpur",
    });
    expect(valid.success).toBe(true);
  });
});
