// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { cleanup, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AppProviders } from "@/app/providers/AppProviders";
import { SalesInvoiceEditorPage } from "@/features/sales/pages/SalesInvoiceEditorPage";
import { useUIStore } from "@/stores/ui-store";
import type { ItemDto, PartyDto } from "@/types/generated/bindings";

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

function mockEditorCommands() {
  vi.mocked(invoke).mockImplementation(async (command) => {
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
          einvoice_applicable: false,
          turnover_10cr_or_more: false,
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
        
          hsn_min_digits: 4,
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
    if (command === "get_invoice_template_preference") {
      return { template_id: "classic" };
    }
    if (command === "get_template_design_settings") {
      return {
        default_sales_template: "classic",
        accent_color: "#475569",
        signature_data_url: null,
        website: null,
        bank_account_holder: null,
        bank_account_type: "Current",
        country_of_supply: "India",
        default_declaration: "Declaration",
        default_jurisdiction_text: "",
        default_cheque_note: "",
        saved_presets_json: "{}",
      };
    }
    if (command === "get_layout_default") return null;
    if (command === "get_document_template_config") return null;
    if (command === "get_sales_invoice") return null;
    if (command === "get_last_sale_rates") return [];
    if (command === "calc_invoice_preview") return null;
    return null;
  });
}

function mountEditor() {
  const router = createMemoryRouter(
    [{ path: "/sales/new", element: <SalesInvoiceEditorPage /> }],
    { initialEntries: ["/sales/new"] },
  );
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
}

describe("Sales invoice editor open performance", () => {
  beforeEach(() => {
    useUIStore.setState({
      activeBusinessId: "biz-1",
      activeFinancialYearId: "fy-1",
      paletteOpen: false,
    });
    vi.mocked(invoke).mockReset();
    mockEditorCommands();
  });

  afterEach(() => {
    cleanup();
  });

  it("opens a new invoice form within the jsdom CI ceiling", async () => {
    const runs = 3;
    const times: number[] = [];

    for (let run = 0; run < runs; run += 1) {
      const startedAt = performance.now();
      mountEditor();
      await screen.findByRole("heading", { name: "New sales document" });
      // Waiting for the loaded party option proves the mount-time queries
      // (settings, states, parties, layout default) have settled.
      await screen.findByRole("option", { name: /Acme Traders/ });
      times.push(performance.now() - startedAt);
      cleanup();
    }

    const sorted = [...times].sort((a, b) => a - b);
    const median = sorted[Math.floor(sorted.length / 2)]!;
    const worst = Math.max(...times);

    console.log(
      `[perf] sales invoice editor open: median ${median.toFixed(1)} ms, ` +
        `worst ${worst.toFixed(1)} ms, runs [${times
          .map((time) => time.toFixed(0))
          .join(", ")}] ms`,
    );

    // Generous CI ceiling: jsdom is much slower than the packaged webview.
    expect(median).toBeLessThan(3000);
    expect(worst).toBeLessThan(3000);
  }, 30000);
});
