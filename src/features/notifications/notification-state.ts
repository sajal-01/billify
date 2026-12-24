// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { create } from "zustand";
import { persist } from "zustand/middleware";
import { unwrapCommand } from "@/lib/ipc";
import {
  commands,
  type NotificationDto,
  type NotificationInput,
  type NotificationSeverity,
} from "@/types/generated/bindings";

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

const persistedActionRoutes: Record<string, `/${string}`> = {
  open_update_panel: "/settings?section=updates",
  open_updates_settings: "/settings?section=updates",
  open_data_backup: "/settings?section=data-backup",
  open_notifications: "/notifications",
};

export function persistedNotificationRoute(
  action: string | null | undefined,
): `/${string}` | null {
  if (!action) return null;
  return persistedActionRoutes[action] ?? null;
}

const demoNotifications: readonly NotificationItem[] = __BILLIFY_DEV__
  ? [
      {
        id: "demo-invoice-ready",
        category: "sales",
        route: categoryRoutes.sales,
        day: "Today",
        title: "Invoice ready to send",
        description:
          "Sales invoice DEMO-1042 for Maple Traders is ready to share.",
        time: "10:45",
        clock: "10:45 AM",
      },
      {
        id: "demo-payment-received",
        category: "payments",
        route: categoryRoutes.payments,
        day: "Today",
        title: "Payment received",
        description:
          "A payment of ₹12,500 from Riverbend Supplies was recorded.",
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
        description:
          "Purchase bill DEMO-208 from Apex Wholesale is due in 3 days.",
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
    ]
  : [];

type SentDemo = { id: string; sentAt: number };

function dayLabel(date: Date, today: Date, yesterday: Date): string {
  return date.toDateString() === today.toDateString()
    ? "Today"
    : date.toDateString() === yesterday.toDateString()
      ? "Yesterday"
      : date.toLocaleDateString(undefined, { dateStyle: "medium" });
}

/** Map a persisted Rust notification into the existing feed shape. */
export function mapPersistedNotification(
  dto: NotificationDto,
  now: Date = new Date(),
): NotificationItem {
  const created = new Date(dto.created);
  const validDate = Number.isNaN(created.getTime()) ? now : created;
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  return {
    id: `persisted:${dto.id}`,
    category: "system",
    day: dayLabel(validDate, now, yesterday),
    route: persistedNotificationRoute(dto.action),
    title: dto.title,
    description: dto.body,
    time: validDate.toTimeString().slice(0, 5),
    clock: validDate.toLocaleTimeString(undefined, {
      hour: "numeric",
      minute: "2-digit",
    }),
  };
}

export function getNotifications(
  sentDemos: readonly SentDemo[],
  dueNotifications: readonly NotificationItem[] = [],
  persisted: readonly NotificationDto[] = [],
): NotificationItem[] {
  const today = new Date();
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  const older: NotificationItem[] = [];
  const recent: NotificationItem[] = [];
  if (__BILLIFY_DEV__)
    for (const { id, sentAt } of sentDemos) {
      const date = new Date(sentAt);
      const day = dayLabel(date, today, yesterday);
      const item: NotificationItem = {
        id,
        category: "system",
        day,
        route: categoryRoutes.system,
        title: "Test notification",
        description: "This notification was sent from the Notifications page.",
        time: date.toTimeString().slice(0, 5),
        clock: date.toLocaleTimeString(undefined, {
          hour: "numeric",
          minute: "2-digit",
        }),
      };
      (day === "Today" || day === "Yesterday" ? recent : older).push(item);
    }
  const persistedItems = persisted
    .filter((dto) => !dto.dismissed)
    .map((dto) => mapPersistedNotification(dto, today));
  const persistedToday = persistedItems.filter(({ day }) => day === "Today");
  const persistedYesterday = persistedItems.filter(
    ({ day }) => day === "Yesterday",
  );
  const persistedOlder = persistedItems.filter(
    ({ day }) => day !== "Today" && day !== "Yesterday",
  );
  const dueToday = dueNotifications.filter(({ day }) => day === "Today");
  const dueUpcoming = dueNotifications.filter(({ day }) => day !== "Today");
  return [
    ...dueToday,
    ...persistedToday,
    ...recent.filter(({ day }) => day === "Today"),
    ...demoNotifications.filter(({ day }) => day === "Today"),
    ...recent.filter(({ day }) => day === "Yesterday"),
    ...persistedYesterday,
    ...demoNotifications.filter(({ day }) => day === "Yesterday"),
    ...persistedOlder,
    ...older,
    ...dueUpcoming,
  ];
}

const severities: readonly NotificationSeverity[] = [
  "info",
  "success",
  "warning",
  "error",
];

export function isNotificationDto(value: unknown): value is NotificationDto {
  if (typeof value !== "object" || value === null) return false;
  const dto = value as Partial<NotificationDto>;
  return (
    typeof dto.id === "string" &&
    typeof dto.kind === "string" &&
    typeof dto.title === "string" &&
    typeof dto.body === "string" &&
    typeof dto.created === "string" &&
    typeof dto.read === "boolean" &&
    typeof dto.dismissed === "boolean" &&
    severities.includes(dto.severity as NotificationSeverity)
  );
}

function mergePersisted(
  current: readonly NotificationDto[],
  incoming: NotificationDto,
): NotificationDto[] {
  const exists = current.some((item) => item.id === incoming.id);
  return exists
    ? current.map((item) => (item.id === incoming.id ? incoming : item))
    : [incoming, ...current];
}

function persistedRawId(id: string): string | null {
  return id.startsWith("persisted:") ? id.slice("persisted:".length) : null;
}

type NotificationState = {
  readIds: string[];
  sentDemos: SentDemo[];
  /** B09: due-bill notifications computed once when the app opens (in memory). */
  dueNotifications: NotificationItem[];
  /** R01: persisted notifications loaded from Rust (in memory). */
  persisted: NotificationDto[];
  setDueNotifications: (items: NotificationItem[]) => void;
  setPersisted: (items: NotificationDto[]) => void;
  loadPersisted: () => Promise<void>;
  sendDemo?: () => void;
  markRead: (id: string) => void;
  markAllRead: () => void;
  dismiss: (id: string) => void;
  clear: () => void;
};

async function refreshPersisted(): Promise<void> {
  try {
    const raw = await unwrapCommand(commands.notificationsList(false));
    if (Array.isArray(raw)) {
      const items = raw
        .filter(isNotificationDto)
        .filter((item) => !item.dismissed);
      useNotificationState.setState({ persisted: items });
    }
  } catch {
    // Keep the optimistic local state when the backend is unavailable.
  }
}

async function syncThenRefresh(
  operation: () => Promise<unknown>,
): Promise<void> {
  try {
    await operation();
  } catch {
    // Mutations update local state optimistically; refresh still runs.
  }
  await refreshPersisted();
}

export const useNotificationState = create<NotificationState>()(
  persist(
    (set, get) => ({
      readIds: [],
      sentDemos: [],
      dueNotifications: [],
      persisted: [],
      setDueNotifications: (items: NotificationItem[]) =>
        set({ dueNotifications: items }),
      setPersisted: (items: NotificationDto[]) => set({ persisted: items }),
      loadPersisted: async () => {
        await refreshPersisted();
      },
      ...(__BILLIFY_DEV__
        ? {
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
          }
        : {}),
      markRead: (id: string) => {
        set((state) => ({
          readIds: state.readIds.includes(id)
            ? state.readIds
            : [...state.readIds, id],
          persisted: persistedRawId(id)
            ? state.persisted.map((item) =>
                item.id === persistedRawId(id) ? { ...item, read: true } : item,
              )
            : state.persisted,
        }));
        const raw = persistedRawId(id);
        if (raw) {
          void syncThenRefresh(() =>
            unwrapCommand(commands.notificationsMarkRead(raw, null)),
          );
        }
      },
      markAllRead: () => {
        const { sentDemos, dueNotifications, persisted } = get();
        set({
          readIds: [
            ...demoNotifications,
            ...(__BILLIFY_DEV__ ? sentDemos : []),
            ...dueNotifications,
          ]
            .map(({ id }) => id)
            .concat(persisted.map(({ id }) => `persisted:${id}`)),
          persisted: persisted.map((item) => ({ ...item, read: true })),
        });
        if (persisted.length > 0) {
          void syncThenRefresh(() =>
            unwrapCommand(commands.notificationsMarkAllRead(null)),
          );
        }
      },
      dismiss: (id: string) => {
        const raw = persistedRawId(id) ?? id;
        const existed = get().persisted.some((item) => item.id === raw);
        set((state) => ({
          persisted: state.persisted.filter((item) => item.id !== raw),
          readIds: state.readIds.filter(
            (readId) => readId !== `persisted:${raw}`,
          ),
        }));
        if (existed) {
          void syncThenRefresh(() =>
            unwrapCommand(commands.notificationsDismiss(raw, null)),
          );
        }
      },
      clear: () => {
        set((state) => ({
          persisted: [],
          readIds: state.readIds.filter(
            (readId) => !readId.startsWith("persisted:"),
          ),
        }));
        void syncThenRefresh(() =>
          unwrapCommand(commands.notificationsClear(null)),
        );
      },
    }),
    {
      name: "billify-demo-notifications",
      partialize: ({ readIds, sentDemos }) =>
        __BILLIFY_DEV__ ? { readIds, sentDemos } : { readIds },
    },
  ),
);

/** Load persisted notifications once and silently ignore missing IPC. */
export async function loadPersistedNotifications(): Promise<void> {
  await refreshPersisted();
}

/**
 * Persist a notification to the Rust notification center. Used by `useToast`
 * (always, so alerts still appear in the center when toasts are off).
 */
export async function pushPersistedNotification(
  input: NotificationInput,
): Promise<NotificationDto | null> {
  try {
    const raw = await unwrapCommand(commands.notificationsPush(input, null));
    const dto = isNotificationDto(raw) ? raw : null;
    if (dto) {
      useNotificationState.setState((state) => ({
        persisted: mergePersisted(state.persisted, dto),
      }));
    }
    try {
      const listed = await unwrapCommand(commands.notificationsList(false));
      if (Array.isArray(listed)) {
        const items = listed
          .filter(isNotificationDto)
          .filter((item) => !item.dismissed);
        const merged =
          dto && !items.some((item) => item.id === dto.id)
            ? [dto, ...items]
            : items;
        useNotificationState.setState({ persisted: merged });
      }
    } catch {
      // Keep the pushed item from the optimistic merge.
    }
    return dto;
  } catch {
    return null;
  }
}

export function countUnread(
  readIds: readonly string[],
  sentDemos: readonly SentDemo[],
  dueNotifications: readonly NotificationItem[] = [],
  persisted: readonly NotificationDto[] = [],
) {
  const computed = [
    ...dueNotifications,
    ...demoNotifications,
    ...(__BILLIFY_DEV__ ? sentDemos : []),
  ].filter(({ id }) => !readIds.includes(id)).length;
  const persistedUnread = persisted.filter(
    (item) =>
      !item.dismissed &&
      !item.read &&
      !readIds.includes(`persisted:${item.id}`),
  ).length;
  return computed + persistedUnread;
}

export function isNotificationRead(
  item: NotificationItem,
  readIds: readonly string[],
  persisted: readonly NotificationDto[] = [],
): boolean {
  if (readIds.includes(item.id)) return true;
  if (!item.id.startsWith("persisted:")) return false;
  const raw = persistedRawId(item.id);
  return persisted.some((dto) => dto.id === raw && dto.read);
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
    clock: input.overdue
      ? "Overdue"
      : input.daysUntilDue === 0
        ? "Today"
        : `${input.daysUntilDue}d`,
  };
}
