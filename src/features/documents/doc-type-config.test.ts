// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it } from "vitest";
import { i18n } from "@/lib/i18n";
import {
  docTypeConfig as configs,
  docTypeByLayout,
  layoutDocTypes,
  legacyLayoutIds,
  type DocType,
} from "./doc-type-config";

const line = {
  item_id: "item",
  item_name: "Pipe",
  hsn_sac: "",
  unit_code: "NOS",
  gst_rate_bps: 0,
  cess_bps: 0,
  quantity: "1",
  unit_price: "3.20",
  discount_kind: "none",
  discount_value: "",
  tax_inclusive: false,
  treatment: "taxable",
  is_service: false,
};
import { emptyConstructionFormValues } from "@/features/sales/schemas/sales-schema";

const sale = {
  doc_date: "2026-01-02",
  due_date: "",
  party_id: "party",
  buyer_type: "registered",
  supply_type: "b2b",
  buyer_gstin: "27AAPFU0939F1ZV",
  buyer_state_code: "07",
  place_of_supply_state_code: "07",
  place_of_supply_reason: "",
  customer_po_no: "",
  customer_po_date: "",
  challan_ref: "",
  payment_mode: "",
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
  construction: emptyConstructionFormValues(),
  lines: [line],
};

describe("P01 document contracts", () => {
  it.each([
    ["tax_gst_bill", "LAY-TGB", "SALES_TAX_INVOICE"],
    ["tax_invoice_format", "LAY-TIF", "SALES_TAX_INVOICE"],
    ["classic", "LAY-CLS", "SALES_TAX_INVOICE"],
    ["modern_blue", "LAY-MBL", "SALES_TAX_INVOICE"],
    ["construction_work", "LAY-CWI", "CONSTRUCTION_INVOICE"],
    ["proforma_invoice", "LAY-PRF", "PROFORMA"],
    ["quotation", "LAY-QTN", "QUOTATION"],
    ["delivery_challan", "LAY-DLC", "DELIVERY_CHALLAN"],
    ["purchase_order", "LAY-PUR", "PURCHASE_ORDER"],
  ] as const)("resolves %s and %s to %s", (legacy, layout, type) => {
    expect(legacyLayoutIds[legacy]).toBe(layout);
    expect(docTypeByLayout(legacy)).toBe(type);
    expect(docTypeByLayout(layout)).toBe(type);
  });
  it.each([undefined, null, "", "unknown", "constructor", "__proto__"])(
    "does not infer a type for %s",
    (id) => expect(docTypeByLayout(id)).toBeUndefined(),
  );
  it("maps every layout to exactly one backend document type", () => {
    const layouts = Object.values(legacyLayoutIds);
    expect(Object.keys(layoutDocTypes).sort()).toEqual([...layouts].sort());

    const declared = Object.values(configs).flatMap((config) => [
      ...config.layoutIds,
    ]);
    expect(new Set(declared).size).toBe(declared.length);
    for (const config of Object.values(configs)) {
      expect(config.layoutIds.length).toBeGreaterThan(0);
      for (const layout of config.layoutIds) {
        expect(layoutDocTypes[layout]).toBe(config.backendDocType);
      }
    }
  });
  it("provides six separate schemas and labels in both languages without fallback", () => {
    const entries = Object.values(configs);
    expect(new Set(entries.map((c) => c.zodSchema)).size).toBe(6);
    for (const c of entries)
      for (const lang of ["en", "hi"])
        expect(i18n.getResource(lang, "translation", c.label)).toEqual(
          expect.any(String),
        );
  });
  it.each([
    ["SALES_TAX_INVOICE", "sales_invoice"],
    ["CONSTRUCTION_INVOICE", "sales_invoice"],
    ["PROFORMA", "proforma_invoice"],
    ["QUOTATION", "quotation"],
    ["DELIVERY_CHALLAN", "delivery_challan"],
  ] as const)("%s retains existing form validation", (id, doc_type) => {
    const schema = configs[id].zodSchema;
    const form = {
      ...sale,
      doc_type,
      // P07–P09 document-specific commercial fields.
      valid_until: "2026-02-01",
      purpose: "advance_request",
      challan_purpose: "other",
    };
    expect(schema.parse(form).lines[0].unit_price).toBe("3.20");
    expect(
      schema.safeParse({
        ...form,
        doc_type: "credit_note",
        linked_invoice_id: "id",
      }).success,
    ).toBe(false);
    expect(schema.safeParse({ ...form, due_date: "2026-01-01" }).success).toBe(
      false,
    );
    expect(
      schema.safeParse({ ...form, lines: [{ ...line, quantity: "0" }] })
        .success,
    ).toBe(false);
  });
  it("validates PO inputs with the purchase-order exception for vendor invoice number", () => {
    const schema = configs.PURCHASE_ORDER.zodSchema;
    const form = {
      doc_type: "purchase_order",
      linked_bill_id: "",
      return_reason: "",
      vendor_invoice_no: "",
      vendor_invoice_date: sale.doc_date,
      bill_date: sale.doc_date,
      due_date: "",
      vendor_id: "vendor",
      supplier_registration_type: "regular",
      place_of_supply_state_code: "07",
      is_reverse_charge: false,
      round_off_enabled: false,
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
      lines: [
        {
          ...line,
          itc_eligibility: "eligible",
          itc_reason: "",
          vendor_part_code: "",
          required_by_date: "",
        },
      ],
    };
    expect(schema.safeParse(form).success).toBe(true);
    expect(
      schema.safeParse({
        ...form,
        doc_type: "purchase_bill",
        vendor_invoice_no: "123",
      }).success,
    ).toBe(false);
    expect(schema.safeParse({ ...form, vendor_id: "" }).success).toBe(false);
  });
  it.each([
    ["SALES_TAX_INVOICE", true, "out", "locked", "INV", []],
    [
      "CONSTRUCTION_INVOICE",
      true,
      "tracked_material_lines",
      "locked",
      "INV",
      [],
    ],
    [
      "PROFORMA",
      false,
      "none",
      "revision_until_paid_or_converted",
      "PI",
      ["SALES_TAX_INVOICE"],
    ],
    [
      "QUOTATION",
      false,
      "none",
      "revision",
      "QT",
      ["PROFORMA", "SALES_TAX_INVOICE", "CONSTRUCTION_INVOICE"],
    ],
    [
      "DELIVERY_CHALLAN",
      false,
      "by_purpose_at_dispatch",
      "revision_before_dispatch",
      "DC",
      ["SALES_TAX_INVOICE"],
    ],
    ["PURCHASE_ORDER", false, "none", "revision", "PO", ["PURCHASE_BILL"]],
  ] as const)(
    "describes %s without enabling a workflow",
    (type: DocType, posting, stock, edit, prefix, targets) => {
      expect(configs[type]).toMatchObject({
        id: type,
        seriesPrefix: prefix,
        accounting: {
          postsLedger: posting,
          hasGstLiability: posting,
          movesStock: stock,
          editableAfterIssue: edit,
        },
      });
      expect(configs[type].allowedConversions).toEqual(targets);
    },
  );
  it("keeps dispatch purpose-specific, and running quantities separate from ordinary sales", () => {
    const challan = configs.DELIVERY_CHALLAN;
    expect(challan.sections[0]).toBe("purpose");
    expect(challan.purposes.stock_transfer).toMatchObject({
      billable: false,
      stock: "between_locations",
    });
    expect(challan.purposes.job_work_out).toMatchObject({
      returnable: true,
      stock: "to_at_party",
    });
    expect(challan.fieldVisibilityRules.returnable).toContain(
      "expected_return_date",
    );
    expect(
      configs.CONSTRUCTION_INVOICE.fieldVisibilityRules.runningBill,
    ).toContain("previous_qty");
    expect(configs.SALES_TAX_INVOICE.sections).toContain("transport");
  });
});
