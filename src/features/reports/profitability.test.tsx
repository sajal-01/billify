// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { createMemoryRouter, RouterProvider } from "react-router";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { useUIStore } from "@/stores/ui-store";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const gstin = "27AAPFU0939F1ZV";

beforeEach(() => {
  useUIStore.setState({
    activeBusinessId: "biz-test",
    activeFinancialYearId: "fy-test",
    theme: "system",
    language: "en",
    paletteOpen: false,
    sidebarOpen: true,
  });
  vi.mocked(invoke).mockReset().mockImplementation(async (command) => {
    switch (command) {
      case "get_auth_session":
        return { user: { id: "u-1", username: "owner", role: "owner" }, can_signup: false };
      case "get_setup_status":
        return { is_complete: true, business_id: "biz-test", financial_year_id: "fy-test" };
      case "get_business_settings":
        return {
          profile: { id: "biz-test", legal_name: "Test Business", gstin, state_code: "27" },
          active_financial_year: { label: "2026–27" },
          document_series: [],
        };
      case "get_profitability_report":
        return {
          group_by: "bill",
          from: "2026-05-01",
          to: "2026-05-31",
          rows: [
            {
              key: "inv-1",
              label: "INV-0001",
              detail: "sales invoice 2026-05-05",
              document_count: 1,
              line_count: 1,
              costed_line_count: 1,
              cost_coverage_bps: 10000,
              quantity: "2.000",
              revenue: "300.00",
              cost: "200.00",
              gross_profit: "100.00",
              margin_bps: 3333,
            },
          ],
          total_revenue: "300.00",
          total_cost: "200.00",
          total_gross_profit: "100.00",
          total_margin_bps: 3333,
          returns_revenue: "0.00",
          returns_cost: "0.00",
          revenue_register_total: "300.00",
          revenue_difference: "0.00",
          cogs_journal_total: "200.00",
          cogs_difference: "0.00",
          notes: [],
        };
      case "get_top_slow_sellers":
        return {
          from: "2026-05-01",
          to: "2026-05-31",
          window_from: "2026-03-03",
          window_to: "2026-05-31",
          top_sellers: [
            {
              item_id: "item-1",
              item_name: "Router X",
              sku: "RTR-X",
              quantity: "2.000",
              revenue: "300.00",
              stock_quantity: "8.000",
              stock_value: "800.00",
              last_sold_date: "2026-05-05",
            },
          ],
          slow_sellers: [],
          notes: [],
        };
      case "get_cash_credit_sales_summary":
        return {
          from: "2026-05-01",
          to: "2026-05-31",
          cash_count: 1,
          cash_taxable: "300.00",
          cash_total: "354.00",
          credit_count: 0,
          credit_taxable: "0.00",
          credit_total: "0.00",
          total_count: 1,
          total_taxable: "300.00",
          total_total: "354.00",
          cash_share_bps: 10000,
          credit_share_bps: 0,
          notes: [],
        };
      case "get_payment_mode_summary":
        return {
          from: "2026-05-01",
          to: "2026-05-31",
          rows: [
            {
              mode: "cash",
              receipt_count: 1,
              receipt_amount: "100.00",
              payment_count: 0,
              payment_amount: "0.00",
            },
          ],
          total_receipts: "100.00",
          total_payments: "0.00",
          notes: [],
        };
      case "get_msme_settings":
        return { limit_days: 45, updated_by: null, updated_at: "2026-04-01T00:00:00Z" };
      case "get_msme_payables_ageing":
        return {
          as_of_date: "2026-06-20",
          limit_days: 45,
          confirm_with_ca: true,
          notice: "Confirm with CA: payment-period rules must be confirmed with your CA.",
          rows: [
            {
              vendor_id: "v-1",
              vendor_name: "MSME Vendor",
              vendor_gstin: null,
              msme_type: "micro",
              udyam_number: "UDYAM-MH-01-0000001",
              bill_id: "b-1",
              bill_number: "PINV-0001",
              bill_date: "2026-05-01",
              due_date: null,
              outstanding: "118.00",
              days_outstanding: 50,
              limit_days: 45,
              days_overdue: 5,
              bucket: "overdue_1_15",
              amount_exceeding_limit: "118.00",
              confirm_with_ca: true,
            },
          ],
          vendors: [],
          buckets: [],
          total_outstanding: "118.00",
          total_exceeding_limit: "118.00",
        };
      case "get_due_bill_notifications":
        return [];
      case "generate_due_recurring_invoices":
        return { generated_count: 0, generated_ids: [], errors: [] };
      default:
        return null;
    }
  });
});

it("shows profitability, top/slow sellers, sales mix and MSME ageing", async () => {
  const user = userEvent.setup();
  const router = createMemoryRouter(routes, { initialEntries: ["/reports"] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  await screen.findByRole("tab", { name: "Trial Balance" });
  await user.click(await screen.findByRole("tab", { name: "Profitability & MSME" }));

  expect(await screen.findByText("INV-0001")).toBeVisible();
  expect(await screen.findByText(/Cost ₹200.00 vs COGS ledger ₹200.00/)).toBeVisible();
  expect(await screen.findByText("Router X")).toBeVisible();
  expect(await screen.findByText(/Confirm with CA: payment-period rules/)).toBeVisible();
  expect(await screen.findByText("MSME Vendor")).toBeVisible();
  expect(invoke).toHaveBeenCalledWith(
    "get_profitability_report",
    expect.objectContaining({
      input: expect.objectContaining({ group_by: "bill" }),
    }),
    undefined,
  );
});
