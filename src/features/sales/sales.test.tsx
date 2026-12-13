// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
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
import { useUIStore } from "@/stores/ui-store";
import type {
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

  it.each([
    { status: "draft" },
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
});
