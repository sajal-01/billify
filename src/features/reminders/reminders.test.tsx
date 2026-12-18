// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { useUIStore } from "@/stores/ui-store";
import {
  REMINDER_TEMPLATES,
  documentShareMessage,
  fillReminderTemplate,
  reminderTemplateText,
} from "@/features/reminders/reminder-templates";
import { canWhatsApp } from "@/features/sharing/components/ShareDocumentDialog";
import { useNotificationState } from "@/features/notifications/notification-state";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const reminders = [
  {
    invoice_id: "inv-1",
    doc_number: "INV-0001",
    doc_date: "2026-04-10",
    due_date: "2026-05-10",
    effective_due_date: "2026-05-10",
    party_id: "party-1",
    party_name: "Alpha Traders",
    party_phone: "9876543210",
    party_email: "alpha@example.com",
    outstanding_amount: "118.00",
    days_past_due: 10,
    ageing_bucket: "0_30",
    opt_out: false,
    last_reminded_on: null,
  },
  {
    invoice_id: "inv-2",
    doc_number: "INV-0002",
    doc_date: "2026-03-10",
    due_date: "2026-04-05",
    effective_due_date: "2026-04-05",
    party_id: "party-2",
    party_name: "Old Debt Ltd",
    party_phone: null,
    party_email: null,
    outstanding_amount: "500.00",
    days_past_due: 95,
    ageing_bucket: "90_plus",
    opt_out: false,
    last_reminded_on: "2026-05-01",
  },
];

const businessSettings = {
  profile: {
    id: "biz-1",
    legal_name: "Tectune Enterprises",
    trade_name: null,
    gstin: null,
    pan: null,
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
    invoice_terms: null,
    invoice_footer: null,
    einvoice_applicable: false,
    turnover_10cr_or_more: false,
    hsn_min_digits: 4,
  },
  active_financial_year: null,
  document_series: [],
};

function setupMocks(overrides?: (cmd: string) => unknown) {
  vi.mocked(invoke).mockImplementation(async (command) => {
    const custom = overrides?.(command);
    if (custom !== undefined) return custom;
    switch (command) {
      case "get_auth_session":
        return { user: { id: "user-test", username: "owner" }, can_signup: false };
      case "get_setup_status":
        return { is_complete: true, business_id: "biz-1", financial_year_id: "fy-1" };
      case "get_business_settings":
        return businessSettings;
      case "list_payment_reminders":
        return reminders;
      case "get_due_soon_setting":
        return { due_soon_days: 7 };
      case "get_due_bill_notifications":
        return [];
      case "list_states":
        return [];
      case "get_sales_invoice":
        return null;
      default:
        return null;
    }
  });
}

beforeEach(() => {
  useNotificationState.setState({ readIds: [], sentDemos: [], dueNotifications: [] });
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

function mount(path = "/reminders") {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return router;
}

describe("reminder templates", () => {
  it("provides English and Hindi variants and fills placeholders", () => {
    for (const variant of REMINDER_TEMPLATES) {
      expect(variant.en.length).toBeGreaterThan(20);
      expect(variant.hi.length).toBeGreaterThan(20);
    }
    const variant = REMINDER_TEMPLATES[0]!;
    const values = {
      party_name: "Alpha",
      invoice_number: "INV-7",
      amount: "₹118.00",
      due_date: "10 May 2026",
      days_overdue: "10",
      business_name: "Tectune",
    };
    const english = fillReminderTemplate(reminderTemplateText(variant, "en"), values);
    expect(english).toContain("Alpha");
    expect(english).toContain("INV-7");
    expect(english).not.toContain("{{");
    const hindi = fillReminderTemplate(reminderTemplateText(variant, "hi"), values);
    expect(hindi).toContain("Alpha");
    expect(hindi).toContain("INV-7");
    expect(hindi).not.toContain("{{");
  });

  it("builds a document share message in both languages", () => {
    const en = documentShareMessage({
      documentLabel: "Invoice",
      documentNumber: "INV-1",
      partyName: "Alpha",
      amount: "₹118.00",
      businessName: "Tectune",
      language: "en",
    });
    expect(en).toContain("INV-1");
    expect(en).toContain("Invoice");
    const hi = documentShareMessage({
      documentLabel: "Invoice",
      documentNumber: "INV-1",
      partyName: "Alpha",
      amount: "₹118.00",
      businessName: "Tectune",
      language: "hi",
    });
    expect(hi).toContain("INV-1");
  });

  it("normalises phones for the WhatsApp enable check", () => {
    expect(canWhatsApp("9876543210")).toBe(true);
    expect(canWhatsApp("+91 98765 43210")).toBe(true);
    expect(canWhatsApp("919876543210")).toBe(true);
    expect(canWhatsApp("12345")).toBe(false);
    expect(canWhatsApp(null)).toBe(false);
  });
});

describe("RemindersPage", () => {
  it("lists overdue bills by age bucket with phone and last-reminded state", async () => {
    mount();
    expect(
      await screen.findByRole("heading", { name: "Payment reminders" }),
    ).toBeInTheDocument();
    expect(await screen.findByText("Alpha Traders")).toBeInTheDocument();
    expect(screen.getByText("Old Debt Ltd")).toBeInTheDocument();
    expect(screen.getByText("0–30 days (1)")).toBeInTheDocument();
    expect(screen.getByText("90+ days (1)")).toBeInTheDocument();
    expect(screen.getByText("₹118.00")).toBeInTheDocument();
  });

  it("marks a party reminded and opts a party out through explicit commands", async () => {
    const calls: Array<{ cmd: string; args: unknown }> = [];
    setupMocks((cmd) => {
      if (cmd === "mark_party_reminded" || cmd === "set_party_reminder_opt_out") {
        return null;
      }
      return undefined;
    });
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      calls.push({ cmd: command, args });
      if (command === "get_auth_session") {
        return { user: { id: "user-test", username: "owner" }, can_signup: false };
      }
      if (command === "get_setup_status") {
        return { is_complete: true, business_id: "biz-1", financial_year_id: "fy-1" };
      }
      if (command === "get_business_settings") return businessSettings;
      if (command === "list_payment_reminders") return reminders;
      if (command === "get_due_soon_setting") return { due_soon_days: 7 };
      if (command === "get_due_bill_notifications") return [];
      if (command === "list_states") return [];
      if (command === "mark_party_reminded") {
        return { party_id: "party-1", opt_out: false, last_reminded_on: "2026-05-20" };
      }
      if (command === "set_party_reminder_opt_out") {
        return { party_id: "party-1", opt_out: true, last_reminded_on: null };
      }
      return null;
    });
    const user = userEvent.setup();
    mount();
    await screen.findByText("Alpha Traders");
    const markButtons = screen.getAllByRole("button", { name: /Mark reminded/ });
    await user.click(markButtons[0]!);
    await waitFor(() =>
      expect(calls.some((c) => c.cmd === "mark_party_reminded")).toBe(true),
    );
    const optButtons = screen.getAllByRole("button", { name: /Opt out/ });
    await user.click(optButtons[0]!);
    await waitFor(() =>
      expect(
        calls.some((c) => c.cmd === "set_party_reminder_opt_out"),
      ).toBe(true),
    );
  });

  it("opens the share dialog with the editable reminder message", async () => {
    const user = userEvent.setup();
    mount();
    await screen.findByText("Alpha Traders");
    const alphaRow = screen.getByText("Alpha Traders").closest("tr")!;
    const shareButton = within(alphaRow).getByRole("button", {
      name: /Share reminder/,
    });
    await user.click(shareButton);
    expect(await screen.findByRole("dialog", { name: "Share document" })).toBeInTheDocument();
    const message = screen.findByLabelText("Message") as unknown as Promise<HTMLTextAreaElement>;
    const messageEl = await message;
    const messageValue = messageEl.value;
    expect(messageValue).toContain("Alpha Traders");
    expect(messageValue).toContain("INV-0001");
    // The attach-yourself notice is shown plainly.
    expect(
      screen.getByText(/Attach the saved file yourself/),
    ).toBeInTheDocument();
  });

  it("shows due-bill notifications in the notification feed when present", async () => {
    const due = [
      {
        invoice_id: "inv-9",
        doc_number: "INV-0009",
        party_id: "party-9",
        party_name: "Due Soon Co",
        due_date: "2026-05-22",
        days_until_due: 2,
        outstanding_amount: "236.00",
        overdue: false,
      },
    ];
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "get_auth_session") {
        return { user: { id: "user-test", username: "owner" }, can_signup: false };
      }
      if (command === "get_setup_status") {
        return { is_complete: true, business_id: "biz-1", financial_year_id: "fy-1" };
      }
      if (command === "get_business_settings") return businessSettings;
      if (command === "list_payment_reminders") return reminders;
      if (command === "get_due_soon_setting") return { due_soon_days: 7 };
      if (command === "get_due_bill_notifications") return due;
      if (command === "list_states") return [];
      return null;
    });
    mount("/notifications");
    const user = userEvent.setup();
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: /Notifications \(/ }),
      ).toHaveAccessibleName(/Notifications \(([6-9]|\d{2,}) unread\)/),
    );
    const bell = screen.getByRole("button", { name: /Notifications \(/ });
    await user.click(bell);
    const pop = await screen.findByRole("dialog", { name: "Notifications" });
    expect(within(pop).getByText(/Bill due in 2 days/)).toBeInTheDocument();
  });
});
