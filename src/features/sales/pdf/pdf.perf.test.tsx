// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { describe, expect, it } from "vitest";
import { generateSalesInvoicePdfBytes } from "@/features/sales/pdf/pdf-generator";
import type {
  BusinessProfileDto,
  SalesInvoiceDto,
} from "@/types/generated/bindings";

// Fixtures mirror src/features/sales/pdf/pdf.test.tsx so the performance run
// exercises the same real document path as production.
const sampleBusiness: BusinessProfileDto = {
  id: "biz-1",
  legal_name: "Tectune Enterprises Pvt Ltd",
  trade_name: "Tectune Enterprises",
  gstin: "27AAPFU0939F1ZV",
  pan: "AAPFU0939F",
  registration_type: "regular",
  einvoice_applicable: false,
  turnover_10cr_or_more: false,
  address_line1: "Plot 42, MIDC Bhosari",
  address_line2: "Sector 7",
  city: "Pune",
  state_code: "27",
  pincode: "411026",
  phone: "020-55501234",
  email: "billing@tectune.in",
  logo_data_url: null,
  bank_name: "HDFC Bank",
  bank_account_no: "50200012345678",
  bank_ifsc: "HDFC0001234",
  bank_branch: "Pimpri",
  bank_upi_id: "tectune@hdfcbank",
  invoice_terms:
    "1. Goods once sold will not be taken back. 2. Subject to Pune jurisdiction.",
  invoice_footer: "This is a computer-generated invoice.",

  hsn_min_digits: 4,
  };

const sampleInvoice: SalesInvoiceDto = {
  id: "inv-perf-1",
  doc_type: "sales_invoice",
  linked_invoice_id: null,
  linked_invoice_number: null,
  linked_invoice_date: null,
  note_reason: null,
  series_id: "ser-1",
  doc_number: "INV/26-27/0001",
  doc_date: "2026-06-15",
  due_date: "2026-07-15",
  financial_year_id: "fy-1",
  business_id: "biz-1",
  party_id: "party-1",
  buyer_type: "registered",
  supply_type: "b2b",
  supplier_gstin: "27AAPFU0939F1ZV",
  supplier_state_code: "27",
  supplier_registration_type: "regular",
  party_name_snapshot: "Apex Traders",
  party_gstin_snapshot: "29BGLPS1234A1Z5",
  party_pan_snapshot: "BGLPS1234A",
  party_billing_address_snapshot: "100 MG Road, Bengaluru - 560001",
  party_billing_state_code_snapshot: "29",
  party_shipping_address_snapshot: "Warehouse 3, Whitefield, Bengaluru",
  party_shipping_state_code_snapshot: "29",
  place_of_supply_state_code: "29",
  document_kind: "tax_invoice",
  tax_regime: "inter_state_igst",
  is_reverse_charge: false,
  round_off_enabled: true,
  received_now: "0.00",
  settled_amount: "0.00",
  balance_due: "2360.00",
  total_gross: "2000.00",
  total_discount: "0.00",
  total_taxable: "2000.00",
  total_cgst: "0.00",
  total_sgst: "0.00",
  total_igst: "360.00",
  total_cess: "0.00",
  total_tax: "360.00",
  round_off: "0.00",
  grand_total: "2360.00",
  amount_in_words: "Rupees Two Thousand Three Hundred Sixty Only",
  hsn_summary: [
    {
      hsn_sac: "9954",
      gst_rate_bps: 1800,
      cess_bps: 0,
      total_quantity: "20",
      taxable_value: "2000.00",
      cgst: "0.00",
      sgst: "0.00",
      igst: "360.00",
      cess: "0.00",
      total_tax: "360.00",
    },
  ],
  notes: "Deliver before 5 PM",
  status: "issued",
  issued_at: "2026-06-15T10:00:00Z",
  cancelled_at: null,
  cancel_reason: null,
  created_at: "2026-06-15T09:50:00Z",
  updated_at: "2026-06-15T10:00:00Z",
  workflow_status: "issued",
  workflow_expired: false,
  allowed_workflow_transitions: [],
  has_successor: false,
  commercial: null,
  created_by_agent: false,
  lines: [
    {
      id: "line-seed",
      line_no: 1,
      item_id: "item-1",
      item_name_snapshot: "Construction material",
      item_sku_snapshot: "CON-9954",
      hsn_sac_snapshot: "9954",
      unit_code_snapshot: "NOS",
      is_service_snapshot: false,
      quantity: "1",
      unit_price: "100.00",
      discount_kind: "none",
      discount_value: 0,
      discount_amount: "0.00",
      gross: "100.00",
      taxable_value: "100.00",
      gst_rate_bps: 1800,
      cess_bps: 0,
      tax_inclusive: false,
      treatment: "taxable",
      cgst: "0.00",
      sgst: "0.00",
      igst: "18.00",
      cess: "0.00",
      total_tax: "18.00",
      line_total: "118.00",
      is_optional: false,
      packages: null,
      gross_weight: null,
      net_weight: null,
      batch_no: null,
      serial_no: null,
      expiry_date: null,
      condition_note: null,
    
      unit_conversion_ratio_thousandths: 1000,
      base_quantity_thousandths: 0,
      price_source: null,
      price_list_id: null,
      scheme_id: null,
      scheme_label: null,
      discount_detail: [],
      },
  ],
};

// 20-line A4 invoice rendered through the construction-work layout, which is
// the densest shipped template and the worst case for pagination.
const twentyLineInvoice: SalesInvoiceDto = {
  ...sampleInvoice,
  lines: Array.from({ length: 20 }, (_, index) => ({
    ...sampleInvoice.lines[0]!,
    id: `line-${index + 1}`,
    line_no: index + 1,
    item_name_snapshot: `Construction material ${index + 1}`,
  })),
};

const stateNames = {
  "27": "Maharashtra",
  "29": "Karnataka",
};

describe("Invoice PDF performance", () => {
  it("renders a 20-line A4 construction invoice within the CI ceiling", async () => {
    const runs = 5;
    const times: number[] = [];

    for (let run = 0; run < runs; run += 1) {
      const startedAt = performance.now();
      const bytes = await generateSalesInvoicePdfBytes({
        invoice: twentyLineInvoice,
        business: sampleBusiness,
        stateNames,
        template: "a4",
        copyLabel: "original",
        design: "construction_work",
      });
      times.push(performance.now() - startedAt);

      expect(new TextDecoder().decode(bytes.slice(0, 5))).toBe("%PDF-");
      expect(bytes.byteLength).toBeGreaterThan(5000);
    }

    const sorted = [...times].sort((a, b) => a - b);
    const median = sorted[Math.floor(sorted.length / 2)]!;
    const worst = Math.max(...times);

    console.log(
      `[perf] 20-line A4 construction PDF: median ${median.toFixed(1)} ms, ` +
        `worst ${worst.toFixed(1)} ms, runs [${times
          .map((time) => time.toFixed(0))
          .join(", ")}] ms`,
    );

    // Generous CI ceiling: Node/jsdom is slower than the packaged webview.
    expect(median).toBeLessThan(5000);
    expect(worst).toBeLessThan(5000);
  }, 60000);
});
