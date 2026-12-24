// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { AppProviders } from "@/app/providers/AppProviders";
import { routes } from "@/app/router/routes";
import { QuickAddPartyDialog } from "@/components";
import { partyFormSchema } from "@/features/parties/schemas/party-schema";
import { useUIStore } from "@/stores/ui-store";
import type { PartyDto } from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const sampleParties: PartyDto[] = [
  {
    id: "party-1",
    name: "Acme Traders",
    party_type: "customer",
    gstin: "27AAPFU0939F1ZV",
    pan: "AAPFU0939F",
    billing_address_line1: "Plot 1",
    billing_address_line2: null,
    billing_city: "Pune",
    billing_state_code: "27",
    billing_pincode: "411001",
    shipping_address_line1: null,
    shipping_address_line2: null,
    shipping_city: null,
    shipping_state_code: null,
    shipping_pincode: null,
    phone: "9876543210",
    email: "acme@example.com",
    credit_days: 30,
    credit_limit: "50000.00",
    opening_balance: "1250.50",
    opening_balance_type: "dr",
    is_active: true,
    deleted_at: null,
    created_at: "2026-12-01T00:00:00Z",
    updated_at: "2026-12-01T00:00:00Z",
    is_prospect: false,
  },
];

describe("partyFormSchema", () => {
  it("validates GSTIN, PAN match, money decimals, and credit days", () => {
    const valid = {
      name: "Acme Traders",
      party_type: "customer" as const,
      gstin: "27AAPFU0939F1ZV",
      pan: "AAPFU0939F",
      billing_address_line1: "",
      billing_address_line2: "",
      billing_city: "",
      billing_state_code: "27",
      billing_pincode: "411001",
      shipping_address_line1: "",
      shipping_address_line2: "",
      shipping_city: "",
      shipping_state_code: "",
      shipping_pincode: "",
      phone: "",
      email: "a@b.com",
      credit_days: 15,
      credit_limit: "10000.00",
      opening_balance: "0.00",
      opening_balance_type: "dr" as const,
    };
    expect(partyFormSchema.safeParse(valid).success).toBe(true);
    expect(
      partyFormSchema.safeParse({ ...valid, gstin: "27AAPFU0939F1Z0" }).success,
    ).toBe(false);
    expect(
      partyFormSchema.safeParse({ ...valid, opening_balance: "1,000.00" })
        .success,
    ).toBe(false);
    expect(
      partyFormSchema.safeParse({ ...valid, billing_state_code: "29" }).success,
    ).toBe(false);
    expect(
      partyFormSchema.safeParse({
        ...valid,
        phone: "+91 8923598626565956",
      }).success,
    ).toBe(false);
    expect(
      partyFormSchema.safeParse({
        ...valid,
        phone: "+44 7700900123",
      }).success,
    ).toBe(true);
    expect(
      partyFormSchema.safeParse({
        ...valid,
        phone: "+65 1234",
      }).success,
    ).toBe(false);
  });
});

describe("PartiesPage, QuickAddPartyDialog, and CSV Import", () => {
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
      if (command === "list_states") {
        return [
          { code: "27", name: "Maharashtra", is_ut: false },
          { code: "29", name: "Karnataka", is_ut: false },
        ];
      }
      if (command === "list_parties") {
        return { items: sampleParties, total: sampleParties.length };
      }
      if (command === "get_party") {
        return sampleParties[0];
      }
      if (command === "list_price_lists") {
        return [];
      }
      if (command === "check_party_duplicates") {
        return { duplicate_gstin: false, duplicate_name: false, warnings: [] };
      }
      return { healthy: true };
    });
  }

  function mount(path = "/parties") {
    const router = createMemoryRouter(routes, { initialEntries: [path] });
    render(
      <AppProviders>
        <RouterProvider router={router} />
      </AppProviders>,
    );
    return router;
  }

  it("renders list, supports search/sort, and navigates to detail on Enter", async () => {
    const user = userEvent.setup();
    mockBaseCommands();
    const router = mount("/parties");

    const rowCell = await screen.findByText("Acme Traders");
    expect(rowCell).toBeInTheDocument();

    expect(screen.getByText("₹1,250.50 DR")).toBeInTheDocument();

    const nameHeading = screen.getByRole("columnheader", { name: "Name" });
    expect(nameHeading).toHaveAttribute("aria-sort", "ascending");
    await user.click(screen.getByRole("button", { name: "Name" }));
    await waitFor(() =>
      expect(nameHeading).toHaveAttribute("aria-sort", "descending"),
    );
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "list_parties",
        expect.objectContaining({
          input: expect.objectContaining({ sort_by: "name", sort_dir: "desc" }),
        }),
        undefined,
      ),
    );

    // Debounced search
    await user.type(screen.getByLabelText("Search parties"), "Acme");
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "list_parties",
        expect.objectContaining({
          input: expect.objectContaining({ search: "Acme" }),
        }),
        undefined,
      ),
    );

    // Keyboard navigation into party detail
    const liveRow = (await screen.findByText("Acme Traders")).closest("tr");
    expect(liveRow).not.toBeNull();
    liveRow?.focus();
    await user.keyboard("{Enter}");
    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/parties/party-1"),
    );
    expect(
      await screen.findByRole("tab", { name: "Ledger" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Back" }));
    await waitFor(() =>
      expect(router.state.location.pathname).toBe("/parties"),
    );
  });

  it("selects only the current page without opening a party", async () => {
    const user = userEvent.setup();
    const nextParty = {
      ...sampleParties[0],
      id: "party-101",
      name: "Next Page Party",
    };
    mockBaseCommands((cmd, args) => {
      if (cmd !== "list_parties") return undefined;
      const offset = (args as { input: { offset: number } }).input.offset;
      return { items: offset ? [nextParty] : sampleParties, total: 101 };
    });
    const router = mount("/parties");

    const table = within(await screen.findByRole("table"));
    const [selectAll, selectParty] = table.getAllByRole("checkbox");
    await user.click(selectParty);
    expect(selectParty).toBeChecked();
    expect(router.state.location.pathname).toBe("/parties");

    selectParty.focus();
    await user.keyboard(" ");
    expect(selectParty).not.toBeChecked();
    expect(router.state.location.pathname).toBe("/parties");

    await user.click(selectAll);
    expect(selectParty).toBeChecked();
    await user.click(screen.getByRole("button", { name: "Next" }));
    expect(await screen.findByText(nextParty.name)).toBeVisible();
    const nextRow = screen.getByRole("row", { name: /Next Page Party/ });
    expect(within(nextRow).getByRole("checkbox")).not.toBeChecked();
    expect(selectAll).not.toBeChecked();
  });

  it("auto-fills state from GSTIN and validates create form", async () => {
    const user = userEvent.setup();
    mockBaseCommands((cmd) => {
      if (cmd === "create_party") {
        return { party: sampleParties[0], warnings: [] };
      }
      return undefined;
    });
    mount("/parties");

    await user.click(await screen.findByRole("button", { name: "Add party" }));
    await user.click(screen.getByRole("button", { name: "Save party" }));
    expect(
      await screen.findByText("Party name is required."),
    ).toBeInTheDocument();

    await user.type(screen.getByLabelText("Party name *"), "New Client");
    await user.type(screen.getByLabelText("GSTIN"), "27AAPFU0939F1ZV");

    await waitFor(() => {
      expect(screen.getByLabelText("Billing state")).toHaveValue("27");
      expect(screen.getByLabelText("PAN")).toHaveValue("AAPFU0939F");
    });

    await user.click(screen.getByRole("button", { name: "Save party" }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "create_party",
        expect.anything(),
        undefined,
      ),
    );
  });

  it("shows CSV dry-run validation report and commits when valid", async () => {
    const user = userEvent.setup();
    let stage: "bad" | "good" = "bad";
    mockBaseCommands((cmd) => {
      if (cmd === "preview_parties_csv_import") {
        return stage === "bad"
          ? {
              total_rows: 2,
              valid_rows: 1,
              error_rows: 1,
              rows: [
                {
                  row_number: 2,
                  name: "Ok Party",
                  party_type: "customer",
                  gstin: null,
                  valid: true,
                  warnings: [],
                  errors: {},
                },
                {
                  row_number: 3,
                  name: "",
                  party_type: "vendor",
                  gstin: "BAD",
                  valid: false,
                  warnings: [],
                  errors: { name: "Party name is required." },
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
                  name: "Ok Party",
                  party_type: "customer",
                  gstin: null,
                  valid: true,
                  warnings: [],
                  errors: {},
                },
              ],
            };
      }
      if (cmd === "commit_parties_csv_import") {
        return { imported_count: 1 };
      }
      return undefined;
    });

    mount("/parties");
    await user.click(await screen.findByRole("button", { name: "Import CSV" }));

    const fileInput = screen.getByLabelText("CSV file");
    const badFile = new File(["name\n"], "bad.csv", { type: "text/csv" });
    await user.upload(fileInput, badFile);

    expect(
      await screen.findByText(/2 rows checked: 1 valid, 1 with errors/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Commit import" }),
    ).toBeDisabled();

    stage = "good";
    const goodFile = new File(["name\nOk Party\n"], "good.csv", {
      type: "text/csv",
    });
    await user.upload(fileInput, goodFile);

    expect(
      await screen.findByText(/1 rows checked: 1 valid, 0 with errors/),
    ).toBeInTheDocument();
    const commitBtn = screen.getByRole("button", { name: "Commit import" });
    expect(commitBtn).toBeEnabled();
    await user.click(commitBtn);

    expect(
      await screen.findByText("Imported 1 parties from CSV."),
    ).toBeInTheDocument();

    const importCalls = vi.mocked(invoke).mock.calls.filter(
      ([command]) =>
        command === "preview_parties_csv_import" ||
        command === "commit_parties_csv_import",
    );
    const badUpload = { contentsBase64: btoa("name\n") };
    const goodUpload = { contentsBase64: btoa("name\nOk Party\n") };
    expect(importCalls).toEqual([
      ["preview_parties_csv_import", badUpload, undefined],
      ["preview_parties_csv_import", goodUpload, undefined],
      ["commit_parties_csv_import", goodUpload, undefined],
    ]);
  });

  it("exports reusable QuickAddPartyDialog from components", async () => {
    const user = userEvent.setup();
    const onCreated = vi.fn();
    mockBaseCommands((cmd) => {
      if (cmd === "create_party") {
        return { party: sampleParties[0], warnings: [] };
      }
      return undefined;
    });

    render(
      <AppProviders>
        <QuickAddPartyDialog
          open={true}
          onOpenChange={() => {}}
          onCreated={onCreated}
        />
      </AppProviders>,
    );

    await user.type(await screen.findByLabelText("Party name *"), "Quick Co");
    await user.click(screen.getByRole("combobox", { name: "Phone country code" }));
    await user.click(await screen.findByRole("option", { name: "United Kingdom (+44)" }));
    await user.type(screen.getByLabelText("Phone"), "7700900123");
    await user.click(screen.getByRole("button", { name: "Save party" }));

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "create_party",
        expect.objectContaining({
          input: expect.objectContaining({
            phone: "+44 7700900123",
          }),
        }),
        undefined,
      ),
    );
    await waitFor(() => expect(onCreated).toHaveBeenCalledWith(sampleParties[0]));
  });
});
