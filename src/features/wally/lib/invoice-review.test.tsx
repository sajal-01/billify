// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { invoke } from "@tauri-apps/api/core";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { I18nextProvider } from "react-i18next";
import { MemoryRouter, Route, Routes, useLocation } from "react-router";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { PurchaseBillEditorPage } from "@/features/purchases/pages/PurchaseBillEditorPage";
import { i18n } from "@/lib/i18n";
import { useUIStore } from "@/stores/ui-store";
import type { InvoiceReview } from "../api/wally-api";
import { WallyPanel } from "../components/WallyPanel";
import { WallySessionProvider } from "../components/WallySessionProvider";
import {
  validateWallyInvoice,
  WALLY_INVOICE_MAX_BYTES,
  WALLY_INVOICE_REVIEW_PARAM,
} from "./invoice-review";

const ipc = vi.hoisted(() => ({
  wallyInvoiceExtract: vi.fn(),
  wallyInvoiceReview: vi.fn(),
  wallyInvoiceDiscard: vi.fn(),
  wallyPreferencesGet: vi.fn(),
  wallyPreferencesSet: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));
vi.mock(import("@/types/generated/bindings"), async (importOriginal) => {
  const actual = await importOriginal();
  return { ...actual, commands: { ...actual.commands, ...ipc } };
});

const reviewPath = `/purchases/new?${WALLY_INVOICE_REVIEW_PARAM}=review-1`;
const ok = <T,>(data: T) => ({ status: "ok", data });
const review = (): InvoiceReview => ({
  id: "review-1",
  conversation_id: "chat-1",
  file_name: "supplier.csv",
  expires_at: Math.floor(Date.now() / 1000) + 60,
  supplier_name: "Acme Supplier",
  supplier_gstin: null,
  invoice_number: "INV-988",
  invoice_date: "2026-07-15",
  vendor_id: "vendor-1",
  warnings: ["Check extracted prices."],
  lines: [
    {
      item_id: "item-1",
      item_name: "Invoice bolts",
      quantity: "2",
      unit_price: "37.50",
    },
    {
      item_id: null,
      item_name: "Unmatched washers",
      quantity: "3",
      unit_price: null,
    },
  ],
});

function LocationText() {
  const { pathname, search } = useLocation();
  return (
    <output data-testid="location">
      {pathname}
      {search}
    </output>
  );
}

function renderFlow(url: string) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const user = userEvent.setup();
  render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={client}>
        <MemoryRouter initialEntries={[url]}>
          <LocationText />
          <Routes>
            <Route
              path="/wally"
              element={
                <WallySessionProvider>
                  <WallyPanel initialConversationId="chat-1" enablePreviewPanel />
                </WallySessionProvider>
              }
            />
            <Route path="/purchases/new" element={<PurchaseBillEditorPage />} />
          </Routes>
        </MemoryRouter>
      </QueryClientProvider>
    </I18nextProvider>,
  );
  return { user, client };
}

function csvFile() {
  const file = new File(["abc"], "supplier.csv", { type: "text/csv" });
  // jsdom's File does not implement Blob.arrayBuffer.
  Object.defineProperty(file, "arrayBuffer", {
    value: async () => new Uint8Array([97, 98, 99]).buffer,
  });
  return file;
}

beforeEach(() => {
  vi.resetAllMocks();
  useUIStore.setState({
    activeBusinessId: "biz-1",
    activeFinancialYearId: "fy-1",
  });
  ipc.wallyInvoiceExtract.mockImplementation(async () => ok(review()));
  ipc.wallyInvoiceReview.mockImplementation(async () => ok(review()));
  ipc.wallyInvoiceDiscard.mockResolvedValue(ok(null));
  ipc.wallyPreferencesGet.mockResolvedValue(
    ok({ reply_style: null, reuse_chat_context: null }),
  );
  ipc.wallyPreferencesSet.mockImplementation(async (input) => ok(input));
  vi.mocked(invoke).mockImplementation(async (command) => {
    switch (command) {
      case "wally_status":
        return {
          settings: { model_tier: "e2b", engine: "stub", enabled: true },
          models: [],
          capability: {},
          probe: { status: "ready" },
        };
      case "wally_conversation_get":
        return { id: "chat-1", title: "Test chat", messages: [] };
      case "get_party":
        return {
          id: "vendor-1",
          name: "Acme Vendor",
          party_type: "vendor",
          is_active: true,
          gstin: null,
        };
      case "get_item":
        return {
          id: "item-1",
          name: "Catalog bolts",
          is_active: true,
          unit_code: "KGS",
          alternate_units: [],
          purchase_price: "10.00",
          hsn_sac_code: "7318",
          tax_rate_bps: 1800,
        };
      case "list_parties":
      case "list_items":
      case "list_purchase_bills":
        return { items: [], total: 0 };
      case "wally_conversation_list":
      case "agent_approval_list":
      case "list_states":
      case "list_warehouses":
        return [];
      default:
        return null;
    }
  });
});

describe("local supplier invoice review", () => {
  it("accepts exactly the supported file extensions and up to 5 MiB", () => {
    for (const ext of ["CSV", "xlsx", "docx", "pdf", "png", "jpg", "jpeg"]) {
      expect(
        validateWallyInvoice({
          name: `invoice.${ext}`,
          size: WALLY_INVOICE_MAX_BYTES,
        }),
      ).toBeNull();
    }
    expect(
      validateWallyInvoice({
        name: "invoice.csv",
        size: WALLY_INVOICE_MAX_BYTES + 1,
      }),
    ).toMatch(/5 MiB/);
    expect(validateWallyInvoice({ name: "invoice.csv", size: 0 })).toMatch(
      /empty/,
    );
    expect(validateWallyInvoice({ name: "invoice.csv.exe", size: 1 })).toMatch(
      /Choose a CSV/,
    );
  });

  it("extracts an attachment without chat text, then hands off only the ID and never saves automatically", async () => {
    const { user, client } = renderFlow("/wally");
    await user.upload(screen.getByLabelText("Supplier invoice"), csvFile());
    await user.click(
      screen.getByRole("button", { name: "Extract invoice locally" }),
    );
    const open = await screen.findByRole("button", {
      name: "Review purchase bill",
    });
    expect(ipc.wallyInvoiceExtract).toHaveBeenCalledWith(
      "chat-1",
      "supplier.csv",
      "YWJj",
    );
    expect(ipc.wallyInvoiceReview).not.toHaveBeenCalled();
    expect(
      vi.mocked(invoke).mock.calls.some(([name]) => name === "wally_chat_send"),
    ).toBe(false);

    await user.click(open);
    expect(screen.getByTestId("location")).toHaveTextContent(reviewPath);
    expect(ipc.wallyInvoiceReview).toHaveBeenCalledWith("review-1");
    expect(
      await screen.findByText("Check extracted prices."),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Vendor invoice / bill no *")).toHaveValue(
      "INV-988",
    );
    expect(screen.getByLabelText("Vendor invoice date *")).toHaveTextContent(
      "15/07/2026",
    );
    expect(screen.getByLabelText("Vendor *")).toHaveTextContent("Acme Vendor");
    expect(screen.getByText("Catalog bolts")).toBeInTheDocument();
    expect(screen.getByText("Unmatched washers")).toBeInTheDocument();
    expect(screen.getByDisplayValue("37.50")).toBeInTheDocument();
    expect(
      screen.getByText("Select a catalog item for this invoice line."),
    ).toBeInTheDocument();
    expect(
      vi
        .mocked(invoke)
        .mock.calls.some(([name]) =>
          /(?:create|update|post)_purchase/.test(name),
        ),
    ).toBe(false);
    expect(
      client
        .getQueryCache()
        .getAll()
        .some((entry) => JSON.stringify(entry.state.data)?.includes("INV-988")),
    ).toBe(false);
  });

  it("discards the temporary review from the editor without clearing its fields", async () => {
    const { user } = renderFlow(reviewPath);
    await user.click(
      await screen.findByRole("button", { name: "Discard extraction" }),
    );
    expect(ipc.wallyInvoiceDiscard).toHaveBeenCalledWith("review-1");
    await waitFor(() =>
      expect(screen.getByTestId("location")).toHaveTextContent(
        /^\/purchases\/new$/,
      ),
    );
    expect(screen.getByLabelText("Vendor invoice / bill no *")).toHaveValue(
      "INV-988",
    );
    expect(
      screen.queryByText("Check extracted prices."),
    ).not.toBeInTheDocument();
  });

  it("retains typed chat text during extraction and discards explicitly", async () => {
    const { user } = renderFlow("/wally");
    const prompt = screen.getByRole("textbox");
    await user.type(prompt, "A separate question");
    await user.upload(screen.getByLabelText("Supplier invoice"), csvFile());
    await user.click(
      screen.getByRole("button", { name: "Extract invoice locally" }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Discard review" }),
    );
    expect(prompt).toHaveValue("A separate question");
    expect(ipc.wallyInvoiceDiscard).toHaveBeenCalledWith("review-1");
    expect(
      vi.mocked(invoke).mock.calls.some(([name]) => name === "wally_chat_send"),
    ).toBe(false);
  });

  it("keeps edits made before the local review arrives", async () => {
    let finish!: (result: ReturnType<typeof ok<InvoiceReview>>) => void;
    ipc.wallyInvoiceReview.mockImplementation(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    );
    renderFlow(reviewPath);
    const number = await screen.findByLabelText("Vendor invoice / bill no *");
    fireEvent.change(number, { target: { value: "MANUAL-01" } });
    await act(async () => finish(ok(review())));
    expect(
      await screen.findByText(/No invoice values were applied/),
    ).toBeInTheDocument();
    expect(number).toHaveValue("MANUAL-01");
    expect(screen.queryByText("Unmatched washers")).not.toBeInTheDocument();
  });

  it("does not apply an expired review", async () => {
    ipc.wallyInvoiceReview.mockResolvedValue(
      ok({ ...review(), expires_at: 1 }),
    );
    renderFlow(reviewPath);
    expect(
      await screen.findByText(/unavailable or expired/),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Vendor invoice / bill no *")).toHaveValue("");
  });

  it("writes preferences only when requested and round-trips false and null separately", async () => {
    const { user } = renderFlow("/wally");
    const settings = screen.getByRole("button", { name: i18n.t("wally.chatSettings") });
    const spin = vi.fn(() => ({ cancel: vi.fn() }));
    Object.defineProperty(settings.querySelector("svg"), "animate", { value: spin });
    await user.click(settings);
    expect(spin).toHaveBeenCalledTimes(1);
    expect(settings).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("complementary", { name: i18n.t("wally.chatSettings") })).toBeVisible();
    const reply = await screen.findByLabelText("Reply style");
    const reuse = screen.getByLabelText("Reuse chat context");
    await user.selectOptions(reply, "detailed");
    await user.selectOptions(reuse, "false");
    expect(ipc.wallyPreferencesSet).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Save preferences" }));
    expect(ipc.wallyPreferencesSet).toHaveBeenLastCalledWith({
      reply_style: "detailed",
      reuse_chat_context: false,
    });
    await screen.findByText("Preferences saved");
    await user.selectOptions(reply, "default");
    await user.selectOptions(reuse, "default");
    await user.click(screen.getByRole("button", { name: "Save preferences" }));
    await waitFor(() =>
      expect(ipc.wallyPreferencesSet).toHaveBeenLastCalledWith({
        reply_style: null,
        reuse_chat_context: null,
      }),
    );
    await user.click(settings);
    expect(spin).toHaveBeenCalledTimes(2);
    expect(settings).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("complementary", { name: i18n.t("wally.chatSettings") })).not.toBeInTheDocument();
  });
});
