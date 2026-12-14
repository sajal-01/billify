// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import type { ReactNode } from "react";
import { renderHook, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  formatLastPoRateHint,
  useLastPoRates,
} from "@/features/purchases/api/purchases-api";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

function createWrapper() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: 0 } },
  });
  return function Wrapper({ children }: { children: ReactNode }) {
    return (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );
  };
}

describe("formatLastPoRateHint", () => {
  it("formats the last rate, PO date and typical lead time", () => {
    expect(
      formatLastPoRateHint({
        item_id: "item-1",
        unit_price: "125.50",
        po_date: "2026-07-12",
        average_lead_time_days: 14,
      }),
    ).toBe(
      "Last PO rate ₹125.50 on 12 Jul 2026 · typical lead time 14 days",
    );
  });

  it("omits the lead-time segment when no receipt history exists", () => {
    expect(
      formatLastPoRateHint({
        item_id: "item-1",
        unit_price: "100.00",
        po_date: "2026-01-05",
        average_lead_time_days: null,
      }),
    ).toBe("Last PO rate ₹100.00 on 05 Jan 2026");
  });
});

describe("useLastPoRates gating", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockReset();
  });

  it("does not query without a vendor", async () => {
    const { result } = renderHook(
      () => useLastPoRates("", ["item-1"]),
      { wrapper: createWrapper() },
    );
    await waitFor(() => expect(result.current.fetchStatus).toBe("idle"));
    expect(invoke).not.toHaveBeenCalled();
  });

  it("does not query without item ids", async () => {
    const { result } = renderHook(() => useLastPoRates("vendor-1", []), {
      wrapper: createWrapper(),
    });
    await waitFor(() => expect(result.current.fetchStatus).toBe("idle"));
    expect(invoke).not.toHaveBeenCalled();
  });

  it("queries once with distinct, trimmed item ids", async () => {
    vi.mocked(invoke).mockResolvedValue([
      {
        item_id: "item-1",
        unit_price: "100.00",
        po_date: "2026-07-01",
        average_lead_time_days: 10,
      },
    ]);
    const { result } = renderHook(
      () => useLastPoRates("vendor-1", ["item-1", " item-1 ", ""]),
      { wrapper: createWrapper() },
    );
    await waitFor(() => expect(result.current.isSuccess).toBe(true));
    expect(result.current.data).toHaveLength(1);
    expect(vi.mocked(invoke).mock.calls[0]?.[0]).toBe("last_po_rates");
    expect(vi.mocked(invoke).mock.calls[0]?.[1]).toEqual({
      vendorId: "vendor-1",
      itemIds: ["item-1"],
    });
  });
});
