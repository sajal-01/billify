// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useForm } from "react-hook-form";
import {
  BatchTrackingFields,
  type BatchTrackingFlags,
  type BatchTrackingLine,
} from "@/components/common/BatchTrackingFields";
import { useUIStore } from "@/stores/ui-store";
import type {
  ExpiringBatchesResult,
  ItemSerialDto,
  ListItemSerialsResult,
} from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const expiring: ExpiringBatchesResult = {
  within_days: 90,
  expired_count: 1,
  within_30_days: 1,
  within_60_days: 1,
  within_90_days: 2,
  batches: [
    {
      item_id: "item-1",
      item_name: "Cough Syrup",
      unit_code: "NOS",
      warehouse_id: "wh-main",
      warehouse_name: "Main Warehouse",
      batch_no: "OLD-1",
      expiry_date: "2026-01-31",
      quantity: "2",
      days_to_expiry: -45,
      is_expired: true,
    },
    {
      item_id: "item-1",
      item_name: "Cough Syrup",
      unit_code: "NOS",
      warehouse_id: "wh-main",
      warehouse_name: "Main Warehouse",
      batch_no: "SOON-1",
      expiry_date: "2027-01-05",
      quantity: "8",
      days_to_expiry: 21,
      is_expired: false,
    },
  ],
};

const serial: ItemSerialDto = {
  id: "ser-1",
  item_id: "item-2",
  item_name: "Water Meter",
  serial_no: "WM-1001",
  warehouse_id: "wh-main",
  warehouse_name: "Main Warehouse",
  status: "issued",
  warranty_start_date: "2026-04-10",
  warranty_end_date: "2027-04-09",
  warranty_notes: "1 year on-site",
};

const serials: ListItemSerialsResult = {
  serials: [serial],
  total: 1,
};

function setupMocks() {
  vi.mocked(invoke).mockImplementation(async (command) => {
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
      case "get_expiring_batches":
        return expiring;
      case "list_item_serials":
        return serials;
      case "set_serial_warranty":
        return serial;
      default:
        return null;
    }
  });
}

function wrap(children: React.ReactNode) {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
}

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
  setupMocks();
});

function mountRoute(path: string) {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
}

describe("BatchExpiryPage", () => {
  it("lists expiring batches with their day counts and serial history", async () => {
    mountRoute("/inventory/batches");

    expect((await screen.findAllByText("Cough Syrup")).length).toBeGreaterThan(
      0,
    );
    await waitFor(() => {
      const call = vi
        .mocked(invoke)
        .mock.calls.find(([name]) => name === "get_expiring_batches");
      expect(call).toBeTruthy();
      expect((call?.[1] as { input: unknown }).input).toEqual({
        within_days: 90,
        warehouse_id: null,
        limit: 200,
      });
    });

    expect((await screen.findAllByText("Cough Syrup")).length).toBeGreaterThan(
      0,
    );
    expect(screen.getByText("OLD-1")).toBeInTheDocument();
    expect(screen.getByText("Expired 45 d ago")).toBeInTheDocument();
    expect(screen.getByText("21 d")).toBeInTheDocument();

    const user = userEvent.setup();
    await user.click(screen.getByRole("tab", { name: "Serial history" }));
    expect(await screen.findByText("WM-1001")).toBeInTheDocument();
    expect(screen.getAllByText("Issued").length).toBeGreaterThan(0);
  });

  it("narrows the window to 30 days when asked", async () => {
    mountRoute("/inventory/batches");
    expect((await screen.findAllByText("Cough Syrup")).length).toBeGreaterThan(
      0,
    );
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "30 days" }));
    await waitFor(() => {
      const call = vi
        .mocked(invoke)
        .mock.calls.find(
          ([name, payload]) =>
            name === "get_expiring_batches" &&
            (payload as { input?: { within_days?: number } })?.input
              ?.within_days === 30,
        );
      expect(call).toBeTruthy();
    });
  });
});

function BatchTrackingFixture({
  line,
  flags,
}: {
  line: BatchTrackingLine;
  flags: BatchTrackingFlags;
}) {
  const { control, register, setValue } = useForm({
    defaultValues: { lines: [line] },
  });
  return (
    <BatchTrackingFields
      index={0}
      line={line}
      flags={flags}
      control={control}
      register={register}
      setValue={setValue}
    />
  );
}

describe("BatchTrackingFields", () => {
  it("renders nothing for an item that does not track batches or serials", () => {
    const { container } = render(
      wrap(
        <BatchTrackingFixture
          line={{ item_id: "item-1", quantity: "1" }}
          flags={{ track_batch: false, track_serial: false, has_expiry: false }}
        />,
      ),
    );
    expect(container).toBeEmptyDOMElement();
  });

  it("asks for a batch and offers the earliest expiry when the item tracks it", async () => {
    vi.mocked(invoke).mockImplementation(async (command) => {
      if (command === "get_batch_pick_suggestions") {
        return {
          item_id: "item-1",
          warehouse_id: "wh-main",
          suggested_batch_no: "B-EARLY",
          suggested_expiry_date: "2026-12-31",
          batches: [
            {
              batch_no: "B-EARLY",
              expiry_date: "2026-12-31",
              quantity: "5",
              is_expired: false,
            },
            {
              batch_no: "B-LATE",
              expiry_date: "2028-01-01",
              quantity: "5",
              is_expired: false,
            },
          ],
        };
      }
      if (command === "list_item_serials") return { serials: [], total: 0 };
      return null;
    });

    render(
      wrap(
        <BatchTrackingFixture
          line={{ item_id: "item-1", quantity: "4", batch_no: "" }}
          flags={{ track_batch: true, track_serial: false, has_expiry: true }}
        />,
      ),
    );

    const batchInput = await screen.findByLabelText("Batch no. *");
    expect(batchInput).toHaveAttribute("list", "line_batch_options_0");
    expect(screen.getByLabelText("Expiry date")).toBeInTheDocument();
    expect(
      await screen.findByRole("button", { name: "Use earliest" }),
    ).toBeInTheDocument();
  });
});
