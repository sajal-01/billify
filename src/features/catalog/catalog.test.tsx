// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { AppProviders } from "@/app/providers/AppProviders";
import { routes } from "@/app/router/routes";
import { ItemPicker } from "@/components";
import {
  hsnCreateSchema,
  itemFormSchema,
  unitCreateSchema,
} from "@/features/catalog/schemas/item-schema";
import { useUIStore } from "@/stores/ui-store";
import type { HsnSacDto, ItemDto, TaxRateDto, UnitDto } from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const sampleUnits: UnitDto[] = [
  { code: "NOS", description: "Numbers", is_active: true },
  { code: "KGS", description: "Kilograms", is_active: true },
];

const sampleRates: TaxRateDto[] = [
  { id: "tr-nil", rate_bps: 0, cess_bps: 0, description: "Nil / Exempt (0%)", effective_from: "2017-07-01" },
  { id: "tr-18", rate_bps: 1800, cess_bps: 0, description: "Standard rate (18%)", effective_from: "2025-09-22" },
];

const sampleHsn: HsnSacDto[] = [
  {
    id: "hsn-8471",
    code: "8471",
    description: "Automatic data processing machines",
    item_type: "goods",
    default_rate_id: "tr-18",
    default_rate_bps: 1800,
    default_cess_bps: 0,
    is_active: true,
  },
];

const sampleItems: ItemDto[] = [
  {
    id: "item-1",
    name: "Thermal Printer",
    sku: "PRT-001",
    hsn_sac_id: "hsn-8471",
    hsn_sac_code: "8471",
    unit_code: "NOS",
    unit_description: "Numbers",
    tax_rate_id: "tr-18",
    tax_rate_bps: 1800,
    cess_bps: 0,
    tax_rate_description: "Standard rate (18%)",
    sale_price: "4500.00",
    purchase_price: "3200.00",
    is_service: false,
    track_stock: true,
    reorder_level: 3,
    tax_inclusive: false,
    is_active: true,
    deleted_at: null,
    created_at: "2026-12-01T00:00:00Z",
    updated_at: "2026-12-01T00:00:00Z",
  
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
    },
];

describe("catalog Zod schemas", () => {
  it("validates item, HSN, and unit schemas", () => {
    const validItem = {
      name: "Widget",
      sku: "WDG-1",
      hsn_sac_id: "hsn-8471",
      unit_code: "NOS",
      tax_rate_id: "tr-18",
      sale_price: "100.00",
      purchase_price: "60.00",
      is_service: false,
      track_stock: true,
      reorder_level: 5,
      tax_inclusive: false,
    };
    expect(itemFormSchema.safeParse(validItem).success).toBe(true);
    expect(
      itemFormSchema.safeParse({
        ...validItem,
        is_service: true,
        track_stock: true,
      }).success,
    ).toBe(false);
    expect(
      itemFormSchema.safeParse({ ...validItem, sale_price: "1,000.00" }).success,
    ).toBe(false);
    expect(
      hsnCreateSchema.safeParse({
        code: "7318",
        description: "Bolts",
        item_type: "goods",
        default_rate_id: "",
      }).success,
    ).toBe(true);
    expect(
      unitCreateSchema.safeParse({ code: "pkt", description: "Packets" }).success,
    ).toBe(true);
  });

  it("validates alternate units, barcodes and MRP", () => {
    const base = {
      name: "Carton item",
      sku: "",
      hsn_sac_id: "",
      unit_code: "PCS",
      tax_rate_id: "",
      sale_price: "10.00",
      purchase_price: "8.00",
      is_service: false,
      track_stock: true,
      reorder_level: 0,
      tax_inclusive: false,
    };
    expect(
      itemFormSchema.safeParse({
        ...base,
        alternate_units: [
          { unit_code: "CTN", conversion_ratio_thousandths: 24000 },
        ],
        barcodes: [{ barcode: "8901234567890" }],
        mrp: "15.00",
        mrp_inclusive: true,
      }).success,
    ).toBe(true);
    // Duplicate alternate unit.
    expect(
      itemFormSchema.safeParse({
        ...base,
        alternate_units: [
          { unit_code: "CTN", conversion_ratio_thousandths: 24000 },
          { unit_code: "CTN", conversion_ratio_thousandths: 12000 },
        ],
      }).success,
    ).toBe(false);
    // The base unit cannot repeat as an alternate.
    expect(
      itemFormSchema.safeParse({
        ...base,
        alternate_units: [
          { unit_code: "PCS", conversion_ratio_thousandths: 1000 },
        ],
      }).success,
    ).toBe(false);
    // Duplicate barcode.
    expect(
      itemFormSchema.safeParse({
        ...base,
        barcodes: [{ barcode: "X1" }, { barcode: "X1" }],
      }).success,
    ).toBe(false);
  });
});

describe("CatalogPage, ItemForm, CSV Import, and ItemPicker", () => {
  beforeEach(() => {
    useUIStore.setState({
      activeBusinessId: "biz-1",
      activeFinancialYearId: "fy-1",
      paletteOpen: false,
    });
    vi.mocked(invoke).mockReset();
  });

  function mockBaseCommands(
    custom?: (cmd: string, args: unknown) => unknown,
  ) {
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (custom) {
        const res = custom(command, args);
        if (res !== undefined) return res;
      }
      if (command === "get_auth_session") {
        return { user: { id: "user-test", username: "owner" }, can_signup: false };
      }
      if (command === "get_setup_status") {
        return {
          is_complete: true,
          business_id: "biz-1",
          financial_year_id: "fy-1",
        };
      }
      if (command === "list_units") return sampleUnits;
      if (command === "list_tax_rates") return sampleRates;
      if (command === "search_hsn_sac") return sampleHsn;
      if (command === "list_items") {
        return { items: sampleItems, total: sampleItems.length };
      }
      return { healthy: true };
    });
  }

  function mount(path = "/items") {
    const router = createMemoryRouter(routes, { initialEntries: [path] });
    render(
      <AppProviders>
        <RouterProvider router={router} />
      </AppProviders>,
    );
    return router;
  }

  it("renders catalog list, filters goods/services, and sorts", async () => {
    const user = userEvent.setup();
    mockBaseCommands();
    mount("/items");

    expect(await screen.findByText("Thermal Printer")).toBeInTheDocument();
    expect(screen.getByText("₹4,500.00")).toBeInTheDocument();
    expect(screen.getByText("18%")).toBeInTheDocument();

    const salePriceHeading = screen.getByRole("columnheader", {
      name: "Sale Price",
    });
    expect(screen.getByRole("columnheader", { name: "Name" })).toHaveAttribute(
      "aria-sort",
      "ascending",
    );
    await user.click(screen.getByRole("button", { name: "Sale Price" }));
    await waitFor(() =>
      expect(salePriceHeading).toHaveAttribute("aria-sort", "ascending"),
    );
    await user.click(screen.getByRole("button", { name: "Sale Price" }));
    await waitFor(() =>
      expect(salePriceHeading).toHaveAttribute("aria-sort", "descending"),
    );
    expect(invoke).toHaveBeenCalledWith(
      "list_items",
      expect.objectContaining({
        input: expect.objectContaining({
          sort_by: "sale_price",
          sort_dir: "desc",
          offset: 0,
        }),
      }),
      undefined,
    );

    await user.click(screen.getByRole("tab", { name: "Services" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "list_items",
        expect.objectContaining({
          input: expect.objectContaining({ item_type: "services" }),
        }),
        undefined,
      ),
    );
  });

  it("sorts units by code in the unit manager dialog", async () => {
    const user = userEvent.setup();
    mockBaseCommands();
    mount();

    await user.click(await screen.findByRole("button", { name: "Manage units" }));
    const dialog = within(await screen.findByRole("dialog"));
    const heading = await dialog.findByRole("columnheader", { name: "Code" });
    const button = dialog.getByRole("button", { name: "Code" });
    const firstUnit = () => dialog.getAllByRole("row")[1];
    expect(heading).not.toHaveAttribute("aria-sort");
    await user.click(button);
    expect(heading).toHaveAttribute("aria-sort", "ascending");
    expect(firstUnit()).toHaveTextContent("KGS");
    await user.keyboard("{Enter}");
    expect(heading).toHaveAttribute("aria-sort", "descending");
    expect(firstUnit()).toHaveTextContent("NOS");
  });

  it("validates HSN policy on taxable items and submits create_item via HsnPicker", async () => {
    const user = userEvent.setup();
    mockBaseCommands((cmd) => {
      if (cmd === "create_item") return sampleItems[0];
      return undefined;
    });
    mount("/items");

    await user.click(await screen.findByRole("button", { name: "Add item" }));
    await user.type(screen.getByLabelText("Item name *"), "Laser Scanner");
    await user.click(screen.getByRole("button", { name: "Save item" }));

    expect(
      await screen.findByText("HSN/SAC code is required for taxable items."),
    ).toBeInTheDocument();

    // Open HSN picker and choose 8471
    await user.click(screen.getByRole("button", { name: "HSN / SAC" }));
    await user.click(
      await screen.findByText("Automatic data processing machines"),
    );

    await user.click(screen.getByRole("button", { name: "Save item" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "create_item",
        expect.objectContaining({
          input: expect.objectContaining({
            name: "Laser Scanner",
            hsn_sac_id: "hsn-8471",
          }),
        }),
        undefined,
      ),
    );
  });

  it("shows CSV dry-run validation report and commits valid items", async () => {
    const user = userEvent.setup();
    let stage: "bad" | "good" = "bad";
    mockBaseCommands((cmd) => {
      if (cmd === "preview_items_csv_import") {
        return stage === "bad"
          ? {
              total_rows: 1,
              valid_rows: 0,
              error_rows: 1,
              rows: [
                {
                  row_number: 2,
                  name: "Bolt",
                  sku: "BLT-1",
                  unit_code: "NOS",
                  valid: false,
                  warnings: [],
                  errors: { hsn_sac: "HSN/SAC '9999' not found in master." },
                },
              ],
            }
          : {
              total_rows: 1,
              valid_rows: 1,
              error_rows: 0,
              rows: [
                {
                  row_number: 2,
                  name: "Laptop",
                  sku: "LTP-1",
                  unit_code: "NOS",
                  valid: true,
                  warnings: [],
                  errors: {},
                },
              ],
            };
      }
      if (cmd === "commit_items_csv_import") return { imported_count: 1 };
      return undefined;
    });

    mount("/items");
    await user.click(await screen.findByRole("button", { name: "Import CSV" }));
    const fileInput = screen.getByLabelText("CSV file");

    await user.upload(
      fileInput,
      new File(["name\nBolt\n"], "bad.csv", { type: "text/csv" }),
    );
    expect(
      await screen.findByText(/1 rows checked: 0 valid, 1 with errors/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Commit import" }),
    ).toBeDisabled();

    stage = "good";
    await user.upload(
      fileInput,
      new File(["name\nLaptop\n"], "good.csv", { type: "text/csv" }),
    );
    const commitBtn = await screen.findByRole("button", {
      name: "Commit import",
    });
    expect(commitBtn).toBeEnabled();
    await user.click(commitBtn);

    expect(
      await screen.findByText("Imported 1 items from CSV."),
    ).toBeInTheDocument();
  });

  it("renders reusable ItemPicker combobox exported from components", async () => {
    const user = userEvent.setup();
    const onSelect = vi.fn();
    mockBaseCommands();

    render(
      <AppProviders>
        <ItemPicker onSelect={onSelect} />
      </AppProviders>,
    );

    const itemRow = await screen.findByText(/Thermal Printer/);
    expect(screen.getByText(/NOS · Stock: Tracked/)).toBeInTheDocument();
    await user.click(itemRow);
    expect(onSelect).toHaveBeenCalledWith(sampleItems[0]);
  });

  it("renders Add custom HSN/SAC as the first option inside HsnPicker without an external button", async () => {
    const user = userEvent.setup();
    mockBaseCommands((cmd) => {
      if (cmd === "create_hsn_sac") {
        return {
          id: "hsn-custom",
          code: "8473",
          description: "Printer parts",
          item_type: "goods",
          default_rate_id: null,
          default_rate_bps: null,
          is_system: false,
        };
      }
      return undefined;
    });

    mount("/items");
    await user.click(await screen.findByRole("button", { name: "Add item" }));

    expect(
      screen.queryByRole("button", { name: /\+ Add custom HSN\/SAC/i }),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "HSN / SAC" }));
    const options = await screen.findAllByRole("option");
    expect(options[0]).toHaveTextContent("+ Add custom HSN/SAC");

    await user.click(options[0]);
    await user.type(screen.getByLabelText("Code (4–8 digits) *"), "8473");
    await user.type(screen.getByLabelText("Description *"), "Printer parts");
    await user.click(screen.getByRole("button", { name: "Save HSN/SAC" }));

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "create_hsn_sac",
        expect.objectContaining({
          input: expect.objectContaining({
            code: "8473",
            description: "Printer parts",
          }),
        }),
        undefined,
      ),
    );
    expect(
      await screen.findByRole("button", { name: "HSN / SAC" }),
    ).toHaveTextContent("8473 — Printer parts");
  });

  it("places + Add custom unit first in Unit dropdown and uses placeholders instead of prefilled zeros", async () => {
    const user = userEvent.setup();
    mockBaseCommands((cmd) => {
      if (cmd === "create_unit") {
        return { code: "BOX", description: "Boxes", is_active: true };
      }
      return undefined;
    });

    mount("/items");
    await user.click(await screen.findByRole("button", { name: "Add item" }));

    const saleInput = screen.getByLabelText("Sale price (₹) *") as HTMLInputElement;
    const purchaseInput = screen.getByLabelText("Purchase price (₹) *") as HTMLInputElement;
    expect(saleInput.value).toBe("");
    expect(saleInput.placeholder).toBe("0.00");
    expect(purchaseInput.value).toBe("");
    expect(purchaseInput.placeholder).toBe("0.00");
    expect(screen.getByRole("spinbutton", { name: "Reorder level" })).toHaveAccessibleDescription(
      "Flags low stock at or below this quantity. Set to 0 to turn off the reminder.",
    );

    const unitSelect = screen.getByLabelText("Unit (UQC) *") as HTMLSelectElement;
    expect(unitSelect.options[0]?.textContent).toBe("+ Add custom unit");
    expect(unitSelect.value).toBe("NOS");

    await user.selectOptions(unitSelect, unitSelect.options[0].value);
    expect(
      await screen.findByRole("heading", { name: "Manage units (UQC)" }),
    ).toBeInTheDocument();

    await user.type(screen.getByLabelText("Unit code"), "box");
    await user.type(screen.getByLabelText("Unit description"), "Boxes");
    await user.click(screen.getByRole("button", { name: "Add unit" }));

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "create_unit",
        { input: { code: "BOX", description: "Boxes" } },
        undefined,
      ),
    );
    await waitFor(() => expect(unitSelect.value).toBe("BOX"));
  });
});
