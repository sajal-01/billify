// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { act, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { AppProviders, createQueryClient } from "@/app/providers/AppProviders";
import { appThemes, defaultAppTheme } from "@/lib/app-themes";
import { cn } from "@/lib/utils";
import { salesKeys } from "@/features/sales/api/query-keys";
import { partiesKeys } from "@/features/parties/api/query-keys";
import { useUIStore } from "@/stores/ui-store";

it("merges conditional and conflicting Tailwind classes", () => {
  expect(
    cn("px-2", false, undefined, { hidden: false, block: true }, [
      "px-4",
      "text-sm",
    ]),
  ).toBe("block px-4 text-sm");
  expect(cn()).toBe("");
});

it("isolates feature, context, filter and detail query keys", () => {
  const scope = { businessId: "business-a", financialYearId: "fy-a" };
  expect(salesKeys.list(scope)).toEqual(["sales", scope, "list", {}]);
  expect(salesKeys.list(scope)).not.toEqual(partiesKeys.list(scope));
  expect(salesKeys.list(scope)).not.toEqual(
    salesKeys.list({ ...scope, businessId: "b" }),
  );
  expect(salesKeys.list(scope)).not.toEqual(
    salesKeys.list({ ...scope, financialYearId: "b" }),
  );
  expect(salesKeys.list(scope, { search: "x" })).not.toEqual(
    salesKeys.list(scope),
  );
  expect(salesKeys.detail(scope, "a")).not.toEqual(
    salesKeys.detail(scope, "b"),
  );
  expect(salesKeys.lists(scope)).toEqual(salesKeys.list(scope).slice(0, 3));
});

describe("UI persistence", () => {
  it("persists only preferences and rejects injected session data on hydration", async () => {
    useUIStore.getState().setPreferences({
      theme: "dark",
      language: "hi",
      sidebarOpen: false,
      colorPalette: appThemes[1]!.id,
    });
    useUIStore.getState().setPaletteOpen(true);
    useUIStore.getState().setActiveContext("secret-business", "secret-fy");
    const stored = JSON.parse(
      localStorage.getItem("billing-ui-preferences") ?? "null",
    ) as { state: Record<string, unknown> };
    expect(stored.state).toEqual({
      theme: "dark",
      language: "hi",
      sidebarOpen: false,
      colorPalette: appThemes[1]!.id,
    });
    useUIStore.getState().setActiveContext(null, null);
    useUIStore.getState().setPaletteOpen(false);
    localStorage.setItem(
      "billing-ui-preferences",
      JSON.stringify({
        version: 1,
        state: {
          ...stored.state,
          activeBusinessId: "injected",
          activeFinancialYearId: "injected",
          paletteOpen: true,
        },
      }),
    );
    await useUIStore.persist.rehydrate();
    expect(useUIStore.getState().activeBusinessId).toBeNull();
    expect(useUIStore.getState().activeFinancialYearId).toBeNull();
    expect(useUIStore.getState().paletteOpen).toBe(false);
    useUIStore.getState().setPreferences({
      theme: "system",
      language: "en",
      sidebarOpen: true,
      colorPalette: defaultAppTheme.id,
    });
  });
});

it("provides stable query client defaults and follows store language", async () => {
  const clients = new Set();
  function Probe() {
    clients.add(useQueryClient());
    const { t } = useTranslation();
    return <span>{t("navigation.sales")}</span>;
  }
  const view = render(
    <AppProviders>
      <Probe />
    </AppProviders>,
  );
  expect(await screen.findByText("Sales Invoices")).toBeInTheDocument();
  act(() =>
    useUIStore
      .getState()
      .setPreferences({ language: "hi", colorPalette: appThemes[1]!.id }),
  );
  await waitFor(() =>
    expect(screen.getByText("बिक्री चालान")).toBeInTheDocument(),
  );
  await waitFor(() =>
    expect(document.documentElement.dataset.appPalette).toBe(appThemes[1]!.id),
  );
  expect(document.documentElement.style.getPropertyValue("--primary")).toBe(
    appThemes[1]!.light.primary,
  );
  act(() => useUIStore.getState().setPreferences({ theme: "dark" }));
  expect(document.documentElement.style.getPropertyValue("--primary")).toBe(
    appThemes[1]!.dark.primary,
  );
  expect(
    document.documentElement.style.getPropertyValue("--app-font-sans"),
  ).toContain("Geist Variable");
  expect(document.documentElement.style.getPropertyValue("--radius")).toBe(
    appThemes[1]!.dark.radius,
  );
  view.rerender(
    <AppProviders>
      <Probe />
    </AppProviders>,
  );
  expect(clients.size).toBe(1);
  act(() =>
    useUIStore
      .getState()
      .setPreferences({
        language: "en",
        theme: "system",
        colorPalette: defaultAppTheme.id,
      }),
  );
  view.unmount();
  const client = createQueryClient();
  expect(client.getDefaultOptions().queries).toMatchObject({
    retry: false,
    refetchOnWindowFocus: false,
  });
  expect(client.getDefaultOptions().mutations?.retry).toBe(false);
});
