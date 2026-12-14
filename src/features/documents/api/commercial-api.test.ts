// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it } from "vitest";
import { formToCommercialDetails } from "./commercial-api";
import {
  emptyConstructionFormValues,
  salesInvoiceFormSchema,
  type SalesInvoiceFormValues,
} from "@/features/sales/schemas/sales-schema";
import type { CommercialDetailsDto } from "@/types/generated/bindings";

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

function buildForm(
  overrides: Record<string, unknown>,
): SalesInvoiceFormValues {
  return salesInvoiceFormSchema.parse({ ...base, ...overrides });
}

describe("formToCommercialDetails", () => {
  it("maps challan fields to decimal strings and integer numbers", () => {
    const form = buildForm({
      doc_type: "delivery_challan",
      challan_purpose: "job_work_out",
      expected_return_date: "2026-03-01",
      consignee_type: "job_worker",
      ship_from_address: "  Main warehouse, Pune  ",
      ship_to_address: "Branch warehouse, Nagpur",
      reference_doc: " JO-42 ",
      packages: " 4 ",
      gross_weight: " 12.50 ",
      net_weight: "11.00",
      advance_requested: " 1500.00 ",
      advance_requested_percent: "25",
      early_pay_discount_percent: "2",
      early_pay_within_days: "7",
    });

    const details = formToCommercialDetails(form);

    expect(details).toMatchObject({
      workflow_status: "draft",
      challan_purpose: "job_work_out",
      expected_return_date: "2026-03-01",
      consignee_type: "job_worker",
      ship_from_address: "Main warehouse, Pune",
      ship_to_address: "Branch warehouse, Nagpur",
      reference_doc: "JO-42",
      packages: 4,
      gross_weight: "12.50",
      net_weight: "11.00",
      // Money and percentages stay decimal strings.
      advance_requested: "1500.00",
      advance_requested_percent: "25",
      early_pay_discount_percent: "2",
      early_pay_within_days: 7,
      revision: 0,
      consignment_value: "0.00",
      advance_percent: "0",
      test_certificate_required: false,
      po_lines: [],
    });
  });

  it("maps blank optional fields to null and keeps existing workflow state", () => {
    const form = buildForm({
      doc_type: "quotation",
      valid_until: "2026-01-17",
    });
    const existing = {
      workflow_status: "sent",
      revision: 2,
      consignment_value: "1234.50",
      advance_percent: "10",
      net_days: 15,
      test_certificate_required: true,
      po_lines: [],
    } as unknown as CommercialDetailsDto;

    const details = formToCommercialDetails(form, existing);

    expect(details.workflow_status).toBe("sent");
    expect(details.revision).toBe(2);
    expect(details.consignment_value).toBe("1234.50");
    expect(details.advance_percent).toBe("10");
    expect(details.net_days).toBe(15);
    expect(details.test_certificate_required).toBe(true);
    expect(details.valid_until).toBe("2026-01-17");
    expect(details.purpose).toBeNull();
    expect(details.reference_quotation_id).toBeNull();
    expect(details.reference_text).toBeNull();
    expect(details.advance_due_date).toBeNull();
    expect(details.early_pay_discount_percent).toBe("");
    expect(details.early_pay_within_days).toBeNull();
    expect(details.lock_quoted_prices).toBe(false);
    expect(details.challan_purpose).toBeNull();
    expect(details.packages).toBeNull();
  });
});
