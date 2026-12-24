// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { I18nextProvider } from "react-i18next";
import { MemoryRouter } from "react-router";
import { expect, it, vi } from "vitest";
import { i18n } from "@/lib/i18n";
import { DashboardPage } from "./DashboardPage";

const ipc = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ipc);
vi.mock("@/stores/ui-store", () => ({
  useUIStore: (
    select: (state: {
      activeBusinessId: string;
      activeFinancialYearId: string;
    }) => string,
  ) => select({ activeBusinessId: "business", activeFinancialYearId: "year" }),
}));

it("requests five recent activities and links activity details to the right chat", async () => {
  ipc.invoke.mockImplementation(async (command: string) => {
    if (command === "get_dashboard")
      return {
        as_of: "2026-12-20",
        sales_month: "1250.00",
        sales_fy: "12000.00",
        receivables: "0.00",
        payables: "0.00",
        low_stock: 0,
        eligible_itc: "0.00",
        production_in_progress: 0,
        ledger_profit: "40.00",
        trend: [],
        recent_invoices: [
          {
            id: "invoice-1",
            number: "INV-1",
            party: "Customer",
            date: "2026-12-21",
            total: "1250.00",
          },
        ],
      };
    if (command === "wally_recent_activity")
      return Array.from({ length: 6 }, (_, i) => ({
        id: `activity-${i}`,
        kind: "lookup",
        summary: `Looked up record ${i}`,
        conversation_id: `chat-${i}`,
        conversation_title: `Chat ${i}`,
        created_at: "2026-12-20T12:00:00Z",
      }));
  });
  render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={new QueryClient()}>
        <MemoryRouter>
          <DashboardPage />
        </MemoryRouter>
      </QueryClientProvider>
    </I18nextProvider>,
  );
  expect(await screen.findByText("Sales this month")).toBeVisible();
  const activity = await screen.findByRole("region", {
    name: "Recent activity",
  });
  const row = await within(activity).findByRole("button", {
    name: "Looked up record 0",
  });
  expect(
    ipc.invoke.mock.calls.find(
      ([command]) => command === "wally_recent_activity",
    )?.[1],
  ).toEqual({ limit: 5 });
  expect(within(activity).getAllByRole("listitem")).toHaveLength(5);
  expect(within(activity).getAllByRole("button")[0]).toHaveAccessibleName(
    "Posted invoice INV-1",
  );
  await userEvent.click(row);
  expect(
    within(activity).getByRole("link", { name: "Chat 0" }),
  ).toHaveAttribute("href", "/wally?chat=chat-0");
});
