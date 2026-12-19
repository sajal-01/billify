// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { MemoryRouter, Route, Routes } from "react-router";
import { beforeEach, expect, it, vi } from "vitest";

import type { NotificationDto } from "@/types/generated/bindings";
import { NotificationButton } from "./NotificationButton";
import { NotificationsPage } from "./NotificationsPage";
import {
  getNotifications,
  loadPersistedNotifications,
  persistedNotificationRoute,
  useNotificationState,
} from "./notification-state";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

function dto(overrides: Partial<NotificationDto> = {}): NotificationDto {
  return {
    id: "n1",
    kind: "update",
    severity: "info",
    title: "Update available",
    body: "Version 1.2.4 is ready.",
    created: new Date().toISOString(),
    read: false,
    dismissed: false,
    dedupe_key: null,
    action: "open_update_panel",
    ...overrides,
  };
}

let serverNotifications: NotificationDto[] = [];

beforeEach(() => {
  useNotificationState.setState({
    readIds: [],
    sentDemos: [],
    dueNotifications: [],
    persisted: [],
  });
  useNotificationState.persist.clearStorage();
  serverNotifications = [
    dto({ id: "n1", title: "Update available", action: "open_update_panel" }),
    dto({
      id: "n2",
      title: "Backup finished",
      action: "open_data_backup",
      read: true,
      severity: "success",
    }),
  ];
  vi.mocked(invoke).mockReset().mockImplementation(async (command, args) => {
    const payload = (args ?? {}) as Record<string, unknown>;
    switch (command) {
      case "notifications_list": {
        const includeDismissed = payload.includeDismissed === true;
        return serverNotifications.filter(
          (item) => includeDismissed || !item.dismissed,
        );
      }
      case "notifications_mark_read": {
        const id = String(payload.id);
        serverNotifications = serverNotifications.map((item) =>
          item.id === id ? { ...item, read: true } : item,
        );
        return null;
      }
      case "notifications_mark_all_read": {
        serverNotifications = serverNotifications.map((item) => ({
          ...item,
          read: true,
        }));
        return serverNotifications.length;
      }
      case "notifications_dismiss": {
        const id = String(payload.id);
        serverNotifications = serverNotifications.map((item) =>
          item.id === id ? { ...item, dismissed: true } : item,
        );
        return null;
      }
      case "notifications_clear": {
        const count = serverNotifications.length;
        serverNotifications = [];
        return count;
      }
      default:
        return null;
    }
  });
});

function renderCenter() {
  const user = userEvent.setup();
  render(
    <MemoryRouter>
      <NotificationButton />
      <Routes>
        <Route path="/" element={<h1>Dashboard</h1>} />
        <Route path="/notifications" element={<NotificationsPage />} />
        <Route path="/settings" element={<h1>Settings</h1>} />
      </Routes>
    </MemoryRouter>,
  );
  return user;
}

it("maps persisted actions to safe routes", () => {
  expect(persistedNotificationRoute("open_update_panel")).toBe(
    "/settings?section=updates",
  );
  expect(persistedNotificationRoute("open_updates_settings")).toBe(
    "/settings?section=updates",
  );
  expect(persistedNotificationRoute("open_data_backup")).toBe(
    "/settings?section=data-backup",
  );
  expect(persistedNotificationRoute("open_notifications")).toBe(
    "/notifications",
  );
  expect(persistedNotificationRoute("https://evil.example")).toBeNull();
  expect(persistedNotificationRoute(null)).toBeNull();
});

it("merges persisted items into the feed ahead of demo items", () => {
  const items = getNotifications([], [], [
    dto({ id: "a", title: "Persisted A", created: new Date().toISOString() }),
    dto({
      id: "b",
      title: "Dismissed",
      dismissed: true,
      created: new Date().toISOString(),
    }),
  ]);
  expect(items[0]).toMatchObject({
    id: "persisted:a",
    category: "system",
    title: "Persisted A",
    description: "Version 1.2.4 is ready.",
    route: "/settings?section=updates",
  });
  expect(items.some((item) => item.title === "Dismissed")).toBe(false);
});

it("loads persisted notifications and includes unread items in the bell count", async () => {
  await act(async () => {
    await loadPersistedNotifications();
  });
  expect(useNotificationState.getState().persisted).toHaveLength(2);
  const user = renderCenter();
  const bell = screen.getByRole("button", {
    name: "Notifications (6 unread)",
  });
  expect(within(bell).getByText("+6")).toBeVisible();
  await user.click(bell);
  const popover = within(screen.getByRole("dialog", { name: "Notifications" }));
  expect(popover.getByText("Update available")).toBeVisible();
  expect(
    popover.getByRole("link", { name: "Update available, unread" }),
  ).toHaveAttribute("href", "/settings?section=updates");
  expect(
    popover.getByRole("link", { name: "Backup finished, read" }),
  ).toHaveAttribute("href", "/settings?section=data-backup");
  expect(
    popover.getByRole("button", { name: "Dismiss Update available" }),
  ).toBeVisible();
});

it("marks a persisted item read through Rust and updates the count", async () => {
  await act(async () => {
    await loadPersistedNotifications();
  });
  const user = renderCenter();
  const bell = screen.getByRole("button", {
    name: "Notifications (6 unread)",
  });
  await user.click(bell);
  await user.click(
    screen.getByRole("link", { name: "Update available, unread" }),
  );
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith(
      "notifications_mark_read",
      { id: "n1", caller: null },
      undefined,
    ),
  );
  expect(await screen.findByRole("heading", { name: "Settings" })).toBeVisible();
  expect(bell).toHaveAccessibleName("Notifications (5 unread)");
});

it("dismisses a persisted item and clears all persisted items", async () => {
  await act(async () => {
    await loadPersistedNotifications();
  });
  const user = renderCenter();
  const bell = screen.getByRole("button", {
    name: "Notifications (6 unread)",
  });
  await user.click(bell);
  await user.click(
    screen.getByRole("button", { name: "Dismiss Update available" }),
  );
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith(
      "notifications_dismiss",
      { id: "n1", caller: null },
      undefined,
    ),
  );
  expect(
    screen.queryByRole("link", { name: /Update available/ }),
  ).not.toBeInTheDocument();
  expect(bell).toHaveAccessibleName("Notifications (5 unread)");

  await user.click(
    screen.getByRole("link", { name: "View all notifications" }),
  );
  const page = within(screen.getByRole("region", { name: "Notifications" }));
  await user.click(page.getByRole("button", { name: "Clear all" }));
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith(
      "notifications_clear",
      { caller: null },
      undefined,
    ),
  );
  expect(useNotificationState.getState().persisted).toHaveLength(0);
  expect(page.getByRole("tab", { name: "All (5)" })).toBeVisible();
});

it("marks all persisted items read with the existing mark-all-read action", async () => {
  await act(async () => {
    await loadPersistedNotifications();
  });
  const user = renderCenter();
  const bell = screen.getByRole("button", {
    name: "Notifications (6 unread)",
  });
  await user.click(bell);
  await user.click(
    screen.getByRole("button", { name: "Mark all read" }),
  );
  await waitFor(() =>
    expect(invoke).toHaveBeenCalledWith(
      "notifications_mark_all_read",
      { caller: null },
      undefined,
    ),
  );
  expect(bell).toHaveAccessibleName("Notifications");
});
