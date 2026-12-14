// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ReactElement } from "react";
import { invoke } from "@tauri-apps/api/core";
import { QuickAddPartyDialog } from "./QuickAddPartyDialog";
import type { PartyDto } from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

function renderDialog(ui: ReactElement) {
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return render(
    <QueryClientProvider client={queryClient}>{ui}</QueryClientProvider>,
  );
}

const prospect: PartyDto = {
  id: "prospect-1",
  name: "Bright Future Traders",
  party_type: "customer",
  gstin: null,
  pan: null,
  billing_address_line1: null,
  billing_address_line2: null,
  billing_city: null,
  billing_state_code: null,
  billing_pincode: null,
  shipping_address_line1: null,
  shipping_address_line2: null,
  shipping_city: null,
  shipping_state_code: null,
  shipping_pincode: null,
  phone: null,
  email: null,
  credit_days: 0,
  credit_limit: "0.00",
  opening_balance: "0.00",
  opening_balance_type: "dr",
  is_active: true,
  is_prospect: true,
  deleted_at: null,
  created_at: "2026-12-13T00:00:00Z",
  updated_at: "2026-12-13T00:00:00Z",
};

describe("QuickAddPartyDialog prospect mode", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation(() => Promise.resolve([]));
  });

  it("keeps the normal party form when allowProspect is false", () => {
    renderDialog(
      <QuickAddPartyDialog
        open
        onOpenChange={vi.fn()}
        onCreated={vi.fn()}
      />,
    );
    expect(
      screen.queryByLabelText(/Prospect — name and phone only/i),
    ).toBeNull();
    expect(screen.getByLabelText("Party name *")).toBeInTheDocument();
    expect(screen.getByLabelText("GSTIN")).toBeInTheDocument();
  });

  it("creates a prospect with name and phone only", async () => {
    vi.mocked(invoke).mockImplementation((command) =>
      command === "create_prospect"
        ? Promise.resolve({ party: prospect, warnings: [] })
        : Promise.resolve([]),
    );
    const onCreated = vi.fn();
    const onOpenChange = vi.fn();
    const user = userEvent.setup();

    renderDialog(
      <QuickAddPartyDialog
        open
        allowProspect
        onOpenChange={onOpenChange}
        onCreated={onCreated}
      />,
    );

    await user.click(
      screen.getByLabelText(/Prospect — name and phone only/i),
    );

    // GSTIN, address and credit fields are gone in prospect mode.
    expect(screen.queryByLabelText("GSTIN")).toBeNull();
    expect(screen.queryByText("Billing address")).toBeNull();

    await user.type(
      screen.getByLabelText("Prospect name *"),
      "  Bright Future Traders  ",
    );
    await user.click(screen.getByRole("button", { name: "Save prospect" }));

    await waitFor(() => expect(onCreated).toHaveBeenCalledWith(prospect));
    expect(onOpenChange).toHaveBeenCalledWith(false);
    expect(invoke).toHaveBeenCalledWith(
      "create_prospect",
      { name: "Bright Future Traders", phone: null },
      undefined,
    );
  });

  it("requires a prospect name and does not call the backend", async () => {
    const onCreated = vi.fn();
    const user = userEvent.setup();

    renderDialog(
      <QuickAddPartyDialog
        open
        allowProspect
        onOpenChange={vi.fn()}
        onCreated={onCreated}
      />,
    );

    await user.click(
      screen.getByLabelText(/Prospect — name and phone only/i),
    );
    await user.click(screen.getByRole("button", { name: "Save prospect" }));

    expect(await screen.findByText("Enter the prospect's name.")).toBeVisible();
    expect(onCreated).not.toHaveBeenCalled();
    expect(
      vi.mocked(invoke).mock.calls.some(([command]) => command === "create_prospect"),
    ).toBe(false);
  });
});
