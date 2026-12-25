// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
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
const signedIn = {
  user: { id: "user-test", username: "owner" },
  can_signup: false,
};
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
        {
          id: "invoice-2",
          number: "INV-002",
          date: "2026-03-30",
          party: "Another Party",
          total: "20.00",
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
      case "get_auth_session":
        return signedIn;
      case "wally_conversation_create":
        return {
          id: "new-chat",
          title: "New chat",
          created_at: "2026-04-15T00:00:00Z",
          updated_at: "2026-04-15T00:00:00Z",
          messages: [],
        };
      case "get_business_settings":
        return {
          profile: {
            id: "biz-test",
            legal_name: "Test Business Limited",
            trade_name: "Test Business",
            registration_type: "regular",
            logo_data_url: "data:image/png;base64,AA==",
          },
          active_financial_year: { label: "2026–27" },
          document_series: [],
        };
      case "list_states":
        return [];
      case "get_backup_activity":
        return Array.from({ length: (args as { all: boolean }).all ? 7 : 5 }, (_, index) => ({
          id: `backup-${index}`,
          timestamp: `2026-04-0${7 - index}T10:00:00Z`,
          action: index === 0 ? "restore" : "create",
          kind: index === 0 ? null : "manual",
        }));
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
            "Restore staged. Restart required: reopen Gintee after it closes.",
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
        platform: "windows",
        architecture: "x86_64",
        sqlite_version: "3.46.0",
        database_size_bytes: "4096",
        app_binary_size_bytes: "1048576",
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
it("toggles dates within the dashboard's recent invoice list", async () => {
  const user = userEvent.setup();
  mount();
  const recent = within(
    await screen.findByRole("region", { name: "Recent invoices" }),
  );
  const first = () => recent.getAllByRole("link")[0];
  expect(first()).toHaveTextContent("INV-001");
  await user.click(recent.getByRole("button", { name: /Date: newest first/ }));
  expect(first()).toHaveTextContent("INV-002");
  await user.click(recent.getByRole("button", { name: /Date: oldest first/ }));
  expect(first()).toHaveTextContent("INV-001");
  expect(getDashboard).toHaveBeenCalledTimes(1);
});
it("updates system health backup status after a confirmed manual backup", async () => {
  const user = userEvent.setup();
  const router = mount();
  await within(await screen.findByRole("main")).findByRole("heading", {
    name: "Dashboard",
  });
  expect(
    screen.queryByRole("region", { name: "Backup status" }),
  ).not.toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: /account menu/ }));
  await user.click(await screen.findByRole("menuitem", { name: "System health" }));
  expect(router.state.location.pathname).toBe("/system-health");
  expect(await screen.findByText(/No backup yet/)).toBeInTheDocument();
  expect(screen.getByText(/Your backups are overdue/)).toBeInTheDocument();
  await user.click(screen.getByRole("link", { name: "Data & Backup" }));
  expect(router.state.location.pathname).toBe("/settings");
  expect(router.state.location.search).toBe("?section=data-backup");
  const create = await screen.findByRole(
    "button",
    { name: "Create manual backup" },
    { timeout: 10_000 },
  );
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
      caller: null,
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
      caller: null,
    },
    undefined,
  );

  await act(() => router.navigate("/system-health"));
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
  await user.click(await screen.findByRole("menuitemradio", { name: "हिन्दी" }));
  await user.click(await screen.findByRole("link", { name: "डेटा और बैकअप" }));
  expect(
    screen.getByRole("heading", { name: "डेटा और बैकअप", level: 2 }),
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
    screen.getByText(/reopen Gintee after it closes/),
  ).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith(
    "restore_backup",
    { password: "😀".repeat(256), caller: null },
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
    expect(invoke).not.toHaveBeenCalledWith(
      "get_backup_status",
      undefined,
      undefined,
    );
    await act(() => router.navigate("/system-health"));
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
      "Gintee kept your original database",
    );

    await act(() => router.navigate("/settings/data-backup"));
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Gintee kept your original database",
    );
    expect(
      screen.getByRole("button", { name: "Create manual backup" }),
    ).toBeEnabled();
  } finally {
    vi.useRealTimers();
  }
});

it("shows recorded database health and expands the five recent backup logs", async () => {
  const user = userEvent.setup();
  mount("/system-health");
  expect(await screen.findByText("device-test")).toBeInTheDocument();
  expect(screen.getByText("Billing test")).toBeInTheDocument();
  expect(screen.getByText("4.0 KB")).toBeInTheDocument();
  const chart = screen.getByRole("group", { name: /Database health by day/ });
  await screen.findByText("Healthy");
  expect(within(chart).getAllByLabelText(/Not checked$/)).toHaveLength(59);
  expect(within(chart).getByLabelText(/: Passed$/)).toBeInTheDocument();
  expect(screen.getByText("Pass rate: 100% (1/1)")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("db_health", undefined, undefined);

  const activity = within(screen.getByRole("region", { name: "Backup activity" }));
  expect(await activity.findAllByRole("listitem")).toHaveLength(5);
  expect(activity.getByText("Restored database backup")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("get_backup_activity", { all: false }, undefined);
  await user.click(activity.getByRole("button", { name: "View all" }));
  expect(await activity.findAllByRole("listitem")).toHaveLength(7);
  expect(invoke).toHaveBeenCalledWith("get_backup_activity", { all: true }, undefined);
  await user.click(activity.getByRole("button", { name: "Show recent" }));
  expect(await activity.findAllByRole("listitem")).toHaveLength(5);
});
it("recovers from IPC errors with explicit retry", async () => {
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "get_auth_session") return signedIn;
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
        platform: "windows",
        architecture: "x86_64",
        sqlite_version: "3.46.0",
        database_size_bytes: "4096",
        app_binary_size_bytes: "1048576",
      };
    }
    throw { code: "DB_ERROR", message: "Safe failure" };
  });
  mount("/system-health");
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
    screen.getByRole("button", { name: "Refresh" }),
  );
  expect(
    await screen.findByText("Check failed"),
  ).toBeInTheDocument();
});
it("starts just one new chat with Mod+N when the sidebar is collapsed", async () => {
  useUIStore.setState({ sidebarOpen: false });
  const router = mount("/sales");
  await screen.findByRole("button", { name: "Expand sidebar" });

  fireEvent.keyDown(window, { key: "n" });
  fireEvent.keyDown(window, { key: "n", ctrlKey: true, repeat: true });
  expect(invoke).not.toHaveBeenCalledWith("wally_conversation_create", undefined, undefined);

  fireEvent.keyDown(window, { key: "n", ctrlKey: true });
  fireEvent.keyDown(window, { key: "n", ctrlKey: true });
  await waitFor(() => {
    expect(router.state.location.pathname).toBe("/wally");
    expect(router.state.location.search).toBe("?chat=new-chat");
  });
  expect(vi.mocked(invoke).mock.calls.filter(([name]) => name === "wally_conversation_create")).toHaveLength(1);
});

it("navigates and changes theme and language through the keyboard palette", async () => {
  const user = userEvent.setup();
  const router = mount();
  await screen.findByRole("button", { name: "Collapse sidebar" });
  await user.keyboard("{Control>}k{/Control}");
  const search = await screen.findByRole("combobox", {
    name: "Search Gintee",
  });
  expect(search).toHaveFocus();
  await user.type(search, "sales");
  await user.keyboard("{Enter}");
  await waitFor(() => expect(router.state.location.pathname).toBe("/sales"));
  expect(
    await within(screen.getByRole("main")).findByRole("heading", {
      name: "Sales Invoices",
    }),
  ).toBeInTheDocument();
  await user.keyboard("{Control>}k{/Control}");
  await user.type(
    screen.getByRole("combobox", { name: "Search Gintee" }),
    "Theme: dark",
  );
  await user.keyboard("{Enter}");
  await waitFor(() => expect(document.documentElement).toHaveClass("dark"));
  await user.click(screen.getByRole("button", { name: "Change language" }));
  expect(
    await screen.findByRole("menuitemradio", { name: "தமிழ்" }),
  ).toHaveAttribute("aria-disabled", "true");
  expect(screen.getByRole("menuitemradio", { name: "ಕನ್ನಡ" })).toHaveAttribute(
    "aria-disabled",
    "true",
  );
  await user.click(screen.getByRole("menuitemradio", { name: "हिन्दी" }));
  expect(
    await within(await screen.findByRole("main")).findByRole("heading", {
      name: "बिक्री चालान",
    }),
  ).toBeInTheDocument();
  act(() => useUIStore.getState().setPreferences({ theme: "system" }));
  await waitFor(() => expect(document.documentElement).not.toHaveClass("dark"));
});
it("returns the page scroll area to the top when navigating", async () => {
  const user = userEvent.setup();
  const router = mount();
  const page = await screen.findByRole("main");
  page.scrollTop = 350;

  await user.click(screen.getByRole("link", { name: "Skip to content" }));
  expect(page).toHaveFocus();
  expect(router.state.location.hash).toBe("");

  await act(() => router.navigate("/reports"));
  expect(
    await within(page).findByRole("heading", { name: "Accounting & Reports" }),
  ).toBeVisible();
  expect(page.scrollTop).toBe(0);
});

it("keeps the compact rail and dismisses the secondary pane on Escape or destination click", async () => {
  const original = window.matchMedia;
  const media = vi.spyOn(window, "matchMedia").mockImplementation((query) => ({
    ...original(query),
    matches: [
      "(max-width:768px)",
      "(width<=768px)",
      "(max-width:48rem)",
      "(width<=48rem)",
    ].includes(query.replace(/ /g, "")),
  }));
  try {
    const user = userEvent.setup();
    const router = mount("/");
    const header = within(await screen.findByRole("banner"));
    const toggle = header.getByRole("button", {
      name: /expand sidebar/i,
    });
    const rail = screen.getByRole("complementary", {
      name: "Primary navigation",
    });
    const pane = document.getElementById(toggle.getAttribute("aria-controls")!);
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(pane).toHaveAttribute("inert");
    await user.click(toggle);
    expect(pane).not.toHaveAttribute("inert");
    await user.keyboard("{Escape}");
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(pane).toHaveAttribute("inert");
    await user.click(toggle);
    await user.click(within(pane!).getByRole("link", { name: "Overview" }));
    expect(router.state.location.pathname).toBe("/");
    expect(toggle).toHaveAttribute("aria-expanded", "false");
    expect(pane).toHaveAttribute("inert");
    expect(rail).toBeVisible();
  } finally {
    media.mockRestore();
  }
});

it("shows application menus and navigates history from the header", async () => {
  const user = userEvent.setup();
  const router = mount();
  const header = within(await screen.findByRole("banner"));
  for (const name of ["File", "Edit", "View", "Help"]) {
    expect(header.getByText(name, { exact: true })).toBeVisible();
  }
  await act(() => router.navigate("/reports"));
  await user.click(header.getByRole("button", { name: /back/i }));
  await waitFor(() => expect(router.state.location.pathname).toBe("/"));
  await user.click(header.getByRole("button", { name: /forward/i }));
  await waitFor(() => expect(router.state.location.pathname).toBe("/reports"));
});

it("collapses and expands the secondary sidebar from the topbar", async () => {
  const user = userEvent.setup();
  mount();
  const header = within(await screen.findByRole("banner"));
  const toggle = header.getByRole("button", {
    name: "Collapse sidebar",
  });
  expect(toggle).toHaveAttribute("aria-expanded", "true");
  expect(
    screen.getByRole("complementary", { name: "Primary navigation" }),
  ).toBeInTheDocument();
  const pane = screen.getByRole("complementary", {
    name: "Workspace navigation",
  });
  expect(pane).not.toHaveAttribute("inert");
  expect(
    screen.getByRole("navigation", { name: "Dashboard menu" }),
  ).toBeInTheDocument();

  await user.click(toggle);
  expect(header.getByRole("button", { name: "Expand sidebar" })).toBe(
    toggle,
  );
  expect(toggle).toHaveFocus();
  expect(toggle).toHaveAttribute("aria-expanded", "false");
  expect(pane).toBeInTheDocument();
  expect(pane).toHaveAttribute("inert");
  expect(document.querySelector(".app-shell")).toHaveAttribute(
    "data-sidebar-open",
    "false",
  );
  expect(
    screen.getByRole("complementary", { name: "Primary navigation" }),
  ).toBeInTheDocument();

  await user.keyboard("{Enter}");
  expect(
    screen.getByRole("complementary", { name: "Workspace navigation" }),
  ).toBe(pane);
  expect(pane).not.toHaveAttribute("inert");
  expect(toggle).toHaveAttribute("aria-expanded", "true");
  expect(
    screen.getByRole("navigation", { name: "Dashboard menu" }),
  ).toBeInTheDocument();
});

it("shows business branding in the secondary sidebar and cycles and saves the theme from the topbar", async () => {
  const user = userEvent.setup();
  mount();
  const header = within(await screen.findByRole("banner"));
  const sidebar = within(
    screen.getByRole("complementary", { name: "Workspace navigation" }),
  );
  // The switcher is icon-only: the name lives in its accessible name and the
  // popover, not in visible header text. Profile data loads asynchronously.
  const switcher = await sidebar.findByRole("button", {
    name: /switch business/i,
  });
  await waitFor(() =>
    expect(switcher).toHaveAccessibleName(/Test Business/),
  );
  expect(sidebar.getByRole("img", { name: "Business logo" })).toHaveAttribute(
    "src",
    "data:image/png;base64,AA==",
  );
  const toggle = header.getByRole("button", { name: /Theme: System/ });
  expect(
    screen.getByRole("button", { name: /You.*account menu/ }),
  ).toHaveTextContent("OW");

  await user.click(toggle);
  expect(toggle).toHaveAccessibleName(/Theme: Light/);
  expect(screen.queryByRole("menu")).not.toBeInTheDocument();
  expect(document.documentElement).not.toHaveClass("dark");
  const storedPreferences = localStorage.getItem("billing-ui-preferences");
  expect(JSON.parse(storedPreferences ?? "null")).toMatchObject({
    state: { theme: "light" },
  });

  await user.click(toggle);
  expect(toggle).toHaveAccessibleName(/Theme: Dark/);
  expect(document.documentElement).toHaveClass("dark");
  await user.click(toggle);
  expect(toggle).toHaveAccessibleName(/Theme: System/);
});

it("changes the theme between light, dark, and system from the account menu", async () => {
  const user = userEvent.setup();
  mount();
  await within(await screen.findByRole("main")).findByRole("heading", {
    name: "Dashboard",
  });
  await user.click(screen.getByRole("button", { name: /You.*account menu/ }));
  (await screen.findByText("Theme")).focus();
  await user.keyboard("{ArrowRight}");
  await user.click(
    await screen.findByRole("menuitemradio", { name: "Dark" }),
  );
  expect(useUIStore.getState().theme).toBe("dark");
  expect(document.documentElement).toHaveClass("dark");

  await user.keyboard("{Escape}{Escape}");
  await user.click(screen.getByRole("button", { name: /You.*account menu/ }));
  (await screen.findByText("Theme")).focus();
  await user.keyboard("{ArrowRight}");
  await user.click(
    await screen.findByRole("menuitemradio", { name: "Light" }),
  );
  expect(useUIStore.getState().theme).toBe("light");
  expect(document.documentElement).not.toHaveClass("dark");
});

it("opens notifications from the topbar and the business profile from the sidebar", async () => {
  const user = userEvent.setup();
  const router = mount();
  await user.click(
    await screen.findByRole("button", { name: "Notifications" }),
  );
  await user.click(
    screen.getByRole("link", { name: "View all notifications" }),
  );
  expect(router.state.location.pathname).toBe("/notifications");
  expect(
    await screen.findByRole("heading", { name: "Notifications" }),
  ).toBeVisible();

  await user.click(
    screen.getByRole("button", { name: /Test Business.*switch business/i }),
  );
  expect(screen.getByRole("button", { name: "New Business" })).toBeDisabled();
  await user.click(screen.getByRole("link", { name: "Business Settings" }));
  expect(router.state.location.pathname).toBe("/settings");
  expect(router.state.location.search).toBe("?section=business-profile");
  expect(
    await screen.findByRole("heading", {
      name: "Business profile & invoice defaults",
    }),
  ).toBeVisible();
});

it("requires sign-in, preserves an existing workspace, and signs out from the account menu", async () => {
  const user = userEvent.setup();
  const businessMock = vi.mocked(invoke).getMockImplementation()!;
  const signedOut = { user: null, can_signup: false };
  let session: typeof signedOut | typeof signedIn = signedOut;
  vi.mocked(invoke).mockImplementation(async (command, args, options) => {
    if (command === "get_auth_session") return session;
    if (command === "auth_login") {
      const input = (args as { input: { username: string; password: string } })
        .input;
      if (
        input.username !== "owner" ||
        input.password !== "correct local password"
      ) {
        throw {
          code: "AUTH_INVALID_CREDENTIALS",
          message: "Incorrect username or password.",
        };
      }
      session = signedIn;
      return session;
    }
    if (command === "auth_logout") {
      session = signedOut;
      return session;
    }
    return businessMock(command, args, options);
  });
  const router = mount("/sales/new");
  expect(
    await screen.findByRole("heading", { name: "Sign in to Gintee" }),
  ).toBeInTheDocument();
  expect(router.state.location.pathname).toBe("/login");
  expect(
    screen.getByRole("link", { name: "Create new account" }),
  ).toHaveAttribute("href", "/signup");
  expect(invoke).not.toHaveBeenCalledWith(
    "get_setup_status",
    undefined,
    undefined,
  );

  await user.type(screen.getByLabelText("Username"), "owner");
  const password = screen.getByLabelText("Password");
  await user.type(password, "incorrect");
  const rememberMe = screen.getByRole("checkbox", { name: "Remember me" });
  expect(rememberMe).not.toBeChecked();
  await user.click(screen.getByRole("button", { name: "Sign in" }));
  expect(invoke).toHaveBeenCalledWith(
    "auth_login",
    { input: { username: "owner", password: "incorrect" }, rememberMe: false },
    undefined,
  );
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Incorrect username or password.",
  );
  await user.clear(password);
  await user.type(password, "correct local password");
  await user.click(rememberMe);
  await user.click(screen.getByRole("button", { name: "Sign in" }));
  expect(invoke).toHaveBeenCalledWith(
    "auth_login",
    {
      input: { username: "owner", password: "correct local password" },
      rememberMe: true,
    },
    undefined,
  );
  expect(
    await within(await screen.findByRole("main")).findByRole("heading", {
      name: "Dashboard",
    }),
  ).toBeInTheDocument();
  expect(router.state.location.pathname).toBe("/");

  await user.click(screen.getByRole("button", { name: /You.*account menu/ }));
  expect(
    await screen.findByRole("menuitem", { name: "Settings" }),
  ).toBeEnabled();
  expect(screen.getByRole("menuitem", { name: "Notifications" })).toBeEnabled();
  await user.click(screen.getByRole("menuitem", { name: "Log out" }));
  expect(
    await screen.findByRole("heading", { name: "Sign in to Gintee" }),
  ).toBeInTheDocument();
  expect(router.state.location.pathname).toBe("/login");
  expect(useUIStore.getState().activeBusinessId).toBeNull();
  expect(useUIStore.getState().activeFinancialYearId).toBeNull();
  expect(screen.queryByRole("navigation")).not.toBeInTheDocument();
  await act(() => router.navigate("/settings"));
  expect(router.state.location.pathname).toBe("/login");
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
  expect(
    screen.getByRole("navigation", { name: "App sections" }),
  ).toBeInTheDocument();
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
