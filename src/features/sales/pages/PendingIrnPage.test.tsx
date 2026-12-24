// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { expect, it, vi } from "vitest";
import { PendingIrnPage } from "./PendingIrnPage";

vi.mock("@/stores/ui-store", () => ({
  useUIStore: (
    select: (state: {
      activeBusinessId: string;
      activeFinancialYearId: string;
    }) => string,
  ) => select({ activeBusinessId: "business", activeFinancialYearId: "year" }),
}));
vi.mock("@/features/sales/api/einvoice-api", () => ({
  usePendingIrnInvoices: () => ({ data: [], isPending: false, isError: false }),
}));

it("uses the shared required calendar and leaves Back navigation to the app header", async () => {
  render(
    <MemoryRouter>
      <PendingIrnPage />
    </MemoryRouter>,
  );
  expect(screen.queryByRole("link", { name: "Back" })).not.toBeInTheDocument();
  const trigger = screen.getByRole("button", { name: "As of date" });
  await userEvent.click(trigger);
  expect(
    await screen.findByRole("dialog", { name: "Choose date" }),
  ).toBeVisible();
  expect(
    screen.queryByRole("button", { name: /clear/i }),
  ).not.toBeInTheDocument();
});
