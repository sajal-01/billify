// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";
import { invoke } from "@tauri-apps/api/core";
import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { useUIStore } from "@/stores/ui-store";
import type { BackupStatus_Serialize } from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const getDashboard = vi.hoisted(() => vi.fn());
vi.mock("@/types/generated/bindings", async (importOriginal) => {
  const bindings =
    await importOriginal<typeof import("@/types/generated/bindings")>();
  return { ...bindings, commands: { ...bindings.commands, getDashboard } };
});
let backupStatus: BackupStatus_Serialize;
beforeEach(() => {
  useUIStore.setState({
    activeBusinessId: null,
    activeFinancialYearId: null,
    theme: "system",
    language: "en",
    paletteOpen: false,
    sidebarOpen: true,
  });
  getDashboard.mockReset().mockResolvedValue({
    status: "ok",
    data: {
      as_of: "2026-04-15",
      sales_month: "9007199254740993.01",
      sales_fy: "9007199254740993.01",
      receivables: "10.00",
      payables: "20.00",
      low_stock: "2",
      eligible_itc: "5.00",
      production_in_progress: "4",
      ledger_profit: "-18.00",
      trend: [{ month: "2026-04", sales: "999.99", height: "75" }],
      recent_invoices: [
        {
          id: "invoice-1",
          number: "INV-001",
          date: "2026-04-14",
          party: "Test Party",
          total: "100.01",
        },
      ],
    },
  });
  vi.mocked(invoke).mockReset();
  backupStatus = {
    last_backup_at: null,
    warning: true,
    settings: { retention_count: 5, warning_days: 7 },
    native_dialogs: true,
    restore_pending: false,
    restore_failed: false,
  };
  vi.mocked(invoke).mockImplementation(async (command, args) => {
    switch (command) {
      case "get_backup_status":
        return backupStatus;
      case "set_backup_settings":
        backupStatus = {
          ...backupStatus,
          settings: (args as { settings: typeof backupStatus.settings })
            .settings,
        };
        return null;
      case "create_manual_backup":
        if ((args as { password: string | null }).password === null)
          return null;
        backupStatus = {
          ...backupStatus,
          last_backup_at: "2026-04-15T10:00:00Z",
          warning: false,
        };
        return {
          message: "Backup saved in the backup folder.",
          restart_required: false,
        };
      case "restore_backup":
        backupStatus = {
          ...backupStatus,
          restore_pending: true,
          restore_failed: false,
        };
        return {
          message:
            "Restore staged. Restart required: reopen Billify after it closes.",
          restart_required: true,
        };
      case "export_all_data":
        return {
          message: "Data saved in the exports folder.",
          restart_required: false,
        };
    }
    if (command === "app_info") {
      return {
        name: "Billing test",
        version: "0.1.0",
        schema_version: 3,
        device_id: "device-test",
      };
    }
    if (command === "get_setup_status") {
      return {
        is_complete: true,
        business_id: "biz-test",
        financial_year_id: "fy-test",
      };
    }
    return { healthy: true };
  });
});
function mount(path = "/") {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  render(
    <AppProviders>
      <RouterProvider router={router} />
    </AppProviders>,
  );
  return router;
}
it("shows scoped KPIs, a readable trend, and recent invoice links", async () => {
  mount();
  expect(await screen.findByText("Sales this month")).toBeInTheDocument();
  expect(getDashboard).toHaveBeenCalledWith("fy-test");
  expect(invoke).not.toHaveBeenCalledWith("db_health", undefined, undefined);
  expect(screen.getAllByText("₹9,00,71,99,25,47,40,993.01")).toHaveLength(2);
  expect(screen.getByText("-₹18.00")).toBeInTheDocument();
  const trend = screen.getByRole("figure", { name: "Monthly sales trend" });
  expect(trend).toHaveTextContent("2026-04");
  expect(trend).toHaveTextContent("₹999.99");
  expect(trend.querySelector("[style]")).toHaveStyle({ height: "75%" });
  expect(screen.getByRole("link", { name: /INV-001/ })).toHaveAttribute(
    "href",
    "/sales/invoice-1",
  );
});
it("updates dashboard backup status after a confirmed manual backup", async () => {
  const user = userEvent.setup();
  const router = mount();
  expect(await screen.findByText(/No backup yet/)).toBeInTheDocument();
  expect(screen.getByText(/Your backups are overdue/)).toBeInTheDocument();
  await user.click(screen.getByRole("link", { name: "Data & Backup" }));
  expect(router.state.location.pathname).toBe("/settings/data-backup");
  const create = await screen.findByRole("button", {
    name: "Create manual backup",
  });
  await user.click(create);
  let dialog = within(screen.getByRole("dialog"));
  await user.click(
    dialog.getByRole("button", { name: "Create manual backup" }),
  );
  await waitFor(() =>
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
  );
  expect(invoke).toHaveBeenCalledWith(
    "create_manual_backup",
    {
      password: null,
    },
    undefined,
  );
  expect(screen.queryByText(/Backup saved/)).not.toBeInTheDocument();

  await user.click(create);
  dialog = within(screen.getByRole("dialog"));
  await user.type(
    dialog.getByLabelText("Password (optional)"),
    "example passphrase",
  );
  await user.click(
    dialog.getByRole("button", { name: "Create manual backup" }),
  );
  expect(
    await dialog.findByText("The passwords do not match."),
  ).toBeInTheDocument();
  expect(
    vi
      .mocked(invoke)
      .mock.calls.filter(([command]) => command === "create_manual_backup"),
  ).toHaveLength(1);
  await user.type(
    dialog.getByLabelText("Confirm password"),
    "example passphrase",
  );
  await user.click(
    dialog.getByRole("button", { name: "Create manual backup" }),
  );
  expect(
    await screen.findByText("Backup saved in the backup folder."),
  ).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith(
    "create_manual_backup",
    {
      password: "example passphrase",
    },
    undefined,
  );

  await act(() => router.navigate("/"));
  await waitFor(() =>
    expect(
      screen
        .getByRole("region", { name: "Backup status" })
        .querySelector("time"),
    ).toHaveAttribute("datetime", "2026-04-15T10:00:00Z"),
  );
  expect(
    screen.queryByText(/Your backups are overdue/),
  ).not.toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Change language" }));
  await user.click(await screen.findByRole("link", { name: "डेटा और बैकअप" }));
  expect(
    screen.getByRole("heading", { name: "डेटा और बैकअप", level: 1 }),
  ).toBeInTheDocument();
  expect(
    screen.queryByText(/Your backups are overdue/),
  ).not.toBeInTheDocument();
});

it("validates backup settings and confirms restore before asking Rust to stage it", async () => {
  const user = userEvent.setup();
  mount("/settings/data-backup");
  const retention = await screen.findByRole("spinbutton", {
    name: "Automatic backups to keep",
  });
  const warningDays = screen.getByRole("spinbutton", { name: /Warn after/ });
  expect(retention).toHaveValue(5);
  await user.clear(warningDays);
  await user.type(warningDays, "366");
  await user.clear(retention);
  await user.type(retention, "0");
  await user.click(
    screen.getByRole("button", { name: "Save backup settings" }),
  );
  expect(
    await screen.findAllByText("Enter a whole number from 1 to 365."),
  ).toHaveLength(2);
  expect(retention).toHaveAttribute("aria-invalid", "true");
  expect(warningDays).toHaveAttribute("aria-invalid", "true");
  expect(invoke).not.toHaveBeenCalledWith(
    "set_backup_settings",
    expect.anything(),
    undefined,
  );
  await user.clear(warningDays);
  await user.type(warningDays, "365");
  await user.clear(retention);
  await user.type(retention, "8");
  await user.click(
    screen.getByRole("button", { name: "Save backup settings" }),
  );
  expect(await screen.findByText("Backup settings saved.")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith(
    "set_backup_settings",
    {
      settings: { retention_count: 8, warning_days: 365 },
    },
    undefined,
  );

  await user.click(screen.getByRole("button", { name: "Export all data" }));
  expect(
    await screen.findByText("Data saved in the exports folder."),
  ).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Restore backup" }));
  const dialog = within(screen.getByRole("dialog"));
  await user.click(dialog.getByRole("button", { name: "Restore backup" }));
  expect(
    await dialog.findByText(
      "Confirm that you want to replace the current database.",
    ),
  ).toBeInTheDocument();
  await user.click(dialog.getByRole("checkbox", { name: /I understand/ }));
  const password = dialog.getByLabelText(/Backup password/);
  await user.click(password);
  await user.paste("😀".repeat(257));
  await user.click(dialog.getByRole("button", { name: "Restore backup" }));
  expect(
    await dialog.findByText("Use a password of at most 1,024 UTF-8 bytes."),
  ).toBeInTheDocument();
  expect(invoke).not.toHaveBeenCalledWith(
    "restore_backup",
    expect.anything(),
    undefined,
  );
  await user.clear(password);
  await user.paste("😀".repeat(256));
  await user.click(dialog.getByRole("button", { name: "Restore backup" }));
  expect(await screen.findByText(/Restore is staged/)).toHaveTextContent(
    "close and reopen it",
  );
  expect(
    screen.getByText(/reopen Billify after it closes/),
  ).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith(
    "restore_backup",
    { password: "😀".repeat(256) },
    undefined,
  );
  expect(
    screen.getByRole("button", { name: "Export all data" }),
  ).toBeDisabled();
});

it("polls for backup status and reports a failed restore without blocking backup actions", async () => {
  vi.useFakeTimers();
  try {
    const router = mount();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(100);
    });
    expect(invoke).toHaveBeenCalledWith(
      "get_backup_status",
      undefined,
      undefined,
    );
    expect(
      screen.queryByText(/kept your original database/),
    ).not.toBeInTheDocument();

    backupStatus = { ...backupStatus, restore_failed: true };
    await act(async () => {
      await vi.advanceTimersByTimeAsync(60_100);
    });
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Billify kept your original database",
    );

    await act(() => router.navigate("/settings/data-backup"));
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Billify kept your original database",
    );
    expect(
      screen.getByRole("button", { name: "Create manual backup" }),
    ).toBeEnabled();
  } finally {
    vi.useRealTimers();
  }
});

it("shows actual IPC metadata and Rust health", async () => {
  mount();
  await userEvent.click(await screen.findByText("Application diagnostics"));
  expect(await screen.findByText("device-test")).toBeInTheDocument();
  expect(screen.getByText("Billing test")).toBeInTheDocument();
  expect(
    await screen.findByText("Database quick_check passed"),
  ).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("db_health", undefined, undefined);
});
it("recovers from IPC errors with explicit retry", async () => {
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "get_setup_status") {
      return {
        is_complete: true,
        business_id: "biz-test",
        financial_year_id: "fy-test",
      };
    }
    if (command === "app_info") {
      return {
        name: "Billing test",
        version: "0.1.0",
        schema_version: 3,
        device_id: "device-test",
      };
    }
    throw { code: "DB_ERROR", message: "Safe failure" };
  });
  mount();
  await userEvent.click(await screen.findByText("Application diagnostics"));
  expect(
    await screen.findByText("Unable to check database health."),
  ).toBeInTheDocument();
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "get_setup_status") {
      return {
        is_complete: true,
        business_id: "biz-test",
        financial_year_id: "fy-test",
      };
    }
    return { healthy: false };
  });
  await userEvent.click(
    screen.getByRole("button", { name: "Retry database health" }),
  );
  expect(
    await screen.findByText("Database quick_check failed"),
  ).toBeInTheDocument();
});
it("navigates and changes theme and language through the keyboard palette", async () => {
  const user = userEvent.setup();
  const router = mount();
  await user.keyboard("{Control>}k{/Control}");
  await user.type(screen.getByRole("combobox"), "sales");
  await user.keyboard("{Enter}");
  await waitFor(() => expect(router.state.location.pathname).toBe("/sales"));
  expect(screen.getByRole("heading", { name: "Sales" })).toBeInTheDocument();
  await user.keyboard("{Control>}k{/Control}");
  await user.type(
    screen.getByRole("combobox", { name: "Command palette" }),
    "Theme: dark",
  );
  await user.keyboard("{Enter}");
  await waitFor(() => expect(document.documentElement).toHaveClass("dark"));
  await user.click(screen.getByRole("button", { name: "Change language" }));
  expect(
    await screen.findByRole("heading", { name: "बिक्री" }),
  ).toBeInTheDocument();
  act(() => useUIStore.getState().setPreferences({ theme: "system" }));
  await waitFor(() => expect(document.documentElement).not.toHaveClass("dark"));
});
it("keeps reports route and 404 inside the shell", async () => {
  const router = mount("/reports");
  expect(
    await screen.findByRole("heading", { name: "Accounting & Reports" }),
  ).toBeInTheDocument();
  await act(() => router.navigate("/missing"));
  expect(
    screen.getByRole("heading", { name: "Page not found" }),
  ).toBeInTheDocument();
  expect(screen.getByRole("navigation")).toBeInTheDocument();
});
it("tracks OS theme changes only while system is selected", async () => {
  const original = window.matchMedia;
  const target = new EventTarget();
  let dark = true;
  window.matchMedia = (query: string) =>
    Object.assign(target, {
      media: query,
      get matches() {
        return dark;
      },
      onchange: null,
      addListener: () => {},
      removeListener: () => {},
    }) as MediaQueryList;
  // Object.assign snapshots accessors, so refresh matches before each event.
  const view = render(
    <AppProviders>
      <span>Theme probe</span>
    </AppProviders>,
  );
  expect(document.documentElement).toHaveClass("dark");
  dark = false;
  Object.assign(target, { matches: false });
  act(() => {
    target.dispatchEvent(new Event("change"));
  });
  expect(document.documentElement).not.toHaveClass("dark");
  act(() => useUIStore.getState().setPreferences({ theme: "light" }));
  Object.assign(target, { matches: true });
  act(() => {
    target.dispatchEvent(new Event("change"));
  });
  expect(document.documentElement).not.toHaveClass("dark");
  view.unmount();
  window.matchMedia = original;
});
