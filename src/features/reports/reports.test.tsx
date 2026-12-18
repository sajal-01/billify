// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { createAccountSchema } from "@/features/reports/schemas/account-schema";
import { useUIStore } from "@/stores/ui-store";
import type {
  AccountDto,
  AccountLedgerDto,
  AccountingReconciliationDto,
  BalanceSheetDto,
  DayBookDto,
  ProfitAndLossDto,
  TrialBalanceDto,
} from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const operational = vi.hoisted(() => ({ get: vi.fn(), export: vi.fn() }));
vi.mock("@/types/generated/bindings", async (importOriginal) => {
  const bindings =
    await importOriginal<typeof import("@/types/generated/bindings")>();
  return {
    ...bindings,
    commands: {
      ...bindings.commands,
      getOperationalReport: operational.get,
      exportOperationalReport: operational.export,
    },
  };
});

const sampleAccounts: AccountDto[] = [
  {
    id: "acct-1000",
    code: "1000",
    name: "Cash in Hand",
    account_type: "asset",
    parent_id: null,
    is_system: true,
    is_active: true,
    created_at: "2026-04-01T00:00:00Z",
    updated_at: "2026-04-01T00:00:00Z",
  },
  {
    id: "acct-1110",
    code: "1110",
    name: "Accounts Receivable",
    account_type: "asset",
    parent_id: null,
    is_system: true,
    is_active: true,
    created_at: "2026-04-01T00:00:00Z",
    updated_at: "2026-04-01T00:00:00Z",
  },
  {
    id: "acct-custom-1",
    code: "5210",
    name: "Factory Power",
    account_type: "expense",
    parent_id: null,
    is_system: false,
    is_active: true,
    created_at: "2026-04-05T00:00:00Z",
    updated_at: "2026-04-05T00:00:00Z",
  },
];

const sampleTrialBalance: TrialBalanceDto = {
  rows: [
    {
      account_id: "acct-1110",
      code: "1110",
      name: "Accounts Receivable",
      account_type: "asset",
      is_system: true,
      is_active: true,
      total_debit: "1180.00",
      total_credit: "0.00",
      net_debit: "1180.00",
      net_credit: "0.00",
    },
    {
      account_id: "acct-4000",
      code: "4000",
      name: "Sales Revenue",
      account_type: "income",
      is_system: true,
      is_active: true,
      total_debit: "0.00",
      total_credit: "1000.00",
      net_debit: "0.00",
      net_credit: "1000.00",
    },
    {
      account_id: "acct-2210",
      code: "2210",
      name: "Output CGST",
      account_type: "liability",
      is_system: true,
      is_active: true,
      total_debit: "0.00",
      total_credit: "90.00",
      net_debit: "0.00",
      net_credit: "90.00",
    },
    {
      account_id: "acct-2220",
      code: "2220",
      name: "Output SGST / UTGST",
      account_type: "liability",
      is_system: true,
      is_active: true,
      total_debit: "0.00",
      total_credit: "90.00",
      net_debit: "0.00",
      net_credit: "90.00",
    },
  ],
  total_debits: "1180.00",
  total_credits: "1180.00",
  total_net_debits: "1180.00",
  total_net_credits: "1180.00",
  is_balanced: true,
};

const sampleRecon: AccountingReconciliationDto = {
  trial_balance_balanced: true,
  balance_sheet_balanced: true,
  receivables: {
    gl_receivables: "1180.00",
    subledger_receivables: "1180.00",
    customer_opening_balances: "0.00",
    open_invoices_outstanding: "1180.00",
    unallocated_customer_advances: "0.00",
    difference: "0.00",
    matched: true,
  },
  inventory: {
    gl_inventory: "500.00",
    stock_valuation: "500.00",
    production_rounding_remainder: "1.00",
    gl_production_variance: "1.00",
    difference: "0.00",
    matched: true,
  },
  gst: {
    gl_output_cgst: "90.00",
    gl_output_sgst: "90.00",
    gl_output_igst: "0.00",
    gl_output_cess: "0.00",
    summary_output_cgst: "90.00",
    summary_output_sgst: "90.00",
    summary_output_igst: "0.00",
    summary_output_cess: "0.00",
    output_difference: "0.00",
    gl_rcm_payable: "0.00",
    summary_rcm_payable: "0.00",
    rcm_difference: "0.00",
    gl_input_cgst: "0.00",
    gl_input_sgst: "0.00",
    gl_input_igst: "0.00",
    gl_input_cess: "0.00",
    summary_eligible_input_cgst: "0.00",
    summary_eligible_input_sgst: "0.00",
    summary_eligible_input_igst: "0.00",
    summary_eligible_input_cess: "0.00",
    input_difference: "0.00",
    matched: true,
  },
  all_reconciled: true,
};

const samplePnl: ProfitAndLossDto = {
  income_rows: [
    {
      account_id: "acct-4000",
      code: "4000",
      name: "Sales Revenue",
      amount: "1000.00",
    },
  ],
  expense_rows: [
    {
      account_id: "acct-5000",
      code: "5000",
      name: "Cost of Goods Sold",
      amount: "600.00",
    },
  ],
  total_income: "1000.00",
  total_expenses: "600.00",
  net_profit: "400.00",
  is_profit: true,
};

const sampleBs: BalanceSheetDto = {
  as_of_date: null,
  asset_rows: [
    {
      account_id: "acct-1110",
      code: "1110",
      name: "Accounts Receivable",
      amount: "1180.00",
    },
  ],
  liability_rows: [
    {
      account_id: "acct-2210",
      code: "2210",
      name: "Output CGST",
      amount: "180.00",
    },
  ],
  equity_rows: [
    {
      account_id: "acct-3000",
      code: "3000",
      name: "Owner Capital",
      amount: "600.00",
    },
  ],
  current_period_net_profit: "400.00",
  total_assets: "1180.00",
  total_liabilities: "180.00",
  total_equity: "1000.00",
  total_liabilities_and_equity: "1180.00",
  is_balanced: true,
};

const journalLines = [
  { account_code: "4100", account_name: "Inventory", debit: "100.00", credit: "0.00" },
  { account_code: "1510", account_name: "Input tax", debit: "9.00", credit: "0.00" },
  { account_code: "2300", account_name: "Accounts payable", debit: "0.00", credit: "109.00" },
];

const sampleDayBook: DayBookDto = {
  total: 2,
  total_debits: "218.00",
  total_credits: "218.00",
  entries: ["2026-05-03", "2026-04-28"].map((entry_date, index) => ({
    id: `entry-${index}`,
    entry_date,
    source_doc_type: "purchase_bill",
    source_doc_id: `bill-${index}`,
    narration: index === 0 ? "Newer bill" : "Older bill",
    status: "posted",
    total_amount: "109.00",
    created_at: `${entry_date}T00:00:00Z`,
    lines: journalLines.map((line, i) => ({
      ...line,
      line_id: `line-${index}-${i}`,
      line_no: i + 1,
      account_id: `acct-${line.account_code}`,
    })),
  })),
};

const sampleLedger: AccountLedgerDto = {
  account: sampleAccounts[0]!,
  opening_balance: "0.00",
  opening_side: "Dr",
  period_debit: "0.00",
  period_credit: "0.00",
  closing_balance: "0.00",
  closing_side: "Dr",
  total_rows: 0,
  lines: [],
};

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

  let accountsState = [...sampleAccounts];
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
      case "get_trial_balance":
        return sampleTrialBalance;
      case "get_accounting_reconciliation":
        return sampleRecon;
      case "get_profit_and_loss":
        return samplePnl;
      case "get_balance_sheet":
        return sampleBs;
      case "get_day_book":
        return sampleDayBook;
      case "get_account_ledger":
        return sampleLedger;
      case "list_accounts":
        return accountsState;
      case "create_account": {
        const input = (
          args as {
            input: { code: string; name: string; account_type: string };
          }
        ).input;
        const created: AccountDto = {
          id: `acct-${input.code}`,
          code: input.code,
          name: input.name,
          account_type: input.account_type,
          parent_id: null,
          is_system: false,
          is_active: true,
          created_at: "2026-04-06T00:00:00Z",
          updated_at: "2026-04-06T00:00:00Z",
        };
        accountsState = [...accountsState, created];
        return created;
      }
      case "set_account_active": {
        const { id, isActive } = args as { id: string; isActive: boolean };
        accountsState = accountsState.map((a) =>
          a.id === id ? { ...a, is_active: isActive } : a,
        );
        return accountsState.find((a) => a.id === id);
      }
      default:
        return null;
    }
  });
});

describe("Operational reports", () => {
  beforeEach(() => {
    operational.get
      .mockReset()
      .mockImplementation(async (input: { kind: string; page: number }) => ({
        status: "ok",
        data: {
          columns: [
            { label: "Document", money: false },
            { label: "Total", money: true },
          ],
          rows:
            input.kind === "stock"
              ? []
              : [[`DOC-${input.page + 1}`, "9007199254740993.01"]],
          has_more: input.page === 0 && input.kind === "sales",
        },
      }));
    operational.export
      .mockReset()
      .mockResolvedValue({ status: "ok", data: "exports/sales.xlsx" });
  });

  it("sorts dates and exact money within the loaded operational page", async () => {
    const user = userEvent.setup();
    operational.get.mockResolvedValueOnce({
      status: "ok",
      data: {
        columns: [
          { label: "Document", money: false },
          { label: "Date", money: false },
          { label: "Total", money: true },
        ],
        rows: [
          ["Larger", "2026-05-03", "9007199254740993.02"],
          ["Smaller", "2026-04-28", "9007199254740993.01"],
        ],
        has_more: true,
      },
    });
    mountReports();
    await user.click(await screen.findByRole("tab", { name: "Operational reports" }));
    const table = await screen.findByRole("table", { name: "Sales register" });
    const rows = within(table);
    const first = () => rows.getAllByRole("row")[1];
    expect(table).toHaveTextContent("Sorting applies to this page only");

    const date = rows.getByRole("button", { name: "Date" });
    await user.click(date);
    expect(rows.getByRole("columnheader", { name: "Date" })).toHaveAttribute("aria-sort", "ascending");
    expect(first()).toHaveTextContent("Smaller");
    await user.click(date);
    expect(first()).toHaveTextContent("Larger");

    const total = rows.getByRole("button", { name: "Total" });
    await user.click(total);
    expect(rows.getByRole("columnheader", { name: "Date" })).not.toHaveAttribute("aria-sort");
    expect(first()).toHaveTextContent("Smaller");
    await user.click(total);
    expect(first()).toHaveTextContent("Larger");
    expect(operational.get).toHaveBeenCalledTimes(1);
  });

  it("opens one range calendar and closes it with Escape without applying changes", async () => {
    const user = userEvent.setup();
    mountReports();
    const trigger = await screen.findByRole("button", { name: "Date range" });
    await user.click(trigger);
    const dialog = await screen.findByRole("dialog", { name: "Date range" });
    expect(within(dialog).getByRole("grid")).toBeVisible();
    expect(within(dialog).getByRole("button", { name: "Apply" })).toBeDisabled();
    expect(trigger).toHaveAttribute("aria-expanded", "true");

    await user.keyboard("{Escape}");
    expect(dialog).not.toBeInTheDocument();
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(trigger).toHaveTextContent("Date range");
  });

  it("shares period filters, resets pagination, and exports the filtered report", async () => {
    vi.setSystemTime(new Date(2026, 3, 15, 12));
    onTestFinished(() => {
      vi.useRealTimers();
    });
    const user = userEvent.setup();
    mountReports();
    expect(
      await screen.findByRole("tab", { name: "Trial Balance", selected: true }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("tab", { name: "Operational reports" }));
    expect(
      await screen.findByText("₹9,00,71,99,25,47,40,993.01"),
    ).toBeInTheDocument();
    const register = screen.getByRole("table", { name: "Sales register" });
    expect(register).toHaveClass("min-w-max", "whitespace-nowrap");
    expect(register.parentElement).toHaveClass("overflow-x-auto");
    expect(register.parentElement).toHaveAttribute("tabindex", "0");
    expect(operational.get).toHaveBeenLastCalledWith({
      kind: "sales",
      financial_year_id: "fy-1",
      date_from: null,
      date_to: null,
      page: 0,
    });
    await user.click(screen.getByRole("button", { name: "Next" }));
    expect(await screen.findByText("DOC-2")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Next" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Export Excel" }));
    expect(await screen.findByText("exports/sales.xlsx")).toBeInTheDocument();
    expect(operational.export).toHaveBeenLastCalledWith(
      {
        kind: "sales",
        financial_year_id: "fy-1",
        date_from: null,
        date_to: null,
        page: 0,
      },
      true,
    );
    await user.click(screen.getByRole("button", { name: "Date range" }));
    const range = within(await screen.findByRole("dialog", { name: "Date range" }));
    await user.click(range.getByRole("button", { name: /April 10th, 2026/ }));
    await user.click(range.getByRole("button", { name: "Apply" }));
    await waitFor(() =>
      expect(operational.get).toHaveBeenLastCalledWith({
        kind: "sales",
        financial_year_id: "fy-1",
        date_from: "2026-04-10",
        date_to: null,
        page: 0,
      }),
    );
    await user.click(screen.getByRole("checkbox", { name: "Active FY only" }));
    await waitFor(() =>
      expect(operational.get).toHaveBeenLastCalledWith({
        kind: "sales",
        financial_year_id: null,
        date_from: "2026-04-10",
        date_to: null,
        page: 0,
      }),
    );
    expect(await screen.findByText("DOC-1")).toBeInTheDocument();
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Report view" }),
      "gstr3b",
    );
    expect(screen.getByText(/not filed returns/)).toBeInTheDocument();
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Report view" }),
      "profit",
    );
    expect(screen.getByText(/Ledger profit in P&L/)).toBeInTheDocument();
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Report view" }),
      "stock",
    );
    expect(
      await screen.findByText("No rows match the selected filters."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Export CSV" })).toBeDisabled();
  });

  it("shows Hindi report titles and retries an IPC failure", async () => {
    const user = userEvent.setup();
    useUIStore.setState({ language: "hi" });
    operational.get.mockResolvedValueOnce({
      status: "error",
      error: { code: "DB_ERROR", message: "Report unavailable" },
    });
    mountReports();
    await user.click(
      await screen.findByRole("tab", { name: "परिचालन रिपोर्ट" }),
    );
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Report unavailable",
    );
    expect(screen.getAllByRole("option")).toHaveLength(17);
    expect(
      screen.getByRole("option", { name: "GSTR-3B (कार्यपत्रक)" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "फिर कोशिश करें" }));
    expect(await screen.findByText("DOC-1")).toBeInTheDocument();
  });
});

function mountReports() {
  const router = createMemoryRouter(routes, { initialEntries: ["/reports"] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
}

describe("createAccountSchema", () => {
  it("validates custom account code, name, and type", () => {
    expect(
      createAccountSchema.safeParse({
        code: "5250",
        name: "Office Rent",
        account_type: "expense",
      }).success,
    ).toBe(true);
    expect(
      createAccountSchema.safeParse({
        code: "",
        name: "Office Rent",
        account_type: "expense",
      }).success,
    ).toBe(false);
  });
});

describe("ReportsPage Accounting UI", () => {
  it("renders Trial Balance, P&L, Balance Sheet, and Reconciliation tabs", async () => {
    const user = userEvent.setup();
    mountReports();

    expect(await screen.findByText("Balanced (Dr = Cr)")).toBeInTheDocument();
    expect(screen.getAllByText("₹1,180.00").length).toBeGreaterThan(0);

    await user.click(screen.getByRole("tab", { name: /P&L & Balance Sheet/i }));
    expect(await screen.findByText(/Net Profit:/)).toBeInTheDocument();
    expect(screen.getByText("Assets = L + E")).toBeInTheDocument();

    await user.click(screen.getByRole("tab", { name: "Reconciliation" }));
    expect(
      await screen.findByText("All 3 Reconciliations Passed"),
    ).toBeInTheDocument();
  });

  it("sorts journal lines per entry without changing the Day Book totals or dates", async () => {
    const user = userEvent.setup();
    mountReports();
    await user.click(await screen.findByRole("tab", { name: "Day Book" }));

    const newer = within(await screen.findByRole("table", { name: "Journal lines: Newer bill" }));
    const older = within(screen.getByRole("table", { name: "Journal lines: Older bill" }));
    const orderedLines = (table: typeof newer) =>
      table.getAllByRole("row").slice(1).map((row) => within(row).getAllByRole("cell")[1]?.textContent);
    expect(orderedLines(newer)).toEqual(["1", "2", "3"]);

    const rowCheckboxes = (table: typeof newer) =>
      table.getAllByRole("row").slice(1).map((row) => within(row).getByRole("checkbox"));
    const selectAll = within(newer.getAllByRole("row")[0]).getByRole("checkbox");
    await user.click(selectAll);
    rowCheckboxes(newer).forEach((checkbox) => expect(checkbox).toBeChecked());
    rowCheckboxes(older).forEach((checkbox) => expect(checkbox).not.toBeChecked());
    await user.click(selectAll);
    await user.click(rowCheckboxes(newer)[0]);

    const debit = newer.getByRole("button", { name: "Debit" });
    await user.click(debit);
    expect(newer.getByRole("columnheader", { name: "Debit" })).toHaveAttribute("aria-sort", "ascending");
    expect(orderedLines(newer)).toEqual(["3", "2", "1"]);
    expect(rowCheckboxes(newer)[0]).not.toBeChecked();
    expect(rowCheckboxes(newer)[2]).toBeChecked();
    expect(newer.getAllByRole("row")[1]).toHaveTextContent("Cr ₹109.00");
    await user.click(debit);
    expect(orderedLines(newer)).toEqual(["1", "2", "3"]);
    await user.click(newer.getByRole("button", { name: "Credit" }));
    await user.click(newer.getByRole("button", { name: "Credit" }));
    expect(orderedLines(newer)).toEqual(["3", "1", "2"]);
    expect(orderedLines(older)).toEqual(["1", "2", "3"]);

    await user.click(screen.getByRole("button", { name: /Date\s*:\s*newest first/ }));
    expect(screen.getAllByRole("table")[0]).toHaveAccessibleName("Journal lines: Older bill");
    expect(orderedLines(newer)).toEqual(["3", "1", "2"]);
    await user.click(newer.getByRole("button", { name: "Line" }));
    expect(orderedLines(newer)).toEqual(["1", "2", "3"]);
    expect(screen.getByText("₹218.00")).toBeVisible();
    expect(vi.mocked(invoke).mock.calls.filter(([command]) => command === "get_day_book")).toHaveLength(1);
  });

  it("lists Chart of Accounts, adds a custom account, and deactivates custom accounts", async () => {
    const user = userEvent.setup();
    mountReports();

    const coaTab = await screen.findByRole("tab", {
      name: "Chart of Accounts",
    });
    await user.click(coaTab);

    expect(await screen.findByText("Cash in Hand")).toBeInTheDocument();
    expect(screen.getByText("Factory Power")).toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Add custom account" }),
    );
    await user.type(screen.getByLabelText("Code *"), "5250");
    await user.type(screen.getByLabelText("Account Name *"), "Factory Rent");
    await user.click(screen.getByRole("button", { name: "Save account" }));

    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "create_account",
        expect.objectContaining({
          input: expect.objectContaining({
            code: "5250",
            name: "Factory Rent",
            account_type: "expense",
          }),
        }),
        undefined,
      );
    });

    await user.click(screen.getAllByRole("button", { name: "Deactivate" })[0]!);
    await waitFor(() => {
      expect(invoke).toHaveBeenCalledWith(
        "set_account_active",
        { id: "acct-custom-1", isActive: false },
        undefined,
      );
    });
  });
});
