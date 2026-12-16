// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { useUIStore } from "@/stores/ui-store";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const bankAccounts = [
  {
    id: "bank-default",
    name: "Bank Account",
    bank_name: null,
    account_number: null,
    ledger_account_id: "acct-1010",
    ledger_account_name: "Bank Account",
    ledger_account_code: "1010",
    opening_balance: "0.00",
    is_default: true,
    is_active: true,
    created_at: "2026-12-16T00:00:00Z",
    updated_at: "2026-12-16T00:00:00Z",
  },
  {
    id: "bank-hdfc",
    name: "HDFC Main",
    bank_name: "HDFC Bank",
    account_number: "50100200",
    ledger_account_id: "acct-hdfc",
    ledger_account_name: "HDFC Current A/c",
    ledger_account_code: "1020",
    opening_balance: "1000.00",
    is_default: false,
    is_active: true,
    created_at: "2026-12-16T00:00:00Z",
    updated_at: "2026-12-16T00:00:00Z",
  },
];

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
    id: "acct-hdfc",
    code: "1020",
    name: "HDFC Current A/c",
    account_type: "asset",
    parent_id: null,
    is_system: false,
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

const businessSettings = {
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
    bank_upi_id: null,
    invoice_terms: null,
    invoice_footer: null,
    einvoice_applicable: false,
    turnover_10cr_or_more: false,
    hsn_min_digits: 4,
  },
  active_financial_year: null,
  document_series: [],
};

const mutateCalls: Array<{ cmd: string; args: unknown }> = [];

function setupMocks() {
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    if (command === "create_bank_account" || command === "set_bank_charge_account_setting") {
      mutateCalls.push({ cmd: command, args });
      return command === "create_bank_account"
        ? bankAccounts[1]
        : { account_id: "acct-5200", account_name: "Operating Expenses", configured_account_id: "acct-5200" };
    }
    switch (command) {
      case "get_auth_session":
        return { user: { id: "user-test", username: "owner" }, can_signup: false };
      case "get_setup_status":
        return { is_complete: true, business_id: "biz-1", financial_year_id: "fy-1" };
      case "list_bank_accounts":
        return bankAccounts;
      case "list_accounts":
        return accounts;
      case "get_bank_charge_account_setting":
        return { account_id: "acct-5200", account_name: "Operating Expenses", configured_account_id: null };
      case "get_business_settings":
        return businessSettings;
      case "get_due_bill_notifications":
        return [];
      default:
        return null;
    }
  });
}

beforeEach(() => {
  mutateCalls.length = 0;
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

function mount(path = "/banking") {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return router;
}

describe("BankingPage — bank accounts", () => {
  it("lists bank accounts mapped to ledger accounts", async () => {
    mount();
    expect(
      await screen.findByRole("heading", { name: "Bank & reconciliation" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("HDFC Main")).toBeInTheDocument();
    expect(screen.getAllByText(/HDFC Current A\/c/).length).toBeGreaterThan(0);
    expect(screen.getByText("₹1,000.00")).toBeInTheDocument();
  });

  it("creates a bank account with the chosen ledger account", async () => {
    const user = userEvent.setup();
    mount();
    await screen.findByText("HDFC Main");
    await user.type(screen.getByLabelText("Name"), "SBI CC");
    await user.type(screen.getByLabelText("Bank"), "SBI");
    await user.selectOptions(screen.getByLabelText("Ledger account"), "acct-hdfc");
    await user.click(screen.getByRole("button", { name: /Add bank account/ }));
    await waitFor(() =>
      expect(mutateCalls.some((c) => c.cmd === "create_bank_account")).toBe(true),
    );
    const call = mutateCalls.find((c) => c.cmd === "create_bank_account");
    const input = (call?.args as { input?: { name?: string; ledger_account_id?: string } }).input;
    expect(input?.name).toBe("SBI CC");
    expect(input?.ledger_account_id).toBe("acct-hdfc");
  });

  it("saves the default bank-charge account setting", async () => {
    const user = userEvent.setup();
    mount();
    await screen.findByText("HDFC Main");
    await user.selectOptions(screen.getByLabelText("Default bank-charge account"), "acct-5200");
    await waitFor(() =>
      expect(
        mutateCalls.some((c) => c.cmd === "set_bank_charge_account_setting"),
      ).toBe(true),
    );
  });
});
