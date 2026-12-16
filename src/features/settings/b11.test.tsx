// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { createMemoryRouter, RouterProvider } from "react-router";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { useUIStore } from "@/stores/ui-store";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const getDashboard = vi.hoisted(() => vi.fn());
vi.mock("@/types/generated/bindings", async (importOriginal) => {
  const bindings =
    await importOriginal<typeof import("@/types/generated/bindings")>();
  return { ...bindings, commands: { ...bindings.commands, getDashboard } };
});

const users = [
  { id: "u-owner", username: "owner", role: "owner", is_active: true, created_at: "2026-01-01T00:00:00Z" },
  { id: "u-cash", username: "cashier1", role: "cashier", is_active: true, created_at: "2026-01-02T00:00:00Z" },
  { id: "u-inactive", username: "olduser", role: "stock_keeper", is_active: false, created_at: "2026-01-03T00:00:00Z" },
];
const rules = [
  { action: "discount_above_limit", enabled: true, threshold: "100.00", updated_by: "owner", updated_at: "2026-01-01T00:00:00Z" },
  { action: "cancel_sales_invoice", enabled: false, threshold: "0.00", updated_by: "owner", updated_at: "2026-01-01T00:00:00Z" },
  { action: "cancel_purchase_bill", enabled: false, threshold: "0.00", updated_by: "owner", updated_at: "2026-01-01T00:00:00Z" },
  { action: "stock_adjustment", enabled: false, threshold: "0.00", updated_by: "owner", updated_at: "2026-01-01T00:00:00Z" },
];
const requests = [
  {
    id: "apr-1",
    action: "discount_above_limit",
    entity_id: "inv-9",
    summary: "Issue invoice with discount 150.00",
    status: "pending",
    requested_by: "cashier1",
    requested_at: "2026-01-04T10:00:00Z",
    decided_by: null,
    decided_at: null,
    consumed_at: null,
  },
];
const auditPage = {
  total: 1,
  items: [
    {
      id: "a-1",
      entity: "sales_invoices",
      entity_id: "inv-9",
      action: "update",
      actor: "owner",
      before_json: '{"status":"draft"}',
      after_json: '{"status":"issued"}',
      device_id: "dev-1",
      at: "2026-01-04T10:00:00Z",
    },
  ],
};

let role = "owner";

beforeEach(() => {
  role = "owner";
  useUIStore.setState({
    activeBusinessId: "biz-test",
    activeFinancialYearId: "fy-test",
    theme: "system",
    language: "en",
    paletteOpen: false,
    sidebarOpen: true,
  });
  getDashboard.mockReset().mockResolvedValue({
    status: "ok",
    data: {
      as_of: "2026-04-15",
      sales_month: "0.00",
      sales_fy: "0.00",
      receivables: "0.00",
      payables: "0.00",
      low_stock: "0",
      eligible_itc: "0.00",
      production_in_progress: "0",
      ledger_profit: "0.00",
      trend: [],
      recent_invoices: [],
    },
  });
  vi.mocked(invoke).mockReset().mockImplementation(async (command, args) => {
    switch (command) {
      case "get_auth_session":
        return { user: { id: "u-1", username: "owner", role }, can_signup: false };
      case "get_setup_status":
        return { is_complete: true, business_id: "biz-test", financial_year_id: "fy-test" };
      case "get_business_settings":
        return {
          profile: {
            id: "biz-test",
            legal_name: "Test Business Limited",
            trade_name: "Test Business",
            registration_type: "regular",
            state_code: "27",
            logo_data_url: null,
          },
          active_financial_year: { label: "2026–27" },
          document_series: [],
        };
      case "list_users":
        return users;
      case "create_user":
        return {
          id: "u-new",
          username: (args as { input: { username: string } }).input.username,
          role: (args as { input: { role: string } }).input.role,
          is_active: true,
          created_at: "2026-01-05T00:00:00Z",
        };
      case "update_user_role":
        return { ...users[1], role: (args as { role: string }).role };
      case "set_user_active":
        return { ...users[1], is_active: (args as { active: boolean }).active };
      case "reset_user_password":
        return users[1];
      case "get_approval_rules":
        return rules;
      case "set_approval_rule":
        return { ...rules[0], enabled: (args as { enabled: boolean }).enabled };
      case "list_approval_requests":
        return requests;
      case "approve_approval_request":
        return { ...requests[0], status: "approved", decided_by: "owner" };
      case "reject_approval_request":
        return { ...requests[0], status: "rejected", decided_by: "owner" };
      case "list_audit_log":
        return auditPage;
      case "export_audit_log":
        return "at,actor,entity,entity_id,action\n2026-01-04,owner,sales_invoices,inv-9,update\n";
      case "list_states":
        return [];
      case "get_backup_status":
        return {
          last_backup_at: null,
          warning: false,
          settings: { retention_count: 5, warning_days: 7 },
          native_dialogs: true,
          restore_pending: false,
          restore_failed: false,
        };
    }
    return null;
  });
});

function mount(path: string) {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return router;
}

it("owner manages users and roles from Settings → Users & roles", async () => {
  const user = userEvent.setup();
  mount("/settings?section=users");
  const section = within(
    await screen.findByRole("region", { name: "Users and roles" }),
  );
  expect(await section.findByText("cashier1")).toBeInTheDocument();
  expect(section.getByText("Deactivated")).toBeInTheDocument();
  await user.type(section.getByLabelText("Username"), "books");
  await user.type(section.getByLabelText("Password"), "a long password");
  await user.selectOptions(section.getByLabelText("Role"), "accountant");
  await user.click(section.getByRole("button", { name: "Add user" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith(
      "create_user",
      { input: { username: "books", password: "a long password", role: "accountant" } },
      undefined,
    ),
  );
  expect(await section.findByText("User created.")).toBeInTheDocument();
  await user.selectOptions(section.getByLabelText("Role for cashier1"), "stock_keeper");
  expect(invoke).toHaveBeenCalledWith(
    "update_user_role",
    { id: "u-cash", role: "stock_keeper" },
    undefined,
  );
  await user.click(
    within(section.getByText("cashier1").closest("li")!).getByRole("button", { name: "Deactivate" }),
  );
  expect(invoke).toHaveBeenCalledWith(
    "set_user_active",
    { id: "u-cash", active: false },
    undefined,
  );
});

it("non-owner sees a permission notice instead of user management controls", async () => {
  role = "cashier";
  mount("/settings?section=users");
  const section = within(
    await screen.findByRole("region", { name: "Users and roles" }),
  );
  expect(
    await section.findByText(/Only the shop owner can manage this section/),
  ).toBeInTheDocument();
  expect(section.queryByRole("button", { name: "Add user" })).not.toBeInTheDocument();
});

it("owner toggles approval rules and decides pending requests", async () => {
  const user = userEvent.setup();
  mount("/settings?section=approvals");
  const section = within(
    await screen.findByRole("region", { name: "Approval rules and requests" }),
  );
  const cancelRule = await section.findByLabelText("Cancel issued sales invoice");
  expect(cancelRule).not.toBeChecked();
  await user.click(cancelRule);
  expect(invoke).toHaveBeenCalledWith(
    "set_approval_rule",
    { action: "cancel_sales_invoice", enabled: true, threshold: null },
    undefined,
  );
  expect(await section.findByText(/Issue invoice with discount 150.00/)).toBeInTheDocument();
  await user.click(section.getByRole("button", { name: "Approve" }));
  expect(invoke).toHaveBeenCalledWith(
    "approve_approval_request",
    { id: "apr-1" },
    undefined,
  );
  expect(await section.findByText("Request approved.")).toBeInTheDocument();
});

it("audit log shows entries, filters by action, and exports CSV", async () => {
  const user = userEvent.setup();
  const createObjectURL = vi.fn().mockReturnValue("blob:audit");
  const revokeObjectURL = vi.fn();
  vi.stubGlobal("URL", { ...URL, createObjectURL, revokeObjectURL });
  mount("/settings?section=audit-log");
  const section = within(
    await screen.findByRole("region", { name: "Audit log" }),
  );
  expect(await section.findByText("sales_invoices")).toBeInTheDocument();
  expect(section.getByText("owner")).toBeInTheDocument();
  expect(section.getByRole("status")).toHaveTextContent("1 entry");
  await user.selectOptions(section.getByLabelText("Action"), "update");
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith(
      "list_audit_log",
      expect.objectContaining({
        input: expect.objectContaining({ action: "update" }),
      }),
      undefined,
    ),
  );
  await user.click(section.getByRole("button", { name: "Export CSV" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith(
      "export_audit_log",
      expect.objectContaining({ input: expect.any(Object) }),
      undefined,
    ),
  );
  expect(createObjectURL).toHaveBeenCalled();
  vi.unstubAllGlobals();
});

it("settings sidebar lists the new B11 sections", async () => {
  const user = userEvent.setup();
  mount("/settings");
  const nav = await screen.findByRole("navigation", { name: "Settings menu" });
  for (const name of ["Users & roles", "Approvals", "Audit log"]) {
    expect(within(nav).getByRole("link", { name })).toBeInTheDocument();
  }
  await user.click(within(nav).getByRole("link", { name: "Audit log" }));
  expect(await screen.findByRole("region", { name: "Audit log" })).toBeInTheDocument();
});
