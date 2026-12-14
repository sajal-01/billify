// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it } from "vitest";
import {
  purchaseBillFormSchema,
  purchaseOrderCommercialDetails,
} from "@/features/purchases/schemas/purchase-schema";

function baseLine(overrides: Record<string, unknown> = {}) {
  return {
    item_id: "item-1",
    item_name: "Steel Sheet 2mm",
    hsn_sac: "7208",
    unit_code: "KGS",
    gst_rate_bps: 1800,
    cess_bps: 0,
    quantity: "10",
    unit_price: "100.00",
    discount_kind: "none",
    discount_value: "",
    tax_inclusive: false,
    treatment: "taxable",
    is_service: false,
    itc_eligibility: "eligible",
    itc_reason: "",
    vendor_part_code: "",
    required_by_date: "",
    ...overrides,
  };
}

function purchaseOrderForm(overrides: Record<string, unknown> = {}) {
  return {
    doc_type: "purchase_order",
    linked_bill_id: "",
    return_reason: "",
    vendor_invoice_no: "",
    vendor_invoice_date: "2026-07-01",
    bill_date: "2026-07-01",
    due_date: "",
    vendor_id: "vendor-1",
    supplier_registration_type: "regular",
    place_of_supply_state_code: "27",
    is_reverse_charge: false,
    round_off_enabled: true,
    bill_discount_pct: "",
    notes: "",
    delivery_location: "",
    expected_delivery_date: "",
    vendor_quote_ref: "",
    vendor_quote_date: "",
    indent_no: "",
    cost_centre: "",
    advance_percent: "",
    net_days: "",
    freight_paid_by: "",
    packing_terms: "",
    insurance_terms: "",
    quality_requirements: "",
    test_certificate_required: false,
    approved_by: "",
    approved_on: "",
    lines: [baseLine()],
    ...overrides,
  };
}

function issuedPaths(values: Record<string, unknown>): string[] {
  const result = purchaseBillFormSchema.safeParse(values);
  return result.success
    ? []
    : result.error.issues.map((issue) => issue.path.join("."));
}

describe("purchase order form schema", () => {
  it("accepts a purchase order with all procurement fields", () => {
    const result = purchaseBillFormSchema.safeParse(
      purchaseOrderForm({
        delivery_location: "Plant 2, Pune",
        expected_delivery_date: "2026-07-20",
        vendor_quote_ref: "VQ-26-09",
        vendor_quote_date: "2026-07-01",
        indent_no: "IND-42",
        cost_centre: "CC-100",
        advance_percent: "10.5",
        net_days: "30",
        freight_paid_by: "vendor",
        packing_terms: "Wooden crates",
        insurance_terms: "Transit insurance by vendor",
        quality_requirements: "Mill test certificate",
        test_certificate_required: true,
        approved_by: "R. Mehta",
        approved_on: "2026-07-02",
        lines: [
          baseLine({
            vendor_part_code: "BRG-7208-2MM",
            required_by_date: "2026-07-18",
          }),
        ],
      }),
    );
    expect(result.success).toBe(true);
  });

  it("leaves an absent expected delivery date blank without guessing", () => {
    const result = purchaseBillFormSchema.safeParse(
      purchaseOrderForm({ expected_delivery_date: "" }),
    );
    expect(result.success).toBe(true);
    if (result.success) {
      expect(result.data.expected_delivery_date).toBe("");
      expect(result.data.test_certificate_required).toBe(false);
    }
  });

  it("rejects an impossible calendar date", () => {
    expect(
      issuedPaths(
        purchaseOrderForm({ expected_delivery_date: "2026-02-30" }),
      ),
    ).toContain("expected_delivery_date");
    expect(
      issuedPaths(
        purchaseOrderForm({
          vendor_quote_date: "2026-13-01",
        }),
      ),
    ).toContain("vendor_quote_date");
    expect(
      issuedPaths(
        purchaseOrderForm({
          approved_on: "2026-04-31",
        }),
      ),
    ).toContain("approved_on");
  });

  it("rejects an expected delivery date before the PO date", () => {
    expect(
      issuedPaths(
        purchaseOrderForm({
          bill_date: "2026-07-10",
          expected_delivery_date: "2026-07-09",
        }),
      ),
    ).toContain("expected_delivery_date");
    expect(
      issuedPaths(
        purchaseOrderForm({
          bill_date: "2026-07-10",
          expected_delivery_date: "2026-07-10",
        }),
      ),
    ).not.toContain("expected_delivery_date");
  });

  it("rejects an invalid per-line required-by date", () => {
    expect(
      issuedPaths(
        purchaseOrderForm({
          lines: [baseLine({ required_by_date: "2026-02-30" })],
        }),
      ),
    ).toContain("lines.0.required_by_date");
  });

  it("validates advance percent as 0-100 with at most two decimals", () => {
    expect(
      issuedPaths(purchaseOrderForm({ advance_percent: "12.5" })),
    ).toEqual([]);
    expect(
      issuedPaths(purchaseOrderForm({ advance_percent: "100" })),
    ).toEqual([]);
    expect(
      issuedPaths(purchaseOrderForm({ advance_percent: "101" })),
    ).toContain("advance_percent");
    expect(
      issuedPaths(purchaseOrderForm({ advance_percent: "12.345" })),
    ).toContain("advance_percent");
    expect(
      issuedPaths(purchaseOrderForm({ advance_percent: "ten" })),
    ).toContain("advance_percent");
  });

  it("requires net days to be a whole number", () => {
    expect(issuedPaths(purchaseOrderForm({ net_days: "30" }))).toEqual([]);
    expect(
      issuedPaths(purchaseOrderForm({ net_days: "3.5" })),
    ).toContain("net_days");
    expect(
      issuedPaths(purchaseOrderForm({ net_days: "thirty" })),
    ).toContain("net_days");
  });

  it("rejects an unknown freight payer", () => {
    expect(
      issuedPaths(purchaseOrderForm({ freight_paid_by: "courier" })),
    ).toContain("freight_paid_by");
  });

  it("keeps the existing vendor and purchase-return rules", () => {
    expect(
      issuedPaths(purchaseOrderForm({ vendor_id: "" })),
    ).toContain("vendor_id");

    const purchaseReturn = purchaseOrderForm({
      doc_type: "purchase_return",
      vendor_invoice_no: "DN-01",
      linked_bill_id: "",
    });
    expect(issuedPaths(purchaseReturn)).toContain("linked_bill_id");
  });
});

describe("purchaseOrderCommercialDetails", () => {
  it("maps form fields to the snake_case commercial DTO", () => {
    const parsed = purchaseBillFormSchema.safeParse(
      purchaseOrderForm({
        delivery_location: "Plant 2, Pune",
        expected_delivery_date: "2026-07-20",
        vendor_quote_ref: "VQ-26-09",
        vendor_quote_date: "2026-07-01",
        indent_no: "IND-42",
        cost_centre: "CC-100",
        advance_percent: "10.5",
        net_days: "30",
        freight_paid_by: "vendor",
        packing_terms: "Wooden crates",
        insurance_terms: "Transit insurance by vendor",
        quality_requirements: "Mill test certificate",
        test_certificate_required: true,
        approved_by: " R. Mehta ",
        approved_on: "2026-07-02",
      }),
    );
    expect(parsed.success).toBe(true);
    if (!parsed.success) return;

    const details = purchaseOrderCommercialDetails(parsed.data, "approved");

    expect(details).toMatchObject({
      workflow_status: "approved",
      delivery_location: "Plant 2, Pune",
      expected_delivery_date: "2026-07-20",
      vendor_quote_ref: "VQ-26-09",
      vendor_quote_date: "2026-07-01",
      indent_no: "IND-42",
      cost_centre: "CC-100",
      advance_percent: "10.5",
      net_days: 30,
      freight_paid_by: "vendor",
      packing_terms: "Wooden crates",
      insurance_terms: "Transit insurance by vendor",
      quality_requirements: "Mill test certificate",
      test_certificate_required: true,
      approved_by: "R. Mehta",
      approved_on: "2026-07-02",
      po_lines: [],
    });
    expect(typeof details.advance_percent).toBe("string");
    expect(typeof details.net_days).toBe("number");
  });

  it("omits approval fields and uses nulls for blank optional values", () => {
    const parsed = purchaseBillFormSchema.safeParse(purchaseOrderForm());
    expect(parsed.success).toBe(true);
    if (!parsed.success) return;

    const details = purchaseOrderCommercialDetails(parsed.data);

    expect(details.workflow_status).toBe("draft");
    expect(details.advance_percent).toBe("");
    expect(details.net_days).toBeNull();
    expect(details.expected_delivery_date).toBeNull();
    expect(details.delivery_location).toBeNull();
    expect(details.freight_paid_by).toBeNull();
    expect(details.test_certificate_required).toBe(false);
    expect("approved_by" in details).toBe(false);
    expect("approved_on" in details).toBe(false);
    expect(details.po_lines).toEqual([]);
  });
});
