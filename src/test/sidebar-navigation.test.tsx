// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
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

const signedIn = {
  user: { id: "user-test", username: "owner" },
  can_signup: false,
};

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
  vi.mocked(invoke).mockReset().mockImplementation(async (command) => {
    switch (command) {
      case "get_auth_session":
        return signedIn;
      case "get_setup_status":
        return {
          is_complete: true,
          business_id: "biz-test",
          financial_year_id: "fy-test",
        };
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
      case "list_parties":
      case "list_items":
      case "list_sales_invoices":
      case "list_purchase_bills":
        return { items: [], total: 0 };
      case "list_states":
        return [];
      case "get_invoice_template_preference":
        return { template_id: "classic" };
      case "get_template_design_settings":
        return {
          default_sales_template: "classic",
          accent_color: "#475569",
          signature_data_url: null,
          website: null,
          bank_account_holder: null,
          bank_account_type: "Current",
          country_of_supply: "India",
          default_declaration: "",
          default_jurisdiction_text: "",
          default_cheque_note: "",
          saved_presets_json: "{}",
        };
      case "list_warehouses":
      case "list_units":
      case "list_tax_rates":
      case "get_last_sale_rates":
      case "get_due_bill_notifications":
      case "get_pdc_reminders":
      case "get_expiring_batches":
        return [];
    }
    return null;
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

function sidebar() {
  return within(
    screen.getByRole("complementary", { name: "Workspace navigation" }),
  );
}

describe("secondary sidebar menus", () => {
  it("maps every sidebar destination route to its own section panel", async () => {
    const user = userEvent.setup();
    const router = mount("/");
    await screen.findByRole("heading", { name: "Dashboard" });
    const rail = within(
      screen.getByRole("complementary", { name: "Primary navigation" }),
    );

    await user.click(rail.getByRole("button", { name: /Sales Invoices/ }));
    await user.click(sidebar().getByRole("link", { name: "POS counter" }));
    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/pos"),
    );
    // /pos belongs to Sales; the panel must not snap back to Dashboard.
    expect(
      await within(screen.getByRole("main")).findByRole("heading", {
        name: "POS counter",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("navigation", { name: "Sales Invoices menu" }),
    ).toBeInTheDocument();

    await user.click(rail.getByRole("button", { name: /Items & Catalog/ }));
    await waitFor(() =>
      expect(
        screen.getByRole("navigation", { name: "Items & Catalog menu" }),
      ).toBeInTheDocument(),
    );
    await user.click(
      sidebar().getByRole("link", { name: "Price lists & schemes" }),
    );
    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/pricing"),
    );
    await within(screen.getByRole("main")).findByRole("heading", {
      name: /Price lists/i,
    });
    expect(
      screen.getByRole("navigation", { name: "Items & Catalog menu" }),
    ).toBeInTheDocument();

    await user.click(rail.getByRole("button", { name: /Payments/ }));
    await waitFor(() =>
      expect(
        screen.getByRole("navigation", { name: "Payments menu" }),
      ).toBeInTheDocument(),
    );
    await user.click(
      sidebar().getByRole("link", { name: "Payment reminders" }),
    );
    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/reminders"),
    );
    await within(screen.getByRole("main")).findByRole("heading", {
      name: "Payment reminders",
    });
    expect(
      screen.getByRole("navigation", { name: "Payments menu" }),
    ).toBeInTheDocument();

    await user.click(rail.getByRole("button", { name: /Payments/ }));
    await waitFor(() =>
      expect(
        screen.getByRole("navigation", { name: "Payments menu" }),
      ).toBeInTheDocument(),
    );
    await user.click(
      sidebar().getByRole("link", { name: "Bank & reconciliation" }),
    );
    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/banking"),
    );
    await within(screen.getByRole("main")).findByRole("heading", {
      name: "Bank & reconciliation",
    });
    expect(
      screen.getByRole("navigation", { name: "Payments menu" }),
    ).toBeInTheDocument();
  });

  it("keeps one heading and highlights exactly one sub-menu row", async () => {
    const user = userEvent.setup();
    const router = mount("/");
    await screen.findByRole("heading", { name: "Dashboard" });
    const rail = within(
      screen.getByRole("complementary", { name: "Primary navigation" }),
    );

    await user.click(rail.getByRole("button", { name: /Sales Invoices/ }));
    const nav = screen.getByRole("navigation", { name: "Sales Invoices menu" });
    expect(within(nav).getAllByRole("heading", { level: 2 })).toHaveLength(1);
    expect(
      within(nav).getByRole("heading", { name: "Sales Invoices", level: 2 }),
    ).toBeInTheDocument();

    await user.click(within(nav).getByRole("link", { name: "New invoice" }));
    await waitFor(() => expect(router.state.location.pathname).toBe("/sales/new"));
    await waitFor(() => {
      const links = within(nav).getAllByRole("link");
      for (const link of links) {
        expect(link).toHaveClass("secondary-sidebar-link");
      }
      const active = links.filter((link) =>
        link.classList.contains("active"),
      );
      expect(active).toHaveLength(1);
      expect(active[0]).toHaveTextContent("New invoice");
      expect(active[0]).toHaveAttribute("aria-current", "page");
    });

    await user.click(
      within(nav).getByRole("link", { name: "Proforma invoice" }),
    );
    await waitFor(() =>
      expect(router.state.location.search).toBe("?docType=proforma_invoice"),
    );
    await waitFor(() => {
      const after = within(nav)
        .getAllByRole("link")
        .filter((link) => link.classList.contains("active"));
      expect(after).toHaveLength(1);
      expect(after[0]).toHaveTextContent("Proforma invoice");
    });
  });

  it("keeps sub-menu links clickable back to back on the sales editor", async () => {
    const user = userEvent.setup();
    const router = mount("/");
    await screen.findByRole("heading", { name: "Dashboard" });
    const rail = within(
      screen.getByRole("complementary", { name: "Primary navigation" }),
    );
    await user.click(rail.getByRole("button", { name: /Sales Invoices/ }));
    await waitFor(() =>
      expect(
        screen.getByRole("navigation", { name: "Sales Invoices menu" }),
      ).toBeInTheDocument(),
    );

    const click = async (
      name: string,
      expectedPath: string,
      expectedSearch: string,
    ) => {
      const nav = screen.getByRole("navigation", {
        name: "Sales Invoices menu",
      });
      const link = within(nav).getByRole("link", { name });
      expect(link).toBeEnabled();
      await user.click(link);
      await waitFor(() => {
        expect(router.state.location.pathname).toBe(expectedPath);
        expect(router.state.location.search).toBe(expectedSearch);
      });
    };

    await click("New invoice", "/sales/new", "");
    const docType = () =>
      (screen.getByLabelText("Document type *") as HTMLSelectElement).value;
    expect(
      await screen.findByRole("heading", { name: "New sales document" }),
    ).toBeInTheDocument();
    expect(docType()).toBe("sales_invoice");

    await click("Proforma invoice", "/sales/new", "?docType=proforma_invoice");
    await waitFor(() => expect(docType()).toBe("proforma_invoice"));

    await click("Quotations", "/sales/new", "?docType=quotation");
    await waitFor(() => expect(docType()).toBe("quotation"));

    await click(
      "Delivery challans",
      "/sales/new",
      "?docType=delivery_challan",
    );
    await waitFor(() => expect(docType()).toBe("delivery_challan"));

    // Every row is still usable after repeated navigation.
    await click("Sales invoices", "/sales", "");
    expect(
      await within(screen.getByRole("main")).findByRole("heading", {
        name: "Sales Invoices",
      }),
    ).toBeInTheDocument();
  });

  it("syncs the purchase editor document type from the sidebar query", async () => {
    const user = userEvent.setup();
    const router = mount("/purchases/new");
    await screen.findByRole("heading", { name: /Record purchase bill/i });
    const nav = screen.getByRole("navigation", {
      name: "Purchase Orders menu",
    });
    expect(
      within(nav).getByRole("heading", { name: "Purchase Orders", level: 2 }),
    ).toBeInTheDocument();
    await user.click(within(nav).getByRole("link", { name: "Purchase orders" }));
    await waitFor(() =>
      expect(router.state.location.search).toBe("?docType=purchase_order"),
    );
    await waitFor(() =>
      expect(
        (screen.getByLabelText("Document type *") as HTMLSelectElement).value,
      ).toBe("purchase_order"),
    );
  });

  it("uses the primary colour for sub-menu hover and active surfaces", () => {
    const css = readFileSync(
      resolve(process.cwd(), "src/styles/index.css"),
      "utf8",
    );
    expect(css).toMatch(
      /\.secondary-sidebar-link:hover,\s*\.secondary-sidebar-link:focus-visible\s*\{[^}]*color-mix\(in srgb, var\(--primary\) 14%, var\(--chrome-bg\)\)/,
    );
    expect(css).toMatch(
      /\.secondary-sidebar-link\.active\s*\{[^}]*color-mix\(in srgb, var\(--primary\) 22%, var\(--chrome-bg\)\)/,
    );
  });
});
