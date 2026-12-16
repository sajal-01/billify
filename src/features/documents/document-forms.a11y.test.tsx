// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { AppProviders } from "@/app/providers/AppProviders";
import { routes } from "@/app/router/routes";
import { useUIStore } from "@/stores/ui-store";
import type { ItemDto, PartyDto } from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const customer: PartyDto = {
  id: "party-1",
  name: "Acme Traders",
  party_type: "customer",
  gstin: "27AAPFU0939F1ZV",
  pan: "AAPFU0939F",
  billing_address_line1: "MG Road",
  billing_address_line2: null,
  billing_city: "Bengaluru",
  billing_state_code: "27",
  billing_pincode: "560001",
  shipping_address_line1: null,
  shipping_address_line2: null,
  shipping_city: null,
  shipping_state_code: "27",
  shipping_pincode: null,
  phone: null,
  email: null,
  credit_days: 30,
  credit_limit: "0.00",
  opening_balance: "0.00",
  opening_balance_type: "dr",
  is_active: true,
  is_prospect: false,
  deleted_at: null,
  created_at: "2026-12-01T00:00:00Z",
  updated_at: "2026-12-01T00:00:00Z",
};

const vendor: PartyDto = {
  ...customer,
  id: "vendor-1",
  name: "Bharat Steel Components",
  party_type: "vendor",
  gstin: "27AABCB1234F1Z2",
  pan: "AABCB1234F",
  opening_balance_type: "cr",
};

const item: ItemDto = {
  id: "item-1",
  name: "Router X",
  sku: "RTR-1",
  hsn_sac_id: "hsn-8471",
  hsn_sac_code: "8471",
  unit_code: "NOS",
  unit_description: "Numbers",
  tax_rate_id: "tr-18",
  tax_rate_bps: 1800,
  cess_bps: 0,
  tax_rate_description: "Standard rate (18%)",
  sale_price: "200.00",
  purchase_price: "120.00",
  is_service: false,
  track_stock: true,
  reorder_level: 2,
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
  };

type ScanControl =
  | HTMLInputElement
  | HTMLSelectElement
  | HTMLTextAreaElement;

/**
 * Every editor control must be reachable by an assistive name. Controls are
 * considered named when they are associated with a label (implicit or
 * explicit), or carry a non-empty aria-label, aria-labelledby or title.
 */
function hasAccessibleName(element: ScanControl): boolean {
  const text = (value: string | null) => Boolean(value && value.trim());

  if (text(element.getAttribute("aria-label"))) return true;

  const labelledBy = element.getAttribute("aria-labelledby");
  if (text(labelledBy)) {
    const resolved = labelledBy!
      .split(/\s+/)
      .map((id) => element.ownerDocument.getElementById(id)?.textContent ?? "")
      .filter((value) => value.trim())
      .join(" ");
    if (text(resolved)) return true;
  }

  // `labels` covers both `<label for>` and wrapping `<label>` associations.
  const labelNodes = element.labels
    ? Array.from(element.labels)
    : [];
  if (
    labelNodes.some((label) => text(label.textContent)) ||
    text(element.closest("label")?.textContent ?? null)
  ) {
    return true;
  }

  return text(element.getAttribute("title"));
}

function describeControl(element: HTMLElement): string {
  const id = element.getAttribute("id");
  const name = element.getAttribute("name");
  const type = element.getAttribute("type");
  const label = `${element.tagName.toLowerCase()}${id ? `#${id}` : ""}${
    name ? `[name="${name}"]` : ""
  }${type ? `[type="${type}"]` : ""}`;
  return `${label} :: ${element.outerHTML.slice(0, 180)}`;
}

function scanControls(form: HTMLElement): {
  total: number;
  unnamed: string[];
} {
  const controls = Array.from(
    form.querySelectorAll<ScanControl>("input, select, textarea"),
  ).filter(
    (element) =>
      !(element instanceof HTMLInputElement && element.type === "hidden"),
  );

  return {
    total: controls.length,
    unnamed: controls
      .filter((element) => !hasAccessibleName(element))
      .map(describeControl),
  };
}

type EditorScenario = {
  name: string;
  path: string;
  formId: string;
  /** Minimum number of visible controls the scenario must render. */
  minControls: number;
  /** Header fields that must resolve to a real label association. */
  labelTexts: string[];
  /** Date pickers expose their label on the trigger button. */
  datePickerButtons?: string[];
};

const scenarios: EditorScenario[] = [
  {
    name: "sales invoice",
    path: "/sales/new",
    formId: "sales-document-editor",
    minControls: 30,
    labelTexts: [
      "Document type *",
      "Party (Customer) *",
      "Place of supply *",
      "Payment mode",
    ],
    datePickerButtons: ["Document date *", "Due date"],
  },
  {
    name: "quotation",
    path: "/sales/new?docType=quotation",
    formId: "sales-document-editor",
    minControls: 40,
    labelTexts: [
      "Document type *",
      "Party (Customer) *",
      "Place of supply *",
      "Enquiry reference",
      "Delivery basis",
    ],
    datePickerButtons: ["Valid until *"],
  },
  {
    name: "proforma invoice",
    path: "/sales/new?docType=proforma_invoice",
    formId: "sales-document-editor",
    minControls: 35,
    labelTexts: [
      "Document type *",
      "Party (Customer) *",
      "Place of supply *",
      "Purpose *",
      "Advance requested (₹)",
    ],
    datePickerButtons: ["Valid until *"],
  },
  {
    name: "delivery challan",
    path: "/sales/new?docType=delivery_challan",
    formId: "sales-document-editor",
    minControls: 40,
    labelTexts: [
      "Document type *",
      "Party (Customer) *",
      "Place of supply *",
      "Purpose *",
      "Consignee type",
      "Ship from",
    ],
  },
  {
    name: "construction invoice",
    path: "/sales/new?template=construction_work",
    formId: "sales-document-editor",
    minControls: 48,
    labelTexts: [
      "Document type *",
      "Party (Customer) *",
      "Place of supply *",
      "Role preset",
      "Project *",
      "Work order *",
      "Bill type *",
      "Retention %",
    ],
  },
  {
    name: "vendor bill",
    path: "/purchases/new",
    formId: "purchases-document-editor",
    minControls: 25,
    labelTexts: [
      "Document type *",
      "Vendor invoice / bill no *",
      "Vendor *",
      "Supplier GST status",
      "Place of supply *",
    ],
    datePickerButtons: [
      "Vendor invoice date *",
      "Posting / bill date *",
      "Due date",
    ],
  },
  {
    name: "purchase order",
    path: "/purchases/new?docType=purchase_order",
    formId: "purchases-document-editor",
    minControls: 38,
    labelTexts: [
      "Document type *",
      "Vendor *",
      "Place of supply *",
      "Delivery location",
      "Vendor quotation ref",
      "Freight paid by",
      "Quality / warranty requirements",
    ],
  },
  {
    name: "purchase return",
    path: "/purchases/new?docType=purchase_return",
    formId: "purchases-document-editor",
    minControls: 27,
    labelTexts: [
      "Document type *",
      "Vendor *",
      "Place of supply *",
      "Original Purchase Bill *",
      "Purchase return reason",
    ],
  },
];

describe("document editor forms accessibility", () => {
  beforeEach(() => {
    useUIStore.setState({
      activeBusinessId: "biz-1",
      activeFinancialYearId: "fy-1",
      paletteOpen: false,
    });
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation(async (command) => {
      switch (command) {
        case "get_auth_session":
          return {
            user: { id: "user-test", username: "owner" },
            can_signup: false,
          };
        case "get_setup_status":
          return {
            is_complete: true,
            business_id: "biz-1",
            financial_year_id: "fy-1",
          };
        case "list_states":
          return [
            { code: "27", name: "Maharashtra", is_ut: false },
            { code: "29", name: "Karnataka", is_ut: false },
          ];
        case "get_business_settings":
          return {
            profile: {
              id: "biz-1",
              legal_name: "Tectune",
              trade_name: null,
              gstin: "27AAPFU0939F1ZV",
              pan: "AAPFU0939F",
              registration_type: "regular",
              address_line1: null,
              address_line2: null,
              city: null,
              state_code: "27",
              pincode: null,
              phone: null,
              email: null,
              logo_data_url: null,
              bank_name: null,
              bank_account_no: null,
              bank_ifsc: null,
              bank_branch: null,
              bank_upi_id: null,
              invoice_terms: "Net 30",
              invoice_footer: null,
            },
            active_financial_year: {
              id: "fy-1",
              label: "2026-27",
              start_date: "2026-04-01",
              end_date: "2027-03-31",
              is_active: true,
              is_locked: false,
            },
            document_series: [],
          };
        case "list_parties":
          return { items: [customer, vendor], total: 2 };
        case "list_items":
          return { items: [item], total: 1 };
        case "list_sales_invoices":
        case "list_purchase_bills":
          return { items: [], total: 0 };
        case "list_projects":
        case "list_work_orders":
        case "list_document_links":
        case "list_payments":
        case "list_pending_returns":
        case "get_last_sale_rates":
        case "last_po_rates":
          return [];
        case "get_document_template_config":
        case "get_document_layout":
        case "get_layout_default":
        case "get_invoice_template_preference":
        case "get_template_design_settings":
        case "check_vendor_invoice_duplicate":
          return null;
        default:
          return null;
      }
    });
  });

  function renderEditor(path: string) {
    const router = createMemoryRouter(routes, { initialEntries: [path] });
    render(
      <AppProviders>
        <RouterProvider router={router} />
      </AppProviders>,
    );
  }

  async function findForm(formId: string): Promise<HTMLFormElement> {
    return waitFor(() => {
      const form = document.getElementById(formId);
      expect(form, `form #${formId} did not render`).not.toBeNull();
      return form as HTMLFormElement;
    });
  }

  it.each(scenarios)(
    "$name: every form control has an accessible name",
    async (scenario) => {
      renderEditor(scenario.path);
      const form = await findForm(scenario.formId);

      // Header fields must be associated with their visible labels.
      for (const labelText of scenario.labelTexts) {
        expect(
          within(form).getByLabelText(labelText),
          `${scenario.name}: expected a control labelled "${labelText}"`,
        ).toBeInTheDocument();
      }

      for (const buttonName of scenario.datePickerButtons ?? []) {
        expect(
          within(form).getByRole("button", { name: buttonName }),
          `${scenario.name}: expected a date picker labelled "${buttonName}"`,
        ).toBeInTheDocument();
      }

      const { total, unnamed } = scanControls(form);
      expect(
        total,
        `${scenario.name}: expected at least ${scenario.minControls} form controls, found ${total}`,
      ).toBeGreaterThanOrEqual(scenario.minControls);
      expect(
        unnamed,
        `${scenario.name}: ${unnamed.length} form control(s) have no accessible name:\n${unnamed.join(
          "\n",
        )}`,
      ).toHaveLength(0);
    },
    20_000,
  );

  it("keeps the primary editor controls in a sensible DOM order", async () => {
    renderEditor("/sales/new");
    const form = await findForm("sales-document-editor");

    const orderedIds = [
      "doc_type",
      "doc_date",
      "due_date",
      "supply_type",
      "party_id",
      "place_of_supply_state_code",
    ];
    const positions = orderedIds.map((id) => {
      const element = form.querySelector(`#${id}`);
      expect(element, `expected control #${id}`).not.toBeNull();
      return Array.from(form.querySelectorAll("*")).indexOf(element!);
    });

    expect(positions, "editor controls are out of DOM order").toEqual(
      [...positions].sort((a, b) => a - b),
    );
  });

  it("exposes custom picker triggers as keyboard-reachable buttons", async () => {
    renderEditor("/sales/new?docType=quotation");
    const form = await findForm("sales-document-editor");

    const itemPicker = within(form).getAllByRole("button", {
      name: /Select item|Item #1/,
    });
    expect(itemPicker.length).toBeGreaterThan(0);
    for (const trigger of itemPicker) {
      expect(trigger.tagName).toBe("BUTTON");
      expect(trigger).toHaveAttribute("type", "button");
    }
  });
});
