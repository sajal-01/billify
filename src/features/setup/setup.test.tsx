// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor, within } from "@testing-library/react";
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
    einvoice_applicable: false,
    turnover_10cr_or_more: false,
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
    hsn_min_digits: 4,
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
  const signedInSession = {
    user: { id: "user-test", username: "owner" },
    can_signup: false,
  };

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

  it("creates the owner account, completes the 5-step wizard, and opens the dashboard", async () => {
    const user = userEvent.setup();
    let signedUp = false;
    let cancelled = false;
    let setupComplete = false;

    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "get_auth_session") {
        return signedUp ? signedInSession : { user: null, can_signup: true };
      }
      if (command === "auth_prepare_recovery") {
        return {
          id: "kit",
          codes: Array.from(
            { length: 12 },
            (_, i) => `CODE${i.toString(36).toUpperCase()}`,
          ),
        };
      }
      if (command === "auth_save_recovery") {
        if (!cancelled) {
          cancelled = true;
          return null;
        }
        signedUp = true;
        return signedInSession;
      }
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
          platform: "windows",
          architecture: "x86_64",
          sqlite_version: "3.46.0",
          database_size_bytes: "4096",
          app_binary_size_bytes: "1048576",
        };
      }
      return { healthy: true };
    });

    const router = mount("/");
    const signupLink = await screen.findByRole("link", {
      name: "Create new account",
    });
    expect(router.state.location.pathname).toBe("/login");
    expect(invoke).not.toHaveBeenCalledWith(
      "get_setup_status",
      undefined,
      undefined,
    );
    await user.click(signupLink);
    const signInLink = await screen.findByRole("link", { name: "Sign in" });
    expect(signInLink).toHaveAttribute("href", "/login");
    await user.click(signInLink);
    await user.click(
      await screen.findByRole("link", { name: "Create new account" }),
    );
    const confirmPassword = await screen.findByLabelText("Confirm password");
    await user.type(screen.getByLabelText("Username"), "owner");
    await user.type(screen.getByLabelText("Password"), "example-password");
    await user.type(confirmPassword, "example-password");
    await user.click(
      screen.getByRole("button", { name: "Continue to recovery codes" }),
    );
    const download = await screen.findByRole("button", {
      name: "Download recovery codes",
    });
    expect(screen.getAllByRole("listitem")).toHaveLength(12);
    await user.click(download);
    expect(await screen.findByText(/No file was saved/)).toBeVisible();
    expect(signedUp).toBe(false);
    await user.click(download);

    expect(
      await screen.findByRole("heading", { name: "Business setup" }),
    ).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/setup");
    const header = within(screen.getByRole("banner"));
    expect(header.getAllByRole("button")).toHaveLength(3);
    expect(
      header.getByRole("button", { name: /billify connectivity/i }),
    ).toBeInTheDocument();
    expect(
      header.getByRole("button", { name: "Change language" }),
    ).toBeInTheDocument();
    expect(header.getByRole("button", { name: /^Theme:/ })).toBeInTheDocument();
    expect(screen.queryByRole("complementary")).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "New chat" }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("progressbar", { name: "Setup progress" }),
    ).toHaveAttribute("aria-valuenow", "1");
    const phone = screen.getByRole("combobox", { name: "Phone country code" });
    expect(screen.getByText("IN (+91)")).toBeVisible();
    await user.click(phone);
    expect(
      await screen.findByRole("option", { name: "India (+91)" }),
    ).toBeVisible();
    await user.keyboard("{Escape}");
    expect(invoke).toHaveBeenCalledWith(
      "auth_prepare_recovery",
      { input: { username: "owner", password: "example-password" } },
      undefined,
    );

    const phoneNumber = screen.getByRole("textbox", { name: "Phone" });
    await user.type(phoneNumber, "s6d2");
    expect(phoneNumber).toHaveValue("62");
    expect(
      screen.queryByText(/Enter a valid 10-digit phone number/),
    ).not.toBeInTheDocument();
    await user.tab();
    expect(
      await screen.findByText(/Enter a valid 10-digit phone number/),
    ).toBeVisible();
    await user.clear(phoneNumber);
    await user.tab();
    await waitFor(() =>
      expect(
        screen.queryByText(/Enter a valid 10-digit phone number/),
      ).not.toBeInTheDocument(),
    );

    // Step 1 validation error when legal_name is empty
    await user.click(screen.getByRole("button", { name: "Next" }));
    expect(
      await screen.findByText("Legal name is required."),
    ).toBeInTheDocument();

    // Fill Step 1
    await user.type(screen.getByLabelText("Legal name *"), "Tectune Pvt Ltd");
    await user.click(screen.getByRole("button", { name: "Next" }));

    // Step 2: Tax registration
    expect(await screen.findByLabelText("GSTIN *")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Back" }));
    const legalName = screen.getByLabelText("Legal name *");
    expect(legalName).toBeVisible();
    expect(legalName).toHaveValue("Tectune Pvt Ltd");
    await user.keyboard("{Control>}{Enter}{/Control}");
    expect(screen.getByLabelText("GSTIN *")).toBeVisible();
    const statePicker = screen.getByRole("combobox", {
      name: /State \/ Union Territory/,
    });
    expect(statePicker).toHaveTextContent("27 — Maharashtra");
    await user.click(statePicker);
    await user.click(
      await screen.findByRole("option", { name: "29 — Karnataka" }),
    );
    expect(statePicker).toHaveTextContent("29 — Karnataka");
    const gstin = screen.getByLabelText("GSTIN *");
    const pan = screen.getByLabelText("PAN");
    await user.type(gstin, "27aapfu0939f1z");
    expect(pan).toHaveValue("");
    await user.type(gstin, "v");
    expect(pan).toHaveValue("AAPFU0939F");
    await user.clear(gstin);
    expect(pan).toHaveValue("");
    await user.type(gstin, "27AAPFU0939F1ZV");
    expect(pan).toHaveValue("AAPFU0939F");
    await user.tab();
    const mismatch = "GSTIN state code does not match selected state.";
    expect(await screen.findByText(mismatch)).toBeVisible();
    await user.click(statePicker);
    await user.click(
      await screen.findByRole("option", { name: "27 — Maharashtra" }),
    );
    await waitFor(() =>
      expect(screen.queryByText(mismatch)).not.toBeInTheDocument(),
    );
    await user.click(screen.getByRole("button", { name: "Next" }));

    // Step 3: Address & bank
    expect(await screen.findByLabelText("City")).toBeInTheDocument();
    await user.type(screen.getByLabelText("City"), "Pune");
    await user.click(screen.getByRole("button", { name: "Next" }));

    // Step 4: Financial year & numbering
    expect(
      await screen.findByLabelText("Financial year *"),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Next" }));

    // Step 5: Review & Submit
    expect(await screen.findByText("Review details")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Complete setup" }));

    expect(
      await screen.findByRole("heading", { name: "Recent invoices" }),
    ).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/");
    expect(useUIStore.getState().activeBusinessId).toBe("biz-1");
    expect(useUIStore.getState().activeFinancialYearId).toBe("fy-1");
  });

  it("displays server-side AppError.fields and jumps to the errored step", async () => {
    const user = userEvent.setup();

    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "get_auth_session") return signedInSession;
      if (command === "get_setup_status") {
        return {
          is_complete: false,
          business_id: null,
          financial_year_id: null,
        };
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

  it("lets user select and persist the default sales invoice template in Settings", async () => {
    const user = userEvent.setup();
    let currentTemplate = "classic";

    useUIStore.setState({
      activeBusinessId: "biz-1",
      activeFinancialYearId: "fy-1",
      paletteOpen: false,
    });

    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_auth_session") return signedInSession;
      if (command === "get_setup_status") {
        return {
          is_complete: true,
          business_id: "biz-1",
          financial_year_id: "fy-1",
        };
      }
      if (command === "list_states") {
        return [{ code: "27", name: "Maharashtra", is_ut: false }];
      }
      if (command === "get_business_settings") {
        return {
          profile: {
            id: "biz-1",
            legal_name: "Tectune Industries Pvt Ltd",
            trade_name: "Tectune",
            gstin: "27AAPFU0939F1ZV",
            pan: "AAPFU0939F",
            registration_type: "regular",
            address_line1: "Plot 42",
            address_line2: null,
            city: "Pune",
            state_code: "27",
            pincode: "411001",
            phone: null,
            email: null,
            logo_data_url: null,
            bank_name: null,
            bank_account_no: null,
            bank_ifsc: null,
            bank_branch: null,
            bank_upi_id: null,
            invoice_terms: null,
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
      }
      if (command === "get_negative_stock_policy") {
        return { policy: "warn" };
      }
      if (command === "get_invoice_template_preference") {
        return { template_id: currentTemplate };
      }
      if (command === "set_invoice_template_preference") {
        currentTemplate = (args as { templateId: string }).templateId;
        return { template_id: currentTemplate };
      }
      return { healthy: true };
    });

    mount("/settings");
    expect(
      await screen.findByRole("heading", {
        name: "Available Invoice Templates",
      }),
    ).toBeInTheDocument();

    const classicRadio = await screen.findByRole("radio", {
      name: /use classic clean gst/i,
    });
    const modernRadio = screen.getByRole("radio", {
      name: /use modern blue banner/i,
    });
    expect(classicRadio).toBeChecked();

    await user.click(modernRadio);
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "set_invoice_template_preference",
        { templateId: "modern_blue" },
        undefined,
      ),
    );
    expect(
      await screen.findByText(
        /Default sales invoice template set to Modern Blue Banner/i,
      ),
    ).toBeInTheDocument();
    expect(modernRadio).toBeChecked();
    expect(classicRadio).not.toBeChecked();
    expect(screen.getAllByRole("radio", { name: /^use /i })[0]).toBe(
      modernRadio,
    );
  });

  it("persists dynamic accent color via ColorWheelPicker, saved template design settings, and default signature upload/removal", async () => {
    const user = userEvent.setup();
    let currentSignature: string | null = null;
    let currentLogo: string | null = "data:image/png;base64,iVBORw0KGgo=";
    let currentAccent = "#1D4ED8";

    useUIStore.setState({
      activeBusinessId: "biz-1",
      activeFinancialYearId: "fy-1",
      paletteOpen: false,
    });

    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_auth_session") return signedInSession;
      if (command === "get_setup_status") {
        return {
          is_complete: true,
          business_id: "biz-1",
          financial_year_id: "fy-1",
        };
      }
      if (command === "list_states") {
        return [{ code: "27", name: "Maharashtra", is_ut: false }];
      }
      if (command === "get_business_settings") {
        return {
          profile: {
            id: "biz-1",
            legal_name: "Tectune Industries Pvt Ltd",
            trade_name: "Tectune",
            gstin: "27AAPFU0939F1ZV",
            pan: "AAPFU0939F",
            registration_type: "regular",
            address_line1: "Plot 42",
            address_line2: null,
            city: "Pune",
            state_code: "27",
            pincode: "411001",
            phone: null,
            email: null,
            logo_data_url: currentLogo,
            bank_name: null,
            bank_account_no: null,
            bank_ifsc: null,
            bank_branch: null,
            bank_upi_id: null,
            invoice_terms: null,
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
      }
      if (command === "get_negative_stock_policy") {
        return { policy: "warn" };
      }
      if (command === "get_invoice_template_preference") {
        return { template_id: "tax_gst_bill" };
      }
      if (command === "get_template_design_settings") {
        return {
          default_sales_template: "tax_gst_bill",
          accent_color: currentAccent,
          signature_data_url: currentSignature,
          website: null,
          bank_account_holder: null,
          bank_account_type: "Current",
          country_of_supply: "India",
          default_declaration: "Declaration",
          default_cheque_note: "",
          saved_presets_json: "{}",
        };
      }
      if (command === "save_template_design_settings") {
        const inp = (args as { input: Record<string, string | null> }).input;
        currentAccent = inp.accent_color ?? currentAccent;
        return {
          default_sales_template: inp.default_sales_template,
          accent_color: currentAccent,
          signature_data_url: currentSignature,
          website: inp.website,
          bank_account_holder: inp.bank_account_holder,
          bank_account_type: inp.bank_account_type,
          country_of_supply: inp.country_of_supply ?? "India",
          default_declaration: inp.default_declaration ?? "Declaration",
          default_cheque_note: inp.default_cheque_note ?? "",
          saved_presets_json: inp.saved_presets_json ?? "{}",
        };
      }
      if (command === "remove_business_logo") {
        currentLogo = null;
        return null;
      }
      if (command === "upload_business_signature") {
        currentSignature = "data:image/png;base64,SIGDATA==";
        return currentSignature;
      }
      if (command === "remove_business_signature") {
        currentSignature = null;
        return null;
      }
      return { healthy: true };
    });

    mount("/settings");
    expect(
      await screen.findByLabelText(/Invoice accent color wheel/i),
    ).toBeInTheDocument();

    const hexInput = screen.getByLabelText("Hex color");
    await user.clear(hexInput);
    await user.type(hexInput, "#16A34A");

    await user.click(
      screen.getByRole("button", {
        name: "Save template colour & design settings",
      }),
    );

    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "save_template_design_settings",
        expect.objectContaining({
          input: expect.objectContaining({
            accent_color: "#16A34A",
          }),
        }),
        undefined,
      ),
    );

    await user.click(
      screen.getByRole("button", { name: "Remove business logo" }),
    );
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "remove_business_logo",
        undefined,
        undefined,
      ),
    );

    const pngFile = new File(
      [new Uint8Array([0x89, 0x50, 0x4e, 0x47])],
      "sig.png",
      {
        type: "image/png",
      },
    );
    const sigInput = screen.getByLabelText(/Upload signature image/i);
    await user.upload(sigInput, pngFile);
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "upload_business_signature",
        expect.any(Object),
        undefined,
      ),
    );

    const removeSigBtn = await screen.findByRole("button", {
      name: "Remove signature",
    });
    await user.click(removeSigBtn);
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "remove_business_signature",
        undefined,
        undefined,
      ),
    );
  });
});
