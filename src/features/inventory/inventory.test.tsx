// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { ItemPicker } from "@/components/common/ItemPicker";
import {
  openingStockSchema,
  stockAdjustmentSchema,
  warehouseSchema,
} from "@/features/inventory/schemas/inventory-schema";
import { GodownFormDialog } from "@/features/inventory/components/GodownFormDialog";
import { useUIStore } from "@/stores/ui-store";
import type {
  ItemDto,
  StockMovementDto,
  StockSummaryItemDto,
  WarehouseDto,
} from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const sampleWarehouse: WarehouseDto = {
  id: "wh-main",
  name: "Main Warehouse",
  code: "MAIN",
  address: null,
  gstin: null,
  negative_stock_policy: null,
  is_default: true,
  is_active: true,
};

const secondWarehouse: WarehouseDto = {
  id: "wh-back",
  name: "Back Godown",
  code: "BACK",
  address: "Plot 7, Industrial Estate",
  gstin: null,
  negative_stock_policy: "block",
  is_default: false,
  is_active: false,
};

const sampleStockItem: StockSummaryItemDto = {
  item_id: "item-1",
  item_name: "Copper Winding Wire",
  sku: "CWW-01",
  hsn_sac_code: "7408",
  unit_code: "KGS",
  warehouse_id: "wh-main",
  warehouse_name: "Main Warehouse",
  track_stock: true,
  track_batch: false,
  track_serial: false,
  has_expiry: false,
  reorder_level: 10,
  current_stock: "4.5",
  wac_cost: "850.00",
  stock_value: "3825.00",
  is_low_stock: true,
  last_movement_date: "2026-06-15",
};

const sampleMovement: StockMovementDto = {
  id: "mov-1",
  item_id: "item-1",
  item_name: "Copper Winding Wire",
  unit_code: "KGS",
  warehouse_id: "wh-main",
  warehouse_name: "Main Warehouse",
  movement_date: "2026-06-15",
  direction: "in",
  quantity: "10",
  source_doc_type: "purchase_bill",
  source_doc_id: "pb-1",
  source_doc_number: "PINV-0001",
  source_line_id: "pbl-1",
  unit_cost: "850.00",
  running_stock: "4.5",
  running_wac: "850.00",
  reason: null,
  batch_no: null,
  serial_no: null,
  expiry_date: null,
  created_at: "2026-06-15T10:00:00Z",
};

const sampleCatalogItem: ItemDto = {
  id: "item-1",
  name: "Copper Winding Wire",
  sku: "CWW-01",
  hsn_sac_id: "hsn-7408",
  hsn_sac_code: "7408",
  unit_code: "KGS",
  unit_description: "Kilograms",
  tax_rate_id: "tr-18",
  tax_rate_bps: 1800,
  cess_bps: 0,
  tax_rate_description: "Standard rate (18%)",
  sale_price: "950.00",
  purchase_price: "850.00",
  is_service: false,
  track_stock: true,
  reorder_level: 10,
  tax_inclusive: false,
  is_active: true,
  deleted_at: null,
  created_at: "2026-06-01T00:00:00Z",
  updated_at: "2026-06-01T00:00:00Z",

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

function setupDefaultMocks() {
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    switch (command) {
      case "get_auth_session":
        return { user: { id: "user-test", username: "owner" }, can_signup: false };
      case "get_setup_status":
        return {
          is_complete: true,
          business_id: "biz-1",
          financial_year_id: "fy-1",
        };
      case "list_warehouses":
        return [sampleWarehouse];
      case "list_all_warehouses":
        return [sampleWarehouse];
      case "create_warehouse": {
        const payload = args as { input: { name: string; code: string } };
        return {
          ...sampleWarehouse,
          id: "wh-new",
          name: payload.input.name,
          code: payload.input.code,
          is_default: false,
        };
      }
      case "update_warehouse": {
        const payload = args as {
          id: string;
          input: { name: string; code: string };
        };
        return {
          ...sampleWarehouse,
          id: payload.id,
          name: payload.input.name,
          code: payload.input.code,
        };
      }
      case "set_warehouse_active": {
        const payload = args as { id: string; isActive: boolean };
        return {
          ...sampleWarehouse,
          id: payload.id,
          is_active: payload.isActive,
          is_default: false,
        };
      }
      case "get_negative_stock_policy":
        return { policy: "warn" };
      case "set_negative_stock_policy": {
        const payload = args as { policy: string };
        return { policy: payload.policy };
      }
      case "get_stock_summary":
        return {
          items: [sampleStockItem],
          total: 1,
          total_stock_value: "3825.00",
          low_stock_count: 1,
        };
      case "get_item_stock_ledger":
        return {
          item: sampleStockItem,
          movements: [sampleMovement],
          total: 1,
        };
      case "create_stock_adjustment":
        return {
          movement: {
            ...sampleMovement,
            id: "mov-2",
            source_doc_type: "adjustment",
            source_doc_id: null,
            source_doc_number: null,
            direction: "in",
            quantity: "5",
            running_stock: "9.5",
            reason: "Count correction",
          },
          warning: null,
        };
      case "list_items":
        return { items: [sampleCatalogItem], total: 1 };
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
  setupDefaultMocks();
});

function mountRoute(path: string) {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return router;
}

describe("inventory Zod schemas", () => {
  it("validates stock adjustment and opening stock inputs", () => {
    expect(
      stockAdjustmentSchema.safeParse({
        item_id: "item-1",
        warehouse_id: "",
        movement_date: "2026-06-15",
        direction: "in",
        quantity: "2.5",
        unit_cost: "850.00",
        reason: "Count correction",
        batch_no: "",
        serial_no: "",
        expiry_date: "",
      }).success,
    ).toBe(true);

    expect(
      stockAdjustmentSchema.safeParse({
        item_id: "item-1",
        movement_date: "2026-06-15",
        direction: "out",
        quantity: "0",
        reason: "Count correction",
      }).success,
    ).toBe(false);

    expect(
      stockAdjustmentSchema.safeParse({
        item_id: "item-1",
        movement_date: "2026-06-15",
        direction: "out",
        quantity: "1.1234",
        reason: "Count correction",
      }).success,
    ).toBe(false);

    expect(
      openingStockSchema.safeParse({
        item_id: "item-1",
        as_of_date: "2026-04-01",
        quantity: "15",
        unit_cost: "800.00",
        notes: "FY opening",
      }).success,
    ).toBe(true);
  });
});

describe("Inventory UI flows", () => {
  it("sorts Last Moved only within the current summary page", async () => {
    const user = userEvent.setup();
    const mock = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, ...args) => {
      if (command !== "get_stock_summary") return mock(command, ...args);
      return {
        items: [
          sampleStockItem,
          {
            ...sampleStockItem,
            item_id: "item-2",
            item_name: "Early",
            last_movement_date: "2026-05-30",
          },
          {
            ...sampleStockItem,
            item_id: "item-3",
            item_name: "Never moved",
            last_movement_date: null,
          },
        ],
        total: 101,
        total_stock_value: "3825.00",
        low_stock_count: 1,
      };
    });
    mountRoute("/inventory");

    const heading = await screen.findByRole("columnheader", {
      name: "Last Moved",
    });
    const order = () =>
      screen
        .getAllByRole("link", { name: /Copper Winding Wire|Early|Never moved/ })
        .map((link) => link.textContent);
    expect(
      screen.getByText("Sorting applies only to the current page."),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Next" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "Last Moved" }));
    expect(heading).toHaveAttribute("aria-sort", "ascending");
    expect(order()).toEqual(["Early", "Copper Winding Wire", "Never moved"]);
    await user.keyboard("{Enter}");
    expect(heading).toHaveAttribute("aria-sort", "descending");
    expect(order()).toEqual(["Copper Winding Wire", "Early", "Never moved"]);
  });

  it("toggles ledger date order without changing recorded running balances", async () => {
    const user = userEvent.setup();
    const mock = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, ...args) => {
      if (command !== "get_item_stock_ledger") return mock(command, ...args);
      return {
        item: sampleStockItem,
        movements: [
          sampleMovement,
          {
            ...sampleMovement,
            id: "mov-older",
            movement_date: "2026-05-30",
            source_doc_number: "PINV-older",
            running_stock: "2",
          },
        ],
        total: 201,
      };
    });
    mountRoute("/inventory/item-1");

    const heading = await screen.findByRole("columnheader", { name: "Date" });
    const firstMovement = () => screen.getAllByRole("row")[1];
    expect(heading).toHaveAttribute("aria-sort", "descending");
    expect(firstMovement()).toHaveTextContent("PINV-0001");
    expect(
      screen.getByText("Sorting applies only to the current page."),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Date" }));
    expect(heading).toHaveAttribute("aria-sort", "ascending");
    expect(firstMovement()).toHaveTextContent("PINV-older");
    expect(firstMovement()).toHaveTextContent("2 KGS");
    await user.click(screen.getByRole("button", { name: "Date" }));
    expect(heading).toHaveAttribute("aria-sort", "descending");
    expect(firstMovement()).toHaveTextContent("PINV-0001");
  });
  it("renders stock summary, submits adjustment, and updates negative stock policy", async () => {
    const user = userEvent.setup();
    mountRoute("/inventory");

    expect(
      await screen.findByText("Copper Winding Wire"),
    ).toBeInTheDocument();
    expect(screen.getByText("4.5 KGS")).toBeInTheDocument();
    expect(screen.getByText("Low stock")).toBeInTheDocument();
    expect(screen.getAllByText("₹3,825.00").length).toBeGreaterThan(0);

    // Change negative stock policy
    await user.selectOptions(
      screen.getByLabelText("Negative stock policy:"),
      "block",
    );
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "set_negative_stock_policy",
        { policy: "block" },
        undefined,
      );
    });

    // Open adjustment dialog and submit
    await user.click(screen.getByRole("button", { name: "Adjust" }));
    expect(
      await screen.findByRole("heading", { name: "Adjust Stock" }),
    ).toBeInTheDocument();

    await user.type(screen.getByLabelText(/Quantity/i), "5");
    await user.click(screen.getByRole("button", { name: "Save adjustment" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "create_stock_adjustment",
        expect.objectContaining({
          input: expect.objectContaining({
            item_id: "item-1",
            direction: "in",
            quantity: "5",
            reason: "Count correction",
          }),
        }),
        undefined,
      );
    });
  });

  it("renders item stock ledger drill-down with purchase doc link and tracking flags", async () => {
    mountRoute("/inventory/item-1");

    expect(
      await screen.findByRole("heading", {
        name: "Copper Winding Wire — Stock Ledger",
      }),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Back" })).toHaveAttribute(
      "href",
      "/inventory",
    );
    expect(screen.getByText("PINV-0001")).toBeInTheDocument();
    expect(screen.getByLabelText("Track batch numbers")).not.toBeChecked();
  });

  it("shows live stock balance in ItemPicker", async () => {
    render(
      <AppProviders>
        <ItemPicker onSelect={vi.fn()} />
      </AppProviders>,
    );

    expect(
      await screen.findByText("KGS · Stock: 4.5 KGS (Low)"),
    ).toBeInTheDocument();
  });
});

describe("godown master schema", () => {
  const validGodown = {
    name: "Main Warehouse",
    code: "MAIN",
    address: "",
    gstin: "",
    negative_stock_policy: "" as const,
    is_default: false,
  };

  it("accepts a valid godown with and without GSTIN", () => {
    expect(warehouseSchema.safeParse(validGodown).success).toBe(true);
    expect(
      warehouseSchema.safeParse({
        ...validGodown,
        gstin: "27AAPFU0939F1ZV",
        negative_stock_policy: "block",
        is_default: true,
      }).success,
    ).toBe(true);
  });

  it("rejects a bad GSTIN", () => {
    const result = warehouseSchema.safeParse({
      ...validGodown,
      gstin: "27AAPFU0939F1Z",
    });
    expect(result.success).toBe(false);
    if (!result.success) {
      expect(result.error.issues[0]?.message).toMatch(/GSTIN/i);
    }
  });

  it("rejects an empty name and an unknown policy", () => {
    expect(
      warehouseSchema.safeParse({ ...validGodown, name: "   " }).success,
    ).toBe(false);
    expect(
      warehouseSchema.safeParse({
        ...validGodown,
        negative_stock_policy: "panic",
      }).success,
    ).toBe(false);
  });
});

describe("GodownFormDialog", () => {
  it("validates and submits a new godown through create_warehouse", async () => {
    const user = userEvent.setup();
    const onSaved = vi.fn();
    render(
      <AppProviders>
        <GodownFormDialog
          open
          warehouse={null}
          onOpenChange={vi.fn()}
          onSaved={onSaved}
        />
      </AppProviders>,
    );

    // Empty name triggers client validation before any IPC.
    await user.click(screen.getByRole("button", { name: "Create godown" }));
    expect(
      await screen.findByText("Godown name is required."),
    ).toBeInTheDocument();
    expect(invoke).not.toHaveBeenCalledWith(
      "create_warehouse",
      expect.anything(),
      expect.anything(),
    );

    await user.type(screen.getByLabelText("Godown name *"), "Back Godown");
    await user.type(screen.getByLabelText("Code *"), "back");
    await user.click(screen.getByRole("button", { name: "Create godown" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "create_warehouse",
        {
          input: expect.objectContaining({
            name: "Back Godown",
            code: "BACK",
            is_default: false,
          }),
        },
        undefined,
      );
    });
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
  });
});

describe("StockSummaryPage godown master tab", () => {
  it("lists godowns including inactive ones and saves edits", async () => {
    const user = userEvent.setup();
    const mock = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, ...args) => {
      if (command !== "list_all_warehouses") return mock(command, ...args);
      return [sampleWarehouse, secondWarehouse];
    });
    mountRoute("/inventory");

    await user.click(await screen.findByRole("tab", { name: "Warehouses" }));

    expect(await screen.findByText("Back Godown")).toBeInTheDocument();
    expect(screen.getByText("Inactive")).toBeInTheDocument();
    expect(screen.getByText("Block")).toBeInTheDocument();

    // Default godown cannot be deactivated.
    const defaultRow = screen.getByText("Main Warehouse").closest("tr")!;
    expect(
      within(defaultRow).getByRole("button", { name: "Deactivate" }),
    ).toBeDisabled();

    // Inactive godown can be activated.
    const inactiveRow = screen.getByText("Back Godown").closest("tr")!;
    await user.click(
      within(inactiveRow).getByRole("button", { name: "Activate" }),
    );
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "set_warehouse_active",
        { id: "wh-back", isActive: true },
        undefined,
      );
    });

    // Edit opens the godown dialog pre-filled.
    await user.click(within(inactiveRow).getByRole("button", { name: "Edit" }));
    expect(
      await screen.findByRole("heading", { name: "Edit Godown" }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Godown name *")).toHaveValue("Back Godown");
  });
});
