// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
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
beforeEach(() => {
  useUIStore.setState({
    activeBusinessId: null,
    activeFinancialYearId: null,
    theme: "system",
    language: "en",
    paletteOpen: false,
    sidebarOpen: true,
  });
  getDashboard.mockReset().mockResolvedValue({
    status: "ok",
    data: {
      as_of: "2026-04-15",
      sales_month: "9007199254740993.01",
      sales_fy: "9007199254740993.01",
      receivables: "10.00",
      payables: "20.00",
      low_stock: "2",
      eligible_itc: "5.00",
      production_in_progress: "4",
      ledger_profit: "-18.00",
      trend: [{ month: "2026-04", sales: "999.99", height: "75" }],
      recent_invoices: [
        {
          id: "invoice-1",
          number: "INV-001",
          date: "2026-04-14",
          party: "Test Party",
          total: "100.01",
        },
      ],
    },
  });
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "app_info") {
      return {
        name: "Billing test",
        version: "0.1.0",
        schema_version: 3,
        device_id: "device-test",
      };
    }
    if (command === "get_setup_status") {
      return {
        is_complete: true,
        business_id: "biz-test",
        financial_year_id: "fy-test",
      };
    }
    return { healthy: true };
  });
});
function mount(path = "/") {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return router;
}
it("shows scoped KPIs, a readable trend, and recent invoice links", async () => {
  mount();
  expect(await screen.findByText("Sales this month")).toBeInTheDocument();
  expect(getDashboard).toHaveBeenCalledWith("fy-test");
  expect(invoke).not.toHaveBeenCalledWith("db_health", undefined, undefined);
  expect(screen.getAllByText("₹9,00,71,99,25,47,40,993.01")).toHaveLength(2);
  expect(screen.getByText("-₹18.00")).toBeInTheDocument();
  const trend = screen.getByRole("figure", { name: "Monthly sales trend" });
  expect(trend).toHaveTextContent("2026-04");
  expect(trend).toHaveTextContent("₹999.99");
  expect(trend.querySelector("[style]")).toHaveStyle({ height: "75%" });
  expect(screen.getByRole("link", { name: /INV-001/ })).toHaveAttribute(
    "href",
    "/sales/invoice-1",
  );
});
it("shows actual IPC metadata and Rust health", async () => {
  mount();
  await userEvent.click(await screen.findByText("Application diagnostics"));
  expect(await screen.findByText("device-test")).toBeInTheDocument();
  expect(screen.getByText("Billing test")).toBeInTheDocument();
  expect(
    await screen.findByText("Database quick_check passed"),
  ).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("db_health", undefined, undefined);
});
it("recovers from IPC errors with explicit retry", async () => {
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "get_setup_status") {
      return {
        is_complete: true,
        business_id: "biz-test",
        financial_year_id: "fy-test",
      };
    }
    if (command === "app_info") {
      return {
        name: "Billing test",
        version: "0.1.0",
        schema_version: 3,
        device_id: "device-test",
      };
    }
    throw { code: "DB_ERROR", message: "Safe failure" };
  });
  mount();
  await userEvent.click(await screen.findByText("Application diagnostics"));
  expect(
    await screen.findByText("Unable to check database health."),
  ).toBeInTheDocument();
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "get_setup_status") {
      return {
        is_complete: true,
        business_id: "biz-test",
        financial_year_id: "fy-test",
      };
    }
    return { healthy: false };
  });
  await userEvent.click(
    screen.getByRole("button", { name: "Retry database health" }),
  );
  expect(
    await screen.findByText("Database quick_check failed"),
  ).toBeInTheDocument();
});
it("navigates and changes theme and language through the keyboard palette", async () => {
  const user = userEvent.setup();
  const router = mount();
  await user.keyboard("{Control>}k{/Control}");
  await user.type(screen.getByRole("combobox"), "sales");
  await user.keyboard("{Enter}");
  await waitFor(() => expect(router.state.location.pathname).toBe("/sales"));
  expect(screen.getByRole("heading", { name: "Sales" })).toBeInTheDocument();
  await user.keyboard("{Control>}k{/Control}");
  await user.type(
    screen.getByRole("combobox", { name: "Command palette" }),
    "Theme: dark",
  );
  await user.keyboard("{Enter}");
  await waitFor(() => expect(document.documentElement).toHaveClass("dark"));
  await user.click(screen.getByRole("button", { name: "Change language" }));
  expect(
    await screen.findByRole("heading", { name: "बिक्री" }),
  ).toBeInTheDocument();
  act(() => useUIStore.getState().setPreferences({ theme: "system" }));
  await waitFor(() => expect(document.documentElement).not.toHaveClass("dark"));
});
it("keeps reports route and 404 inside the shell", async () => {
  const router = mount("/reports");
  expect(
    await screen.findByRole("heading", { name: "Accounting & Reports" }),
  ).toBeInTheDocument();
  await act(() => router.navigate("/missing"));
  expect(
    screen.getByRole("heading", { name: "Page not found" }),
  ).toBeInTheDocument();
  expect(screen.getByRole("navigation")).toBeInTheDocument();
});
it("tracks OS theme changes only while system is selected", async () => {
  const original = window.matchMedia;
  const target = new EventTarget();
  let dark = true;
  window.matchMedia = (query: string) =>
    Object.assign(target, {
      media: query,
      get matches() {
        return dark;
      },
      onchange: null,
      addListener: () => {},
      removeListener: () => {},
    }) as MediaQueryList;
  // Object.assign snapshots accessors, so refresh matches before each event.
  const view = render(
    <AppProviders>
      <span>Theme probe</span>
    </AppProviders>,
  );
  expect(document.documentElement).toHaveClass("dark");
  dark = false;
  Object.assign(target, { matches: false });
  act(() => {
    target.dispatchEvent(new Event("change"));
  });
  expect(document.documentElement).not.toHaveClass("dark");
  act(() => useUIStore.getState().setPreferences({ theme: "light" }));
  Object.assign(target, { matches: true });
  act(() => {
    target.dispatchEvent(new Event("change"));
  });
  expect(document.documentElement).not.toHaveClass("dark");
  view.unmount();
  window.matchMedia = original;
});
