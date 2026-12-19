// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { editionKeys } from "@/features/edition/api/edition-api";
import { useUIStore } from "@/stores/ui-store";
import type {
  EditionInfo,
  UpdateFlag,
  UpdateInfoDto,
  UpdateStatusDto,
} from "@/types/generated/bindings";
import { updateKeys } from "@/features/updates/api/updates-api";
import { UpdateDetails } from "@/features/updates/components/UpdateDetails";
import { UpdateHeaderButton } from "@/features/updates/components/UpdateHeaderButton";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const cloudEdition: EditionInfo = {
  edition: "cloud",
  plan_name: "Active",
  status: "active",
  source: "developer",
};

const freeEdition: EditionInfo = {
  edition: "free",
  plan_name: "Offline",
  status: "active",
  source: "developer",
};

function updateInfo(overrides: Partial<UpdateInfoDto> = {}): UpdateInfoDto {
  return {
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
    ...overrides,
  };
}

function statusDto(
  overrides: Partial<UpdateStatusDto> = {},
): UpdateStatusDto {
  return {
    state: { state: "available" },
    current_version: "1.2.3",
    last_checked: "2026-12-18T10:00:00Z",
    update: updateInfo(),
    update_required: false,
    auto_install: false,
    auto_install_at: null,
    channel: "production",
    edition: "cloud",
    ...overrides,
  };
}

let currentStatus: UpdateStatusDto;
let currentEdition: EditionInfo;

beforeEach(() => {
  currentEdition = cloudEdition;
  currentStatus = statusDto();
  vi.mocked(invoke).mockReset().mockImplementation(async (command, args) => {
    const payload = (args ?? {}) as Record<string, unknown>;
    switch (command) {
      case "edition_get":
        return currentEdition;
      case "update_status":
      case "update_check":
        return currentStatus;
      case "update_install":
        currentStatus = statusDto({
          state: {
            state: "downloading",
            bytes: "15728640",
            total_bytes: "31457280",
            percent: 50,
          },
        });
        return currentStatus;
      case "update_cancel_auto_install":
        currentStatus = {
          ...currentStatus,
          auto_install: false,
          auto_install_at: null,
        };
        return currentStatus;
      case "update_set_work_guard":
        return currentStatus;
      case "notifications_list":
        return [];
      case "notification_settings_get":
        return { toast_enabled: true, toast_position: "top-right" };
      case "plugin:event|listen":
        return 1;
      case "plugin:event|unlisten":
        return null;
      default:
        void payload;
        return null;
    }
  });
  useUIStore.setState({ language: "en" });
});

afterEach(() => {
  useUIStore.setState({ language: "en" });
});

function renderWithCache(
  ui: ReactNode,
  options: {
    status?: UpdateStatusDto | null;
    edition?: EditionInfo | null;
  } = {},
) {
  const client = new QueryClient({
    defaultOptions: {
      queries: { retry: false },
      mutations: { retry: false },
    },
  });
  if (options.edition !== null) {
    currentEdition = options.edition ?? currentEdition;
    client.setQueryData(editionKeys.info(), currentEdition);
  }
  if (options.status !== null) {
    currentStatus = options.status ?? currentStatus;
    client.setQueryData(updateKeys.status(), currentStatus);
  }
  return render(
    <QueryClientProvider client={client}>{ui}</QueryClientProvider>,
  );
}

describe("header update button", () => {
  it("hides in the Free edition even when an update is available", () => {
    const view = renderWithCache(<UpdateHeaderButton />, {
      edition: freeEdition,
    });
    expect(view.container).toBeEmptyDOMElement();
  });

  it("appears only in active update states and colours by flag", () => {
    const activeStates: Array<{
      state: UpdateStatusDto["state"];
      name: RegExp;
    }> = [
      { state: { state: "available" }, name: /Update available: v1\.2\.4/ },
      {
        state: {
          state: "downloading",
          bytes: "15728640",
          total_bytes: "31457280",
          percent: 45,
        },
        name: /Downloading update 45%/,
      },
      { state: { state: "verifying" }, name: /Verifying update/ },
      { state: { state: "ready" }, name: /Update ready to install/ },
      { state: { state: "installing" }, name: /Installing update/ },
      { state: { state: "restarting" }, name: /Restarting/ },
    ];
    for (const entry of activeStates) {
      const status = statusDto({ state: entry.state });
      const view = renderWithCache(<UpdateHeaderButton />, { status });
      const button = screen.getByRole("button", { name: entry.name });
      expect(button).toBeVisible();
      expect(button).toHaveAttribute("title", button.getAttribute("aria-label"));
      view.unmount();
    }

    const inactiveStates: UpdateStatusDto["state"][] = [
      { state: "idle" },
      { state: "checking" },
      { state: "error", message: "Failed", retry: true },
      { state: "up_to_date", last_checked: "2026-12-18T10:00:00Z" },
    ];
    for (const state of inactiveStates) {
      const view = renderWithCache(<UpdateHeaderButton />, {
        status: statusDto({ state }),
      });
      expect(
        screen.queryByRole("button", { name: /update|downloading|verifying/i }),
      ).not.toBeInTheDocument();
      view.unmount();
    }

    const flags: Array<[UpdateFlag, string]> = [
      ["essential", "ring-red-600/60"],
      ["auto", "ring-blue-600/60"],
      ["bugfix", "ring-amber-500/70"],
      ["feature", "ring-emerald-600/60"],
    ];
    for (const [flag, ringClass] of flags) {
      const view = renderWithCache(<UpdateHeaderButton />, {
        status: statusDto({ update: updateInfo({ flag }) }),
      });
      const button = screen.getByRole("button", { name: /Update available/ });
      expect(button).toHaveAttribute("data-flag", flag);
      expect(button.className).toContain(ringClass);
      // Pulse is only enabled when reduced motion is not requested.
      expect(button.className).toContain("motion-safe:animate-pulse");
      expect(button.className).not.toMatch(/(^|\s)animate-pulse(\s|$)/);
      view.unmount();
    }
  });

  it("shows update details, size and release date in the panel", () => {
    renderWithCache(<UpdateHeaderButton />);
    fireEvent.click(screen.getByRole("button", { name: /Update available/ }));
    const panel = screen.getByRole("dialog", { name: "Update" });
    expect(panel).toHaveTextContent("Essential");
    expect(panel).toHaveTextContent("1.2.3 → 1.2.4");
    expect(panel).toHaveTextContent("Important fix");
    expect(panel).toHaveTextContent("Fixes a critical issue.");
    expect(panel).toHaveTextContent("30.0 MB");
    expect(panel).toHaveTextContent("2026-12-01");
  });

  it("closes the panel on Escape and outside click while the update continues", async () => {
    const user = userEvent.setup();
    renderWithCache(<UpdateHeaderButton />);
    const trigger = screen.getByRole("button", { name: /Update available/ });
    await user.click(trigger);
    expect(screen.getByRole("dialog", { name: "Update" })).toBeVisible();
    await user.keyboard("{Escape}");
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );

    await user.click(trigger);
    expect(screen.getByRole("dialog", { name: "Update" })).toBeVisible();
    await user.click(document.body);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    // The status cache still holds the update, so reopening shows it again.
    await user.click(trigger);
    expect(screen.getByRole("dialog", { name: "Update" })).toHaveTextContent(
      "Important fix",
    );
  });

  it("installs through Rust and shows progress in the panel", async () => {
    const user = userEvent.setup();
    renderWithCache(<UpdateHeaderButton />);
    await user.click(screen.getByRole("button", { name: /Update available/ }));
    const panel = screen.getByRole("dialog", { name: "Update" });
    await user.click(
      within(panel).getByRole("button", { name: "Install and restart" }),
    );
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "update_install",
        { caller: null },
        undefined,
      ),
    );
    await waitFor(() =>
      expect(within(panel).getByText("Downloading")).toBeVisible(),
    );
    await waitFor(() =>
      expect(
        within(panel).getByText("50% · 15.0 MB of 30.0 MB"),
      ).toBeVisible(),
    );
    expect(
      within(panel).getByText(/continues in the background/i),
    ).toBeVisible();
  });

  it("cancels an automatic install through Rust", async () => {
    const user = userEvent.setup();
    const autoAt = new Date(Date.now() + 60_000).toISOString();
    const status = statusDto({
      auto_install: true,
      auto_install_at: autoAt,
    });
    renderWithCache(<UpdateHeaderButton />, { status });
    await user.click(screen.getByRole("button", { name: /Update available/ }));
    expect(
      screen.getByText(/Installing automatically in/),
    ).toBeVisible();
    await user.click(
      screen.getByRole("button", { name: "Cancel automatic install" }),
    );
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith(
        "update_cancel_auto_install",
        { caller: null },
        undefined,
      ),
    );
  });
});

describe("update details", () => {
  it("shows the localised Hindi title and description when language is hi", () => {
    useUIStore.setState({ language: "hi" });
    render(
      <UpdateDetails
        status={statusDto()}
        onInstall={() => {}}
        onRetry={() => {}}
        onCancelAutoInstall={() => {}}
      />,
    );
    expect(screen.getByText("महत्वपूर्ण सुधार")).toBeVisible();
    expect(screen.getByText("गंभीर समस्या ठीक हुई।")).toBeVisible();
  });

  it("announces download progress only at 10 percent steps", () => {
    const downloading = (percent: number) =>
      statusDto({
        state: {
          state: "downloading",
          bytes: "14155776",
          total_bytes: "31457280",
          percent,
        },
      });
    const props = {
      onInstall: () => {},
      onRetry: () => {},
      onCancelAutoInstall: () => {},
    };
    const view = render(<UpdateDetails status={downloading(45)} {...props} />);
    const live = () =>
      view.container.querySelector('span[aria-live="polite"].sr-only')
        ?.textContent ?? "";
    expect(screen.getByText(/45%/)).toBeVisible();
    expect(screen.getByText(/13\.5 MB of 30\.0 MB/)).toBeVisible();
    expect(live()).toContain("40%");

    view.rerender(<UpdateDetails status={downloading(49)} {...props} />);
    expect(live()).toContain("40%");

    view.rerender(<UpdateDetails status={downloading(50)} {...props} />);
    expect(live()).toContain("50%");
  });

  it("shows an error with retry", async () => {
    const user = userEvent.setup();
    const retry = vi.fn();
    render(
      <UpdateDetails
        status={statusDto({
          state: { state: "error", message: "Network unavailable", retry: true },
        })}
        onInstall={() => {}}
        onRetry={retry}
        onCancelAutoInstall={() => {}}
      />,
    );
    expect(screen.getByRole("alert")).toHaveTextContent(
      "Network unavailable",
    );
    await user.click(screen.getByRole("button", { name: "Retry" }));
    expect(retry).toHaveBeenCalledTimes(1);
  });
});
