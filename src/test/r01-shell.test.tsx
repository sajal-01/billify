// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, expect, it, vi } from "vitest";
import { createMemoryRouter, RouterProvider } from "react-router";

import { routes } from "@/app/router/routes";
import { AppProviders } from "@/app/providers/AppProviders";
import { useNotificationState } from "@/features/notifications/notification-state";
import { useToastStore } from "@/features/notifications/toast-store";
import { useUIStore } from "@/stores/ui-store";
import type { UpdateStatusDto } from "@/types/generated/bindings";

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

let editionInfo: {
  edition: "free" | "cloud";
  plan_name: string;
  status: string;
  source: string;
};

function statusDto(overrides: Partial<UpdateStatusDto> = {}): UpdateStatusDto {
  return {
    state: { state: "available" },
    current_version: "1.2.3",
    last_checked: "2026-12-18T10:00:00Z",
    update: {
      version: "1.2.4",
      flag: "essential",
      title: "Important fix",
      description: "Fixes a critical issue.",
      notes: "",
      pub_date: "2026-12-01T00:00:00Z",
      size_bytes: "31457280",
      min_supported_version: "1.0.0",
      kind: "full",
      i18n_hi_title: "महत्वपूर्ण सुधार",
      i18n_hi_description: "गंभीर समस्या ठीक हुई।",
    },
    update_required: false,
    auto_install: false,
    auto_install_at: null,
    channel: "production",
    edition: editionInfo.edition,
    ...overrides,
  };
}

let updateStatus: UpdateStatusDto;

beforeEach(() => {
  useUIStore.setState({
    activeBusinessId: null,
    activeFinancialYearId: null,
    theme: "system",
    language: "en",
    paletteOpen: false,
    sidebarOpen: true,
  });
  useNotificationState.setState({
    readIds: [],
    sentDemos: [],
    dueNotifications: [],
    persisted: [],
  });
  useToastStore.getState().reset();
  editionInfo = {
    edition: "free",
    plan_name: "Offline",
    status: "active",
    source: "developer",
  };
  updateStatus = statusDto();
  getDashboard.mockReset().mockResolvedValue({
    status: "ok",
    data: {
      as_of: "2026-04-15",
      sales_month: "0.00",
      sales_fy: "0.00",
      receivables: "0.00",
      payables: "0.00",
      low_stock: "0",
      eligible_itc: "0.00",
      production_in_progress: "0",
      ledger_profit: "0.00",
      trend: [],
      recent_invoices: [],
    },
  });
  vi.mocked(invoke)
    .mockReset()
    .mockImplementation(async (command) => {
      switch (command) {
        case "get_auth_session":
          return signedIn;
        case "get_setup_status":
          return {
            is_complete: true,
            business_id: "biz-test",
            financial_year_id: "fy-test",
          };
        case "get_business_settings":
          return {
            profile: {
              id: "biz-test",
              legal_name: "Test Business Limited",
              trade_name: "Test Business",
              registration_type: "regular",
              state_code: "27",
              logo_data_url: null,
            },
            active_financial_year: { label: "2026–27" },
            document_series: [],
          };
        case "list_states":
          return [];
        case "app_info":
          return {
            name: "Billing test",
            version: "0.1.0",
            schema_version: 44,
            device_id: "device-test",
            platform: "windows",
            architecture: "x86_64",
            sqlite_version: "3.46.0",
            database_size_bytes: "4096",
            app_binary_size_bytes: "1048576",
          };
        case "edition_get":
          return editionInfo;
        case "update_status":
        case "update_check":
        case "update_download":
        case "update_install":
        case "update_cancel_auto_install":
        case "update_set_work_guard":
          return updateStatus;
        case "notification_settings_get":
          return { toast_enabled: true, toast_position: "top-right" };
        case "notifications_list":
        case "automation_activity":
        case "wally_recent_activity":
          return [];
        case "automation_status":
          return {
            online: false,
            connectivity: "disabled",
            launched_at: "2026-12-20T09:00:00Z",
            jobs: [],
          };
        case "notifications_push":
          return {
            id: "n-1",
            kind: "toast",
            severity: "info",
            title: "Hello",
            body: "World",
            created: new Date().toISOString(),
            read: false,
            dismissed: false,
            dedupe_key: null,
            action: null,
          };
        case "plugin:event|listen":
          return 1;
        case "plugin:event|unlisten":
          return null;
        case "get_backup_status":
          return {
            last_backup_at: null,
            warning: true,
            settings: { retention_count: 5, warning_days: 7 },
            native_dialogs: true,
            restore_pending: false,
            restore_failed: false,
          };
        case "get_backup_activity":
          return [];
        default:
          return { healthy: true };
      }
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

it("shows the version chip, Free plan line and available updates on Free", async () => {
  const user = userEvent.setup();
  mount("/");
  const header = within(await screen.findByRole("banner"));
  expect(await header.findByTestId("app-version-chip")).toHaveTextContent(
    "v0.1.0",
  );
  expect(screen.queryByText("DEV")).not.toBeInTheDocument();
  expect(
    await header.findByRole("button", { name: "New update available" }),
  ).toBeVisible();
  await user.click(screen.getByRole("button", { name: /account menu/ }));
  expect(await screen.findByText("Free · Offline")).toBeVisible();
});

it("shows the Cloud update button and developer plan line on Cloud", async () => {
  const user = userEvent.setup();
  editionInfo = {
    edition: "cloud",
    plan_name: "Active",
    status: "active",
    source: "developer",
  };
  updateStatus = statusDto({ edition: "cloud" });
  mount("/");
  const header = within(await screen.findByRole("banner"));
  const updateButton = await header.findByRole("button", {
    name: "New update available",
  });
  expect(updateButton).toBeVisible();
  await user.click(screen.getByRole("button", { name: /account menu/ }));
  expect(await screen.findByText("Cloud · Active (developer)")).toBeVisible();
});

it("shows the blocking Update required screen with install and backup access", async () => {
  const user = userEvent.setup();
  updateStatus = statusDto({
    update_required: true,
    state: { state: "available" },
  });
  const router = mount("/");
  expect(
    await screen.findByRole("heading", { name: "Update required" }),
  ).toBeVisible();
  await user.click(screen.getByRole("button", { name: "Download update" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith(
      "update_download",
      undefined,
      undefined,
    ),
  );

  const backupLink = screen.getByRole("link", {
    name: "Backup or export data",
  });
  expect(backupLink).toHaveAttribute("href", "/settings?section=data-backup");
  await user.click(backupLink);
  await waitFor(() => expect(router.state.location.pathname).toBe("/settings"));
  expect(router.state.location.search).toBe("?section=data-backup");
  expect(
    await screen.findByRole("button", { name: "Create manual backup" }),
  ).toBeVisible();
  expect(
    screen.queryByRole("heading", { name: "Update required" }),
  ).not.toBeInTheDocument();
  act(() => {
    router.navigate("/");
  });
  expect(
    await screen.findByRole("heading", { name: "Update required" }),
  ).toBeVisible();
});
