// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { AppProviders } from "@/app/providers/AppProviders";
import { routes } from "@/app/router/routes";
import { useUIStore } from "@/stores/ui-store";
import {
  isValidGstin,
  setupWizardSchema,
  type SetupWizardValues,
} from "@/features/setup/schemas/setup-schema";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

function validInput(): SetupWizardValues {
  return {
    legal_name: "Tectune Industries Pvt Ltd",
    trade_name: "Tectune",
    registration_type: "regular",
    gstin: "27AAPFU0939F1ZV",
    pan: "AAPFU0939F",
    address_line1: "Plot 42, MIDC",
    address_line2: "",
    city: "Pune",
    state_code: "27",
    pincode: "411001",
    phone: "9876543210",
    email: "billing@tectune.in",
    bank_name: "HDFC Bank",
    bank_account_no: "1234567890",
    bank_ifsc: "HDFC0001234",
    bank_branch: "Pune Main",
    bank_upi_id: "tectune@hdfcbank",
    invoice_terms: "Subject to Pune jurisdiction.",
    invoice_footer: "Thank you.",
    fy_label: "2026-27",
    fy_start_date: "2026-04-01",
    fy_end_date: "2027-03-31",
    sales_invoice_prefix: "INV",
    credit_note_prefix: "CN",
    debit_note_prefix: "DN",
    quotation_prefix: "QT",
    purchase_invoice_prefix: "PINV",
    receipt_prefix: "RCPT",
    payment_prefix: "PAY",
  };
}

describe("setupWizardSchema", () => {
  it("accepts valid regular, composition, and unregistered payloads", () => {
    expect(setupWizardSchema.safeParse(validInput()).success).toBe(true);

    const comp = { ...validInput(), registration_type: "composition" as const };
    expect(setupWizardSchema.safeParse(comp).success).toBe(true);

    const unreg = {
      ...validInput(),
      registration_type: "unregistered" as const,
      gstin: "",
      pan: "",
    };
    expect(setupWizardSchema.safeParse(unreg).success).toBe(true);
  });

  it("rejects invalid GSTIN checksum, state mismatch, PAN mismatch, and bad FY dates", () => {
    expect(isValidGstin("27AAPFU0939F1ZV")).toBe(true);
    expect(isValidGstin("27AAPFU0939F1Z0")).toBe(false);

    const badGstin = { ...validInput(), gstin: "27AAPFU0939F1Z0" };
    expect(setupWizardSchema.safeParse(badGstin).success).toBe(false);

    const stateMismatch = { ...validInput(), state_code: "29" };
    expect(setupWizardSchema.safeParse(stateMismatch).success).toBe(false);

    const panMismatch = { ...validInput(), pan: "BBPFU0939F" };
    expect(setupWizardSchema.safeParse(panMismatch).success).toBe(false);

    const unregWithGstin = {
      ...validInput(),
      registration_type: "unregistered" as const,
    };
    expect(setupWizardSchema.safeParse(unregWithGstin).success).toBe(false);

    const badFy = {
      ...validInput(),
      fy_start_date: "2027-04-01",
      fy_end_date: "2026-03-31",
    };
    expect(setupWizardSchema.safeParse(badFy).success).toBe(false);
  });
});

describe("SetupWizardPage and SetupGuard", () => {
  beforeEach(() => {
    useUIStore.setState({
      activeBusinessId: null,
      activeFinancialYearId: null,
      paletteOpen: false,
    });
    vi.mocked(invoke).mockReset();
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

  it("redirects incomplete setup to /setup and completes the 5-step wizard", async () => {
    const user = userEvent.setup();
    let setupComplete = false;

    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "get_setup_status") {
        return setupComplete
          ? {
              is_complete: true,
              business_id: "biz-1",
              financial_year_id: "fy-1",
            }
          : { is_complete: false, business_id: null, financial_year_id: null };
      }
      if (command === "list_states") {
        return [
          { code: "27", name: "Maharashtra", is_ut: false },
          { code: "29", name: "Karnataka", is_ut: false },
        ];
      }
      if (command === "complete_setup") {
        setupComplete = true;
        return {
          is_complete: true,
          business_id: "biz-1",
          financial_year_id: "fy-1",
        };
      }
      if (command === "get_backup_status") {
        return {
          last_backup_at: null,
          warning: true,
          settings: { retention_count: 5, warning_days: 7 },
          native_dialogs: true,
          restore_pending: false,
          restore_failed: false,
        };
      }
      if (command === "get_dashboard") {
        return {
          as_of: "2026-04-01",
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
        };
      }
      if (command === "app_info") {
        return {
          name: "Billify",
          version: "0.1.0",
          schema_version: 3,
          device_id: "dev-1",
        };
      }
      return { healthy: true };
    });

    const router = mount("/");
    expect(
      await screen.findByRole("heading", { name: "Business setup" }),
    ).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/setup");

    // Step 1 validation error when legal_name is empty
    await user.click(screen.getByRole("button", { name: "Next" }));
    expect(await screen.findByText("Legal name is required.")).toBeInTheDocument();

    // Fill Step 1
    await user.type(screen.getByLabelText("Legal name *"), "Tectune Pvt Ltd");
    await user.click(screen.getByRole("button", { name: "Next" }));

    // Step 2: Tax registration
    expect(await screen.findByLabelText("GSTIN *")).toBeInTheDocument();
    await user.type(screen.getByLabelText("GSTIN *"), "27AAPFU0939F1ZV");
    await user.click(screen.getByRole("button", { name: "Next" }));

    // Step 3: Address & bank
    expect(await screen.findByLabelText("City")).toBeInTheDocument();
    await user.type(screen.getByLabelText("City"), "Pune");
    await user.click(screen.getByRole("button", { name: "Next" }));

    // Step 4: Financial year & numbering
    expect(await screen.findByLabelText("Financial year *")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Next" }));

    // Step 5: Review & Submit
    expect(await screen.findByText("Review details")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Complete setup" }));

    await waitFor(() => expect(router.state.location.pathname).toBe("/"));
    expect(useUIStore.getState().activeBusinessId).toBe("biz-1");
    expect(useUIStore.getState().activeFinancialYearId).toBe("fy-1");
  });

  it("displays server-side AppError.fields and jumps to the errored step", async () => {
    const user = userEvent.setup();

    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "get_setup_status") {
        return { is_complete: false, business_id: null, financial_year_id: null };
      }
      if (command === "list_states") {
        return [{ code: "27", name: "Maharashtra", is_ut: false }];
      }
      if (command === "complete_setup") {
        throw {
          code: "VALIDATION_ERROR",
          message: "Please fix the highlighted fields.",
          fields: { gstin: "Server rejected GSTIN." },
        };
      }
      return { healthy: true };
    });

    mount("/setup");
    await user.type(
      await screen.findByLabelText("Legal name *"),
      "Tectune Pvt Ltd",
    );
    await user.click(screen.getByRole("button", { name: "Next" }));
    await user.type(await screen.findByLabelText("GSTIN *"), "27AAPFU0939F1ZV");
    await user.click(screen.getByRole("button", { name: "Next" }));
    await user.click(screen.getByRole("button", { name: "Next" }));
    await user.click(screen.getByRole("button", { name: "Next" }));
    await user.click(screen.getByRole("button", { name: "Complete setup" }));

    expect(
      await screen.findByText("Server rejected GSTIN."),
    ).toBeInTheDocument();
    expect(screen.getByText(/Step 2 of 5/)).toBeInTheDocument();
  });
});
