// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { stockTransferSchema } from "@/features/inventory/schemas/inventory-schema";
import { useUIStore } from "@/stores/ui-store";
import type {
  ItemDto,
  StockTransferDto,
  StockTransferSummaryDto,
  WarehouseDto,
} from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const mainGodown: WarehouseDto = {
  id: "wh-main",
  name: "Main Warehouse",
  code: "MAIN",
  address: null,
  gstin: null,
  negative_stock_policy: null,
  is_default: true,
  is_active: true,
};

const branchGodown: WarehouseDto = {
  id: "wh-branch",
  name: "Branch Godown",
  code: "BRN",
  address: null,
  gstin: null,
  negative_stock_policy: null,
  is_default: false,
  is_active: true,
};

const sampleTransferSummary: StockTransferSummaryDto = {
  id: "trf-1",
  transfer_no: "TRF-0001",
  transfer_date: "2026-06-15",
  from_warehouse_name: "Main Warehouse",
  to_warehouse_name: "Branch Godown",
  status: "posted",
  line_count: 1,
};

const sampleTransfer: StockTransferDto = {
  id: "trf-1",
  transfer_no: "TRF-0001",
  transfer_date: "2026-06-15",
  financial_year_id: "fy-1",
  from_warehouse_id: "wh-main",
  from_warehouse_name: "Main Warehouse",
  to_warehouse_id: "wh-branch",
  to_warehouse_name: "Branch Godown",
  status: "posted",
  notes: "Monthly replenishment",
  cancel_reason: null,
  cancelled_at: null,
  created_at: "2026-06-15T10:00:00Z",
  lines: [
    {
      id: "line-1",
      line_no: 1,
      item_id: "item-1",
      item_name_snapshot: "Copper Winding Wire",
      unit_code_snapshot: "KGS",
      quantity: "5",
      base_quantity_thousandths: 5000,
    },
  ],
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

function setupMocks() {
  vi.mocked(invoke).mockImplementation(async (command) => {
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
        return [mainGodown, branchGodown];
      case "list_stock_transfers":
        return { transfers: [sampleTransferSummary], total: 1 };
      case "get_stock_transfer":
        return sampleTransfer;
      case "create_stock_transfer":
        return sampleTransfer;
      case "cancel_stock_transfer":
        return {
          ...sampleTransfer,
          status: "cancelled",
          cancel_reason: "Wrong godown selected",
          cancelled_at: "2026-06-16T09:00:00Z",
        };
      case "get_stock_summary":
        return {
          items: [],
          total: 0,
          total_stock_value: "0.00",
          low_stock_count: 0,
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
  setupMocks();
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

describe("stockTransferSchema", () => {
  const base = {
    transfer_date: "2026-06-15",
    from_warehouse_id: "wh-main",
    to_warehouse_id: "wh-branch",
    notes: "",
    lines: [{ item_id: "item-1", quantity: "5" }],
  };

  it("accepts a well-formed transfer", () => {
    expect(stockTransferSchema.safeParse(base).success).toBe(true);
  });

  it("rejects a transfer to the same godown", () => {
    const result = stockTransferSchema.safeParse({
      ...base,
      to_warehouse_id: "wh-main",
    });
    expect(result.success).toBe(false);
    if (!result.success) {
      expect(
        result.error.issues.some(
          (issue) =>
            issue.path[0] === "to_warehouse_id" &&
            issue.message === "Choose a different destination godown.",
        ),
      ).toBe(true);
    }
  });

  it("rejects an empty line list and invalid quantities", () => {
    expect(stockTransferSchema.safeParse({ ...base, lines: [] }).success).toBe(
      false,
    );
    expect(
      stockTransferSchema.safeParse({
        ...base,
        lines: [{ item_id: "item-1", quantity: "0" }],
      }).success,
    ).toBe(false);
    expect(
      stockTransferSchema.safeParse({
        ...base,
        lines: [{ item_id: "item-1", quantity: "1.2345" }],
      }).success,
    ).toBe(false);
  });
});

describe("stock transfer page", () => {
  it("lists transfers returned by the backend", async () => {
    mountRoute("/inventory/transfers");

    expect(
      await screen.findByRole("heading", { name: "Stock transfers" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("TRF-0001")).toBeInTheDocument();
    expect(screen.getByText("Main Warehouse")).toBeInTheDocument();
    expect(screen.getByText("Branch Godown")).toBeInTheDocument();
    expect(invoke).toHaveBeenCalledWith(
      "list_stock_transfers",
      expect.objectContaining({
        input: expect.objectContaining({
          financial_year_id: "fy-1",
          limit: 50,
          offset: 0,
        }),
      }),
      undefined,
    );
  });

  it("requires a reason before a transfer can be cancelled", async () => {
    const user = userEvent.setup();
    mountRoute("/inventory/transfers");

    await user.click(
      await screen.findByRole("button", { name: "View transfer TRF-0001" }),
    );
    expect(
      await screen.findByRole("heading", { name: "Transfer TRF-0001" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Monthly replenishment")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Cancel transfer" }));

    const confirm = screen.getByRole("button", { name: "Confirm cancel" });
    expect(confirm).toBeDisabled();

    await user.type(
      screen.getByLabelText("Cancellation reason *"),
      "Wrong godown selected",
    );
    expect(confirm).toBeEnabled();
    await user.click(confirm);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "cancel_stock_transfer",
        {
          id: "trf-1",
          reason: "Wrong godown selected",
          caller: null,
        },
        undefined,
      );
    });
  });

  it("posts a transfer built from two godowns and item lines", async () => {
    const user = userEvent.setup();
    mountRoute("/inventory/transfers");

    await user.click(
      await screen.findByRole("button", { name: "New transfer" }),
    );
    await waitFor(() =>
      expect(screen.getByLabelText("From godown *")).toHaveValue("wh-main"),
    );
    expect(screen.getByLabelText("To godown *")).toHaveValue("wh-branch");

    await user.click(screen.getByRole("button", { name: "Select item…" }));
    await user.click(await screen.findByText(/Copper Winding Wire/));

    const qty = screen.getByLabelText("Quantity *");
    await user.clear(qty);
    await user.type(qty, "5");
    await user.type(screen.getByLabelText("Notes"), "Monthly replenishment");

    await user.click(screen.getByRole("button", { name: "Post transfer" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "create_stock_transfer",
        expect.objectContaining({
          input: expect.objectContaining({
            from_warehouse_id: "wh-main",
            to_warehouse_id: "wh-branch",
            financial_year_id: "fy-1",
            notes: "Monthly replenishment",
            lines: [
              {
                item_id: "item-1",
                quantity: "5",
                unit_code: null,
              },
            ],
          }),
          caller: null,
        }),
        undefined,
      );
    });
  });

  it("shows a message when only one godown exists", async () => {
    const mock = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, ...args) => {
      if (command !== "list_warehouses") return mock(command, ...args);
      return [mainGodown];
    });
    mountRoute("/inventory/transfers");

    expect(
      await screen.findByText(/Transfers need two godowns/i),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "New transfer" }),
    ).toBeDisabled();
  });
});
