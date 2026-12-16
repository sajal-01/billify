// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { create } from "zustand";
import { persist } from "zustand/middleware";

export const notificationCategories = {
  sales: "Sales",
  payments: "Payments",
  inventory: "Inventory",
  purchases: "Purchases",
  backups: "Backups",
  system: "System",
} as const;

export type NotificationCategory = keyof typeof notificationCategories;

const categoryRoutes = {
  sales: "/sales",
  payments: "/payments",
  inventory: "/inventory",
  purchases: "/purchases",
  backups: "/settings?section=data-backup",
  system: null,
} as const satisfies Record<NotificationCategory, `/${string}` | null>;

export type NotificationItem = {
  id: string;
  category: NotificationCategory;
  day: string;
  route: `/${string}` | null;
  title: string;
  description: string;
  time: string;
  clock: string;
};

const demoNotifications: readonly NotificationItem[] = [
  {
    id: "demo-invoice-ready",
    category: "sales",
    route: categoryRoutes.sales,
    day: "Today",
    title: "Invoice ready to send",
    description: "Sales invoice DEMO-1042 for Maple Traders is ready to share.",
    time: "10:45",
    clock: "10:45 AM",
  },
  {
    id: "demo-payment-received",
    category: "payments",
    route: categoryRoutes.payments,
    day: "Today",
    title: "Payment received",
    description: "A payment of ₹12,500 from Riverbend Supplies was recorded.",
    time: "09:20",
    clock: "9:20 AM",
  },
  {
    id: "demo-low-stock",
    category: "inventory",
    route: categoryRoutes.inventory,
    day: "Today",
    title: "Stock running low",
    description: "Packing tape has fallen below its reorder level.",
    time: "08:35",
    clock: "8:35 AM",
  },
  {
    id: "demo-purchase-due",
    category: "purchases",
    route: categoryRoutes.purchases,
    day: "Yesterday",
    title: "Purchase bill due soon",
    description: "Purchase bill DEMO-208 from Apex Wholesale is due in 3 days.",
    time: "16:15",
    clock: "4:15 PM",
  },
  {
    id: "demo-backup-complete",
    category: "backups",
    route: categoryRoutes.backups,
    day: "Yesterday",
    title: "Backup completed",
    description: "Your business data was backed up successfully.",
    time: "14:00",
    clock: "2:00 PM",
  },
];

type SentDemo = { id: string; sentAt: number };

export function getNotifications(
  sentDemos: readonly SentDemo[],
  dueNotifications: readonly NotificationItem[] = [],
): NotificationItem[] {
  const today = new Date();
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  const older: NotificationItem[] = [];
  const recent: NotificationItem[] = [];
  for (const { id, sentAt } of sentDemos) {
    const date = new Date(sentAt);
    const day =
      date.toDateString() === today.toDateString()
        ? "Today"
        : date.toDateString() === yesterday.toDateString()
          ? "Yesterday"
          : date.toLocaleDateString(undefined, { dateStyle: "medium" });
    const item: NotificationItem = {
      id,
      category: "system",
      day,
      route: categoryRoutes.system,
      title: "Test notification",
      description:
        "This notification was sent from the Notifications page.",
      time: date.toTimeString().slice(0, 5),
      clock: date.toLocaleTimeString(undefined, {
        hour: "numeric",
        minute: "2-digit",
      }),
    };
    (day === "Today" || day === "Yesterday" ? recent : older).push(item);
  }
  const dueToday = dueNotifications.filter(({ day }) => day === "Today");
  const dueUpcoming = dueNotifications.filter(({ day }) => day !== "Today");
  return [
    ...dueToday,
    ...recent.filter(({ day }) => day === "Today"),
    ...demoNotifications.filter(({ day }) => day === "Today"),
    ...recent.filter(({ day }) => day === "Yesterday"),
    ...demoNotifications.filter(({ day }) => day === "Yesterday"),
    ...older,
    ...dueUpcoming,
  ];
}

type NotificationState = {
  readIds: string[];
  sentDemos: SentDemo[];
  /** B09: due-bill notifications computed once when the app opens (in memory). */
  dueNotifications: NotificationItem[];
  setDueNotifications: (items: NotificationItem[]) => void;
  sendDemo: () => void;
  markRead: (id: string) => void;
  markAllRead: () => void;
};

export const useNotificationState = create<NotificationState>()(
  persist(
    (set) => ({
      readIds: [],
      sentDemos: [],
      dueNotifications: [],
      setDueNotifications: (items: NotificationItem[]) =>
        set({ dueNotifications: items }),
      sendDemo: () =>
        set((state) => {
          const sentAt = Date.now();
          return {
            sentDemos: [
              { id: `test-${sentAt}-${state.sentDemos.length}`, sentAt },
              ...state.sentDemos,
            ],
          };
        }),
      markRead: (id: string) =>
        set((state) => ({
          readIds: state.readIds.includes(id)
            ? state.readIds
            : [...state.readIds, id],
        })),
      markAllRead: () =>
        set(({ sentDemos, dueNotifications: due }) => ({
          readIds: [...demoNotifications, ...sentDemos, ...due].map(
            ({ id }) => id,
          ),
        })),
    }),
    {
      name: "billify-demo-notifications",
      partialize: ({ readIds, sentDemos }) => ({ readIds, sentDemos }),
    },
  ),
);

export function countUnread(
  readIds: readonly string[],
  sentDemos: readonly SentDemo[],
  dueNotifications: readonly NotificationItem[] = [],
) {
  return [...dueNotifications, ...demoNotifications, ...sentDemos].filter(
    ({ id }) => !readIds.includes(id),
  ).length;
}


/**
 * B09: converts due-bill results from Rust into notification items and merges
 * them ahead of the existing feed, newest urgency first. The caller passes
 * items already shaped from the command result; ids are prefixed `due:`.
 */
export function dueNotificationItem(input: {
  invoiceId: string;
  partyName: string;
  docNumber: string | null;
  dueDate: string;
  daysUntilDue: number;
  outstandingAmount: string;
  overdue: boolean;
  formattedAmount: string;
  language: "en" | "hi";
}): NotificationItem {
  const isHi = input.language === "hi";
  const title = input.overdue
    ? isHi
      ? "अतिदेय बिल"
      : "Overdue bill"
    : input.daysUntilDue === 0
      ? isHi
        ? "बिल आज देय है"
        : "Bill due today"
      : isHi
        ? `बिल ${input.daysUntilDue} दिन में देय`
        : `Bill due in ${input.daysUntilDue} day${input.daysUntilDue === 1 ? "" : "s"}`;
  const number = input.docNumber?.trim() || input.invoiceId;
  const description = isHi
    ? `${input.partyName} · ${number} · ${input.formattedAmount} · देय ${input.dueDate}`
    : `${input.partyName} · ${number} · ${input.formattedAmount} · due ${input.dueDate}`;
  return {
    id: `due:${input.invoiceId}`,
    category: "payments",
    day: input.overdue || input.daysUntilDue <= 1 ? "Today" : "Upcoming",
    route: "/reminders",
    title,
    description,
    time: "00:00",
    clock: input.overdue ? "Overdue" : input.daysUntilDue === 0 ? "Today" : `${input.daysUntilDue}d`,
  };
}