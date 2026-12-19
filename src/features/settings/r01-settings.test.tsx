// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import type { ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import {
  DevBadge,
  DeveloperSection,
  DevUpdateEndpointOverride,
} from "@/features/edition/DeveloperSection";
import { NotificationSettingsSection } from "@/features/notifications/NotificationSettingsSection";
import { ToastViewport } from "@/features/notifications/ToastViewport";
import { useToastStore } from "@/features/notifications/toast-store";
import { UpdatesSection } from "@/features/updates/components/UpdatesSection";
import { i18n } from "@/lib/i18n";
import type {
  NotificationSettings,
  UpdateStatusDto,
} from "@/types/generated/bindings";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

function downloadingStatus(percent: number): UpdateStatusDto {
  return {
    state: {
      state: "downloading",
      bytes: "14155776",
      total_bytes: "31457280",
      percent,
    },
    current_version: "1.2.3",
    last_checked: "2026-12-18T10:00:00Z",
    update: {
      version: "1.2.4",
      flag: "auto",
      title: "Security patch",
      description: "Keeps your data safe.",
      notes: "",
      pub_date: "2026-12-01T00:00:00Z",
      size_bytes: "31457280",
      min_supported_version: "1.0.0",
      kind: "full",
      i18n_hi_title: "सुरक्षा पैच",
      i18n_hi_description: "आपका डेटा सुरक्षित रखता है।",
    },
    update_required: false,
    auto_install: false,
    auto_install_at: null,
    channel: "production",
    edition: "free",
  };
}

let serverStatus: UpdateStatusDto;
let serverSettings: NotificationSettings;

beforeEach(() => {
  serverStatus = downloadingStatus(45);
  serverSettings = { toast_enabled: true, toast_position: "top-right" };
  useToastStore.getState().reset();
  vi.mocked(invoke).mockReset().mockImplementation(async (command, args) => {
    const payload = (args ?? {}) as Record<string, unknown>;
    switch (command) {
      case "edition_get":
        return {
          edition: "free",
          plan_name: "Offline",
          status: "active",
          source: "developer",
        };
      case "app_info":
        return {
          name: "Billify",
          version: "1.2.3",
          schema_version: 44,
          device_id: "device-test",
          platform: "windows",
          architecture: "x86_64",
          sqlite_version: "3.46.0",
          database_size_bytes: "4096",
          app_binary_size_bytes: "1048576",
        };
      case "update_status":
        return serverStatus;
      case "update_check":
        serverStatus = {
          ...serverStatus,
          state: { state: "ready" },
        };
        return serverStatus;
      case "update_install":
        return serverStatus;
      case "update_cancel_auto_install":
        return serverStatus;
      case "notification_settings_get":
        return serverSettings;
      case "notification_settings_set": {
        serverSettings = payload.settings as NotificationSettings;
        return serverSettings;
      }
      case "notifications_list":
        return [];
      case "notifications_push":
        return {
          id: "pushed-1",
          kind: "test",
          severity: "info",
          title: "Test notification",
          body: "This is how notifications appear on this device.",
          created: new Date().toISOString(),
          read: false,
          dismissed: false,
          dedupe_key: null,
          action: null,
        };
      default:
        return null;
    }
  });
});

function renderWithQuery(ui: ReactNode) {
  const client = new QueryClient({
    defaultOptions: {
      queries: { retry: false },
      mutations: { retry: false },
    },
  });
  return render(
    <QueryClientProvider client={client}>{ui}</QueryClientProvider>,
  );
}

describe("settings updates section", () => {
  it("shows live progress and checks only when the button is clicked", async () => {
    const user = userEvent.setup();
    renderWithQuery(<UpdatesSection />);
    const section = screen.getByRole("region", {
      name: "Software update",
    });
    expect(await within(section).findByText(/45%/)).toBeVisible();
    expect(within(section).getByText("Downloading")).toBeVisible();
    expect(within(section).getByText(/13\.5 MB of 30\.0 MB/)).toBeVisible();
    expect(within(section).getByText("1.2.3")).toBeVisible();
    const updateCheckCalls = () =>
      vi
        .mocked(invoke)
        .mock.calls.filter(([command]) => command === "update_check");
    expect(updateCheckCalls()).toHaveLength(0);

    await user.click(
      within(section).getByRole("button", { name: "Check for update" }),
    );
    await waitFor(() => expect(updateCheckCalls()).toHaveLength(1));
    expect(await within(section).findByText("Update ready to install")).toBeVisible();
  });

  it("shows install progress details in the same section", async () => {
    serverStatus = downloadingStatus(50);
    renderWithQuery(<UpdatesSection />);
    const section = screen.getByRole("region", {
      name: "Software update",
    });
    expect(
      await within(section).findByText("50% · 13.5 MB of 30.0 MB"),
    ).toBeVisible();
    expect(within(section).getByText("Verifying")).toBeVisible();
    expect(within(section).getByText("Installing")).toBeVisible();
  });
});

describe("settings notification section", () => {
  it("persists toast settings and sends a test notification", async () => {
    const user = userEvent.setup();
    renderWithQuery(
      <>
        <NotificationSettingsSection />
        <ToastViewport />
      </>,
    );
    await waitFor(() =>
      expect(useToastStore.getState().settings).toEqual({
        toast_enabled: true,
        toast_position: "top-right",
      }),
    );

    const toggle = screen.getByRole("switch", {
      name: "Show toast notifications",
    });
    await user.click(toggle);
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "notification_settings_set",
        {
          settings: { toast_enabled: false, toast_position: "top-right" },
          caller: null,
        },
        undefined,
      ),
    );
    expect(useToastStore.getState().settings.toast_enabled).toBe(false);

    await user.selectOptions(
      screen.getByRole("combobox", { name: "Toast position" }),
      "bottom-left",
    );
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "notification_settings_set",
        {
          settings: { toast_enabled: false, toast_position: "bottom-left" },
          caller: null,
        },
        undefined,
      ),
    );
    expect(useToastStore.getState().settings.toast_position).toBe(
      "bottom-left",
    );

    // Turn toasts back on so the test button shows a visible toast.
    await user.click(toggle);
    await waitFor(() =>
      expect(useToastStore.getState().settings.toast_enabled).toBe(true),
    );
    await user.click(
      screen.getByRole("button", { name: "Show test notification" }),
    );
    expect(await screen.findByText("Test notification")).toBeVisible();
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "notifications_push",
        expect.objectContaining({
          input: expect.objectContaining({ kind: "test" }),
          caller: null,
        }),
        undefined,
      ),
    );
  });
});

describe("production channel", () => {
  it("hides every developer-only section and badge", () => {
    expect(__BILLIFY_DEV__).toBe(false);
    const developer = render(<DeveloperSection />);
    expect(developer.container).toBeEmptyDOMElement();
    developer.unmount();
    const badge = render(<DevBadge />);
    expect(badge.container).toBeEmptyDOMElement();
    badge.unmount();
    const endpoint = render(<DevUpdateEndpointOverride />);
    expect(endpoint.container).toBeEmptyDOMElement();
  });
});

describe("i18n keys", () => {
  function lookup(bundle: unknown, path: string): unknown {
    return path.split(".").reduce<unknown>((current, part) => {
      if (typeof current !== "object" || current === null) return undefined;
      return (current as Record<string, unknown>)[part];
    }, bundle);
  }

  it("has English and Hindi strings for every new key", () => {
    const en = i18n.getResourceBundle("en", "translation");
    const hi = i18n.getResourceBundle("hi", "translation");
    const keys = [
      "edition.free",
      "edition.cloud",
      "edition.plan.offline",
      "edition.plan.active",
      "edition.source.developer",
      "notifications.heading",
      "notifications.markAllRead",
      "notifications.clearAll",
      "notifications.dismissItem",
      "notifications.settings.title",
      "notifications.settings.showToasts",
      "notifications.settings.position",
      "notifications.settings.test",
      "notifications.settings.positions.top-center",
      "notifications.settings.positions.bottom-center",
      "notifications.settings.positions.top-left",
      "notifications.settings.positions.bottom-left",
      "notifications.settings.positions.top-right",
      "notifications.settings.positions.bottom-right",
      "toasts.dismiss",
      "toasts.close",
      "updates.title",
      "updates.check",
      "updates.installAndRestart",
      "updates.flags.essential",
      "updates.flags.auto",
      "updates.flags.bugfix",
      "updates.flags.feature",
      "updates.header.available",
      "updates.header.ready",
      "updates.updateRequired.title",
      "updates.updateRequired.backupLink",
      "settings.about.title",
      "settings.about.buildProduction",
    ];
    for (const key of keys) {
      expect(typeof lookup(en, key), `en ${key}`).toBe("string");
      expect(typeof lookup(hi, key), `hi ${key}`).toBe("string");
      expect(String(lookup(en, key)).length).toBeGreaterThan(0);
      expect(String(lookup(hi, key)).length).toBeGreaterThan(0);
    }
    expect(lookup(hi, "edition.cloud")).toBe("क्लाउड");
    expect(lookup(hi, "notifications.settings.showToasts")).not.toBe(
      lookup(en, "notifications.settings.showToasts"),
    );
  });
});
