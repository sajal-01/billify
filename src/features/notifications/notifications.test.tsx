// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter, Route, Routes } from "react-router";
import { beforeEach, expect, it, vi } from "vitest";

vi.hoisted(() => vi.stubGlobal("__BILLIFY_DEV__", true));

import { NotificationButton } from "./NotificationButton";
import { NotificationsPage } from "./NotificationsPage";
import { useNotificationState } from "./notification-state";

beforeEach(() => {
  useNotificationState.setState({ readIds: [], sentDemos: [] });
  useNotificationState.persist.clearStorage();
});

function renderNotifications() {
  const user = userEvent.setup();
  render(
    <MemoryRouter>
      <NotificationButton />
      <Routes>
        <Route path="/" element={<h1>Dashboard</h1>} />
        <Route path="/notifications" element={<NotificationsPage />} />
        <Route path="/sales" element={<h1>Sales</h1>} />
      </Routes>
    </MemoryRouter>,
  );
  return user;
}

it("shares read state between the popover, badge, and notifications route", async () => {
  const user = renderNotifications();
  const bell = screen.getByRole("button", { name: "Notifications (5 unread)" });
  expect(within(bell).getByText("+5")).toBeVisible();
  await user.click(bell);
  const popover = within(screen.getByRole("dialog", { name: "Notifications" }));
  expect(popover.getByRole("heading", { name: "Today" })).toBeVisible();
  expect(popover.getByRole("heading", { name: "Yesterday" })).toBeVisible();
  expect(popover.getAllByRole("listitem")).toHaveLength(5);

  await user.click(popover.getByRole("tab", { name: "Unread" }));
  await user.click(
    popover.getByRole("link", { name: /invoice ready to send/i }),
  );
  expect(await screen.findByRole("heading", { name: "Sales" })).toBeVisible();
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(bell).toHaveAccessibleName("Notifications (4 unread)");

  await user.click(bell);
  await user.click(
    screen.getByRole("link", { name: "View all notifications" }),
  );
  const page = within(screen.getByRole("region", { name: "Notifications" }));
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(page.getByRole("tab", { name: "All (5)" })).toBeVisible();
  expect(page.queryByRole("combobox")).not.toBeInTheDocument();
  expect(
    page.getByRole("link", { name: "Invoice ready to send, read" }),
  ).toHaveAttribute("href", "/sales");
  await user.click(page.getByRole("button", { name: "Mark all read" }));
  expect(bell).toHaveAccessibleName("Notifications");
  await user.click(page.getByRole("tab", { name: "Unread" }));
  expect(page.getByText("No unread notifications.")).toBeVisible();
});

it("filters the popover by category and marks every category read", async () => {
  const user = renderNotifications();
  const bell = screen.getByRole("button", { name: "Notifications (5 unread)" });
  await user.tab();
  expect(bell).toHaveFocus();
  await user.keyboard("{Enter}");
  const popover = within(screen.getByRole("dialog", { name: "Notifications" }));
  await user.selectOptions(
    popover.getByRole("combobox", { name: "Notification category" }),
    "inventory",
  );
  expect(popover.getAllByRole("listitem")).toHaveLength(1);
  expect(popover.getByText("Stock running low")).toBeVisible();
  await user.click(popover.getByRole("button", { name: "Mark all read" }));
  expect(bell).toHaveAccessibleName("Notifications");
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  expect(bell).toHaveFocus();
});

it("sends a demo and marks it read without navigating when its route is null", async () => {
  const user = renderNotifications();
  const bell = screen.getByRole("button", { name: "Notifications (5 unread)" });
  await user.click(bell);
  await user.click(
    screen.getByRole("link", { name: "View all notifications" }),
  );
  const page = within(screen.getByRole("region", { name: "Notifications" }));
  await user.click(
    page.getByRole("button", { name: "Send new notification" }),
  );
  expect(page.getByRole("tab", { name: "All (6)" })).toBeVisible();
  expect(bell).toHaveAccessibleName("Notifications (6 unread)");
  expect(localStorage.getItem("billify-demo-notifications")).toContain(
    "sentDemos",
  );
  await user.click(page.getByRole("tab", { name: "Unread" }));
  await user.click(
    page.getByRole("button", { name: "Test notification, unread" }),
  );
  expect(page.queryByText("Test notification")).not.toBeInTheDocument();
  expect(page.getByRole("tab", { name: "Unread" })).toHaveFocus();
  expect(bell).toHaveAccessibleName("Notifications (5 unread)");
});

it("rehydrates read IDs from local storage", async () => {
  const id = "demo-backup-complete";
  useNotificationState.getState().markRead(id);
  const saved = window.localStorage.getItem("billify-demo-notifications");
  expect(saved).toContain(id);
  useNotificationState.setState({ readIds: [] });
  window.localStorage.setItem("billify-demo-notifications", saved!);
  await act(async () => {
    await useNotificationState.persist.rehydrate();
  });
  renderNotifications();
  expect(
    screen.getByRole("button", { name: "Notifications (4 unread)" }),
  ).toBeVisible();
});
