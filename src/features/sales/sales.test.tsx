// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { AppProviders } from "@/app/providers/AppProviders";
import { routes } from "@/app/router/routes";
import {
  percentStringToBps,
  emptyConstructionFormValues,
  salesInvoiceFormSchema,
} from "@/features/sales/schemas/sales-schema";
import {
  ConversionDialog,
  parseQuantityThousandths,
  remainingQuantityString,
  remainingQuantityThousandths,
  sumConvertedQuantities,
  type ConversionSourceLine,
} from "@/features/documents/components/ConversionDialog";
import { useUIStore } from "@/stores/ui-store";
import type {
  DocumentLinkDto,
  ItemDto,
  PartyDto,
  SalesInvoiceDto,
  SalesInvoiceSummaryDto,
} from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const sampleParty: PartyDto = {
  id: "party-1",
  name: "Acme Traders",
  party_type: "customer",
  gstin: "27AAPFU0939F1ZV",
  pan: "AAPFU0939F",
  billing_address_line1: "MG Road",
  billing_address_line2: null,
  billing_city: "Bengaluru",
  billing_state_code: "27",
  billing_pincode: "560001",
  shipping_address_line1: null,
  shipping_address_line2: null,
  shipping_city: null,
  shipping_state_code: "27",
  shipping_pincode: null,
  phone: null,
  email: null,
  credit_days: 30,
  credit_limit: "0.00",
  opening_balance: "0.00",
  opening_balance_type: "dr",
  is_active: true,
  is_prospect: false,
  deleted_at: null,
  created_at: "2026-12-01T00:00:00Z",
  updated_at: "2026-12-01T00:00:00Z",
};

const sampleItem: ItemDto = {
  id: "item-1",
  name: "Router X",
  sku: "RTR-1",
  hsn_sac_id: "hsn-8471",
  hsn_sac_code: "8471",
  unit_code: "NOS",
  unit_description: "Numbers",
  tax_rate_id: "tr-18",
  tax_rate_bps: 1800,
  cess_bps: 0,
  tax_rate_description: "Standard rate (18%)",
  sale_price: "200.00",
  purchase_price: "120.00",
  is_service: false,
  track_stock: true,
  reorder_level: 2,
  tax_inclusive: false,
  is_active: true,
  deleted_at: null,
  created_at: "2026-12-01T00:00:00Z",
  updated_at: "2026-12-01T00:00:00Z",

  category: null,
  brand: null,
  mrp: "0.00",
  mrp_inclusive: false,
  alternate_units: [],
  barcodes: [],
  track_batch: false,
  track_serial: false,
  has_expiry: false,
  parent_item_id: null,
  variant_attributes: [],
  is_variant_parent: false,
  variant_count: 0,
  };

const sampleSummary: SalesInvoiceSummaryDto = {
  id: "inv-1",
  doc_type: "sales_invoice",
  linked_invoice_id: null,
  doc_number: "INV-0001",
  doc_date: "2026-06-15",
  due_date: "2026-07-15",
  party_id: "party-1",
  party_name_snapshot: "Acme Traders",
  party_gstin_snapshot: "29AAPFU0939F1Z0",
  total_taxable: "200.00",
  total_tax: "36.00",
  grand_total: "236.00",
  status: "issued",
  workflow_status: "issued",
  valid_until: null,
  expired: false,
  project_id: null,
  project_name: null,
};

const sampleDetail: SalesInvoiceDto = {
  id: "inv-1",
  doc_type: "sales_invoice",
  linked_invoice_id: null,
  linked_invoice_number: null,
  linked_invoice_date: null,
  note_reason: null,
  series_id: "ser-1",
  doc_number: "INV-0001",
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
  party_name_snapshot: "Acme Traders",
  party_gstin_snapshot: "29AAPFU0939F1Z0",
  party_pan_snapshot: "AAPFU0939F",
  party_billing_address_snapshot: "MG Road, Bengaluru, 29, 560001",
  party_billing_state_code_snapshot: "29",
  party_shipping_address_snapshot: null,
  party_shipping_state_code_snapshot: "29",
  place_of_supply_state_code: "29",
  document_kind: "tax_invoice",
  tax_regime: "inter_state_igst",
  is_reverse_charge: false,
  round_off_enabled: true,
  received_now: "0.00",
  settled_amount: "0.00",
  balance_due: "236.00",
  total_gross: "200.00",
  total_discount: "0.00",
  total_taxable: "200.00",
  total_cgst: "0.00",
  total_sgst: "0.00",
  total_igst: "36.00",
  total_cess: "0.00",
  total_tax: "36.00",
  round_off: "0.00",
  grand_total: "236.00",
  amount_in_words: "Rupees Two Hundred Thirty Six Only",
  hsn_summary: [
    {
      hsn_sac: "8471",
      gst_rate_bps: 1800,
      cess_bps: 0,
      total_quantity: "1",
      taxable_value: "200.00",
      cgst: "0.00",
      sgst: "0.00",
      igst: "36.00",
      cess: "0.00",
      total_tax: "36.00",
    },
  ],
  notes: "Deliver ASAP",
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
      id: "line-1",
      line_no: 1,
      item_id: "item-1",
      item_name_snapshot: "Router X",
      item_sku_snapshot: "RTR-1",
      hsn_sac_snapshot: "8471",
      unit_code_snapshot: "NOS",
      is_service_snapshot: false,
      quantity: "1",
      unit_price: "200.00",
      discount_kind: "none",
      discount_value: 0,
      discount_amount: "0.00",
      gross: "200.00",
      taxable_value: "200.00",
      gst_rate_bps: 1800,
      cess_bps: 0,
      tax_inclusive: false,
      treatment: "taxable",
      cgst: "0.00",
      sgst: "0.00",
      igst: "36.00",
      cess: "0.00",
      total_tax: "36.00",
      line_total: "236.00",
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

describe("salesInvoiceFormSchema and percent conversion", () => {
  it("validates invoice lines, dates, linked note rules, and bps conversion", () => {
    expect(percentStringToBps("12.5")).toBe(1250);
    expect(percentStringToBps("10")).toBe(1000);
    expect(percentStringToBps("101")).toBeNull();

    const valid = {
      doc_type: "sales_invoice" as const,
      linked_invoice_id: "",
      note_reason: "",
      doc_date: "2026-06-15",
      due_date: "2026-07-15",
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
      round_off_enabled: true,
      invoice_discount_pct: "",
      notes: "",
      construction: emptyConstructionFormValues(),
      lines: [
        {
          item_id: "item-1",
          item_name: "Router X",
          hsn_sac: "8471",
          unit_code: "NOS",
          gst_rate_bps: 1800,
          cess_bps: 0,
          quantity: "1.500",
          unit_price: "200.00",
          discount_kind: "none" as const,
          discount_value: "",
          tax_inclusive: false,
          treatment: "taxable" as const,
          is_service: false,
        },
      ],
    };
    expect(salesInvoiceFormSchema.safeParse(valid).success).toBe(true);
    expect(
      salesInvoiceFormSchema.safeParse({
        ...valid,
        due_date: "2026-06-01",
      }).success,
    ).toBe(false);
    expect(
      salesInvoiceFormSchema.safeParse({
        ...valid,
        doc_type: "credit_note" as const,
        linked_invoice_id: "",
      }).success,
    ).toBe(false);
  });

  it("treats warehouse_id as optional and accepts a godown id", () => {
    const base = {
      doc_type: "sales_invoice" as const,
      doc_date: "2026-06-15",
      due_date: "",
      party_id: "party-1",
      buyer_type: "registered" as const,
      supply_type: "b2b" as const,
      buyer_gstin: "27AAPFU0939F1ZV",
      place_of_supply_state_code: "27",
      customer_po_date: "",
      payment_mode: "" as const,
      received_now: "",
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
      round_off_enabled: true,
      invoice_discount_pct: "",
      construction: emptyConstructionFormValues(),
      lines: [
        {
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
        },
      ],
    };
    expect(salesInvoiceFormSchema.safeParse(base).success).toBe(true);
    expect(
      salesInvoiceFormSchema.safeParse({ ...base, warehouse_id: "" }).success,
    ).toBe(true);
    expect(
      salesInvoiceFormSchema.safeParse({ ...base, warehouse_id: "wh-1" })
        .success,
    ).toBe(true);
  });

  it("enforces supply type, GSTIN, B2C threshold, POS reason and received-now rules", () => {
    const base = {
      doc_type: "sales_invoice" as const,
      linked_invoice_id: "",
      note_reason: "",
      doc_date: "2026-06-15",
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
      lines: [
        {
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
        },
      ],
    };
    expect(salesInvoiceFormSchema.safeParse(base).success).toBe(true);
    expect(
      salesInvoiceFormSchema.safeParse({
        ...base,
        buyer_gstin: "",
      }).success,
    ).toBe(false);
    expect(
      salesInvoiceFormSchema.safeParse({
        ...base,
        supply_type: "b2c",
        buyer_type: "unregistered",
        buyer_gstin: "",
        buyer_state_code: "",
        lines: [{ ...base.lines[0], unit_price: "50000.00" }],
      }).success,
    ).toBe(false);
    expect(
      salesInvoiceFormSchema.safeParse({
        ...base,
        supply_type: "b2c",
        buyer_type: "unregistered",
        buyer_gstin: "",
        buyer_state_code: "27",
        lines: [{ ...base.lines[0], unit_price: "50000.00" }],
      }).success,
    ).toBe(true);
    expect(
      salesInvoiceFormSchema.safeParse({
        ...base,
        place_of_supply_state_code: "29",
      }).success,
    ).toBe(false);
    expect(
      salesInvoiceFormSchema.safeParse({
        ...base,
        place_of_supply_state_code: "29",
        place_of_supply_reason: "Installed in Karnataka",
      }).success,
    ).toBe(true);
    expect(
      salesInvoiceFormSchema.safeParse({
        ...base,
        received_now: "10.00",
      }).success,
    ).toBe(false);
    expect(
      salesInvoiceFormSchema.safeParse({
        ...base,
        received_now: "10.00",
        payment_mode: "upi",
      }).success,
    ).toBe(true);

    const running = {
      ...base,
      construction: {
        ...emptyConstructionFormValues(),
        active: true,
        project_id: "project-1",
        work_order_id: "wo-1",
        bill_type: "running" as const,
        lines: [
          {
            group_id: "",
            boq_item_no: "BOQ-1",
            contract_qty: "100",
            previous_qty: "60",
            this_bill_qty: "50",
            cumulative_qty: "110",
            percent_complete: "110",
            is_variation: false,
          },
        ],
      },
      lines: [{ ...base.lines[0], quantity: "50" }],
    };
    expect(salesInvoiceFormSchema.safeParse(running).success).toBe(false);
    expect(
      salesInvoiceFormSchema.safeParse({
        ...running,
        construction: {
          ...running.construction,
          lines: [
            {
              ...running.construction.lines[0],
              is_variation: true,
            },
          ],
        },
      }).success,
    ).toBe(true);
  });
});

describe("Money safety regression check", () => {
  it("never uses parseFloat or Number() on money paths in src/", () => {
    const rawModules = import.meta.glob<string>("/src/**/*.{ts,tsx}", {
      query: "?raw",
      import: "default",
      eager: true,
    });

    const checkedFiles = Object.entries(rawModules).filter(([filePath]) => {
      if (filePath.includes("/generated/") || filePath.includes("/test/")) {
        return false;
      }
      return !filePath.includes(".test.");
    });

    expect(checkedFiles.length).toBeGreaterThan(10);

    for (const [filePath, content] of checkedFiles) {
      expect(
        content,
        `Forbidden parseFloat() found in ${filePath}`,
      ).not.toMatch(/\bparseFloat\s*\(/);
      if (
        filePath.includes("/features/sales/") ||
        filePath.includes("/features/parties/") ||
        filePath.includes("/features/catalog/")
      ) {
        expect(
          content,
          `Forbidden Number() coercion found in ${filePath}`,
        ).not.toMatch(/\bNumber\s*\(/);
      }
    }
  });
});

describe("conversion remaining-quantity helpers", () => {
  it("parses decimal quantities into integer thousandths without floats", () => {
    expect(parseQuantityThousandths("1.234")).toBe(1234n);
    expect(parseQuantityThousandths("")).toBe(0n);
    expect(parseQuantityThousandths("abc")).toBeNull();
    expect(parseQuantityThousandths("1.2345")).toBeNull();
  });

  it("computes full, partial and over-converted remaining quantities", () => {
    expect(remainingQuantityString("4", "0")).toBe("4");
    expect(remainingQuantityString("4", "1.5")).toBe("2.5");
    expect(remainingQuantityString("2.5", "0.75")).toBe("1.75");
    expect(remainingQuantityString("4", "4")).toBe("0");
    // Over-converted lines are floored at zero rather than going negative.
    expect(remainingQuantityString("4", "5.5")).toBe("0");
    expect(remainingQuantityThousandths("1", "3")).toBe(0n);
  });

  it("sums converted quantities only for links sourced from this document", () => {
    const links: DocumentLinkDto[] = [
      {
        id: "link-1",
        source_doc_type: "quotation",
        source_doc_id: "q-1",
        target_doc_type: "proforma_invoice",
        target_doc_id: "pi-1",
        target_doc_number: "PI-0001",
        moved_stock: false,
        lines: [
          {
            source_line_id: "line-1",
            target_line_id: "target-1",
            converted_qty: "1.5",
          },
        ],
      },
      {
        id: "link-2",
        source_doc_type: "quotation",
        source_doc_id: "q-1",
        target_doc_type: "proforma_invoice",
        target_doc_id: "pi-2",
        target_doc_number: "PI-0002",
        moved_stock: false,
        lines: [
          {
            source_line_id: "line-1",
            target_line_id: "target-2",
            converted_qty: "0.5",
          },
          {
            source_line_id: "line-2",
            target_line_id: "target-3",
            converted_qty: "2",
          },
        ],
      },
      {
        id: "link-3",
        source_doc_type: "proforma_invoice",
        source_doc_id: "pi-1",
        target_doc_type: "sales_invoice",
        target_doc_id: "inv-1",
        target_doc_number: "INV-0001",
        moved_stock: false,
        lines: [
          {
            source_line_id: "line-1",
            target_line_id: "target-4",
            converted_qty: "9",
          },
        ],
      },
    ];

    const totals = sumConvertedQuantities(links, "quotation", "q-1");
    expect(totals.get("line-1")).toBe(2000n);
    expect(totals.get("line-2")).toBe(2000n);
    expect(totals.has("missing")).toBe(false);
  });
});

describe("ConversionDialog", () => {
  const sourceLines: ConversionSourceLine[] = [
    {
      line_no: 1,
      item_name: "Router X",
      unit_code: "NOS",
      quantity: "4",
      already_converted_quantity: "1",
      is_optional: false,
    },
    {
      line_no: 2,
      item_name: "Cable",
      unit_code: "MTR",
      quantity: "2",
      already_converted_quantity: "2",
      is_optional: false,
    },
    {
      line_no: 3,
      item_name: "Installation",
      unit_code: "LS",
      quantity: "1",
      already_converted_quantity: "0",
      is_optional: true,
    },
  ];

  function renderDialog() {
    const onConfirm = vi.fn();
    render(
      <AppProviders>
        <ConversionDialog
          open
          onOpenChange={() => undefined}
          sourceDocType="quotation"
          sourceDocNumber="QT-0012"
          sourceLines={sourceLines}
          allowedTargets={[
            { doc_type: "sales_invoice", label: "Sales Tax Invoice" },
          ]}
          onConfirm={onConfirm}
        />
      </AppProviders>,
    );
    return { onConfirm };
  }

  it("disables fully converted lines and keeps optional lines unticked", () => {
    renderDialog();

    expect(screen.getByLabelText("Convert quantity 1")).toHaveValue("3");
    expect(screen.getByLabelText("Convert quantity 2")).toBeDisabled();
    expect(screen.getByText("Fully converted")).toBeInTheDocument();

    const optionalLine = screen.getByRole("checkbox", {
      name: "Select line 3: Installation",
    });
    expect(optionalLine).not.toBeChecked();
    expect(
      screen.getByRole("checkbox", { name: "Select line 1: Router X" }),
    ).toBeChecked();
  });

  it("rejects over-remaining and zero quantities inline", async () => {
    const user = userEvent.setup();
    const { onConfirm } = renderDialog();

    const quantity = screen.getByLabelText("Convert quantity 1");
    await user.clear(quantity);
    await user.type(quantity, "4");
    expect(
      screen.getByText("Quantity cannot exceed the remaining 3."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Create draft" }),
    ).toBeDisabled();

    await user.clear(quantity);
    await user.type(quantity, "0");
    expect(
      screen.getByRole("button", { name: "Create draft" }),
    ).toBeDisabled();

    await user.clear(quantity);
    await user.type(quantity, "2");
    const confirm = screen.getByRole("button", { name: "Create draft" });
    expect(confirm).toBeEnabled();
    await user.click(confirm);
    expect(onConfirm).toHaveBeenCalledWith(
      { lines: [{ line_no: 1, quantity: "2" }] },
      "sales_invoice",
    );
  });

  it("selects every remaining line, including optional ones", async () => {
    const user = userEvent.setup();
    renderDialog();

    await user.click(
      screen.getByRole("button", { name: "Convert all remaining" }),
    );
    expect(
      screen.getByRole("checkbox", { name: "Select line 3: Installation" }),
    ).toBeChecked();
    expect(screen.getByLabelText("Convert quantity 3")).toHaveValue("1");
    expect(
      screen.getByRole("checkbox", { name: "Select line 2: Cable" }),
    ).not.toBeChecked();
  });

  it("requires a project and work order before creating a construction invoice", async () => {
    const user = userEvent.setup();
    const onConfirm = vi.fn();

    function Harness() {
      const [projectId, setProjectId] = useState("");
      const [workOrderId, setWorkOrderId] = useState("");
      const [billType, setBillType] = useState("running");
      return (
        <ConversionDialog
          open
          onOpenChange={() => undefined}
          sourceDocType="quotation"
          sourceDocNumber="QT-0012"
          sourceLines={sourceLines}
          allowedTargets={[
            { doc_type: "construction_invoice", label: "Construction Invoice" },
          ]}
          defaultTargetType="construction_invoice"
          construction={{
            projects: [{ id: "proj-1", label: "Metro Tower" }],
            workOrders: [{ id: "wo-1", label: "WO-100" }],
            projectId,
            workOrderId,
            billType,
            onProjectChange: (id) => {
              setProjectId(id);
              setWorkOrderId("");
            },
            onWorkOrderChange: setWorkOrderId,
            onBillTypeChange: setBillType,
          }}
          onConfirm={onConfirm}
        />
      );
    }

    render(
      <AppProviders>
        <Harness />
      </AppProviders>,
    );

    const createDraft = screen.getByRole("button", { name: "Create draft" });
    expect(createDraft).toBeDisabled();
    expect(
      screen.getByText(
        "Select a project and work order to create the construction invoice.",
      ),
    ).toBeInTheDocument();

    await user.selectOptions(screen.getByLabelText(/Project/), "proj-1");
    expect(createDraft).toBeDisabled();

    await user.selectOptions(screen.getByLabelText(/Work order/), "wo-1");
    expect(createDraft).toBeEnabled();

    await user.selectOptions(screen.getByLabelText("Bill type"), "final");
    await user.click(createDraft);
    expect(onConfirm).toHaveBeenCalledWith(
      { lines: [{ line_no: 1, quantity: "3" }] },
      "construction_invoice",
    );
  });
});

describe("SalesPage, SalesInvoiceEditorPage, and SalesInvoiceDetailPage", () => {
  beforeEach(() => {
    useUIStore.setState({
      activeBusinessId: "biz-1",
      activeFinancialYearId: "fy-1",
      paletteOpen: false,
    });
    vi.mocked(invoke).mockReset();
  });

  function mockSalesCommands(custom?: (cmd: string, args: unknown) => unknown) {
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (custom) {
        const res = custom(command, args);
        if (res !== undefined) return res;
      }
      if (command === "get_auth_session") {
        return {
          user: { id: "user-test", username: "owner" },
          can_signup: false,
        };
      }
      if (command === "get_setup_status") {
        return {
          is_complete: true,
          business_id: "biz-1",
          financial_year_id: "fy-1",
        };
      }
      if (command === "list_states") {
        return [
          { code: "27", name: "Maharashtra", is_ut: false },
          { code: "29", name: "Karnataka", is_ut: false },
        ];
      }
      if (command === "get_business_settings") {
        return {
          profile: {
            id: "biz-1",
            legal_name: "Tectune",
            trade_name: null,
            gstin: "27AAPFU0939F1ZV",
            pan: "AAPFU0939F",
            registration_type: "regular",
            address_line1: null,
            address_line2: null,
            city: null,
            state_code: "27",
            pincode: null,
            phone: null,
            email: null,
            logo_data_url: null,
            bank_name: null,
            bank_account_no: null,
            bank_ifsc: null,
            bank_branch: null,
            bank_upi_id: null,
            invoice_terms: "Net 30",
            invoice_footer: null,
          },
          active_financial_year: {
            id: "fy-1",
            label: "2026-27",
            start_date: "2026-04-01",
            end_date: "2027-03-31",
            is_active: true,
            is_locked: false,
          },
          document_series: [],
        };
      }
      if (command === "list_parties") {
        return { items: [sampleParty], total: 1 };
      }
      if (command === "list_items") {
        return { items: [sampleItem], total: 1 };
      }
      if (command === "list_sales_invoices") {
        return { items: [sampleSummary], total: 1 };
      }
      if (command === "get_sales_invoice") {
        return sampleDetail;
      }
      if (command === "get_last_sale_rates") {
        return [];
      }
      if (command === "get_document_workflow") {
        return {
          id: "inv-1",
          doc_type: "sales_invoice",
          doc_number: "INV-0001",
          status: "issued",
          workflow_status: "issued",
          allowed_statuses: [],
          valid_until: null,
          expired: false,
          allowed_transitions: [],
          has_successor: false,
        };
      }
      if (command === "list_warehouses") {
        return [];
      }
      if (command === "transition_document") {
        return {
          id: "inv-1",
          doc_type: "sales_invoice",
          doc_number: "INV-0001",
          status: "issued",
          workflow_status: "sent",
          allowed_statuses: [],
          valid_until: null,
          expired: false,
          allowed_transitions: [],
          has_successor: false,
        };
      }
      if (command === "convert_document") {
        return "converted-1";
      }
      if (command === "list_document_links") {
        return [];
      }
      if (command === "link_advance_receipt") {
        return null;
      }
      if (command === "revise_quotation") {
        return { ...sampleDetail, id: "revised-1", status: "draft" };
      }
      if (command === "mark_challan_delivered") {
        return sampleDetail;
      }
      if (command === "list_pending_returns") {
        return [];
      }
      if (command === "list_payments") {
        return { items: [], total: 0 };
      }
      if (command === "calc_invoice_preview") {
        return {
          document_kind: "tax_invoice",
          tax_regime: "inter_state_igst",
          state_tax_kind: "none",
          is_reverse_charge: false,
          lines: [
            {
              hsn_sac: "8471",
              quantity: "1",
              unit_price: "200.00",
              gross: "200.00",
              discount: "0.00",
              taxable_value: "200.00",
              gst_rate_bps: 1800,
              cess_bps: 0,
              cgst: "0.00",
              sgst: "0.00",
              igst: "36.00",
              cess: "0.00",
              total_tax: "36.00",
              line_total: "236.00",
            },
          ],
          hsn_summary: [],
          total_gross: "200.00",
          total_discount: "0.00",
          total_taxable: "200.00",
          total_cgst: "0.00",
          total_sgst: "0.00",
          total_igst: "36.00",
          total_cess: "0.00",
          total_tax: "36.00",
          subtotal_before_round_off: "236.00",
          round_off: "0.00",
          grand_total: "236.00",
          reverse_charge_tax: "0.00",
          amount_in_words: "Rupees Two Hundred Thirty Six Only",
        };
      }
      return { healthy: true };
    });
  }

  function mount(path = "/sales") {
    const router = createMemoryRouter(routes, { initialEntries: [path] });
    render(
      <AppProviders>
        <RouterProvider router={router} />
      </AppProviders>,
    );
    return router;
  }

  it("renders sales list, filters, and navigates to detail on Enter", async () => {
    const user = userEvent.setup();
    mockSalesCommands();
    const router = mount("/sales");

    const numCell = await screen.findByText("INV-0001");
    expect(numCell).toBeInTheDocument();
    expect(screen.getByText("₹236.00")).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "Credit Notes" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "list_sales_invoices",
        expect.objectContaining({
          input: expect.objectContaining({ doc_type: "credit_note" }),
        }),
        undefined,
      ),
    );

    const liveRow = (await screen.findByText("INV-0001")).closest("tr");
    liveRow?.focus();
    await user.keyboard("{Enter}");
    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/sales/inv-1"),
    );
  });

  it("shows the workflow badge, expired chip, and allowed transition buttons", async () => {
    const user = userEvent.setup();
    mockSalesCommands((cmd) =>
      cmd === "get_sales_invoice"
        ? {
            ...sampleDetail,
            doc_type: "quotation",
            doc_number: "QT-0007",
            workflow_status: "sent",
            workflow_expired: true,
            allowed_workflow_transitions: ["accepted", "rejected"],
          }
        : undefined,
    );
    mount("/sales/inv-1");

    expect(
      await screen.findByLabelText("Workflow status: Sent"),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Expired")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Mark accepted" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Mark rejected" }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Mark accepted" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "transition_document",
        {
          input: {
            doc_type: "quotation",
            id: "inv-1",
            to_status: "accepted",
            note: null,
          },
        },
        undefined,
      ),
    );
  });

  it("renders a lineage strip that resolves the source document number", async () => {
    mockSalesCommands((cmd, args) => {
      if (cmd === "get_sales_invoice") {
        const id = (args as { id: string }).id;
        if (id === "source-1") {
          return {
            ...sampleDetail,
            id: "source-1",
            doc_type: "quotation",
            doc_number: "QT-0012",
          };
        }
        return {
          ...sampleDetail,
          id: "pi-1",
          doc_type: "proforma_invoice",
          doc_number: "PI-0007",
          workflow_status: "sent",
        };
      }
      if (cmd === "list_document_links") {
        return [
          {
            id: "link-1",
            source_doc_type: "quotation",
            source_doc_id: "source-1",
            target_doc_type: "proforma_invoice",
            target_doc_id: "pi-1",
            target_doc_number: "PI-0007",
            moved_stock: false,
            lines: [],
          },
        ];
      }
      return undefined;
    });
    mount("/sales/pi-1");

    const sourceLink = await screen.findByRole("link", {
      name: "From QT-0012",
    });
    expect(sourceLink).toHaveAttribute("href", "/sales/source-1");
    expect(
      screen.getByRole("navigation", { name: "Document lineage" }),
    ).toBeInTheDocument();
  });

  it("keeps one-click full conversion with an empty line selection for a single-line document", async () => {
    const user = userEvent.setup();
    mockSalesCommands((cmd) =>
      cmd === "get_sales_invoice"
        ? {
            ...sampleDetail,
            doc_type: "quotation",
            doc_number: "QT-0001",
            workflow_status: "sent",
          }
        : undefined,
    );
    mount("/sales/inv-1");

    await screen.findByRole("heading", { name: "QT-0001" });
    await user.click(
      screen.getByRole("button", { name: "Convert document" }),
    );
    await user.click(
      await screen.findByRole("menuitem", {
        name: "Convert to Proforma Invoice",
      }),
    );

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "convert_document",
        {
          input: expect.objectContaining({
            source_doc_type: "quotation",
            target_doc_type: "proforma_invoice",
            line_numbers: [],
          }),
        },
        undefined,
      ),
    );
    const convertCall = vi
      .mocked(invoke)
      .mock.calls.find(([command]) => command === "convert_document");
    expect(convertCall?.[1]).not.toHaveProperty("input.line_quantities");
  });

  it("converts a quotation into a construction invoice with the chosen project and work order", async () => {
    const user = userEvent.setup();
    mockSalesCommands((cmd) => {
      if (cmd === "get_sales_invoice") {
        return {
          ...sampleDetail,
          doc_type: "quotation",
          doc_number: "QT-0009",
          workflow_status: "sent",
        };
      }
      if (cmd === "list_projects") {
        return [
          {
            id: "proj-1",
            name: "Metro Tower",
            party_id: "party-1",
            party_name: "Acme Traders",
            site_address: null,
            default_sac: null,
            is_active: true,
            created_at: "2026-06-01T00:00:00Z",
            updated_at: "2026-06-01T00:00:00Z",
          },
        ];
      }
      if (cmd === "list_work_orders") {
        return [
          {
            id: "wo-1",
            project_id: "proj-1",
            wo_no: "WO-100",
            wo_date: "2026-06-01",
            contract_value: "100000.00",
            approved_variations: "0.00",
            notes: null,
            created_at: "2026-06-01T00:00:00Z",
            updated_at: "2026-06-01T00:00:00Z",
          },
        ];
      }
      return undefined;
    });
    mount("/sales/inv-1");

    await screen.findByRole("heading", { name: "QT-0009" });
    await user.click(
      screen.getByRole("button", { name: "Convert document" }),
    );
    await user.click(
      await screen.findByRole("menuitem", {
        name: "Convert to Construction Invoice",
      }),
    );

    // The dialog opens even though the quotation has a single line, because a
    // project and work order must be chosen first.
    expect(
      await screen.findByRole("heading", {
        name: "Convert Construction Invoice",
      }),
    ).toBeInTheDocument();

    await screen.findByRole("option", { name: "Metro Tower" });
    await user.selectOptions(screen.getByLabelText(/Project/), "proj-1");

    await screen.findByRole("option", { name: "WO-100" });
    await user.selectOptions(screen.getByLabelText(/Work order/), "wo-1");

    await user.click(screen.getByRole("button", { name: "Create draft" }));

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "convert_document",
        {
          input: expect.objectContaining({
            source_doc_type: "quotation",
            target_doc_type: "construction_invoice",
            construction: {
              project_id: "proj-1",
              work_order_id: "wo-1",
              bill_type: "running",
            },
          }),
        },
        undefined,
      ),
    );
  });

  it("sends the selected lines and quantities from the partial conversion dialog", async () => {
    const user = userEvent.setup();
    const secondLine = {
      ...sampleDetail.lines[0],
      id: "line-2",
      line_no: 2,
      item_name_snapshot: "Switch",
      quantity: "2",
    };
    mockSalesCommands((cmd) =>
      cmd === "get_sales_invoice"
        ? {
            ...sampleDetail,
            doc_type: "quotation",
            doc_number: "QT-0012",
            workflow_status: "sent",
            lines: [sampleDetail.lines[0], secondLine],
          }
        : undefined,
    );
    mount("/sales/inv-1");

    await screen.findByRole("heading", { name: "QT-0012" });
    await user.click(
      screen.getByRole("button", { name: "Convert document" }),
    );
    await user.click(
      await screen.findByRole("menuitem", {
        name: "Convert to Proforma Invoice",
      }),
    );

    expect(
      await screen.findByRole("heading", { name: "Convert Proforma Invoice" }),
    ).toBeInTheDocument();
    const quantity = screen.getByLabelText("Convert quantity 1");
    await user.clear(quantity);
    await user.type(quantity, "0.5");
    const submit = screen.getByRole("button", { name: "Create draft" });
    expect(submit).toBeEnabled();
    await user.click(submit);

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "convert_document",
        {
          input: expect.objectContaining({
            source_doc_type: "quotation",
            target_doc_type: "proforma_invoice",
            line_numbers: [],
            line_quantities: [
              { line_no: 1, quantity: "0.5" },
              { line_no: 2, quantity: "2" },
            ],
          }),
        },
        undefined,
      ),
    );
  });

  it("surfaces a backend conversion rejection in the action error region", async () => {
    const user = userEvent.setup();
    const secondLine = {
      ...sampleDetail.lines[0],
      id: "line-2",
      line_no: 2,
      item_name_snapshot: "Switch",
      quantity: "2",
    };
    mockSalesCommands((cmd) => {
      if (cmd === "convert_document") {
        return Promise.reject({
          code: "VALIDATION_ERROR",
          message: "Quantity exceeds the remaining quantity.",
          fields: null,
        });
      }
      if (cmd === "get_sales_invoice") {
        return {
          ...sampleDetail,
          doc_type: "delivery_challan",
          doc_number: "DC-0005",
          workflow_status: "issued",
          lines: [sampleDetail.lines[0], secondLine],
        };
      }
      return undefined;
    });
    mount("/sales/inv-1");

    await screen.findByRole("heading", { name: "DC-0005" });
    await user.click(
      screen.getByRole("button", { name: "Convert document" }),
    );
    await user.click(
      await screen.findByRole("menuitem", {
        name: "Convert to Sales Tax Invoice",
      }),
    );
    await user.click(await screen.findByRole("button", { name: "Create draft" }));

    expect(
      await screen.findAllByText("Quantity exceeds the remaining quantity."),
    ).not.toHaveLength(0);
  });

  it("lists pending returns in a collapsible section", async () => {
    const user = userEvent.setup();
    mockSalesCommands((cmd) =>
      cmd === "list_pending_returns"
        ? [
            {
              id: "dc-1",
              doc_number: "DC-0007",
              party_id: "party-1",
              party_name: "Acme Traders",
              expected_return_date: "2026-06-10",
              days_overdue: 5,
            },
          ]
        : undefined,
    );
    mount("/sales");

    await user.click(
      await screen.findByRole("button", { name: /Pending returns/ }),
    );
    expect(await screen.findByText("DC-0007")).toBeInTheDocument();
    const panel = document.getElementById("pending-returns-panel");
    expect(panel).not.toBeNull();
    expect(within(panel as HTMLElement).getByText("Acme Traders")).toBeInTheDocument();
    expect(screen.getByText("5 days overdue")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "DC-0007" })).toHaveAttribute(
      "href",
      "/sales/dc-1",
    );
  });

  it("opens invoice preview in a right-side sheet", async () => {
    const user = userEvent.setup();
    mockSalesCommands();
    mount("/sales");

    await user.click(
      await screen.findByRole("button", {
        name: "Preview invoice INV-0001",
      }),
    );
    const preview = await screen.findByRole("dialog", {
      name: "Invoice preview",
    });
    expect(preview).toHaveAttribute("data-slot", "sheet-content");
    expect(preview).toHaveAttribute("data-side", "right");
    expect(
      within(preview).getByRole("group", { name: "Invoice preview controls" }),
    ).toBeInTheDocument();
  });

  it("scopes register selection to the filtered rows without opening a document", async () => {
    const user = userEvent.setup();
    const second = { ...sampleSummary, id: "inv-2", doc_number: "INV-0002" };
    const credit = {
      ...sampleSummary,
      id: "credit-1",
      doc_number: "CN-0001",
      doc_type: "credit_note",
    };
    mockSalesCommands((command, args) => {
      if (command !== "list_sales_invoices") return undefined;
      const { input } = args as { input: { doc_type: string | null } };
      return input.doc_type === "credit_note"
        ? { items: [credit], total: 1 }
        : { items: [sampleSummary, second], total: 2 };
    });
    const router = mount();

    const first = await screen.findByRole("checkbox", { name: /INV-0001/ });
    const other = screen.getByRole("checkbox", { name: /INV-0002/ });
    const selectAll = within(
      screen.getByRole("table").querySelector("thead")!,
    ).getByRole("checkbox");
    await user.click(first);
    expect(first).toBeChecked();
    expect(selectAll).toBePartiallyChecked();
    other.focus();
    await user.keyboard("[Space]");
    expect(other).toBeChecked();
    expect(selectAll).toBeChecked();
    expect(router.state.location.pathname).toBe("/sales");

    await user.click(screen.getByRole("tab", { name: "Credit Notes" }));
    const creditCheckbox = await screen.findByRole("checkbox", {
      name: /CN-0001/,
    });
    expect(creditCheckbox).not.toBeChecked();
    await user.click(
      within(screen.getByRole("table").querySelector("thead")!).getByRole(
        "checkbox",
      ),
    );
    expect(creditCheckbox).toBeChecked();
    expect(
      screen.queryByRole("checkbox", { name: /INV-0001/ }),
    ).not.toBeInTheDocument();
  });

  it("toggles the sales date header and sends the sort to the register query", async () => {
    const user = userEvent.setup();
    mockSalesCommands();
    mount("/sales");

    const date = await screen.findByRole("button", { name: "Date" });
    const heading = screen.getByRole("columnheader", { name: "Date" });
    expect(heading).toHaveAttribute("aria-sort", "descending");
    expect(date.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
    for (const [direction, aria] of [
      ["asc", "ascending"],
      ["desc", "descending"],
    ] as const) {
      await user.click(date);
      expect(heading).toHaveAttribute("aria-sort", aria);
      await waitFor(() =>
        expect(invoke).toHaveBeenLastCalledWith(
          "list_sales_invoices",
          expect.objectContaining({
            input: expect.objectContaining({
              sort_by: "doc_date",
              sort_dir: direction,
              offset: 0,
            }),
          }),
          undefined,
        ),
      );
    }
  });

  it("selects or clears all invoice lines without following their stock links", async () => {
    const user = userEvent.setup();
    const additionalLine = {
      ...sampleDetail.lines[0]!,
      id: "line-2",
      line_no: 2,
      item_name_snapshot: "Router Y",
    };
    mockSalesCommands((command) =>
      command === "get_sales_invoice"
        ? {
            ...sampleDetail,
            lines: [...sampleDetail.lines, additionalLine],
          }
        : undefined,
    );
    const router = mount("/sales/inv-1");

    const item = await screen.findByRole("link", { name: "Router X" });
    expect(item).toHaveAttribute("href", "/inventory/item-1");
    expect(item).toHaveClass("underline");
    const parent = screen.getByRole("checkbox", {
      name: "Select all line items",
    });
    const line = screen.getByRole("checkbox", {
      name: "Select line 1: Router X",
    });
    const second = screen.getByRole("checkbox", {
      name: "Select line 2: Router Y",
    });
    await user.click(line);
    expect(line).toBeChecked();
    expect(parent).toBePartiallyChecked();
    await user.click(parent);
    expect(parent).toBeChecked();
    expect(second).toBeChecked();
    await user.click(parent);
    expect(parent).not.toBeChecked();
    expect(line).not.toBeChecked();
    expect(second).not.toBeChecked();
    expect(router.state.location.pathname).toBe("/sales/inv-1");
    await user.click(item);
    expect(router.state.location.pathname).toBe("/inventory/item-1");
  });

  it("filters and clears both dates from a single date-range control", async () => {
    vi.setSystemTime(new Date(2026, 3, 15, 12));
    onTestFinished(() => {
      vi.useRealTimers();
    });
    const user = userEvent.setup();
    mockSalesCommands();
    mount();
    expect(
      await screen.findByRole("searchbox", { name: "Search sales documents" }),
    ).toBeVisible();
    expect(screen.queryByLabelText("Date from")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Date range" }));
    const picker = within(
      await screen.findByRole("dialog", { name: "Date range" }),
    );
    await user.click(picker.getByRole("button", { name: "Date from" }));
    await user.click(
      await screen.findByRole("button", { name: /April 2nd, 2026/ }),
    );
    await user.click(picker.getByRole("button", { name: "Date to" }));
    expect(
      await screen.findByRole("button", { name: /April 1st, 2026/ }),
    ).toHaveAttribute("aria-disabled", "true");
    await user.click(screen.getByRole("button", { name: /April 30th, 2026/ }));
    const expectDates = (date_from: string | null, date_to: string | null) =>
      expect(invoke).toHaveBeenCalledWith(
        "list_sales_invoices",
        expect.objectContaining({
          input: expect.objectContaining({ date_from, date_to }),
        }),
        undefined,
      );
    await waitFor(() => expectDates("2026-04-02", "2026-04-30"));

    vi.mocked(invoke).mockClear();
    await user.click(picker.getByRole("button", { name: "Clear" }));
    expect(picker.getByRole("button", { name: "Date from" })).toHaveTextContent(
      "Pick a date",
    );
    expect(picker.getByRole("button", { name: "Date to" })).toHaveTextContent(
      "Pick a date",
    );
    await waitFor(() => expectDates(null, null));
    await user.click(picker.getByRole("button", { name: "Done" }));
    expect(
      screen.queryByRole("dialog", { name: "Date range" }),
    ).not.toBeInTheDocument();
  });

  it("validates editor, adds/deletes lines, previews via Rust, and issues with confirmation", async () => {
    const user = userEvent.setup();
    mockSalesCommands((cmd) => {
      if (cmd === "create_sales_draft") {
        return { ...sampleDetail, status: "draft", doc_number: null };
      }
      if (cmd === "issue_sales_invoice") {
        return sampleDetail;
      }
      return undefined;
    });
    const router = mount("/sales/new");

    // Validation errors on empty submit
    await user.click(await screen.findByRole("button", { name: "Save draft" }));
    expect(
      await screen.findByText("Select a customer/party."),
    ).toBeInTheDocument();
    expect(screen.getByText("Select an item.")).toBeInTheDocument();

    // Select party -> auto-fills PoS to the Bill To state
    await user.selectOptions(
      screen.getByLabelText("Party (Customer) *"),
      "party-1",
    );
    expect(screen.getByLabelText("Place of supply *")).toHaveValue("27");

    // Add and remove a second line
    await user.click(screen.getByRole("button", { name: /\+ Add line/ }));
    expect(screen.getByLabelText("Remove line 2")).toBeInTheDocument();
    await user.click(screen.getByLabelText("Remove line 2"));

    // Pick item on line 1 via ItemPicker dialog
    await user.click(screen.getByRole("button", { name: "Select item…" }));
    await user.click(await screen.findByText("Router X (RTR-1)"));

    // Debounced calc_invoice_preview updates totals
    expect(await screen.findAllByText("₹236.00")).not.toHaveLength(0);
    expect(
      screen.getByText("Rupees Two Hundred Thirty Six Only"),
    ).toBeInTheDocument();

    // Issue invoice -> confirmation dialog -> confirm
    await user.click(screen.getByRole("button", { name: "Issue invoice" }));
    expect(
      await screen.findByRole("heading", { name: "Confirm issue" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Confirm issue" }));

    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/sales/inv-1"),
    );
    expect(
      await screen.findByRole("heading", { name: "INV-0001" }),
    ).toBeInTheDocument();
  });

  it("shows the applied scheme and its unconfirmed GST flag on the line", async () => {
    const user = userEvent.setup();
    mockSalesCommands((cmd) => {
      if (cmd === "resolve_prices") {
        return {
          lines: [
            {
              item_id: "item-1",
              unit_price: "100.00",
              price_source: "default_price_list",
              price_list_id: "pl-1",
              price_list_name: "Festive",
              discount_steps: [],
              free_quantity: "1.000",
              scheme_id: "scheme-1",
              scheme_label: "Diwali buy 10 get 1",
              scheme_gst_unconfirmed: true,
            },
          ],
        };
      }
      return undefined;
    });
    mount("/sales/new");

    await screen.findByRole("option", { name: /Acme Traders/ });
    await user.selectOptions(
      await screen.findByLabelText("Party (Customer) *"),
      "party-1",
    );
    await user.click(screen.getByRole("button", { name: "Select item…" }));
    await user.click(await screen.findByText("Router X (RTR-1)"));

    expect(await screen.findByText("Scheme: Diwali buy 10 get 1")).toBeInTheDocument();
    expect(
      screen.getByText(
        "The GST treatment of this scheme's free goods is not confirmed. Check it with your CA.",
      ),
    ).toBeInTheDocument();
  });

  it.each([
    { status: "cancelled" },
    { doc_type: "credit_note" },
    { document_kind: "bill_of_supply" },
    { supplier_registration_type: "composition" },
    { buyer_type: "unregistered" },
    { financial_year_id: "fy-other" },
    { business_id: "biz-other" },
  ])(
    "does not offer GST JSON for an ineligible invoice (%j)",
    async (overrides) => {
      mockSalesCommands((cmd) =>
        cmd === "get_sales_invoice"
          ? { ...sampleDetail, ...overrides }
          : undefined,
      );
      mount("/sales/inv-1");

      await screen.findByRole("heading", { name: "INV-0001" });
      expect(
        screen.queryByRole("region", { name: "GST portal JSON" }),
      ).not.toBeInTheDocument();
    },
  );

  it("offers IRP only for an eligible service invoice", async () => {
    mockSalesCommands((cmd) =>
      cmd === "get_sales_invoice"
        ? {
            ...sampleDetail,
            lines: sampleDetail.lines.map((line) => ({
              ...line,
              is_service_snapshot: true,
            })),
          }
        : undefined,
    );
    mount("/sales/inv-1");

    expect(
      await screen.findByRole("button", { name: "Export IRP JSON" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Standalone e-way bill export" }),
    ).not.toBeInTheDocument();
  });

  it("exports scoped IRP JSON and distinguishes a cancelled save", async () => {
    const user = userEvent.setup();
    let saved = false;
    mockSalesCommands((cmd) =>
      cmd === "export_gst_portal_json" ? saved : undefined,
    );
    mount("/sales/inv-1");

    const exportButton = await screen.findByRole("button", {
      name: "Export IRP JSON",
    });
    await user.click(exportButton);
    expect(
      await screen.findByText("Save cancelled. No file was saved."),
    ).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith(
      "export_gst_portal_json",
      {
        input: {
          invoice_id: "inv-1",
          business_id: "biz-1",
          financial_year_id: "fy-1",
          transport: null,
        },
      },
      undefined,
    );

    saved = true;
    await user.click(exportButton);
    expect(await screen.findByText("IRP JSON saved.")).toBeInTheDocument();
    expect(
      screen.queryByText("Save cancelled. No file was saved."),
    ).not.toBeInTheDocument();
  });

  it("blocks invalid road transport and missing standalone confirmation", async () => {
    const user = userEvent.setup();
    mockSalesCommands();
    mount("/sales/inv-1");

    await user.click(
      await screen.findByRole("button", {
        name: "Standalone e-way bill export",
      }),
    );
    await user.type(screen.getByLabelText("Vehicle number"), "ka-01 ab 1234");
    const distance = screen.getByLabelText("Distance (km)");
    await user.type(distance, "12.5");
    const submit = screen.getByRole("button", {
      name: "Export standalone e-way bill JSON",
    });
    await user.click(submit);
    expect(
      await screen.findByText("Enter a whole number of kilometres."),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Confirm the supplier is not IRN-enabled for this transaction.",
      ),
    ).toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalledWith(
      "export_gst_portal_json",
      expect.anything(),
      undefined,
    );
  });

  it("exports confirmed road transport with a normalized vehicle number", async () => {
    const user = userEvent.setup();
    mockSalesCommands((cmd) =>
      cmd === "export_gst_portal_json" ? true : undefined,
    );
    mount("/sales/inv-1");

    await user.click(
      await screen.findByRole("button", {
        name: "Standalone e-way bill export",
      }),
    );
    await user.type(screen.getByLabelText("Vehicle number"), "ka-01 ab 1234");
    await user.type(screen.getByLabelText("Distance (km)"), "125");
    const confirmation = screen.getByRole("checkbox", {
      name: /I confirm the supplier/,
    });
    await user.click(confirmation);
    await user.click(
      screen.getByRole("button", { name: "Export standalone e-way bill JSON" }),
    );
    expect(
      await screen.findByText("Standalone e-way bill JSON saved."),
    ).toBeInTheDocument();
    expect(confirmation).not.toBeChecked();
    expect(invoke).toHaveBeenCalledWith(
      "export_gst_portal_json",
      {
        input: {
          invoice_id: "inv-1",
          business_id: "biz-1",
          financial_year_id: "fy-1",
          transport: expect.objectContaining({
            vehicle_number: "KA01AB1234",
            distance_km: 125,
            confirm_standalone: true,
          }),
        },
      },
      undefined,
    );
  });

  it("does not expose raw GST export error details", async () => {
    const user = userEvent.setup();
    mockSalesCommands((cmd) => {
      if (cmd === "export_gst_portal_json") {
        return Promise.reject({
          code: "VALIDATION_ERROR",
          message: "Private file path",
          fields: { vehicle_number: "Private vehicle value" },
        });
      }
      return undefined;
    });
    mount("/sales/inv-1");

    await user.click(
      await screen.findByRole("button", { name: "Export IRP JSON" }),
    );
    expect(
      await screen.findByText(
        /This invoice or its transport details could not be exported/,
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Private/)).not.toBeInTheDocument();
  });

  it("does not carry road transport inputs or confirmation to another invoice", async () => {
    const user = userEvent.setup();
    mockSalesCommands((cmd, args) => {
      if (
        cmd === "get_sales_invoice" &&
        (args as { id: string }).id === "inv-2"
      ) {
        return { ...sampleDetail, id: "inv-2", doc_number: "INV-0002" };
      }
      return undefined;
    });
    const router = mount("/sales/inv-1");

    await user.click(
      await screen.findByRole("button", {
        name: "Standalone e-way bill export",
      }),
    );
    await user.type(screen.getByLabelText("Vehicle number"), "KA01AB1234");
    await user.click(
      screen.getByRole("checkbox", { name: /I confirm the supplier/ }),
    );
    await act(async () => {
      await router.navigate("/sales/inv-2");
    });
    await screen.findByRole("heading", { name: "INV-0002" });
    await user.click(
      screen.getByRole("button", { name: "Standalone e-way bill export" }),
    );
    expect(screen.getByLabelText("Vehicle number")).toHaveValue("");
    expect(
      screen.getByRole("checkbox", { name: /I confirm the supplier/ }),
    ).not.toBeChecked();
  });

  it("supports cancel with required reason and credit note creation from detail view", async () => {
    const user = userEvent.setup();
    let cancelled = false;
    mockSalesCommands((cmd) => {
      if (cmd === "cancel_sales_invoice") {
        cancelled = true;
        return {
          ...sampleDetail,
          status: "cancelled",
          cancel_reason: "Wrong price",
        };
      }
      if (cmd === "get_sales_invoice") {
        return cancelled
          ? {
              ...sampleDetail,
              status: "cancelled",
              cancel_reason: "Wrong price",
            }
          : sampleDetail;
      }
      return undefined;
    });

    const router = mount("/sales/inv-1");
    await screen.findByRole("heading", { name: "INV-0001" });

    // Credit note navigation
    await user.click(screen.getByRole("button", { name: "Credit Note" }));
    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/sales/new"),
    );
    expect(router.state.location.search).toContain("docType=credit_note");
    expect(router.state.location.search).toContain("linkedInvoiceId=inv-1");

    // Navigate back to detail and test cancel dialog validation
    const router2 = mount("/sales/inv-1");
    await screen.findByRole("heading", { name: "INV-0001" });
    const cancelButton = screen.getByRole("button", {
      name: /^discard$/i,
    });
    expect(cancelButton.parentElement?.firstElementChild).toBe(cancelButton);
    await user.click(cancelButton);
    await user.click(screen.getByRole("button", { name: "Confirm cancel" }));
    expect(
      await screen.findByText("Cancellation reason is required."),
    ).toBeInTheDocument();

    await user.type(
      screen.getByLabelText("Cancellation reason *"),
      "Wrong price",
    );
    await user.click(screen.getByRole("button", { name: "Confirm cancel" }));
    expect(await screen.findByText("Wrong price")).toBeInTheDocument();
    expect(router2.state.location.pathname).toBe("/sales/inv-1");
  });

  it("places Quick add party as the first option in the Party dropdown without an external button", async () => {
    const user = userEvent.setup();
    mockSalesCommands();
    mount("/sales/new");

    const partySelect = (await screen.findByLabelText(
      "Party (Customer) *",
    )) as HTMLSelectElement;
    expect(
      screen.queryByRole("button", { name: /\+ Quick add party/i }),
    ).not.toBeInTheDocument();
    expect(partySelect.options[0]?.textContent).toBe("+ Quick add party");
    expect(partySelect.value).toBe("");

    await user.selectOptions(partySelect, partySelect.options[0].value);
    expect(
      await screen.findByRole("heading", { name: "Quick add party" }),
    ).toBeInTheDocument();
    expect(partySelect.value).toBe("");
  });

  it("displays human-readable invoice numbers for Linked Invoice and uses date pickers", async () => {
    mockSalesCommands();
    mount("/sales/new?docType=credit_note&linkedInvoiceId=inv-1");

    const linkedSelect = (await screen.findByLabelText(
      "Linked Invoice *",
    )) as HTMLSelectElement;
    await waitFor(() => expect(linkedSelect.value).toBe("inv-1"));
    expect(linkedSelect.selectedOptions[0]?.textContent).toContain("INV-0001");
    expect(
      screen.getByRole("button", { name: "Document date *" }),
    ).toHaveAttribute("aria-haspopup", "dialog");
    expect(screen.getByRole("button", { name: "Due date" })).toHaveAttribute(
      "aria-haspopup",
      "dialog",
    );
  });

  it("shows the assistant badge on an agent-created draft in the editor", async () => {
    mockSalesCommands((cmd) =>
      cmd === "get_sales_invoice"
        ? {
            ...sampleDetail,
            status: "draft",
            doc_number: null,
            created_by_agent: true,
          }
        : undefined,
    );
    mount("/sales/inv-1/edit");

    expect(
      await screen.findByRole("heading", { name: "Edit draft" }),
    ).toBeInTheDocument();
    expect(
      await screen.findByText("Created by assistant"),
    ).toBeInTheDocument();
  });

  it.each([{ status: "issued" }, { status: "draft" }])(
    "shows the assistant badge on the detail page for a $status document created by the assistant",
    async ({ status }) => {
      mockSalesCommands((cmd) =>
        cmd === "get_sales_invoice"
          ? { ...sampleDetail, status, created_by_agent: true }
          : undefined,
      );
      mount("/sales/inv-1");

      expect(await screen.findByText("Created by assistant")).toBeInTheDocument();
    },
  );

  it("does not show the assistant badge for a user-created document", async () => {
    mockSalesCommands();
    mount("/sales/inv-1");

    await screen.findByRole("heading", { name: "INV-0001" });
    expect(screen.queryByText("Created by assistant")).not.toBeInTheDocument();
  });

  it("opens the issue confirmation dialog and issues only on confirm", async () => {
    const user = userEvent.setup();
    mockSalesCommands((cmd) => {
      if (cmd === "get_sales_invoice") {
        return { ...sampleDetail, id: "inv-1", status: "draft" };
      }
      if (cmd === "issue_sales_invoice") {
        return { ...sampleDetail, id: "inv-1", status: "issued" };
      }
      return undefined;
    });
    mount("/sales/inv-1");
    await user.click(await screen.findByRole("button", { name: /Issue now/ }));
    const dialog = await screen.findByRole("dialog", {
      name: "Issue this document?",
    });
    expect(invoke).not.toHaveBeenCalledWith(
      "issue_sales_invoice",
      expect.anything(),
    );
    await user.click(
      within(dialog).getByRole("button", { name: "Issue document" }),
    );
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "issue_sales_invoice",
        { id: "inv-1", caller: null },
        undefined,
      ),
    );
  });

  it("shows the Godown selector with the default godown first when several exist", async () => {
    const user = userEvent.setup();
    mockSalesCommands((cmd) =>
      cmd === "list_warehouses"
        ? [
            {
              id: "wh-2",
              name: "Branch Godown",
              code: "G2",
              address: null,
              gstin: null,
              negative_stock_policy: null,
              is_default: false,
              is_active: true,
            },
            {
              id: "wh-1",
              name: "Main Godown",
              code: "G1",
              address: null,
              gstin: null,
              negative_stock_policy: null,
              is_default: true,
              is_active: true,
            },
          ]
        : undefined,
    );
    mount("/sales/new");

    const select = (await screen.findByLabelText("Godown")) as HTMLSelectElement;
    expect(select.tagName).toBe("SELECT");
    expect(select.value).toBe("");
    const labels = Array.from(select.options).map((option) =>
      option.textContent,
    );
    expect(labels).toEqual([
      "Default godown",
      "Main Godown (default)",
      "Branch Godown",
    ]);

    await user.selectOptions(select, "wh-2");
    expect(select.value).toBe("wh-2");
  });

  it("hides the Godown selector when there is only one godown", async () => {
    mockSalesCommands((cmd) =>
      cmd === "list_warehouses"
        ? [
            {
              id: "wh-1",
              name: "Main Godown",
              code: "G1",
              address: null,
              gstin: null,
              negative_stock_policy: null,
              is_default: true,
              is_active: true,
            },
          ]
        : undefined,
    );
    mount("/sales/new");

    expect(
      await screen.findByRole("heading", { name: "New sales document" }),
    ).toBeInTheDocument();
    await screen.findByRole("option", { name: /Acme Traders/ });
    expect(screen.queryByLabelText("Godown")).not.toBeInTheDocument();
  });

  it("opens the issue confirmation from the assistant deep link", async () => {
    mockSalesCommands((cmd) => {
      if (cmd === "get_sales_invoice") {
        return { ...sampleDetail, id: "inv-1", status: "draft" };
      }
      return undefined;
    });
    mount("/sales/inv-1?confirmIssue=1");
    expect(
      await screen.findByRole("dialog", { name: "Issue this document?" }),
    ).toBeInTheDocument();
  });
});
