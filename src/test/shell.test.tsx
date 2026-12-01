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
beforeEach(() => {
  useUIStore.setState({
    theme: "system",
    language: "en",
    paletteOpen: false,
    sidebarOpen: true,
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
it("shows actual IPC metadata and Rust health", async () => {
  mount();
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
