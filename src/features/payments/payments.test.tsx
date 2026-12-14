// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { createMemoryRouter, RouterProvider } from "react-router";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { AppProviders } from "@/app/providers/AppProviders";
import { routes } from "@/app/router/routes";
import { useUIStore } from "@/stores/ui-store";
import {
  decimalRupeesToPaise,
  recordPaymentFormSchema,
} from "@/features/payments/schemas/payment-schema";
import { buildLedgerPdfDefinition } from "@/features/sales/pdf/ledger-doc-def";
import type {
  AgeingReportDto,
  BusinessProfileDto,
  OpenInvoiceDto,
  PartyDto,
  PartyLedgerDto,
  PaymentSummaryDto,
} from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const sampleBusiness: BusinessProfileDto = {
  id: "biz-1",
  legal_name: "Tectune Enterprises Pvt Ltd",
  trade_name: "Tectune Enterprises",
  gstin: "27AAPFU0939F1ZV",
  pan: "AAPFU0939F",
  registration_type: "regular",
  einvoice_applicable: false,
  turnover_10cr_or_more: false,
  address_line1: "MIDC Bhosari",
  address_line2: null,
  city: "Pune",
  state_code: "27",
  pincode: "411026",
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

  hsn_min_digits: 4,
  };

const sampleParty: PartyDto = {
  id: "party-1",
  name: "Acme Traders",
  party_type: "customer",
  gstin: "29AAPFU0939F1Z0",
  pan: "AAPFU0939F",
  billing_address_line1: "MG Road",
  billing_address_line2: null,
  billing_city: "Bengaluru",
  billing_state_code: "29",
  billing_pincode: "560001",
  shipping_address_line1: null,
  shipping_address_line2: null,
  shipping_city: null,
  shipping_state_code: null,
  shipping_pincode: null,
  phone: "9999988888",
  email: "ap@acme.in",
  credit_days: 30,
  credit_limit: "50000.00",
  opening_balance: "100.00",
  opening_balance_type: "dr",
  is_active: true,
  deleted_at: null,
  created_at: "2026-04-01T00:00:00Z",
  updated_at: "2026-04-01T00:00:00Z",
  is_prospect: false,
};

const sampleOpenInvoice: OpenInvoiceDto = {
  id: "inv-1",
  doc_number: "INV-0001",
  doc_date: "2026-06-15",
  due_date: "2026-06-25",
  effective_due_date: "2026-06-25",
  party_id: "party-1",
  party_name: "Acme Traders",
  grand_total: "236.00",
  note_adjustment: "0.00",
  net_collectible: "236.00",
  settled_amount: "0.00",
  outstanding_amount: "236.00",
  days_past_due: 5,
  ageing_bucket: "0_30",
};

const samplePaymentSummary: PaymentSummaryDto = {
  id: "pay-1",
  doc_number: "RCPT-0001",
  payment_type: "receipt",
  payment_date: "2026-06-20",
  party_id: "party-1",
  party_name: "Acme Traders",
  mode: "cheque",
  reference: "CHQ-1101",
  cheque_status: "pending",
  amount: "200.00",
  allocated_amount: "150.00",
  unallocated_amount: "50.00",
  tds_amount: "0.00",
  discount_allowed: "0.00",
  status: "posted",
  is_reversal: false,
};

const sampleAgeing: AgeingReportDto = {
  as_of_date: "2026-07-01",
  not_due: "0.00",
  days_0_30: "236.00",
  days_31_60: "0.00",
  days_61_90: "0.00",
  days_90_plus: "0.00",
  total_invoiced_outstanding: "236.00",
  total_unallocated_advance: "50.00",
  total_net_outstanding: "186.00",
  parties: [
    {
      party_id: "party-1",
      party_name: "Acme Traders",
      party_type: "customer",
      not_due: "0.00",
      days_0_30: "236.00",
      days_31_60: "0.00",
      days_61_90: "0.00",
      days_90_plus: "0.00",
      total_invoiced_outstanding: "236.00",
      unallocated_advance: "50.00",
      net_outstanding: "186.00",
    },
  ],
  open_invoices: [sampleOpenInvoice],
};

const sampleLedger: PartyLedgerDto = {
  party_id: "party-1",
  party_name: "Acme Traders",
  party_gstin: "29AAPFU0939F1Z0",
  from_date: null,
  to_date: null,
  period_opening_balance: "100.00",
  period_opening_balance_type: "dr",
  total_debits: "236.00",
  total_credits: "200.00",
  closing_balance: "136.00",
  closing_balance_type: "dr",
  open_invoices_due: "86.00",
  open_bills_due: "0.00",
  unallocated_advance: "50.00",
  lines: [
    {
      id: "inv-1",
      date: "2026-06-15",
      entry_kind: "sales_invoice",
      doc_number: "INV-0001",
      description: "Sales Invoice",
      reference_id: "inv-1",
      debit: "236.00",
      credit: "0.00",
      running_balance: "336.00",
      running_balance_type: "dr",
    },
    {
      id: "pay-1",
      date: "2026-06-20",
      entry_kind: "receipt",
      doc_number: "RCPT-0001",
      description: "Receipt [CHEQUE] (CHQ-1101)",
      reference_id: "pay-1",
      debit: "0.00",
      credit: "200.00",
      running_balance: "136.00",
      running_balance_type: "dr",
    },
  ],
};

describe("payment schema and ledger PDF safety", () => {
  it("parses paise without floats and blocks over-allocation or over-settlement", () => {
    expect(decimalRupeesToPaise("123.45")).toBe(12345);
    expect(decimalRupeesToPaise("12.5")).toBe(1250);
    expect(decimalRupeesToPaise("12.345")).toBeNull();

    const overCash = recordPaymentFormSchema.safeParse({
      payment_type: "receipt",
      party_id: "party-1",
      payment_date: "2026-06-20",
      mode: "upi",
      amount: "100.00",
      reference: "",
      bank_account: "",
      cheque_number: "",
      cheque_date: "",
      notes: "",
      allocations: [
        {
          invoice_id: "inv-1",
          doc_number: "INV-0001",
          doc_date: "2026-06-15",
          outstanding_amount: "236.00",
          selected: true,
          cash_amount: "150.00",
          tds_amount: "0.00",
          discount_allowed: "0.00",
        },
      ],
    });
    expect(overCash.success).toBe(false);
  });

  it("never uses Number() or parseFloat() in features/payments/", () => {
    const rawModules = import.meta.glob<string>(
      "/src/features/payments/**/*.{ts,tsx}",
      { query: "?raw", import: "default", eager: true },
    );
    const nonTest = Object.entries(rawModules).filter(
      ([p]) => !p.includes(".test."),
    );
    expect(nonTest.length).toBeGreaterThan(4);
    for (const [p, content] of nonTest) {
      expect(content, `parseFloat found in ${p}`).not.toMatch(/\bparseFloat\s*\(/);
      expect(content, `Number() found in ${p}`).not.toMatch(/\bNumber\s*\(/);
    }
  });

  it("builds printable A4 ledger PDF definition reusing pdfmake helpers", () => {
    const def = buildLedgerPdfDefinition({
      ledger: sampleLedger,
      business: sampleBusiness,
      stateNames: { "27": "Maharashtra", "29": "Karnataka" },
    });
    const text = JSON.stringify(def);
    expect(text).toContain("PARTY LEDGER STATEMENT");
    expect(text).toContain("Acme Traders");
    expect(text).toContain("₹136.00 DR");
  });
});

describe("PaymentsPage, RecordReceiptDialog, and PartyLedgerPanel", () => {
  beforeEach(() => {
    useUIStore.setState({
      activeBusinessId: "biz-1",
      activeFinancialYearId: "fy-1",
      paletteOpen: false,
    });
    vi.mocked(invoke).mockReset();
  });

  function mockCommands(
    custom?: (cmd: string, args: unknown) => unknown,
  ) {
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (custom) {
        const res = custom(command, args);
        if (res !== undefined) return res;
      }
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
            profile: sampleBusiness,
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
          return { items: [sampleParty], total: 1 };
        case "get_party":
          return sampleParty;
        case "list_payments":
          return { items: [samplePaymentSummary], total: 1 };
        case "list_party_open_invoices":
          return [sampleOpenInvoice];
        case "list_party_open_purchase_bills":
          return [];
        case "get_outstanding_ageing":
          return sampleAgeing;
        case "get_party_ledger":
          return sampleLedger;
        default:
          throw new Error(`Unexpected invoke: ${command}`);
      }
    });
  }

  function mount(path: string) {
    const router = createMemoryRouter(routes, { initialEntries: [path] });
    render(
      <AppProviders>
        <RouterProvider router={router} />
      </AppProviders>,
    );
    return router;
  }

  it("sends payment header sorts to the backend and renders the returned order", async () => {
    const user = userEvent.setup();
    const older = { ...samplePaymentSummary, id: "pay-older", doc_number: "RCPT-OLDER", payment_date: "2026-04-01" };
    mockCommands((command, args) => {
      if (command !== "list_payments") return undefined;
      const { input } = args as { input: { sort_by: string; sort_dir: string } };
      expect(input.sort_by).toBe("payment_date");
      return {
        items: input.sort_dir === "asc" ? [older, samplePaymentSummary] : [samplePaymentSummary, older],
        total: 2,
      };
    });
    mount("/payments");

    const date = await screen.findByRole("button", { name: "Date" });
    const firstPayment = () => screen.getAllByRole("row")[1];
    expect(firstPayment()).toHaveTextContent("RCPT-0001");
    await user.click(date);
    await waitFor(() =>
      expect(
        screen.getByRole("columnheader", { name: "Date" }),
      ).toHaveAttribute("aria-sort", "ascending"),
    );
    await waitFor(() => expect(firstPayment()).toHaveTextContent("RCPT-OLDER"));
    await user.click(screen.getByRole("button", { name: "Date" }));
    await waitFor(() =>
      expect(
        screen.getByRole("columnheader", { name: "Date" }),
      ).toHaveAttribute("aria-sort", "descending"),
    );
    await waitFor(() => expect(firstPayment()).toHaveTextContent("RCPT-0001"));
  });

  it("returns to the last available payment page when the requested page no longer exists", async () => {
    const user = userEvent.setup();
    const offsets: number[] = [];
    let total = 101;
    mockCommands((command, args) => {
      if (command !== "list_payments") return undefined;
      const { input } = args as { input: { offset: number } };
      offsets.push(input.offset);
      if (input.offset === 100) total = 99;
      return { items: input.offset < total ? [samplePaymentSummary] : [], total };
    });
    mount("/payments");

    await user.click(await screen.findByRole("button", { name: "Next" }));

    expect(await screen.findByText("Showing 1–99 of 99")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Previous" })).toBeDisabled();
    expect(offsets).toEqual([0, 100, 0]);
  });

  it("renders PaymentsPage list & ageing tab, records receipt with invoice allocation, and reverses payment", async () => {
    const user = userEvent.setup();
    const recorded: unknown[] = [];
    const reversed: unknown[] = [];

    mockCommands((cmd, args) => {
      if (cmd === "list_party_open_invoices") {
        return [sampleOpenInvoice, {
          ...sampleOpenInvoice,
          id: "inv-earlier",
          doc_number: "INV-EARLIER",
          doc_date: "2026-06-10",
        }];
      }
      if (cmd === "record_payment") {
        recorded.push(args);
        return {
          ...samplePaymentSummary,
          id: "pay-2",
          doc_number: "RCPT-0002",
          allocations: [],
        };
      }
      if (cmd === "reverse_payment") {
        reversed.push(args);
        return {
          ...samplePaymentSummary,
          status: "reversed",
          cheque_status: "bounced",
          allocations: [],
        };
      }
      return undefined;
    });

    mount("/payments");
    expect(await screen.findByText("RCPT-0001")).toBeInTheDocument();

    // Switch to Ageing tab
    await user.click(screen.getByRole("tab", { name: "Outstanding & Ageing" }));
    expect(await screen.findByText("Net outstanding")).toBeInTheDocument();
    expect(screen.getAllByText("₹186.00").length).toBeGreaterThan(0);

    // Record a new receipt
    await user.click(
      screen.getByRole("button", { name: "Record receipt / payment" }),
    );
    expect(
      await screen.findByRole("heading", { name: "Record Receipt / Payment" }),
    ).toBeInTheDocument();

    await user.selectOptions(screen.getByLabelText("Party *"), "party-1");
    const amount = screen.getByLabelText("Amount received / paid (₹) *");
    await user.type(amount, "300.00");
    const apply = await screen.findByLabelText("Apply INV-0001");
    const table = within(within(screen.getByRole("dialog")).getByRole("table"));
    const selectAll = within(table.getAllByRole("row")[0]).getByRole("checkbox");
    const cash = table.getByLabelText("Cash for INV-0001");
    const cashBeforeSelection = (cash as HTMLInputElement).value;
    await user.click(selectAll);
    expect(apply).not.toBeChecked();
    expect(cash).toHaveValue(cashBeforeSelection);
    expect(amount).toHaveValue("300.00");
    await user.click(apply);
    await user.click(screen.getByLabelText("Apply INV-EARLIER"));
    const date = table.getByRole("button", { name: "Date" });
    const first = () => table.getAllByRole("row")[1];
    await user.click(date);
    expect(first()).toHaveTextContent("INV-EARLIER");
    await user.click(date);
    expect(first()).toHaveTextContent("INV-0001");
    await user.click(date);
    expect(table.getByLabelText("Cash for INV-0001")).toHaveValue("236.00");
    expect(table.getByLabelText("Cash for INV-EARLIER")).toHaveValue("64.00");

    // Changing the amount still allocates in form order, not displayed date order.
    await user.clear(amount);
    await user.type(amount, "250.00");
    expect(first()).toHaveTextContent("INV-EARLIER");
    expect(table.getByLabelText("Cash for INV-0001")).toHaveValue("236.00");
    expect(table.getByLabelText("Cash for INV-EARLIER")).toHaveValue("14.00");
    await user.click(screen.getByRole("button", { name: "Save payment" }));

    await waitFor(() => expect(recorded).toHaveLength(1));
    expect(recorded[0]).toMatchObject({
      input: { allocations: [
        { invoice_id: "inv-1", cash_amount: "236.00" },
        { invoice_id: "inv-earlier", cash_amount: "14.00" },
      ] },
    });

    // Switch back to list tab & trigger Reverse dialog
    await user.click(screen.getByRole("tab", { name: "Payments & Receipts" }));
    await user.click(await screen.findByRole("button", { name: "Reverse" }));
    await user.type(
      await screen.findByLabelText("Reversal reason *"),
      "Cheque bounced",
    );
    await user.click(screen.getByRole("button", { name: "Confirm reverse" }));
    await waitFor(() => expect(reversed).toHaveLength(1));
  });

  it("renders PartyDetailPage Ledger tab and exports printable ledger PDF", async () => {
    const user = userEvent.setup();
    const exported: unknown[] = [];
    mockCommands((cmd, args) => {
      if (cmd === "export_party_ledger_pdf") {
        exported.push(args);
        return {
          file_name: "LEDGER-Acme-Traders.pdf",
          relative_path: "exports/LEDGER-Acme-Traders.pdf",
          export_path:
            "C:/Users/demo/AppData/Roaming/Billify/exports/LEDGER-Acme-Traders.pdf",
          size_bytes: 12000,
        };
      }
      return undefined;
    });

    mount("/parties/party-1");
    await screen.findByRole("heading", { name: "Acme Traders" });
    await user.click(screen.getByRole("tab", { name: "Ledger" }));

    expect(await screen.findAllByText("₹136.00 DR")).not.toHaveLength(0);
    expect(screen.getByText("Opening Balance")).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Print / PDF statement" }),
    );
    expect(
      await screen.findByRole("heading", {
        name: "Printable Party Ledger Statement",
      }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Save Ledger PDF" }));
    await waitFor(() => expect(exported).toHaveLength(1));
    expect(
      await screen.findByText(/Saved LEDGER-Acme-Traders\.pdf/),
    ).toBeInTheDocument();
  });

  it("supports partial installment payments lower than invoice due without over-allocation error", async () => {
    const user = userEvent.setup();
    const recorded: unknown[] = [];
    mockCommands((cmd, args) => {
      if (cmd === "record_payment") {
        recorded.push(args);
        return {
          ...samplePaymentSummary,
          id: "pay-partial",
          doc_number: "RCPT-0002",
          amount: "100.00",
          unallocated_amount: "0.00",
          allocations: [],
        };
      }
      return undefined;
    });

    const { RecordReceiptDialog } = await import(
      "@/features/payments/components/RecordReceiptDialog"
    );
    const { QueryClient, QueryClientProvider } = await import(
      "@tanstack/react-query"
    );
    const qc = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });

    render(
      <QueryClientProvider client={qc}>
        <RecordReceiptDialog
          open={true}
          onOpenChange={() => {}}
          scope={{ businessId: "biz-1", financialYearId: "fy-1" }}
          defaultPartyId="party-1"
          defaultInvoiceId="inv-1"
          defaultAmount="236.00"
        />
      </QueryClientProvider>,
    );

    const cashInput = (await screen.findByLabelText(
      "Cash for INV-0001",
    )) as HTMLInputElement;
    expect(cashInput.value).toBe("236.00");

    const amountInput = screen.getByLabelText(
      "Amount received / paid (₹) *",
    ) as HTMLInputElement;
    await user.clear(amountInput);
    await user.type(amountInput, "100.00");

    expect(cashInput.value).toBe("100.00");
    await user.click(screen.getByRole("button", { name: "Save payment" }));

    await waitFor(() => expect(recorded).toHaveLength(1));
    expect(recorded[0]).toEqual({
      input: expect.objectContaining({
        amount: "100.00",
        allocations: [
          {
            invoice_id: "inv-1",
            cash_amount: "100.00",
            tds_amount: "0.00",
            discount_allowed: "0.00",
          },
        ],
      }),
    });
  });
});
