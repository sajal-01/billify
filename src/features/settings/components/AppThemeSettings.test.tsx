// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it } from "vitest";
import { defaultAppTheme, appThemes } from "@/lib/app-themes";
import { useUIStore } from "@/stores/ui-store";
import { AppThemeSettings } from "./AppThemeSettings";

beforeEach(() => {
  useUIStore.setState({ colorPalette: defaultAppTheme.id });
});

it("reveals the complete catalogue, persists one selection and keeps it visible when collapsed", async () => {
  const user = userEvent.setup();
  render(<AppThemeSettings />);
  expect(screen.getAllByRole("radio")).toHaveLength(3);
  expect(
    screen.getByRole("radio", { name: defaultAppTheme.name }),
  ).toBeChecked();

  await user.click(screen.getByRole("button", { name: "View more themes" }));
  expect(
    screen.queryByRole("button", { name: "View more themes" }),
  ).not.toBeInTheDocument();
  expect(screen.getAllByRole("radio")).toHaveLength(11);
  const lastTheme = appThemes[appThemes.length - 1]!;
  const radio = screen.getByRole("radio", { name: lastTheme.name });
  await user.click(screen.getByText(lastTheme.name));
  expect(radio).toBeChecked();
  expect(radio).toHaveAccessibleDescription("Currently active theme");
  expect(useUIStore.getState().colorPalette).toBe(lastTheme.id);
  expect(localStorage.getItem("billing-ui-preferences")).toContain(
    lastTheme.id,
  );

  await user.click(screen.getByRole("button", { name: "View fewer themes" }));
  expect(screen.getAllByRole("radio")).toHaveLength(3);
  expect(screen.getByRole("radio", { name: lastTheme.name })).toBeChecked();
});

it("falls back to the new default when hydrating a removed palette", async () => {
  localStorage.setItem(
    "billing-ui-preferences",
    JSON.stringify({
      version: 1,
      state: { colorPalette: "rose", theme: "dark" },
    }),
  );
  await useUIStore.persist.rehydrate();
  expect(useUIStore.getState()).toMatchObject({
    colorPalette: defaultAppTheme.id,
    theme: "dark",
  });
});
