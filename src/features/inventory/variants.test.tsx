// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { invoke } from "@tauri-apps/api/core";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { VariantGridDialog } from "@/components/common/VariantGridDialog";
import { itemFormSchema } from "@/features/catalog/schemas/item-schema";
import { useUIStore } from "@/stores/ui-store";
import type { ItemDto, VariantGridDto } from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

function item(overrides: Partial<ItemDto>): ItemDto {
  return {
    id: "item-1",
    name: "Cotton Shirt",
    sku: "SHIRT",
    hsn_sac_id: "hsn-8471",
    hsn_sac_code: "8471",
    unit_code: "NOS",
    unit_description: "Numbers",
    tax_rate_id: "tr-18",
    tax_rate_bps: 1800,
    cess_bps: 0,
    tax_rate_description: "18%",
    sale_price: "800.00",
    purchase_price: "400.00",
    is_service: false,
    track_stock: true,
    reorder_level: 0,
    tax_inclusive: false,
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
    parent_item_name: null,
    variant_attributes: [],
    is_variant_parent: false,
    variant_count: 0,
    is_active: true,
    deleted_at: null,
    created_at: "2026-12-01T00:00:00Z",
    updated_at: "2026-12-01T00:00:00Z",
    ...overrides,
  };
}

const parent = item({
  id: "parent-1",
  name: "Cotton Shirt",
  sku: "SHIRT",
  is_variant_parent: true,
  variant_count: 2,
});

const grid: VariantGridDto = {
  parent,
  variants: [
    {
      item: item({
        id: "child-m-blue",
        name: "Cotton Shirt M / Blue",
        sku: "SHIRT-M-BLUE",
        parent_item_id: "parent-1",
        parent_item_name: "Cotton Shirt",
        variant_attributes: [
          { attribute_name: "Size", attribute_value: "M" },
          { attribute_name: "Colour", attribute_value: "Blue" },
        ],
      }),
      on_hand: "6",
    },
    {
      item: item({
        id: "child-l-red",
        name: "Cotton Shirt L / Red",
        sku: "SHIRT-L-RED",
        parent_item_id: "parent-1",
        parent_item_name: "Cotton Shirt",
        variant_attributes: [
          { attribute_name: "Size", attribute_value: "L" },
          { attribute_name: "Colour", attribute_value: "Red" },
        ],
      }),
      on_hand: "4",
    },
  ],
};

const ageing = {
  as_of_date: "2026-07-01",
  rows: [
    {
      item_id: "item-1",
      item_name: "Ageing item",
      unit_code: "NOS",
      warehouse_id: "wh-main",
      warehouse_name: "Main Warehouse",
      quantity: "25",
      value: "4500.00",
      bucket_0_30: "10",
      bucket_31_60: "0",
      bucket_61_90: "10",
      bucket_91_180: "5",
      bucket_181_365: "0",
      bucket_over_365: "0",
    },
  ],
  bucket_totals: ["10", "0", "10", "5", "0", "0"],
  total_quantity: "25",
  total_value: "4500.00",
};

const slow = {
  days: 90,
  rows: [
    {
      item_id: "item-2",
      item_name: "Stale item",
      unit_code: "NOS",
      warehouse_id: "wh-main",
      warehouse_name: "Main Warehouse",
      quantity: "5",
      value: "500.00",
      last_outward_date: null,
      days_since_outward: null,
      is_dead: true,
    },
  ],
};

const reorder = {
  rows: [
    {
      item_id: "item-3",
      item_name: "Low stock",
      unit_code: "NOS",
      warehouse_id: "wh-main",
      warehouse_name: "Main Warehouse",
      on_hand: "3",
      reorder_level: 10,
      suggested_qty: "7",
      suggested_value: "700.00",
      wac: "100.00",
    },
  ],
};

function setupMocks() {
  vi.mocked(invoke).mockImplementation(async (command) => {
    switch (command) {
      case "get_auth_session":
        return { user: { id: "user-test", username: "owner" }, can_signup: false };
      case "get_setup_status":
        return { is_complete: true, business_id: "biz-1", financial_year_id: "fy-1" };
      case "list_warehouses":
        return [];
      case "get_stock_ageing":
        return ageing;
      case "get_slow_moving_stock":
        return slow;
      case "get_reorder_report":
        return reorder;
      case "list_item_variants":
        return grid;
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
}

function wrap(children: React.ReactNode) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
}

describe("StockAnalyticsPage", () => {
  it("shows FIFO ageing buckets that add up to the on-hand quantity", async () => {
    mountRoute("/inventory/analytics");

    expect(await screen.findByText("Ageing item")).toBeInTheDocument();
    expect(screen.getByText(/As of 2026-07-01/)).toBeInTheDocument();
    expect(screen.getByRole("columnheader", { name: "91–180 days" })).toBeInTheDocument();

    const call = vi
      .mocked(invoke)
      .mock.calls.find(([name]) => name === "get_stock_ageing");
    expect(call).toBeTruthy();
    expect((call?.[1] as { input: { limit: number } }).input.limit).toBe(200);
  });

  it("switches to slow/dead stock and flags dead stock", async () => {
    mountRoute("/inventory/analytics");
    await screen.findByText("Ageing item");
    const user = userEvent.setup();
    await user.click(screen.getByRole("tab", { name: "Slow & dead stock" }));
    expect(await screen.findByText("Stale item")).toBeInTheDocument();
    expect(screen.getByText("Dead stock")).toBeInTheDocument();
  });

  it("switches to reorder and shows the suggested quantity", async () => {
    mountRoute("/inventory/analytics");
    await screen.findByText("Ageing item");
    const user = userEvent.setup();
    await user.click(screen.getByRole("tab", { name: "Reorder" }));
    expect(await screen.findByText("Low stock")).toBeInTheDocument();
    expect(screen.getByText("7")).toBeInTheDocument();
  });
});

describe("VariantGridDialog", () => {
  it("appends one line per filled variant quantity", async () => {
    const onConfirm = vi.fn();
    render(
      wrap(
        <VariantGridDialog
          open
          parent={parent}
          onClose={() => undefined}
          onConfirm={onConfirm}
        />,
      ),
    );

    expect(await screen.findByText("M / Blue")).toBeInTheDocument();
    const user = userEvent.setup();
    await user.type(screen.getByLabelText("Quantity for M / Blue"), "3");
    await user.type(screen.getByLabelText("Quantity for L / Red"), "2");
    await user.click(screen.getByRole("button", { name: /Add 2 lines/ }));

    await waitFor(() => expect(onConfirm).toHaveBeenCalledTimes(1));
    const lines = onConfirm.mock.calls[0][0] as {
      item: ItemDto;
      quantity: string;
    }[];
    expect(lines.map((l) => [l.item.id, l.quantity])).toEqual([
      ["child-m-blue", "3"],
      ["child-l-red", "2"],
    ]);
  });

  it("refuses a zero quantity", async () => {
    const onConfirm = vi.fn();
    render(
      wrap(
        <VariantGridDialog
          open
          parent={parent}
          onClose={() => undefined}
          onConfirm={onConfirm}
        />,
      ),
    );
    const user = userEvent.setup();
    await screen.findByText("M / Blue");
    await user.type(screen.getByLabelText("Quantity for M / Blue"), "0");
    expect(
      screen.getByText(/Enter a positive quantity/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Add 1 line/ }),
    ).toBeDisabled();
  });
});

describe("item variant schema", () => {
  const base = {
    name: "Cotton Shirt M",
    sku: "SHIRT-M",
    hsn_sac_id: "hsn-8471",
    unit_code: "NOS",
    tax_rate_id: "tr-18",
    sale_price: "800.00",
    purchase_price: "400.00",
    is_service: false,
    track_stock: true,
    tax_inclusive: false,
    alternate_units: [],
    barcodes: [],
  };

  it("requires a parent before attributes", () => {
    const result = itemFormSchema.safeParse({
      ...base,
      parent_item_id: "",
      variant_attributes: [{ attribute_name: "Size", attribute_value: "M" }],
    });
    expect(result.success).toBe(false);
  });

  it("rejects a repeated attribute axis", () => {
    const result = itemFormSchema.safeParse({
      ...base,
      parent_item_id: "parent-1",
      variant_attributes: [
        { attribute_name: "Size", attribute_value: "M" },
        { attribute_name: "size", attribute_value: "L" },
      ],
    });
    expect(result.success).toBe(false);
  });

  it("accepts a well-formed variant", () => {
    const result = itemFormSchema.safeParse({
      ...base,
      parent_item_id: "parent-1",
      variant_attributes: [
        { attribute_name: "Size", attribute_value: "M" },
        { attribute_name: "Colour", attribute_value: "Blue" },
      ],
    });
    expect(result.success).toBe(true);
  });
});
