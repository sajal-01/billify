// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { createMemoryRouter, RouterProvider } from "react-router";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { useUIStore } from "@/stores/ui-store";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const accounts = [
  {
    id: "acct-1010",
    code: "1010",
    name: "Bank Account",
    account_type: "asset",
    parent_id: null,
    is_system: true,
    is_active: true,
    created_at: "2026-04-01T00:00:00Z",
    updated_at: "2026-04-01T00:00:00Z",
  },
  {
    id: "acct-5200",
    code: "5200",
    name: "Operating Expenses",
    account_type: "expense",
    parent_id: null,
    is_system: true,
    is_active: true,
    created_at: "2026-04-01T00:00:00Z",
    updated_at: "2026-04-01T00:00:00Z",
  },
];

const voucher = {
  id: "exp-1",
  doc_number: null,
  voucher_date: "2026-06-15",
  financial_year_id: "fy-test",
  category: "Office rent",
  cost_centre_id: null,
  cost_centre_name: null,
  payment_account_id: "acct-1010",
  payment_account_name: "Bank Account",
  expense_account_id: "acct-5200",
  expense_account_name: "Operating Expenses",
  vendor_name: null,
  vendor_gstin: null,
  taxable_value: "1000.00",
  tax_rate_id: "tr-18",
  gst_rate_bps: 1800,
  cgst: "90.00",
  sgst: "90.00",
  igst: "0.00",
  cess: "0.00",
  itc_eligibility: "eligible",
  itc_reason: null,
  total: "1180.00",
  notes: null,
  attachment_name: null,
  has_attachment: false,
  status: "draft",
  posted_at: null,
  cancelled_at: null,
  cancel_reason: null,
  journal_entry_id: null,
  created_at: "2026-06-15T00:00:00Z",
  updated_at: "2026-06-15T00:00:00Z",
};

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
      case "list_accounts":
        return accounts;
      case "list_cost_centres":
        return [];
      case "list_expense_vouchers":
        return [voucher];
      case "preview_expense_voucher":
        return {
          taxable_value: "1000.00",
          cgst: "90.00",
          sgst: "90.00",
          igst: "0.00",
          cess: "0.00",
          total: "1180.00",
          itc_eligible_tax: "180.00",
          expense_charge: "1000.00",
        };
      case "create_expense_voucher_draft":
        return voucher;
      case "post_expense_voucher":
        return { ...voucher, status: "posted", doc_number: "EXP-0001", journal_entry_id: "je-1" };
      case "get_cost_centre_summary":
        return [];
      case "list_pending_sales_orders":
        return [];
      case "list_salesmen":
        return [];
      case "get_salesman_commission_report":
        return {
          from: "2026-06-01",
          to: "2026-06-30",
          rows: [],
          total_taxable: "0.00",
          total_commission: "0.00",
          note: "Commission is a report only and is not posted to the books automatically.",
        };
      case "list_recurring_invoices":
        return [];
      case "get_due_bill_notifications":
        return [];
      default:
        return null;
    }
  });
});

async function mount(path: string) {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return router;
}

it("records an expense voucher, previews it and posts the draft", async () => {
  const user = userEvent.setup();
  await mount("/expenses");
  await screen.findByRole("region", { name: "Expense vouchers" });

  await user.type(screen.getByLabelText("Category"), "Office rent");
  await user.type(screen.getByLabelText("Taxable value"), "1000.00");
  await user.selectOptions(screen.getByLabelText("GST rate"), "tr-18");
  await user.click(screen.getByRole("button", { name: "Preview" }));
  expect(
    await screen.findByText(/Total ₹1,180.00, ITC ₹180.00, expense charge ₹1,000.00/),
  ).toBeVisible();

  await user.click(screen.getByRole("button", { name: "Save draft" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith(
      "create_expense_voucher_draft",
      expect.objectContaining({
        input: expect.objectContaining({
          category: "Office rent",
          taxable_value: "1000.00",
          itc_eligibility: "eligible",
        }),
        caller: "user",
      }),
      undefined,
    );
  });
  expect(await screen.findByText("Expense draft saved.")).toBeVisible();

  await user.click(screen.getByRole("button", { name: "Post" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith(
      "post_expense_voucher",
      { id: "exp-1", caller: "user" },
      undefined,
    );
  });
  expect(await screen.findByText("Expense voucher posted to the journal.")).toBeVisible();
});

it("shows pending sales orders, commission note and recurring schedules", async () => {
  const user = userEvent.setup();
  await mount("/reports");
  await screen.findByRole("tab", { name: "Trial Balance" });
  await user.click(await screen.findByRole("tab", { name: "Orders, commission & recurring" }));
  expect(await screen.findByText("Pending sales orders")).toBeVisible();
  expect(
    await screen.findByText(/Sales orders are not posting documents/),
  ).toBeVisible();
  expect(
    await screen.findByText(/Commission is a report only and is not posted to the books automatically/),
  ).toBeVisible();
  expect(await screen.findByText("Recurring invoices")).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Generate due drafts" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith(
      "generate_due_recurring_invoices",
      expect.objectContaining({ caller: "user" }),
      undefined,
    );
  });
});
