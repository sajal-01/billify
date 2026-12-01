// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import {
  bomFormSchema,
  bpsToPercentString,
  percentStringToBps,
  productionOrderSchema,
} from "@/features/production/schemas/production-schema";
import { useUIStore } from "@/stores/ui-store";
import type {
  BomDto,
  ItemDto,
  ProductionFeasibilityDto,
  ProductionOrderDto,
} from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const sampleFinishedItem: ItemDto = {
  id: "fg-1",
  name: "Control Panel",
  sku: "FG-PNL",
  hsn_sac_id: "hsn-8537",
  hsn_sac_code: "8537",
  unit_code: "NOS",
  unit_description: "Numbers",
  tax_rate_id: "tr-18",
  tax_rate_bps: 1800,
  cess_bps: 0,
  tax_rate_description: "Standard rate (18%)",
  sale_price: "2500.00",
  purchase_price: "0.00",
  is_service: false,
  track_stock: true,
  reorder_level: 2,
  tax_inclusive: false,
  is_active: true,
  deleted_at: null,
  created_at: "2026-06-01T00:00:00Z",
  updated_at: "2026-06-01T00:00:00Z",
};

const sampleRawItem: ItemDto = {
  ...sampleFinishedItem,
  id: "rm-1",
  name: "Steel Sheet",
  sku: "RM-STL",
  unit_code: "KGS",
  unit_description: "Kilograms",
  sale_price: "150.00",
  purchase_price: "100.00",
};

const sampleBom: BomDto = {
  id: "bom-1",
  finished_item_id: "fg-1",
  finished_item_name: "Control Panel",
  finished_sku: "FG-PNL",
  finished_unit_code: "NOS",
  version: 1,
  is_active: true,
  notes: "Standard",
  is_used: false,
  created_at: "2026-06-01T00:00:00Z",
  updated_at: "2026-06-01T00:00:00Z",
  components: [
    {
      id: "bc-1",
      line_no: 1,
      component_item_id: "rm-1",
      component_item_name: "Steel Sheet",
      component_sku: "RM-STL",
      unit_code: "KGS",
      qty: "2",
      scrap_bp: 500,
      current_stock: "3",
      wac_cost: "0.00",
      purchase_price: "100.00",
    },
  ],
};

const sampleFeasibility: ProductionFeasibilityDto = {
  finished_item_id: "fg-1",
  finished_item_name: "Control Panel",
  finished_unit_code: "NOS",
  bom_id: "bom-1",
  bom_version: 1,
  requested_qty: "2",
  negative_stock_policy: "warn",
  can_produce: true,
  has_shortage: true,
  requires_warning_confirmation: true,
  blocked_by_policy: false,
  cost_estimated: true,
  has_zero_cost: false,
  estimated_components_cost: "420.00",
  components: [
    {
      component_item_id: "rm-1",
      component_item_name: "Steel Sheet",
      unit_code: "KGS",
      bom_qty: "2",
      scrap_bp: 500,
      required_qty: "4.2",
      available_qty: "3",
      shortfall_qty: "1.2",
      unit_cost: "100.00",
      line_cost: "420.00",
      is_cost_estimated: true,
      has_zero_cost: false,
    },
  ],
};

const sampleDraftOrder: ProductionOrderDto = {
  id: "po-1",
  series_id: "ser-prod",
  doc_number: null,
  status: "draft",
  bom_id: "bom-1",
  bom_version: 1,
  finished_item_id: "fg-1",
  finished_item_name: "Control Panel",
  finished_sku: "FG-PNL",
  finished_unit_code: "NOS",
  financial_year_id: "fy-1",
  planned_qty: "2",
  produced_qty: null,
  start_date: "2026-06-15",
  completion_date: null,
  labour_cost: "50.00",
  overhead_cost: "20.00",
  total_cost: "0.00",
  unit_cost: "0.00",
  rounding_remainder: "0.00",
  cost_estimated: true,
  wastage_qty: null,
  wastage_notes: null,
  notes: null,
  cancel_reason: null,
  started_at: null,
  completed_at: null,
  cancelled_at: null,
  created_at: "2026-06-15T00:00:00Z",
  updated_at: "2026-06-15T00:00:00Z",
  components: [
    {
      id: "preview-0",
      line_no: 1,
      component_item_id: "rm-1",
      item_name_snapshot: "Steel Sheet",
      unit_code_snapshot: "KGS",
      bom_qty: "2",
      scrap_bp: 500,
      required_qty: "4.2",
      consumed_qty: "4.2",
      unit_cost: "100.00",
      line_cost: "420.00",
      is_cost_estimated: true,
    },
  ],
};

function setupMocks() {
  let orderState = sampleDraftOrder;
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
      case "list_items":
        return {
          items: [sampleFinishedItem, sampleRawItem],
          total: 2,
        };
      case "get_stock_summary":
        return {
          items: [],
          total: 0,
          total_stock_value: "0.00",
          low_stock_count: 0,
        };
      case "list_boms":
        return { items: [sampleBom], total: 1 };
      case "create_bom":
        return sampleBom;
      case "check_production_feasibility":
        return sampleFeasibility;
      case "list_production_orders":
        return {
          items: [
            {
              id: orderState.id,
              doc_number: orderState.doc_number,
              status: orderState.status,
              bom_id: orderState.bom_id,
              bom_version: orderState.bom_version,
              finished_item_id: orderState.finished_item_id,
              finished_item_name: orderState.finished_item_name,
              finished_unit_code: orderState.finished_unit_code,
              planned_qty: orderState.planned_qty,
              produced_qty: orderState.produced_qty,
              start_date: orderState.start_date,
              completion_date: orderState.completion_date,
              total_cost: orderState.total_cost,
              unit_cost: orderState.unit_cost,
              cost_estimated: orderState.cost_estimated,
              created_at: orderState.created_at,
            },
          ],
          total: 1,
        };
      case "get_production_order":
        return orderState;
      case "start_production_order": {
        const input = (args as { input: { allow_negative_stock_warning: boolean } })
          .input;
        if (!input.allow_negative_stock_warning) {
          throw {
            code: "NEGATIVE_STOCK_WARNING",
            message:
              "Component stock is insufficient and will go negative under 'warn' policy.",
          };
        }
        orderState = {
          ...orderState,
          status: "in_progress",
          doc_number: "PROD-0001",
        };
        return orderState;
      }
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

describe("production Zod schemas and scrap conversions", () => {
  it("converts scrap % to basis points cleanly and rejects self-reference", () => {
    expect(percentStringToBps("5")).toBe(500);
    expect(percentStringToBps("2.5")).toBe(250);
    expect(percentStringToBps("12.34")).toBe(1234);
    expect(bpsToPercentString(500)).toBe("5");
    expect(bpsToPercentString(250)).toBe("2.5");

    expect(
      bomFormSchema.safeParse({
        finished_item_id: "fg-1",
        notes: "",
        components: [{ component_item_id: "fg-1", qty: "1", scrap_pct: "5" }],
      }).success,
    ).toBe(false);

    expect(
      productionOrderSchema.safeParse({
        finished_item_id: "fg-1",
        start_date: "2026-06-15",
        planned_qty: "10",
        labour_cost: "100.00",
        overhead_cost: "25.00",
      }).success,
    ).toBe(true);
  });
});

describe("Production UI workflows", () => {
  it("creates a BOM with ItemPicker and converts scrap % to basis points", async () => {
    const user = userEvent.setup();
    mountRoute("/production/boms/new");

    await screen.findByRole("heading", { name: "New Bill of Materials" });
    await user.click(screen.getAllByRole("button", { name: "Select item…" })[0]!);
    await user.click(await screen.findByText(/Control Panel \(FG-PNL\)/));

    await user.click(screen.getByRole("button", { name: "Select item…" }));
    await user.click(await screen.findByText(/Steel Sheet \(RM-STL\)/));

    const scrapInput = screen.getByLabelText("Scrap %");
    await user.clear(scrapInput);
    await user.type(scrapInput, "5");

    await user.click(screen.getByRole("button", { name: "Create BOM" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "create_bom",
        expect.objectContaining({
          input: expect.objectContaining({
            finished_item_id: "fg-1",
            components: [
              expect.objectContaining({
                component_item_id: "rm-1",
                qty: "1",
                scrap_bp: 500,
              }),
            ],
          }),
        }),
        undefined,
      );
    });
  });

  it("renders shortage calculator shortfall and cost-estimated badge", async () => {
    const user = userEvent.setup();
    mountRoute("/production");

    const calcTab = await screen.findByRole("tab", {
      name: "Shortage Calculator",
    });
    await user.click(calcTab);
    expect(
      await screen.findByText(/Can I produce N units\?/i),
    ).toBeInTheDocument();
    expect(await screen.findByText("1.2 KGS")).toBeInTheDocument();
    expect(screen.getByText("Est. cost")).toBeInTheDocument();
  });

  it("requires shortage warning confirmation dialog before starting under warn policy", async () => {
    const user = userEvent.setup();
    mountRoute("/production/orders/po-1");

    expect(
      await screen.findByText("Cost estimated (fallback)"),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Start production" }),
    );

    expect(
      await screen.findByRole("heading", {
        name: "Shortage Warning — Confirm Negative Stock",
      }),
    ).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Proceed with negative stock" }),
    );

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "start_production_order",
        {
          input: {
            id: "po-1",
            allow_negative_stock_warning: true,
          },
        },
        undefined,
      );
    });
  });
});
