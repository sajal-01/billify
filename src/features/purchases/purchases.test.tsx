// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { AppProviders } from "@/app/providers/AppProviders";
import { routes } from "@/app/router/routes";
import { purchaseBillFormSchema } from "@/features/purchases/schemas/purchase-schema";
import { useBusinessBranding } from "@/stores/business-branding-store";
import { useUIStore } from "@/stores/ui-store";
import type {
  ItemDto,
  PartyDto,
  PurchaseBillDto,
  PurchaseBillSummaryDto,
} from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock(import("@/stores/business-branding-store"), async (importOriginal) => ({
  ...(await importOriginal()),
  useBusinessBranding: vi.fn(),
}));

const defaultBranding = {
  avatarColor: null,
  showLogo: true,
  signatureMode: null,
  signatureText: "",
  showSignature: true,
};

const sampleVendor: PartyDto = {
  id: "vendor-1",
  name: "Bharat Steel Components",
  party_type: "vendor",
  gstin: "27AABCB1234F1Z2",
  pan: "AABCB1234F",
  billing_address_line1: "MIDC Bhosari",
  billing_address_line2: null,
  billing_city: "Pune",
  billing_state_code: "27",
  billing_pincode: "411026",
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
  opening_balance_type: "cr",
  is_active: true,
  is_prospect: false,
  deleted_at: null,
  created_at: "2026-12-01T00:00:00Z",
  updated_at: "2026-12-01T00:00:00Z",
};

const sampleItem: ItemDto = {
  id: "item-1",
  name: "Steel Sheet 2mm",
  sku: "ST-2MM",
  hsn_sac_id: "hsn-7208",
  hsn_sac_code: "7208",
  unit_code: "KGS",
  unit_description: "Kilograms",
  tax_rate_id: "tr-18",
  tax_rate_bps: 1800,
  cess_bps: 0,
  tax_rate_description: "Standard rate (18%)",
  sale_price: "150.00",
  purchase_price: "100.00",
  is_service: false,
  track_stock: true,
  reorder_level: 10,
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

const sampleSummary: PurchaseBillSummaryDto = {
  id: "pb-1",
  doc_type: "purchase_bill",
  doc_number: "PB-0001",
  vendor_invoice_no: "SUPP-26-009",
  vendor_invoice_date: "2026-07-01",
  bill_date: "2026-07-02",
  due_date: "2026-08-01",
  vendor_id: "vendor-1",
  vendor_name_snapshot: "Bharat Steel Components",
  vendor_gstin_snapshot: "27AABCB1234F1Z2",
  total_taxable: "1000.00",
  total_tax: "180.00",
  grand_total: "1180.00",
  vendor_payable: "1180.00",
  eligible_itc: "180.00",
  blocked_itc_17_5: "0.00",
  is_reverse_charge: false,
  status: "posted",
  workflow_status: "received",
  expected_delivery_date: null,
  overdue: false,
};

const sampleDetail: PurchaseBillDto = {
  id: "pb-1",
  doc_type: "purchase_bill",
  linked_bill_id: null,
  linked_bill_number: null,
  return_reason: null,
  series_id: "series-pb",
  doc_number: "PB-0001",
  vendor_invoice_no: "SUPP-26-009",
  vendor_invoice_date: "2026-07-01",
  bill_date: "2026-07-02",
  due_date: "2026-08-01",
  financial_year_id: "fy-1",
  business_id: "biz-1",
  vendor_id: "vendor-1",
  supplier_registration_type: "regular",
  vendor_name_snapshot: "Bharat Steel Components",
  vendor_gstin_snapshot: "27AABCB1234F1Z2",
  vendor_pan_snapshot: "AABCB1234F",
  vendor_address_snapshot: "MIDC Bhosari, Pune - 411026",
  vendor_state_code_snapshot: "27",
  place_of_supply_state_code: "27",
  buyer_gstin_snapshot: "27AABCU9603R1ZM",
  buyer_state_code: "27",
  tax_regime: "intra_state",
  is_reverse_charge: false,
  round_off_enabled: true,
  total_gross: "1000.00",
  total_discount: "0.00",
  total_taxable: "1000.00",
  total_cgst: "90.00",
  total_sgst: "90.00",
  total_igst: "0.00",
  total_cess: "0.00",
  total_tax: "180.00",
  round_off: "0.00",
  grand_total: "1180.00",
  vendor_payable: "1180.00",
  eligible_itc: "100.00",
  ineligible_itc: "0.00",
  blocked_itc_17_5: "80.00",
  amount_in_words: "Rupees One Thousand One Hundred Eighty Only",
  hsn_summary: [
    {
      hsn_sac: "7208",
      gst_rate_bps: 1800,
      cess_bps: 0,
      total_quantity: "10",
      taxable_value: "1000.00",
      cgst: "90.00",
      sgst: "90.00",
      igst: "0.00",
      cess: "0.00",
      total_tax: "180.00",
    },
  ],
  notes: "Raw material supply",
  status: "posted",
  posted_at: "2026-07-02T10:00:00Z",
  cancelled_at: null,
  cancel_reason: null,
  created_at: "2026-07-02T10:00:00Z",
  updated_at: "2026-07-02T10:00:00Z",
  workflow_status: "received",
  po_tracking: null,
  lines: [
    {
      id: "line-1",
      line_no: 1,
      item_id: "item-1",
      item_name_snapshot: "Steel Sheet 2mm",
      item_sku_snapshot: "ST-2MM",
      hsn_sac_snapshot: "7208",
      unit_code_snapshot: "KGS",
      is_service_snapshot: false,
      quantity: "10",
      unit_price: "100.00",
      discount_kind: "none",
      discount_value: 0,
      discount_amount: "0.00",
      gross: "1000.00",
      taxable_value: "1000.00",
      gst_rate_bps: 1800,
      cess_bps: 0,
      tax_inclusive: false,
      treatment: "taxable",
      cgst: "90.00",
      sgst: "90.00",
      igst: "0.00",
      cess: "0.00",
      total_tax: "180.00",
      line_total: "1180.00",
      itc_eligibility: "blocked_17_5",
      itc_reason: "Canteen renovation capital item",
    
      unit_conversion_ratio_thousandths: 1000,
      base_quantity_thousandths: 0,
      batch_no: null,
      serial_no: null,
      expiry_date: null,
      },
  ],
};

const samplePoDetail: PurchaseBillDto = {
  ...sampleDetail,
  id: "po-1",
  doc_type: "purchase_order",
  doc_number: "PO-0001",
  vendor_invoice_no: "",
  status: "posted",
  workflow_status: "sent",
  po_tracking: {
    workflow_status: "sent",
    advance_requested: "0.00",
    advance_requested_percent: "0.00",
    early_pay_discount_percent: "0.00",
    revision: 0,
    lock_quoted_prices: false,
    consignment_value: "1180.00",
    advance_percent: "0.00",
    test_certificate_required: false,
    po_lines: [
      {
        line_id: "po-line-1",
        line_no: 1,
        item_id: "item-1",
        item_name: "Steel Plate 5mm",
        ordered_qty: "10",
        received_qty: "10",
        pending_qty: "0",
        over_received: false,
        vendor_part_code: null,
        required_by_date: null,
      },
      {
        line_id: "po-line-2",
        line_no: 2,
        item_id: "item-2",
        item_name: "Steel Rod 8mm",
        ordered_qty: "20",
        received_qty: "5",
        pending_qty: "15",
        over_received: false,
        vendor_part_code: null,
        required_by_date: null,
      },
    ],
  },
};

describe("purchase-schema and decimal safety", () => {
  it("requires itc_reason when line ITC is blocked_17_5 or ineligible", () => {
    const blockedWithoutReason = purchaseBillFormSchema.safeParse({
      doc_type: "purchase_bill",
      linked_bill_id: "",
      return_reason: "",
      vendor_invoice_no: "SUPP-01",
      vendor_invoice_date: "2026-07-01",
      bill_date: "2026-07-02",
      due_date: "",
      vendor_id: "vendor-1",
      supplier_registration_type: "regular",
      place_of_supply_state_code: "27",
      is_reverse_charge: false,
      round_off_enabled: true,
      bill_discount_pct: "",
      notes: "",
      lines: [
        {
          item_id: "item-1",
          item_name: "Catering",
          hsn_sac: "9963",
          unit_code: "NOS",
          gst_rate_bps: 500,
          cess_bps: 0,
          quantity: "1",
          unit_price: "100.00",
          discount_kind: "none",
          discount_value: "",
          tax_inclusive: false,
          treatment: "taxable",
          itc_eligibility: "blocked_17_5",
          itc_reason: "",
        },
      ],
    });
    expect(blockedWithoutReason.success).toBe(false);
  });

  it("requires linked_bill_id when doc_type is purchase_return", () => {
    const returnNoLink = purchaseBillFormSchema.safeParse({
      doc_type: "purchase_return",
      linked_bill_id: "",
      return_reason: "Damaged lot",
      vendor_invoice_no: "DN-01",
      vendor_invoice_date: "2026-07-05",
      bill_date: "2026-07-05",
      due_date: "",
      vendor_id: "vendor-1",
      supplier_registration_type: "regular",
      place_of_supply_state_code: "27",
      is_reverse_charge: false,
      round_off_enabled: true,
      bill_discount_pct: "",
      notes: "",
      lines: [
        {
          item_id: "item-1",
          item_name: "Steel Sheet 2mm",
          hsn_sac: "7208",
          unit_code: "KGS",
          gst_rate_bps: 1800,
          cess_bps: 0,
          quantity: "1",
          unit_price: "100.00",
          discount_kind: "none",
          discount_value: "",
          tax_inclusive: false,
          treatment: "taxable",
          itc_eligibility: "eligible",
          itc_reason: "",
        },
      ],
    });
    expect(returnNoLink.success).toBe(false);
  });

  it("treats warehouse_id as optional and accepts a godown id", () => {
    const base = {
      doc_type: "purchase_bill",
      linked_bill_id: "",
      return_reason: "",
      vendor_invoice_no: "SUPP-01",
      vendor_invoice_date: "2026-07-01",
      bill_date: "2026-07-02",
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
      freight_paid_by: "" as const,
      packing_terms: "",
      insurance_terms: "",
      quality_requirements: "",
      test_certificate_required: false,
      approved_by: "",
      approved_on: "",
      lines: [
        {
          item_id: "item-1",
          item_name: "Steel Sheet 2mm",
          hsn_sac: "7208",
          unit_code: "KGS",
          gst_rate_bps: 1800,
          cess_bps: 0,
          quantity: "1",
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
        },
      ],
    };
    expect(purchaseBillFormSchema.safeParse(base).success).toBe(true);
    expect(
      purchaseBillFormSchema.safeParse({ ...base, warehouse_id: "" }).success,
    ).toBe(true);
    expect(
      purchaseBillFormSchema.safeParse({ ...base, warehouse_id: "wh-1" })
        .success,
    ).toBe(true);
  });

  it("never uses parseFloat() or Number() in features/purchases or DocumentLineItemsSection", () => {
    const rawModules = {
      ...import.meta.glob<string>("/src/features/purchases/**/*.{ts,tsx}", {
        query: "?raw",
        import: "default",
        eager: true,
      }),
      ...import.meta.glob<string>(
        "/src/components/common/DocumentLineItemsSection.tsx",
        {
          query: "?raw",
          import: "default",
          eager: true,
        },
      ),
    };
    const nonTest = Object.entries(rawModules).filter(
      ([p]) => !p.includes(".test."),
    );
    expect(nonTest.length).toBeGreaterThan(4);
    for (const [p, content] of nonTest) {
      expect(content, `parseFloat found in ${p}`).not.toMatch(
        /\bparseFloat\s*\(/,
      );
      expect(content, `Number() found in ${p}`).not.toMatch(/\bNumber\s*\(/);
    }
  });
});

describe("Purchases pages & vendor workflows", () => {
  beforeEach(() => {
    useUIStore.setState({
      activeBusinessId: "biz-1",
      activeFinancialYearId: "fy-1",
      paletteOpen: false,
    });
    vi.mocked(invoke).mockReset();
    vi.mocked(useBusinessBranding).mockReturnValue(defaultBranding);
  });

  function mockCommands(custom?: (cmd: string, args: unknown) => unknown) {
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (custom) {
        const res = custom(command, args);
        if (res !== undefined) return res;
      }
      switch (command) {
        case "get_auth_session":
          return {
            user: { id: "user-test", username: "owner" },
            can_signup: false,
          };
        case "get_setup_status":
          return {
            is_complete: true,
            business_id: "biz-1",
            financial_year_id: "fy-1",
          };
        case "list_states":
          return [{ code: "27", name: "Maharashtra", is_ut: false }];
        case "get_business_settings":
          return {
            profile: {
              id: "biz-1",
              legal_name: "Tectune Manufacturing Pvt Ltd",
              trade_name: "Tectune",
              gstin: "27AABCU9603R1ZM",
              pan: "AABCU9603R",
              registration_type: "regular",
              state_code: "27",
              address_line1: "Plot 12",
              address_line2: null,
              city: "Pune",
              pincode: "411001",
              phone: null,
              email: null,
              bank_name: null,
              bank_account_no: null,
              bank_ifsc: null,
              upi_id: null,
              invoice_terms: null,
              invoice_declaration: null,
              logo_data_url: "data:image/png;base64,ISSUER",
            },
            financial_years: [],
            series: [],
            print_preferences: {
              template_id: "classic",
              show_logo: true,
              show_bank_details: true,
              show_upi_qr: true,
              show_signature_box: true,
              footer_note: null,
            },
          };
        case "get_app_info":
          return {
            name: "billify",
            version: "0.1.0",
            schema_version: 6,
            device_id: "device-test",
            platform: "windows",
            architecture: "x86_64",
            sqlite_version: "3.46.0",
            database_size_bytes: "4096",
            app_binary_size_bytes: "1048576",
          };
        case "check_db_health":
          return { ok: true, sqlite_version: "3.46.0" };
        case "list_parties":
          return { items: [sampleVendor], total: 1 };
        case "list_warehouses":
          return [];
        case "list_items":
          return { items: [sampleItem], total: 1 };
        case "list_purchase_bills":
          return { items: [sampleSummary], total: 1 };
        case "get_purchase_bill":
          return sampleDetail;
        case "get_document_workflow":
          return {
            id: "pb-1",
            doc_type: "purchase_bill",
            doc_number: "PB-0001",
            status: "posted",
            workflow_status: "received",
            allowed_statuses: [],
            valid_until: null,
            expired: false,
            allowed_transitions: [],
            has_successor: false,
          };
        case "transition_document":
          return {
            id: "pb-1",
            doc_type: "purchase_order",
            doc_number: "PO-0001",
            status: "draft",
            workflow_status: "approved",
            allowed_statuses: [],
            valid_until: null,
            expired: false,
            allowed_transitions: [],
            has_successor: false,
          };
        case "convert_document":
          return "converted-1";
        case "list_document_links":
          return [];
        case "list_open_purchase_orders":
          return [];
        case "list_payments":
          return { items: [], total: 0 };
        case "check_vendor_invoice_duplicate":
          return false;
        case "list_party_open_purchase_bills":
          return [
            {
              id: "pb-1",
              doc_number: "SUPP-26-009",
              doc_date: "2026-07-02",
              due_date: "2026-08-01",
              effective_due_date: "2026-08-01",
              party_id: "vendor-1",
              party_name: "Bharat Steel Components",
              grand_total: "1180.00",
              note_adjustment: "0.00",
              net_collectible: "1180.00",
              settled_amount: "0.00",
              outstanding_amount: "1180.00",
              days_past_due: 0,
              ageing_bucket: "not_due",
            },
          ];
        case "calc_invoice_preview":
          return {
            tax_regime: "intra_state",
            lines: [
              {
                line_no: 1,
                hsn_sac: "7208",
                quantity: "1",
                unit_price: "100.00",
                discount_amount: "0.00",
                gross: "100.00",
                taxable_value: "100.00",
                gst_rate_bps: 1800,
                cess_bps: 0,
                cgst: "9.00",
                sgst: "9.00",
                igst: "0.00",
                cess: "0.00",
                total_tax: "18.00",
                line_total: "118.00",
              },
            ],
            total_gross: "100.00",
            total_discount: "0.00",
            total_taxable: "100.00",
            total_cgst: "9.00",
            total_sgst: "9.00",
            total_igst: "0.00",
            total_cess: "0.00",
            total_tax: "18.00",
            round_off: "0.00",
            grand_total: "118.00",
            amount_in_words: "Rupees One Hundred Eighteen Only",
            hsn_summary: [],
          };
        default:
          return null;
      }
    });
  }

  function renderAt(path: string) {
    const router = createMemoryRouter(routes, { initialEntries: [path] });
    return render(
      <AppProviders>
        <RouterProvider router={router} />
      </AppProviders>,
    );
  }

  it("renders PurchasesPage register and filters purchase returns", async () => {
    const user = userEvent.setup();
    const listCalls: Array<{ doc_type: string | null }> = [];
    mockCommands((cmd, args) => {
      if (cmd === "list_purchase_bills") {
        listCalls.push((args as { input: { doc_type: string | null } }).input);
      }
      return undefined;
    });

    renderAt("/purchases");
    expect(await screen.findByText("SUPP-26-009")).toBeInTheDocument();
    expect(screen.getByText("Bharat Steel Components")).toBeInTheDocument();

    await user.click(
      screen.getByRole("tab", { name: "Purchase Returns (Debit Notes)" }),
    );
    await waitFor(() => {
      expect(listCalls.some((c) => c.doc_type === "purchase_return")).toBe(
        true,
      );
    });
  });

  it("selects bills on the current register page without opening them", async () => {
    const user = userEvent.setup();
    const nextBill = {
      ...sampleSummary,
      id: "pb-2",
      vendor_invoice_no: "SUPP-26-010",
    };
    mockCommands((command, args) => {
      if (command !== "list_purchase_bills") return undefined;
      const { input } = args as { input: { offset: number } };
      return {
        items: [input.offset === 0 ? sampleSummary : nextBill],
        total: 101,
      };
    });
    renderAt("/purchases");

    const bill = await screen.findByRole("checkbox", { name: /SUPP-26-009/ });
    await user.click(bill);
    expect(bill).toBeChecked();
    const table = screen.getByRole("table", { name: "Purchase bills table" });
    const selectAll = within(table.querySelector("thead")!).getByRole(
      "checkbox",
    );
    expect(selectAll).toBeChecked();
    await user.click(screen.getByRole("button", { name: "Next" }));
    const nextCheckbox = await screen.findByRole("checkbox", {
      name: /SUPP-26-010/,
    });
    expect(nextCheckbox).not.toBeChecked();
    expect(selectAll).not.toBeChecked();
    await user.click(selectAll);
    expect(nextCheckbox).toBeChecked();
    expect(
      screen.queryByRole("checkbox", { name: /SUPP-26-009/ }),
    ).not.toBeInTheDocument();
  });

  it("sorts purchase bills from the headers before paginating", async () => {
    const user = userEvent.setup();
    const listCalls: unknown[] = [];
    mockCommands((cmd, args) => {
      if (cmd === "list_purchase_bills") {
        listCalls.push((args as { input: unknown }).input);
        return { items: [sampleSummary], total: 101 };
      }
      return undefined;
    });
    renderAt("/purchases");

    const billDate = await screen.findByRole("button", { name: "Bill Date" });
    const dateHeading = screen.getByRole("columnheader", { name: "Bill Date" });
    expect(dateHeading).toHaveAttribute("aria-sort", "descending");
    await user.click(screen.getByRole("button", { name: /next/i }));
    await waitFor(() =>
      expect(listCalls[listCalls.length - 1]).toMatchObject({ offset: 100 }),
    );
    await user.click(billDate);
    expect(dateHeading).toHaveAttribute("aria-sort", "ascending");
    await waitFor(() =>
      expect(listCalls[listCalls.length - 1]).toMatchObject({
        sort_by: "bill_date",
        sort_dir: "asc",
        offset: 0,
      }),
    );
    await user.click(screen.getByRole("button", { name: "Vendor Payable" }));
    await waitFor(() =>
      expect(listCalls[listCalls.length - 1]).toMatchObject({
        sort_by: "vendor_payable",
        sort_dir: "asc",
        offset: 0,
      }),
    );
  });

  it("creates, checks duplicate, validates ITC reason, and posts a purchase bill", async () => {
    const user = userEvent.setup();
    mockCommands((cmd) => {
      if (cmd === "check_vendor_invoice_duplicate") return true;
      if (cmd === "create_purchase_draft") {
        return {
          ...sampleDetail,
          id: "pb-draft",
          status: "draft",
          doc_number: null,
        };
      }
      if (cmd === "post_purchase_bill") {
        return { ...sampleDetail, id: "pb-draft", status: "posted" };
      }
      return undefined;
    });

    renderAt("/purchases/new");

    const invNoInput = await screen.findByLabelText(
      /Vendor invoice \/ bill no/i,
    );
    await user.type(invNoInput, "SUPP-26-009");
    await user.selectOptions(screen.getByLabelText(/Vendor \*/i), "vendor-1");

    expect(
      await screen.findByText(/Duplicate vendor invoice number/i),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Select item/i }));
    await user.click(await screen.findByText(/Steel Sheet 2mm/i));
    await waitFor(() => {
      expect(
        (screen.getByLabelText(/Rate \(₹\) \*/i) as HTMLInputElement).value,
      ).toBe("100.00");
    });

    // Switch line ITC to blocked_17_5 without reason and verify validation error
    await user.selectOptions(
      screen.getByLabelText(/ITC Eligibility \(GSTR-3B\) \*/i),
      "blocked_17_5",
    );
    await user.click(
      screen.getByRole("button", { name: "Post purchase bill" }),
    );
    expect(
      await screen.findByText(/Specify Section 17\(5\) blocked-credit reason/i),
    ).toBeInTheDocument();

    // Provide ITC reason and confirm posting
    await user.type(
      screen.getByLabelText(/ITC Classification Reason/i),
      "Motor vehicle purchase",
    );
    await user.click(
      screen.getByRole("button", { name: "Post purchase bill" }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Confirm & Post" }),
    );

    await waitFor(() => {
      expect(screen.getByText(/PB-0001 — SUPP-26-009/i)).toBeInTheDocument();
    });
  }, 15_000);

  it("uses business visibility defaults in the editor and preserves a custom signature in print and export", async () => {
    const user = userEvent.setup();
    const customSignature =
      "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABAQMAAAAl21bKAAAABlBMVEUAAAD///+l2Z/dAAAACklEQVR4nGNgAAAAAgABSK+kcQAAAABJRU5ErkJggg==";
    vi.mocked(useBusinessBranding).mockReturnValue({
      ...defaultBranding,
      showLogo: false,
      showSignature: false,
    });
    mockCommands((cmd) => {
      if (cmd === "get_document_template_config") {
        return {
          template_id: "tax_invoice_format",
          meta_json: JSON.stringify({ declaration_text: "Sample declaration" }),
          logo_mode: "default",
          signature_mode: "custom",
          signature_data_url: customSignature,
        };
      }
      if (cmd === "export_purchase_pdf") {
        return { file_name: "branded-purchase.pdf", size_bytes: 123 };
      }
      return undefined;
    });

    const editor = renderAt("/purchases/new");
    expect(await screen.findByText("No logo displayed")).toBeInTheDocument();
    expect(screen.queryByAltText("Document logo")).not.toBeInTheDocument();
    editor.unmount();

    renderAt("/purchases/pb-1");
    await user.click(
      await screen.findByRole("button", { name: "Print / PDF" }),
    );
    const sheet = within(await screen.findByTestId("invoice-print-sheet"));
    expect(await sheet.findByAltText("Authorized signature")).toHaveAttribute(
      "src",
      customSignature,
    );
    expect(sheet.queryByAltText(/logo$/i)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Save PDF" }));
    expect(
      await screen.findByText(/Saved branded-purchase\.pdf/),
    ).toBeInTheDocument();
  });

  it("renders PurchaseBillDetailPage with ITC breakdown, payment allocation dialog, and cancel", async () => {
    const user = userEvent.setup();
    let cancelled = false;
    mockCommands((cmd) => {
      if (cmd === "cancel_purchase_bill") {
        cancelled = true;
        return {
          ...sampleDetail,
          status: "cancelled",
          cancel_reason: "Entered in wrong GSTIN",
        };
      }
      if (cmd === "get_purchase_bill" && cancelled) {
        return {
          ...sampleDetail,
          status: "cancelled",
          cancel_reason: "Entered in wrong GSTIN",
        };
      }
      return undefined;
    });

    renderAt("/purchases/pb-1");

    expect(
      await screen.findByText(/PB-0001 — SUPP-26-009/i),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Steel Sheet 2mm" }),
    ).toHaveAttribute("href", "/inventory/item-1");
    const line = screen.getByRole("checkbox", {
      name: "Select line 1: Steel Sheet 2mm",
    });
    const selectAll = screen.getByRole("checkbox", {
      name: "Select all line items",
    });
    await user.click(selectAll);
    expect(line).toBeChecked();
    await user.click(line);
    expect(selectAll).not.toBeChecked();
    expect(screen.getByText(/Eligible ITC \(Table 4A\)/i)).toBeInTheDocument();
    expect(screen.getAllByText("₹100.00").length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText("₹80.00")).toBeInTheDocument();

    // Open Record vendor payment dialog (reusing RecordReceiptDialog)
    await user.click(
      screen.getByRole("button", { name: "Record vendor payment" }),
    );
    expect(
      await screen.findByRole("heading", { name: /Record/i }),
    ).toBeInTheDocument();
    await user.keyboard("{Escape}");

    // Cancel bill with audit reason
    const cancelButton = screen.getByRole("button", { name: "Cancel" });
    expect(cancelButton.parentElement?.firstElementChild).toBe(cancelButton);
    await user.click(cancelButton);
    await user.type(
      await screen.findByLabelText(/Cancellation reason/i),
      "Entered in wrong GSTIN",
    );
    await user.click(
      screen.getByRole("button", { name: "Confirm cancellation" }),
    );

    expect(
      await screen.findByText(/Entered in wrong GSTIN/i),
    ).toBeInTheDocument();
  });

  it("shows the Godown selector with the default godown first when several exist", async () => {
    const user = userEvent.setup();
    mockCommands((cmd) =>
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
    renderAt("/purchases/new");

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
    mockCommands((cmd) =>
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
    renderAt("/purchases/new");

    expect(
      await screen.findByRole("heading", { name: "Record purchase bill" }),
    ).toBeInTheDocument();
    expect(
      await screen.findByLabelText(/Vendor invoice \/ bill no/i),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText("Godown")).not.toBeInTheDocument();
  });

  it("places Quick add vendor as the first option in the Vendor dropdown without an external button", async () => {
    const user = userEvent.setup();
    mockCommands();
    renderAt("/purchases/new");

    const vendorSelect = (await screen.findByLabelText(
      /Vendor \*/i,
    )) as HTMLSelectElement;
    expect(
      screen.queryByRole("button", { name: /\+ Quick add vendor/i }),
    ).not.toBeInTheDocument();
    expect(vendorSelect.options[0]?.textContent).toBe("+ Quick add vendor");
    expect(vendorSelect.value).toBe("");

    await user.selectOptions(vendorSelect, vendorSelect.options[0].value);
    expect(
      await screen.findByRole("heading", { name: "Quick add party" }),
    ).toBeInTheDocument();
    expect(vendorSelect.value).toBe("");
  });

  function mockPurchaseOrder(convertCalls: unknown[] = []) {
    mockCommands((cmd, args) => {
      if (cmd === "get_purchase_bill") {
        return (args as { id: string }).id === "po-1"
          ? samplePoDetail
          : sampleDetail;
      }
      if (cmd === "convert_document") {
        convertCalls.push(args);
        return "converted-1";
      }
      return undefined;
    });
  }

  async function openPurchaseOrderConversion() {
    const user = userEvent.setup();
    renderAt("/purchases/po-1");
    await user.click(
      await screen.findByRole("button", {
        name: /Convert to Purchase Bill/i,
      }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: /Convert Vendor Bill/i,
    });
    return { user, dialog };
  }

  it("defaults PO conversion to pending quantities and disables fully received lines", async () => {
    mockPurchaseOrder();
    const { dialog } = await openPurchaseOrderConversion();

    const fullyReceived = within(dialog).getByRole("checkbox", {
      name: "Select line 1: Steel Plate 5mm",
    });
    expect(fullyReceived).toBeDisabled();
    expect(within(dialog).getByText("Fully received")).toBeInTheDocument();
    expect(
      within(dialog).getByLabelText("Convert quantity for line 1"),
    ).toBeDisabled();

    const pendingLine = within(dialog).getByRole("checkbox", {
      name: "Select line 2: Steel Rod 8mm",
    });
    expect(pendingLine).toBeChecked();
    expect(
      (
        within(dialog).getByLabelText(
          "Convert quantity for line 2",
        ) as HTMLInputElement
      ).value,
    ).toBe("15");
  });

  it("rejects a conversion quantity above the pending quantity inline", async () => {
    const convertCalls: unknown[] = [];
    mockPurchaseOrder(convertCalls);
    const { user, dialog } = await openPurchaseOrderConversion();

    const quantity = within(dialog).getByLabelText(
      "Convert quantity for line 2",
    );
    await user.clear(quantity);
    await user.type(quantity, "18");
    await user.click(
      within(dialog).getByRole("button", { name: "Create draft" }),
    );

    expect(
      await within(dialog).findByText(
        /Quantity cannot exceed the remaining 15/i,
      ),
    ).toBeInTheDocument();
    expect(convertCalls).toHaveLength(0);
  });

  it("sends the selected line when converting a partially received PO", async () => {
    const convertCalls: unknown[] = [];
    mockPurchaseOrder(convertCalls);
    const { user, dialog } = await openPurchaseOrderConversion();

    await user.click(
      within(dialog).getByRole("button", { name: "Create draft" }),
    );

    await waitFor(() => expect(convertCalls).toHaveLength(1));
    expect(convertCalls[0]).toMatchObject({
      input: {
        source_doc_type: "purchase_order",
        source_doc_id: "po-1",
        target_doc_type: "purchase_bill",
        line_numbers: [],
        line_quantities: [{ line_no: 2, quantity: "15" }],
        lock_quoted_prices: false,
      },
    });
  });

  it("warns but still allows receiving more than the ordered quantity", async () => {
    const convertCalls: unknown[] = [];
    mockPurchaseOrder(convertCalls);
    const { user, dialog } = await openPurchaseOrderConversion();

    const quantity = within(dialog).getByLabelText(
      "Convert quantity for line 2",
    );
    await user.clear(quantity);
    await user.type(quantity, "22");

    expect(
      within(dialog).getByText(/Receiving more than the ordered quantity/i),
    ).toBeInTheDocument();
    expect(
      within(dialog).queryByText(/cannot exceed the remaining/i),
    ).not.toBeInTheDocument();

    await user.click(
      within(dialog).getByRole("button", { name: "Create draft" }),
    );
    await waitFor(() => expect(convertCalls).toHaveLength(1));
    expect(convertCalls[0]).toMatchObject({
      input: { line_quantities: [{ line_no: 2, quantity: "22" }] },
    });
  });
});
