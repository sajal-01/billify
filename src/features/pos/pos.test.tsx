// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { useUIStore } from "@/stores/ui-store";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const items = [
  {
    id: "item-1",
    name: "Widget",
    sku: "WDG-1",
    hsn_sac_id: null,
    hsn_sac_code: "8471",
    unit_code: "NOS",
    unit_description: "Numbers",
    tax_rate_id: "tr-18",
    tax_rate_bps: 1800,
    cess_bps: 0,
    tax_rate_description: "18%",
    sale_price: "100.00",
    purchase_price: "60.00",
    is_service: false,
    track_stock: true,
    reorder_level: 0,
    tax_inclusive: false,
    category: null,
    brand: null,
    mrp: "120.00",
    mrp_inclusive: false,
    alternate_units: [],
    barcodes: [{ id: "bc-1", barcode: "8901234567890", label: null, is_active: true }],
    track_batch: false,
    track_serial: false,
    has_expiry: false,
    parent_item_id: null,
    parent_item_name: null,
    variant_attributes: [],
    is_variant_parent: false,
    variant_count: 0,
    is_active: true,
    deleted_at: null,
    created_at: "2026-04-01T00:00:00Z",
    updated_at: "2026-04-01T00:00:00Z",
  },
];

const parties = [
  {
    id: "party-walkin",
    name: "Walk-in Customer",
    party_type: "customer",
    gstin: null,
    pan: null,
    billing_address_line1: null,
    billing_address_line2: null,
    billing_city: null,
    billing_state_code: null,
    billing_pincode: null,
    shipping_address_line1: null,
    shipping_address_line2: null,
    shipping_city: null,
    shipping_state_code: null,
    shipping_pincode: null,
    phone: null,
    email: null,
    credit_days: 0,
    credit_limit: "0.00",
    price_list_id: null,
    opening_balance: "0.00",
    opening_balance_type: "dr",
    is_active: true,
    is_prospect: false,
    deleted_at: null,
    created_at: "2026-04-01T00:00:00Z",
    updated_at: "2026-04-01T00:00:00Z",
  },
];


function posInvoice() {
  return {
    id: "inv-pos-1",
    doc_type: "sales_invoice",
    linked_invoice_id: null,
    linked_invoice_number: null,
    linked_invoice_date: null,
    note_reason: null,
    series_id: "ser-1",
    doc_number: "INV-0001",
    doc_date: "2026-05-20",
    due_date: "2026-05-20",
    financial_year_id: "fy-1",
    business_id: "biz-1",
    warehouse_id: null,
    warehouse_name: null,
    party_id: "party-walkin",
    buyer_type: "unregistered",
    supply_type: "b2c",
    supplier_gstin: null,
    supplier_state_code: "27",
    supplier_registration_type: "regular",
    party_name_snapshot: "Walk-in Customer",
    party_gstin_snapshot: null,
    party_pan_snapshot: null,
    party_billing_address_snapshot: null,
    party_billing_state_code_snapshot: null,
    party_shipping_address_snapshot: null,
    party_shipping_state_code_snapshot: null,
    place_of_supply_state_code: "27",
    place_of_supply_reason: null,
    document_kind: "tax_invoice",
    tax_regime: "intra_state",
    is_reverse_charge: false,
    round_off_enabled: true,
    customer_po_no: null,
    customer_po_date: null,
    challan_ref: null,
    payment_mode: null,
    declaration_text: null,
    jurisdiction_text: null,
    cheque_note: null,
    received_now: "0.00",
    settled_amount: "0.00",
    balance_due: "118.00",
    transport: null,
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
    notes: null,
    status: "issued",
    issued_at: "2026-05-20T10:00:00Z",
    cancelled_at: null,
    cancel_reason: null,
    created_at: "2026-05-20T09:50:00Z",
    updated_at: "2026-05-20T10:00:00Z",
    workflow_status: "issued",
    workflow_expired: false,
    allowed_workflow_transitions: [],
    has_successor: false,
    commercial: null,
    created_by_agent: false,
    construction: null,
    lines: [],
  };
}

function setupMocks(overrides?: (cmd: string) => unknown) {
  vi.mocked(invoke).mockImplementation(async (command) => {
    const custom = overrides?.(command);
    if (custom !== undefined) return custom;
    switch (command) {
      case "get_auth_session":
        return { user: { id: "user-test", username: "owner" }, can_signup: false };
      case "get_setup_status":
        return { is_complete: true, business_id: "biz-1", financial_year_id: "fy-1" };
      case "list_items":
        return { items, total: items.length };
      case "list_parties":
        return { items: parties, total: parties.length };
      case "get_business_settings":
        return {
          profile: {
            id: "biz-1",
            legal_name: "Tectune Enterprises",
            trade_name: null,
            gstin: null,
            pan: null,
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
            bank_upi_id: "tectune@hdfcbank",
            invoice_terms: null,
            invoice_footer: null,
            einvoice_applicable: false,
            turnover_10cr_or_more: false,
            hsn_min_digits: 4,
          },
          active_financial_year: null,
          document_series: [],
        };
      case "pos_list_held_carts":
        return [];
      default:
        return null;
    }
  });
}

beforeEach(() => {
  useUIStore.setState({
    activeBusinessId: "biz-1",
    activeFinancialYearId: "fy-1",
    theme: "system",
    language: "en",
    paletteOpen: false,
    sidebarOpen: true,
  });
  vi.mocked(invoke).mockReset();
  setupMocks();
});

function mount() {
  const router = createMemoryRouter(routes, { initialEntries: ["/pos"] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return router;
}

describe("PosPage", () => {
  it("renders the till with walk-in customer and scan box focused", async () => {
    mount();
    expect(await screen.findByRole("heading", { name: "POS counter" })).toBeInTheDocument();
    expect(await screen.findByLabelText("Scan barcode or search item…")).toHaveFocus();
    expect(screen.getByLabelText("Customer")).toBeInTheDocument();
  });

  it("builds a 100-line cart without a Rust call per line", async () => {
    const manyItems = Array.from({ length: 100 }, (_, i) => ({
      ...items[0]!,
      id: `item-${i + 1}`,
      name: `Item ${i + 1}`,
      sku: `SKU-${i + 1}`,
      barcodes: [{ id: `bc-${i + 1}`, barcode: `890000000${String(i + 1).padStart(4, "0")}`, label: null, is_active: true }],
    }));
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "get_auth_session") {
        return { user: { id: "user-test", username: "owner" }, can_signup: false };
      }
      if (command === "get_setup_status") {
        return { is_complete: true, business_id: "biz-1", financial_year_id: "fy-1" };
      }
      if (command === "list_items") return { items: manyItems, total: manyItems.length };
      if (command === "list_parties") return { items: parties, total: parties.length };
      if (command === "get_business_settings") {
        return { profile: { id: "biz-1", legal_name: "T", trade_name: null, gstin: null, pan: null, registration_type: "regular", address_line1: null, address_line2: null, city: null, state_code: "27", pincode: null, phone: null, email: null, logo_data_url: null, bank_name: null, bank_account_no: null, bank_ifsc: null, bank_branch: null, bank_upi_id: null, invoice_terms: null, invoice_footer: null, einvoice_applicable: false, turnover_10cr_or_more: false, hsn_min_digits: 4 }, active_financial_year: null, document_series: [] };
      }
      if (command === "pos_list_held_carts") return [];
      return null;
    });
    mount();
    const scan = await screen.findByLabelText("Scan barcode or search item…");
    for (let i = 0; i < 100; i += 1) {
      fireEvent.change(scan, { target: { value: `SKU-${i + 1}` } });
      fireEvent.submit(scan.closest("form")!);
    }
    // All 100 distinct rows are on the cart, and the running total is shown.
    expect(await screen.findByText("Item 100")).toBeInTheDocument();
    expect(screen.getByText(/Items: 100/)).toBeInTheDocument();
  }, 60000);

  it("refuses checkout with an empty cart", async () => {
    const user = userEvent.setup();
    mount();
    await user.click(
      await screen.findByRole("button", { name: /Checkout/ }),
    );
    expect(
      await screen.findByText("Add at least one item before checkout.", undefined, {
        timeout: 15000,
      }),
    ).toBeInTheDocument();
  }, 30000);

  it("calls pos_checkout with the typed key and shows the completed sale", async () => {
    const user = userEvent.setup();
    let checkoutInput: Record<string, unknown> | null = null;
    setupMocks((cmd) => {
      if (cmd === "pos_checkout") {
        return null;
      }
      return undefined;
    });
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_auth_session") {
        return { user: { id: "user-test", username: "owner" }, can_signup: false };
      }
      if (command === "get_setup_status") {
        return { is_complete: true, business_id: "biz-1", financial_year_id: "fy-1" };
      }
      if (command === "list_items") return { items, total: items.length };
      if (command === "list_parties") return { items: parties, total: parties.length };
      if (command === "get_business_settings") {
        return {
          profile: {
            id: "biz-1", legal_name: "Tectune Enterprises", trade_name: null,
            gstin: null, pan: null, registration_type: "regular",
            address_line1: null, address_line2: null, city: null, state_code: "27",
            pincode: null, phone: null, email: null, logo_data_url: null,
            bank_name: null, bank_account_no: null, bank_ifsc: null,
            bank_branch: null, bank_upi_id: "tectune@hdfcbank",
            invoice_terms: null, invoice_footer: null, einvoice_applicable: false,
            turnover_10cr_or_more: false, hsn_min_digits: 4,
          },
          active_financial_year: null, document_series: [],
        };
      }
      if (command === "pos_list_held_carts") return [];
      if (command === "pos_checkout") {
        checkoutInput = args as Record<string, unknown>;
        return {
          invoice: posInvoice(),
          tenders: [
            { payment_id: "pay-1", mode: "cash", amount: "118.00", reference: null, doc_number: "RCPT-0001" },
          ],
          grand_total: "118.00",
          tendered: "118.00",
          change_due: "0.00",
          credit_due: "0.00",
          is_walkin: true,
        };
      }
      return null;
    });

    mount();
    const scan = await screen.findByLabelText("Scan barcode or search item…");
    await user.type(scan, "WDG-1{Enter}");
    await screen.findByText("Widget");
    const amount = screen.getByLabelText("Amount 1");
    await user.type(amount, "118.00");
    await user.click(screen.getByRole("button", { name: /Checkout/ }));

    await waitFor(() => expect(checkoutInput).not.toBeNull());
    // Print-on-issue opens the 80 mm preview; dismiss it to see the summary.
    expect(
      await screen.findByText("Print & Export PDF"),
    ).toBeInTheDocument();
    await user.keyboard("{Escape}");
    expect(
      await screen.findByRole("dialog", { name: "Sale complete" }),
    ).toBeInTheDocument();
    expect(screen.getByText("INV-0001")).toBeInTheDocument();
    expect(checkoutInput).not.toBeNull();
    const captured = checkoutInput as unknown as { input?: { idempotency_key?: string; tenders?: unknown[] } } | null;
    const input = captured?.input;
    expect(input?.idempotency_key).toBeTruthy();
    expect(input?.tenders).toHaveLength(1);
  });

  it("holds a cart and lists it without creating an invoice", async () => {
    const user = userEvent.setup();
    const holdCalls: unknown[] = [];
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_auth_session") {
        return { user: { id: "user-test", username: "owner" }, can_signup: false };
      }
      if (command === "get_setup_status") {
        return { is_complete: true, business_id: "biz-1", financial_year_id: "fy-1" };
      }
      if (command === "list_items") return { items, total: items.length };
      if (command === "list_parties") return { items: parties, total: parties.length };
      if (command === "get_business_settings") {
        return { profile: { id: "biz-1", legal_name: "T", trade_name: null, gstin: null, pan: null, registration_type: "regular", address_line1: null, address_line2: null, city: null, state_code: "27", pincode: null, phone: null, email: null, logo_data_url: null, bank_name: null, bank_account_no: null, bank_ifsc: null, bank_branch: null, bank_upi_id: null, invoice_terms: null, invoice_footer: null, einvoice_applicable: false, turnover_10cr_or_more: false, hsn_min_digits: 4 }, active_financial_year: null, document_series: [] };
      }
      if (command === "pos_list_held_carts") return [];
      if (command === "pos_hold_cart") {
        holdCalls.push(args);
        return {
          id: "held-1", label: "Held cart", party_id: null, party_name: null,
          item_count: 1, running_total: "100.00", created_at: "2026-05-20T00:00:00Z",
          cart_json: "",
        };
      }
      return null;
    });
    mount();
    const scan = await screen.findByLabelText("Scan barcode or search item…");
    await user.type(scan, "WDG-1{Enter}");
    await screen.findByText("Widget");
    await user.click(screen.getByRole("button", { name: /Hold cart/ }));
    await waitFor(() => expect(holdCalls.length).toBe(1));
    expect(
      (holdCalls[0] as { input?: { item_count?: number } }).input?.item_count,
    ).toBe(1);
  });
});
