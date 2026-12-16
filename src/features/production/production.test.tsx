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
  WarehouseDto,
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

const sampleRawItem: ItemDto = {
  ...sampleFinishedItem,
  id: "rm-1",
  name: "Steel Sheet",
  sku: "RM-STL",
  unit_code: "KGS",
  unit_description: "Kilograms",
  sale_price: "150.00",
  purchase_price: "100.00",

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

const sampleWarehouses: WarehouseDto[] = [
  {
    id: "wh-main",
    name: "Main Warehouse",
    code: "MAIN",
    address: null,
    gstin: null,
    negative_stock_policy: null,
    is_default: true,
    is_active: true,
  },
  {
    id: "wh-branch",
    name: "Branch Godown",
    code: "BRN",
    address: null,
    gstin: null,
    negative_stock_policy: null,
    is_default: false,
    is_active: true,
  },
];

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
  warehouse_id: "wh-main",
  warehouse_name: "Main Warehouse",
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
      case "list_warehouses":
        return sampleWarehouses;
      case "list_boms":
        return { items: [sampleBom], total: 1 };
      case "create_production_order_draft": {
        const input = (args as { input: ProductionOrderDto }).input;
        orderState = {
          ...sampleDraftOrder,
          warehouse_id: input.warehouse_id,
          warehouse_name:
            input.warehouse_id === "wh-branch" ? "Branch Godown" : "Main Warehouse",
        };
        return orderState;
      }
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
  it("sorts loaded orders by start date and updates the active column", async () => {
    const user = userEvent.setup();
    const mock = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, ...args) => {
      if (command !== "list_production_orders") return mock(command, ...args);
      return {
        items: [
          { ...sampleDraftOrder, doc_number: "PROD-10" },
          {
            ...sampleDraftOrder,
            id: "po-2",
            doc_number: "PROD-2",
            start_date: "2026-05-30",
          },
        ],
        total: 101,
      };
    });
    mountRoute("/production");

    const dateHeading = await screen.findByRole("columnheader", {
      name: "Start Date",
    });
    const firstOrder = () => screen.getAllByRole("row")[1];
    expect(dateHeading).toHaveAttribute("aria-sort", "descending");
    expect(firstOrder()).toHaveTextContent("PROD-10");
    expect(
      screen.getByText("Sorting applies only to the current page."),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Start Date" }));
    expect(dateHeading).toHaveAttribute("aria-sort", "ascending");
    expect(firstOrder()).toHaveTextContent("PROD-2");
    await user.click(screen.getByRole("button", { name: "Start Date" }));
    expect(dateHeading).toHaveAttribute("aria-sort", "descending");
    expect(firstOrder()).toHaveTextContent("PROD-10");
    await user.click(screen.getByRole("button", { name: "Order #" }));
    expect(dateHeading).not.toHaveAttribute("aria-sort");
    expect(screen.getByRole("columnheader", { name: "Order #" })).toHaveAttribute(
      "aria-sort",
      "ascending",
    );
    expect(firstOrder()).toHaveTextContent("PROD-2");
  });
  it("sorts the BOM list by finished item independently of orders", async () => {
    const user = userEvent.setup();
    const mock = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, ...args) => {
      if (command !== "list_boms") return mock(command, ...args);
      return {
        items: [
          sampleBom,
          { ...sampleBom, id: "bom-2", finished_item_name: "Enclosure" },
        ],
        total: 2,
      };
    });
    mountRoute("/production");

    await user.click(
      await screen.findByRole("tab", { name: /Bills of Materials/ }),
    );
    const heading = await screen.findByRole("columnheader", {
      name: "Finished Item",
    });
    expect(heading).toHaveAttribute("aria-sort", "ascending");
    expect(screen.getAllByRole("row")[1]).toHaveTextContent("Control Panel");
    await user.click(screen.getByRole("button", { name: "Finished Item" }));
    expect(heading).toHaveAttribute("aria-sort", "descending");
    expect(screen.getAllByRole("row")[1]).toHaveTextContent("Enclosure");
    await user.click(screen.getByRole("tab", { name: "Production Orders" }));
    expect(screen.getByRole("columnheader", { name: "Start Date" })).toHaveAttribute(
      "aria-sort",
      "descending",
    );
  });

  it("creates a BOM with ItemPicker and converts scrap % to basis points", async () => {
    const user = userEvent.setup();
    mountRoute("/production/boms/new");

    await screen.findByRole("heading", { name: "New Bill of Materials" });
    expect(screen.getByRole("link", { name: "Back" })).toHaveAttribute(
      "href",
      "/production",
    );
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

  it("renders shortage details and sorts numeric shortfall", async () => {
    const user = userEvent.setup();
    const mock = vi.mocked(invoke).getMockImplementation()!;
    const component = sampleFeasibility.components[0]!;
    vi.mocked(invoke).mockImplementation(async (command, ...args) => {
      if (command !== "check_production_feasibility") return mock(command, ...args);
      return {
        ...sampleFeasibility,
        components: [
          { ...component, required_qty: "15", shortfall_qty: "12" },
          {
            ...component,
            component_item_id: "rm-2",
            component_item_name: "Copper Strip",
            required_qty: "5",
            shortfall_qty: "2",
          },
        ],
      };
    });
    mountRoute("/production");

    const calcTab = await screen.findByRole("tab", {
      name: "Shortage Calculator",
    });
    await user.click(calcTab);
    expect(
      await screen.findByText(/Can I produce N units\?/i),
    ).toBeInTheDocument();
    expect(await screen.findByText("12 KGS")).toBeInTheDocument();
    expect(screen.getAllByText("Est. cost")).not.toHaveLength(0);
    const heading = screen.getByRole("columnheader", { name: "Shortfall" });
    const button = screen.getByRole("button", { name: "Shortfall" });
    const firstComponent = () => screen.getAllByRole("row")[1];
    await user.click(button);
    expect(heading).toHaveAttribute("aria-sort", "ascending");
    expect(firstComponent()).toHaveTextContent("Copper Strip");
    await user.click(button);
    expect(heading).toHaveAttribute("aria-sort", "descending");
    expect(firstComponent()).toHaveTextContent("Steel Sheet");
  });

  it("sorts actual component rows by numeric line cost", async () => {
    const user = userEvent.setup();
    const mock = vi.mocked(invoke).getMockImplementation()!;
    const component = sampleDraftOrder.components[0]!;
    vi.mocked(invoke).mockImplementation(async (command, ...args) => {
      if (command !== "get_production_order") return mock(command, ...args);
      return {
        ...sampleDraftOrder,
        status: "completed",
        components: [
          component,
          {
            ...component,
            id: "actual-2",
            line_no: 2,
            component_item_id: "rm-2",
            item_name_snapshot: "Copper Strip",
            consumed_qty: "1",
            line_cost: "90.00",
          },
        ],
      };
    });
    mountRoute("/production/orders/po-1");

    const button = await screen.findByRole("button", { name: "Line Cost" });
    const heading = screen.getByRole("columnheader", { name: "Line Cost" });
    const firstComponent = () => screen.getAllByRole("row")[1];
    expect(screen.getByRole("columnheader", { name: "Consumed" })).toBeVisible();
    expect(firstComponent()).toHaveTextContent("Steel Sheet");
    await user.click(button);
    expect(heading).toHaveAttribute("aria-sort", "ascending");
    expect(firstComponent()).toHaveTextContent("Copper Strip");
    expect(firstComponent()).toHaveTextContent("1 KGS");
    await user.click(button);
    expect(heading).toHaveAttribute("aria-sort", "descending");
    expect(firstComponent()).toHaveTextContent("Steel Sheet");
  });

  it("shows the godown selector with two godowns and sends warehouse_id", async () => {
    mountRoute("/production/orders/new");

    const godownSelect = await screen.findByLabelText("Godown");
    await waitFor(() => expect(godownSelect).toHaveValue("wh-main"));
    expect(
      screen.getByRole("option", { name: "Branch Godown" }),
    ).toBeInTheDocument();

    const user = userEvent.setup();
    await user.selectOptions(godownSelect, "wh-branch");
    expect(godownSelect).toHaveValue("wh-branch");
    await user.selectOptions(
      screen.getByLabelText("Finished item (active BOM) *"),
      "fg-1",
    );
    await user.type(screen.getByLabelText(/Planned quantity/), "4");
    const saveButton = screen.getByRole("button", {
      name: "Save draft order",
    });
    await waitFor(() => expect(saveButton).toBeEnabled());
    await user.click(saveButton);

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "create_production_order_draft",
        expect.objectContaining({
          input: expect.objectContaining({
            finished_item_id: "fg-1",
            warehouse_id: "wh-branch",
          }),
        }),
        undefined,
      );
    });
  });

  it("requires shortage warning confirmation dialog before starting under warn policy", async () => {
    const user = userEvent.setup();
    mountRoute("/production/orders/po-1");

    expect(
      await screen.findByText("Cost estimated (fallback)"),
    ).toBeInTheDocument();

    expect(screen.getByRole("link", { name: "Back" })).toHaveAttribute(
      "href",
      "/production",
    );
    expect(screen.getByRole("link", { name: "Edit draft" })).toHaveAttribute(
      "href",
      "/production/orders/po-1/edit",
    );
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
