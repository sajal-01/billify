// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { createMemoryRouter, RouterProvider } from "react-router";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { useUIStore } from "@/stores/ui-store";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const requestExport = vi.hoisted(() => vi.fn());
vi.mock("@/types/generated/bindings", async (importOriginal) => {
  const bindings =
    await importOriginal<typeof import("@/types/generated/bindings")>();
  return {
    ...bindings,
    commands: { ...bindings.commands, requestGstr1Export: requestExport },
  };
});

const gstin = "27AAPFU0939F1ZV";

const preflight = {
  period: "2026-05",
  blocking_error_count: 1,
  warning_count: 1,
  checks: [
    {
      code: "missing_or_invalid_hsn",
      severity: "error",
      message: "Missing or invalid HSN/SAC on document lines.",
      count: 1,
      documents: [
        {
          document_id: "inv-1",
          doc_type: "sales_invoice",
          doc_number: "INV-0001",
          doc_date: "2026-05-05",
          party_name: "Buyer Corp",
          detail: "HSN/SAC is missing on a line.",
        },
      ],
    },
    {
      code: "cancelled_document",
      severity: "warning",
      message: "Cancelled documents in the period.",
      count: 0,
      documents: [],
    },
  ],
};

const sections = [
  {
    section: "b2b",
    label: "B2B invoices (registered / SEZ)",
    document_count: 1,
    taxable_value: "200.00",
    cgst: "18.00",
    sgst: "18.00",
    igst: "0.00",
    cess: "0.00",
    total: "236.00",
    documents: [
      {
        document_id: "inv-1",
        doc_type: "sales_invoice",
        doc_number: "INV-0001",
        doc_date: "2026-05-05",
        party_name: "Buyer Corp",
        gstin: "27BBPFU0939F1Z0",
        taxable_value: "200.00",
        cgst: "18.00",
        sgst: "18.00",
        igst: "0.00",
        cess: "0.00",
        total: "236.00",
        detail: "",
      },
    ],
  },
  {
    section: "b2cs",
    label: "B2CS invoices (other consumer supplies)",
    document_count: 0,
    taxable_value: "0.00",
    cgst: "0.00",
    sgst: "0.00",
    igst: "0.00",
    cess: "0.00",
    total: "0.00",
    documents: [],
  },
];

const gstr3bTables = {
  period: "2026-05",
  gstin,
  legal_name: "Test Business",
  itc_source: "gstr_2b_b12a",
  direct_json_status: "unverified",
  direct_json_message:
    "Direct portal JSON for GSTR-1 and GSTR-3B is blocked until an official-tool-generated JSON is supplied.",
  notes: ["GSTR-3B values use the labels defined in the official V5.8 worksheet."],
  tables: [
    {
      table: "3.1",
      title: "3.1 Details of Outward Supplies and inward supplies liable to reverse charge",
      columns: ["Total Taxable value", "Integrated Tax", "Central Tax", "State/UT Tax", "Cess"],
      rows: [
        {
          row_key: "3.1.a",
          label:
            "(a) Outward Taxable  supplies  (other than zero rated, nil rated and exempted)",
          values: ["350.00", "0.00", "31.50", "31.50", "0.00"],
        },
      ],
    },
  ],
};

const summary = {
  period: "2026-05",
  gstin,
  buckets: [
    {
      section: "3.1",
      bucket: "(a) Taxable outward",
      taxable_value: "200.00",
      cgst: "18.00",
      sgst: "18.00",
      igst: "0.00",
      cess: "0.00",
      documents: [],
    },
  ],
  books_eligible_itc: "18.00",
  itc_2b_available: "18.00",
  itc_2b_ineligible: "0.00",
  itc_source: "gstr_2b_b12a",
  ims_reject_count: 0,
  ims_pending_count: 0,
  ims_undecided_count: 1,
  differences: [
    {
      line: "Eligible ITC: books versus GSTR-2B (imported)",
      books: "18.00",
      prepared_return: "18.00",
      difference: "0.00",
      note: "ITC from B12a GSTR-2B import. IMS rejected: 0; pending: 0; undecided: 1.",
    },
  ],
};

beforeEach(() => {
  requestExport.mockReset().mockResolvedValue({
    status: "error",
    error: {
      code: "GSTR1_PREFLIGHT_BLOCKED",
      message: "GSTR-1 export is refused while 1 blocking pre-filing error(s) exist.",
    },
  });
  useUIStore.setState({
    activeBusinessId: "biz-test",
    activeFinancialYearId: "fy-test",
    theme: "system",
    language: "en",
    paletteOpen: false,
    sidebarOpen: true,
  });
  vi.mocked(invoke).mockReset().mockImplementation(async (command) => {
    switch (command) {
      case "get_auth_session":
        return { user: { id: "u-1", username: "owner", role: "owner" }, can_signup: false };
      case "get_setup_status":
        return { is_complete: true, business_id: "biz-test", financial_year_id: "fy-test" };
      case "get_business_settings":
        return {
          profile: { id: "biz-test", legal_name: "Test Business", gstin, state_code: "27" },
          active_financial_year: { label: "2026–27" },
          document_series: [],
        };
      case "get_gstr1_preflight":
        return preflight;
      case "get_gstr1_export_status":
        return {
          export_available: false,
          official_format_status: "unverified",
          blocking_error_count: 1,
          message: "GSTR-1 export is blocked: resolve the blocking pre-filing errors first.",
        };
      case "get_gstr1_prepared_sections":
        return sections;
      case "get_gstr3b_summary":
        return summary;
      case "get_gstr3b_tables":
        return gstr3bTables;
      case "export_gstr1_section_csvs":
        return {
          period: "2026-05",
          directory: "C:/exports/gstr1",
          files: [
            {
              section: "b2b,sez,de",
              file_name: "b2b,sez,de.csv",
              path: "C:/exports/gstr1/b2b,sez,de.csv",
              row_count: 1,
            },
          ],
          message: "ok",
        };
      case "export_gstr3b_csv":
        return "C:/exports/gstr3b.csv";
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
  await screen.findByRole("tab", { name: "Trial Balance" });
}

it("shows pre-filing checks, blocked export status, sections and GSTR-3B differences", async () => {
  const user = userEvent.setup();
  await mount();
  await user.click(await screen.findByRole("tab", { name: "GSTR-1 & 3B" }));

  expect(
    await screen.findByText(/blocking error\(s\), 1 warning\(s\)/),
  ).toBeVisible();
  expect(await screen.findByText("missing_or_invalid_hsn")).toBeVisible();
  expect(
    await screen.findByText(/GSTR-1 export is blocked: resolve the blocking pre-filing errors first/),
  ).toBeVisible();

  // Drill-down from a pre-filing check document.
  await user.click(screen.getAllByRole("button", { name: "View documents" })[0]!);
  expect(await screen.findByText(/HSN\/SAC is missing on a line/)).toBeVisible();

  // GSTR-1 section totals and drill-down.
  expect(await screen.findByText("B2B invoices (registered / SEZ)")).toBeVisible();
  expect(await screen.findByText(/Eligible ITC — books ₹18.00, GSTR-2B ₹18.00/)).toBeVisible();
  expect(
    await screen.findByText(/ITC from B12a GSTR-2B import/),
  ).toBeVisible();

  // Requesting the export is refused with a clear message.
  await user.click(screen.getByRole("button", { name: "Try GSTR-1 export" }));
  expect(
    await screen.findByText(/GSTR-1 export is refused while 1 blocking pre-filing error/),
  ).toBeVisible();
  // GSTR-3B V5.8 table labels and printable working report.
  expect(
    await screen.findByText("GSTR-3B working tables (V5.8 labels)"),
  ).toBeVisible();
  expect(
    await screen.findByText(/Outward Taxable\s+supplies\s+\(other than zero rated, nil rated and exempted\)/),
  ).toBeVisible();
  expect(screen.getByRole("button", { name: "Print report" })).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Export GSTR-1 section CSVs" }));
  expect(await screen.findByText(/GSTR-1 section CSVs written to/)).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Export GSTR-3B CSV" }));
  expect(await screen.findByText(/GSTR-3B CSV saved to/)).toBeVisible();

  expect(requestExport).toHaveBeenCalledWith(
    {
      business_id: "biz-test",
      financial_year_id: "fy-test",
      period: expect.stringMatching(/^\d{4}-\d{2}$/),
    },
    "user",
  );
});
