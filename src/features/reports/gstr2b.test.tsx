// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { createMemoryRouter, RouterProvider } from "react-router";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { useUIStore } from "@/stores/ui-store";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const gstin = "27AAPFU0939F1ZV";
const sourceKey = "key-1";

const reconciliationRows = [
  {
    bucket: "mismatch",
    supplier_gstin: "27VDPFU0939F1Z5",
    supplier_name: "Synthetic Supplier A",
    invoice_number_2b: "INV/002/26-27",
    invoice_number_books: "INV-2-26-27",
    invoice_number_normalised: "INV22627",
    invoice_date_2b: "2026-05-11",
    invoice_date_books: "2026-05-11",
    received_invoice_id: "ri-1",
    purchase_bill_id: "pb-1",
    purchase_bill_number: "PINV-0001",
    taxable_2b: "300.00",
    taxable_books: "300.00",
    cgst_2b: "27.00",
    cgst_books: "27.00",
    sgst_2b: "28.00",
    sgst_books: "27.00",
    igst_2b: "0.00",
    igst_books: "0.00",
    cess_2b: "0.00",
    cess_books: "0.00",
    total_2b: "355.00",
    total_books: "354.00",
    differences: [
      { field: "sgst", in_2b: "28.00", in_books: "27.00", difference: "1.00" },
    ],
    source_key: sourceKey,
    ims_status: null,
    ims_reason: null,
    minor_difference: false,
    minor_differences: [],
  },
];

const possibleMatch = {
  kind: "gstin_one_char_difference",
  supplier_gstin_2b: "27VDPFU0939F1Z5",
  supplier_gstin_books: "27VDPFU0939F1Z6",
  supplier_name: "Synthetic Supplier A",
  invoice_number_2b: "INV-3",
  invoice_number_books: "INV-3",
  invoice_date_2b: "2026-05-12",
  invoice_date_books: "2026-05-12",
  taxable_2b: "100.00",
  taxable_books: "100.00",
  total_2b: "118.00",
  total_books: "118.00",
  received_invoice_id: "ri-2",
  purchase_bill_id: "pb-2",
  purchase_bill_number: "PINV-0002",
  differences: [
    { field: "supplier_gstin", in_2b: "27VDPFU0939F1Z5", in_books: "27VDPFU0939F1Z6", difference: "1 character differs" },
  ],
  confirmed: false,
  confirmed_at: null,
};

const report = {
  gstin,
  tax_period: "2026-05",
  date_tolerance_days: 0,
  amount_tolerance_paise: 0,
  rows: reconciliationRows,
  possible_matches: [possibleMatch],
  duplicates: [
    {
      source: "portal",
      reason: "same_gstin_and_invoice_number",
      supplier_gstin: "27VDPFU0939F1Z5",
      supplier_name: "Synthetic Supplier A",
      invoice_number: "INV/002/26-27",
      invoice_date: "2026-05-11",
      taxable_value: "300.00",
      total: "355.00",
      received_invoice_ids: ["ri-1", "ri-3"],
      purchase_bill_ids: [],
      count: 2,
    },
  ],
  matched_count: 0,
  mismatch_count: 1,
  only_in_2b_count: 0,
  only_in_books_count: 0,
  minor_difference_count: 0,
  possible_match_count: 1,
  duplicate_count: 1,
};

const itcSummary = {
  gstin,
  tax_period: "2026-05",
  available_2b_itc: "109.00",
  ineligible_2b_itc: "0.00",
  book_eligible_itc: "108.00",
  book_ineligible_itc: "0.00",
  book_blocked_17_5_itc: "0.00",
  buckets: [],
  ims_accept_count: 0,
  ims_reject_count: 0,
  ims_pending_count: 0,
  ims_undecided_count: 1,
  ims_rejected_itc: "0.00",
  ims_pending_itc: "0.00",
  at_risk_itc: "0.00",
};

const followups = [
  {
    supplier_gstin: "27VDPFU0939F1Z5",
    supplier_name: "Synthetic Supplier A",
    phone: "9876543210",
    email: "supplier-a@example.test",
    only_in_2b_count: 0,
    mismatch_count: 1,
    only_in_books_count: 0,
    itc_2b_total: "55.00",
    itc_book_total: "54.00",
    reasons: ["Details differ between GSTR-2B and books"],
  },
];

const previewResult = {
  file_kind: "csv",
  preset: null,
  headers: ["Supplier GSTIN", "Invoice Number", "Invoice Date", "Taxable Value"],
  header_signature: "sig-1",
  mapping: {
    gstin_col: null,
    tax_period_col: null,
    supplier_gstin_col: 0,
    supplier_name_col: null,
    invoice_number_col: 1,
    invoice_date_col: 2,
    document_type_col: null,
    taxable_col: 3,
    cgst_col: null,
    sgst_col: null,
    igst_col: null,
    cess_col: null,
    total_col: null,
    itc_eligible_col: null,
  },
  saved_mappings: [],
  total_rows: 1,
  valid_rows: 1,
  duplicate_rows: 0,
  error_rows: 0,
  rows: [
    {
      row_number: 1,
      supplier_gstin: "27VDPFU0939F1Z5",
      supplier_name: null,
      invoice_number: "INV-1",
      invoice_number_normalised: "INV1",
      invoice_date: "2026-05-10",
      document_type: "invoice",
      taxable_value: "100.00",
      cgst: "0.00",
      sgst: "0.00",
      igst: "0.00",
      cess: "0.00",
      total: "100.00",
      itc_eligible: true,
      valid: true,
      duplicate: false,
      errors: [],
    },
  ],
};

beforeEach(() => {
  useUIStore.setState({
    activeBusinessId: "biz-test",
    activeFinancialYearId: "fy-test",
    theme: "system",
    language: "en",
    paletteOpen: false,
    sidebarOpen: true,
  });
  vi.mocked(invoke).mockReset().mockImplementation(async (command, args) => {
    switch (command) {
      case "get_auth_session":
        return { user: { id: "u-1", username: "owner", role: "owner" }, can_signup: false };
      case "get_setup_status":
        return { is_complete: true, business_id: "biz-test", financial_year_id: "fy-test" };
      case "get_business_settings":
        return {
          profile: {
            id: "biz-test",
            legal_name: "Test Business Limited",
            gstin,
            registration_type: "regular",
            state_code: "27",
          },
          active_financial_year: { label: "2026–27" },
          document_series: [],
        };
      case "get_gstr2b_tolerance_settings":
        return {
          amount_tolerance_paise: 0,
          date_tolerance_days: 0,
          updated_by: "SEED",
          updated_at: "2026-12-17T00:00:00Z",
        };
      case "get_ims_export_status":
        return {
          upload_format_available: true,
          official_format_status: "verified_from_utility_v2_0",
          message:
            "IMS decisions can be exported in the IMS Offline Utility V2.0 upload JSON format (verified from the utility). Official GSTR-2B portal JSON remains unverified.",
        };
      case "get_gstr2b_report":
        return report;
      case "get_gstr2b_reconciliation":
        return reconciliationRows;
      case "confirm_gstr2b_possible_match":
        return { ...report, possible_matches: [{ ...possibleMatch, confirmed: true, confirmed_at: "2026-12-18T00:00:00Z" }] };
      case "export_gstr2b_report":
        return "C:/exports/gstr2b-report.xlsx";
      case "export_purchase_register_template":
        return "C:/exports/purchase-register.xlsx";
      case "export_ims_decisions":
        return "C:/exports/ims-decisions.json";
      case "preview_ims_json_import":
        return {
          gstin,
          tax_period: "2026-05",
          rtin: gstin,
          ignored_sections: ["eco"],
          total_rows: 1,
          duplicate_rows: 0,
          rows: [
            {
              row_number: 1,
              section: "b2b",
              document_type: "invoice",
              supplier_gstin: "27VDPFU0939F1Z5",
              supplier_name: "Synthetic Supplier A",
              invoice_number: "INV-9",
              invoice_number_normalised: "INV9",
              invoice_date: "2026-05-10",
              taxable_value: "100.00",
              cgst: "9.00",
              sgst: "9.00",
              igst: "0.00",
              cess: "0.00",
              total: "118.00",
              action: "accept",
              remarks: null,
              duplicate: false,
            },
          ],
        };
      case "commit_ims_json_import":
        return {
          import_id: "imp-2",
          row_count: 1,
          imported_count: 1,
          duplicate_count: 0,
          updated_count: 0,
        };
      case "get_itc_summary":
        return itcSummary;
      case "list_supplier_followups":
        return followups;
      case "set_ims_decision":
        return {
          id: "ri-1",
          import_id: "imp-1",
          gstin,
          tax_period: (args as { input: { tax_period: string } }).input.tax_period,
          document_type: "invoice",
          supplier_gstin: "27VDPFU0939F1Z5",
          supplier_name: "Synthetic Supplier A",
          invoice_number: "INV/002/26-27",
          invoice_number_normalised: "INV22627",
          invoice_date: "2026-05-11",
          taxable_value: "300.00",
          cgst: "27.00",
          sgst: "28.00",
          igst: "0.00",
          cess: "0.00",
          total: "355.00",
          itc_eligible: true,
          source_key: sourceKey,
          ims_status: "reject",
          ims_reason: "Goods not received",
          ims_decided_at: "2026-12-17T00:00:00Z",
        };
      case "build_supplier_followup_message":
        return {
          message: "Hello Synthetic Supplier A, differences found.",
          whatsapp_url: "https://wa.me/919876543210?text=Hello",
          mailto_url: "mailto:supplier-a@example.test?body=Hello",
        };
      case "open_share_url":
        return null;
      case "preview_received_invoice_import":
        return previewResult;
      case "commit_received_invoice_import":
        return {
          import_id: "imp-1",
          row_count: 1,
          imported_count: 1,
          duplicate_count: 0,
          updated_count: 0,
        };
      case "save_received_invoice_mapping":
        return {
          id: "map-1",
          name: "Mapping",
          header_signature: "sig-1",
          mapping: previewResult.mapping,
        };
      case "get_due_bill_notifications":
        return [];
      default:
        return null;
    }
  });
});

async function mount() {
  const router = createMemoryRouter(routes, { initialEntries: ["/reports"] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  // Wait for the route-level lazy chunk to load.
  await screen.findByRole("tab", { name: "Trial Balance" });
}

it("shows the synthetic-record notice, no-upload-format status and ITC summary", async () => {
  const user = userEvent.setup();
  await mount();
  await user.click(await screen.findByRole("tab", { name: "GSTR-2B & IMS" }));

  expect(
    await screen.findByText(/No official GSTR-2B portal JSON format is verified/),
  ).toBeVisible();
  expect(
    await screen.findByText(/IMS decisions can be exported in the IMS Offline Utility V2.0/),
  ).toBeVisible();
  expect(await screen.findByText("₹109.00")).toBeVisible();
  expect(await screen.findByText("₹108.00")).toBeVisible();
  expect(await screen.findByText(/sgst: 28.00 vs 27.00/)).toBeVisible();
});

it("records an IMS decision with a reason and opens a supplier follow-up share", async () => {
  const user = userEvent.setup();
  await mount();
  await user.click(await screen.findByRole("tab", { name: "GSTR-2B & IMS" }));

  const decisionSelect = await screen.findByLabelText("IMS decision");
  await user.selectOptions(decisionSelect, "reject");
  await user.type(screen.getByLabelText("Reason"), "Goods not received");
  await user.click(screen.getByRole("button", { name: "Save decision" }));

  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith(
      "set_ims_decision",
      {
        input: {
          gstin,
          tax_period: expect.stringMatching(/^\d{4}-\d{2}$/),
          source_key: sourceKey,
          status: "reject",
          reason: "Goods not received",
        },
        caller: "user",
      },
      undefined,
    );
  });
  expect(await screen.findByText("IMS decision saved locally.")).toBeVisible();

  await user.click(screen.getByRole("button", { name: "Share on WhatsApp" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith(
      "build_supplier_followup_message",
      expect.objectContaining({
        input: expect.objectContaining({ supplier_gstin: "27VDPFU0939F1Z5" }),
      }),
      undefined,
    );
    expect(invoke).toHaveBeenCalledWith(
      "open_share_url",
      expect.objectContaining({
        kind: "whatsapp",
        message: "Hello Synthetic Supplier A, differences found.",
      }),
      undefined,
    );
  });
});

it("previews, saves the mapping and commits a received-invoice file", async () => {
  const user = userEvent.setup();
  await mount();
  await user.click(await screen.findByRole("tab", { name: "GSTR-2B & IMS" }));

  const fileInput = await screen.findByLabelText("Received-invoice file");
  const file = new File(
    ["Supplier GSTIN,Invoice Number,Invoice Date,Taxable Value\n27VDPFU0939F1Z5,INV-1,2026-05-10,100.00\n"],
    "synthetic.csv",
    { type: "text/csv" },
  );
  await user.upload(fileInput, file);

  expect(
    await screen.findByText(/1 rows checked: 1 valid, 0 duplicates, 0 with errors/),
  ).toBeVisible();
  const panel = within(screen.getByRole("region", { name: "Import received invoices (CSV/XLSX)" }));

  await user.type(panel.getByLabelText("Mapping name"), "Synthetic mapping");
  await user.click(panel.getByRole("button", { name: "Save mapping" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith(
      "save_received_invoice_mapping",
      expect.objectContaining({
        input: expect.objectContaining({ name: "Synthetic mapping", header_signature: "sig-1" }),
        caller: "user",
      }),
      undefined,
    );
  });

  await user.click(panel.getByRole("button", { name: "Import rows" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith(
      "commit_received_invoice_import",
      expect.objectContaining({
        input: expect.objectContaining({
          gstin,
          file_name: "synthetic.csv",
        }),
        caller: "user",
      }),
      undefined,
    );
  });
  expect(
    await screen.findByText(/Imported 1 new rows, updated 0, skipped 0 duplicates/),
  ).toBeVisible();
});

it("confirms a possible match, shows duplicate watch and exports the three files", async () => {
  const user = userEvent.setup();
  await mount();
  await user.click(await screen.findByRole("tab", { name: "GSTR-2B & IMS" }));

  expect(await screen.findByText(/Same invoice, supplier GSTIN differs by one character/)).toBeVisible();
  expect(await screen.findByText(/Duplicate watch/)).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Confirm match" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith(
      "confirm_gstr2b_possible_match",
      expect.objectContaining({
        input: expect.objectContaining({
          gstin,
          received_invoice_id: "ri-2",
          purchase_bill_id: "pb-2",
          confirmed: true,
        }),
        caller: "user",
      }),
      undefined,
    );
  });

  await user.click(screen.getByRole("button", { name: "Export reconciliation report (XLSX)" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith(
      "export_gstr2b_report",
      expect.objectContaining({ input: expect.objectContaining({ gstin }) }),
      undefined,
    );
  });
  expect(await screen.findByText(/C:\/exports\/gstr2b-report.xlsx/)).toBeVisible();

  await user.click(screen.getByRole("button", { name: "Export Purchase Register v2.4 (XLSX)" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith(
      "export_purchase_register_template",
      expect.objectContaining({
        input: expect.objectContaining({ gstin, financial_year_id: "fy-test" }),
      }),
      undefined,
    );
  });

  await user.click(screen.getByRole("button", { name: "Export IMS decisions (JSON)" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith(
      "export_ims_decisions",
      expect.objectContaining({ input: expect.objectContaining({ gstin }) }),
      undefined,
    );
  });
});

it("previews and imports an IMS utility download JSON", async () => {
  const user = userEvent.setup();
  await mount();
  await user.click(await screen.findByRole("tab", { name: "GSTR-2B & IMS" }));

  const fileInput = await screen.findByLabelText("IMS download JSON file");
  const file = new File(
    [JSON.stringify({ rtin: gstin, imsDetails: { b2b: [] } })],
    "ims-download.json",
    { type: "application/json" },
  );
  await user.upload(fileInput, file);
  expect(
    await screen.findByText(/1 IMS record\(s\) parsed, 0 already present/),
  ).toBeVisible();
  expect(await screen.findByText(/Ignored sections: eco/)).toBeVisible();
  const panel = within(
    screen.getByRole("region", { name: "Import IMS Offline Utility V2.0 download JSON" }),
  );
  await user.click(panel.getByRole("button", { name: "Import rows" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith(
      "commit_ims_json_import",
      expect.objectContaining({
        input: expect.objectContaining({ gstin, file_name: "ims-download.json" }),
        caller: "user",
      }),
      undefined,
    );
  });
});
