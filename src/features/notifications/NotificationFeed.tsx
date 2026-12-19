// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Tabs } from "@base-ui/react/tabs";
import {
  Archive,
  Banknote,
  Bell,
  CheckCheck,
  Boxes,
  ReceiptText,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";
import { useId, useMemo, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { i18n as appI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import {
  countUnread,
  getNotifications,
  isNotificationRead,
  notificationCategories,
  useNotificationState,
  type NotificationCategory,
} from "./notification-state";

const i18nProps = { i18n: appI18n };

const categoryIcons = {
  sales: ReceiptText,
  payments: Banknote,
  inventory: Boxes,
  purchases: Archive,
  backups: ShieldCheck,
  system: Bell,
} satisfies Record<NotificationCategory, typeof ReceiptText>;

const filters = ["all", "unread"] as const;

export function NotificationFeed({
  compact = false,
  heading,
  actions,
  onNavigate,
}: {
  compact?: boolean;
  heading: ReactNode;
  actions?: ReactNode;
  onNavigate?: () => void;
}) {
  const { t } = useTranslation(undefined, i18nProps);
  const {
    readIds,
    sentDemos,
    dueNotifications,
    persisted,
    markRead,
    markAllRead,
    dismiss,
    clear,
  } = useNotificationState();
  const notifications = useMemo(
    () => getNotifications(sentDemos, dueNotifications, persisted),
    [sentDemos, dueNotifications, persisted],
  );
  const [category, setCategory] = useState("all");
  const unreadTab = useRef<HTMLButtonElement>(null);
  const feedId = useId();
  const hasUnread =
    countUnread(readIds, sentDemos, dueNotifications, persisted) > 0;
  const persistedIds = useMemo(
    () => new Set(persisted.map((item) => `persisted:${item.id}`)),
    [persisted],
  );
  const tabClass =
    "min-h-8 rounded-md px-3 py-1.5 text-sm font-medium text-muted-foreground hover:text-foreground focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring data-active:text-foreground";
  const muted = "text-muted-foreground";
  const border = compact
    ? "border-border"
    : "border-border dark:border-neutral-800";

  return (
    <div className={cn(compact ? "flex min-h-0 flex-col" : "text-foreground")}>
      <div
        className={cn(
          "flex flex-wrap items-center justify-between gap-x-4 gap-y-2 border-b px-5 py-3",
          !compact && "sm:px-7",
          border,
        )}
      >
        <div>
          {heading}
          {/*<p className={cn("m-0 text-xs", muted)}>Demo notifications</p>*/}
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            aria-disabled={!hasUnread}
            onClick={() => {
              if (hasUnread) markAllRead();
            }}
            className={cn(
              "inline-flex min-h-8 items-center gap-1.5 rounded-lg border-0 px-2 py-1 text-sm font-medium underline-offset-4 hover:underline focus-visible:outline-2 aria-disabled:cursor-default aria-disabled:no-underline aria-disabled:opacity-50",
              "text-foreground focus-visible:outline-ring",
              !compact && "bg-muted dark:bg-neutral-900",
            )}
          >
            <CheckCheck size={15} aria-hidden="true" />{" "}
            {t("notifications.markAllRead")}
          </button>
          <button
            type="button"
            disabled={persisted.length === 0}
            onClick={() => clear()}
            className={cn(
              "inline-flex min-h-8 items-center gap-1.5 rounded-lg border-0 px-2 py-1 text-sm font-medium underline-offset-4 hover:underline focus-visible:outline-2 disabled:cursor-default disabled:no-underline disabled:opacity-50",
              "text-foreground focus-visible:outline-ring",
              !compact && "bg-muted dark:bg-neutral-900",
            )}
          >
            <Trash2 size={15} aria-hidden="true" />{" "}
            {t("notifications.clearAll")}
          </button>
          {actions}
        </div>
      </div>
      <Tabs.Root
        defaultValue="all"
        orientation={compact ? "horizontal" : "vertical"}
        className={cn(
          compact
            ? "flex min-h-0 flex-col"
            : "grid items-start gap-5 p-5 sm:p-7 md:grid-cols-[minmax(8rem,16rem)_minmax(0,1fr)] md:gap-8",
        )}
      >
        <div
          className={cn(
            compact
              ? "flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-5 py-3"
              : "min-w-0",
            border,
          )}
        >
          <Tabs.List
            aria-label="Filter notifications by read status"
            className={cn(
              "gap-0.5 p-0.5",
              compact ? "inline-flex" : "flex flex-col",
            )}
          >
            <Tabs.Tab
              value="all"
              aria-label={
                compact
                  ? undefined
                  : `${t("notifications.all")} (${notifications.length})`
              }
              className={cn(
                tabClass,
                !compact && "flex justify-between text-start",
              )}
            >
              {t("notifications.all")}
              {!compact && (
                <span className="font-mono text-xs text-muted-foreground">
                  {notifications.length}
                </span>
              )}
            </Tabs.Tab>
            <Tabs.Tab
              value="unread"
              ref={unreadTab}
              className={cn(tabClass, !compact && "text-start")}
            >
              {t("notifications.unreadTab")}
            </Tabs.Tab>
          </Tabs.List>
          {compact && (
            <select
              aria-label={t("notifications.categoryLabel")}
              value={category}
              onChange={(event) => setCategory(event.currentTarget.value)}
              className="max-w-full rounded-lg border border-border bg-muted px-2 py-1.5 text-sm text-foreground focus-visible:outline-2 focus-visible:outline-ring"
            >
              <option value="all">{t("notifications.allCategories")}</option>
              {Object.keys(notificationCategories).map((value) => (
                <option value={value} key={value}>
                  {t(`notifications.categories.${value}`)}
                </option>
              ))}
            </select>
          )}
        </div>
        {filters.map((filter) => {
          const items = notifications.filter(
            (item) =>
              (category === "all" || item.category === category) &&
              (filter === "all" ||
                !isNotificationRead(item, readIds, persisted)),
          );

          return (
            <Tabs.Panel
              key={filter}
              value={filter}
              className={cn(
                "min-w-0 focus-visible:-outline-offset-2",
                compact
                  ? "min-h-0 overflow-y-auto overscroll-contain px-5 pt-3 pb-4 focus-visible:outline-ring"
                  : "overflow-hidden rounded-2xl border bg-card focus-visible:outline-ring dark:border-neutral-800 dark:bg-neutral-900",
              )}
            >
              {items.length === 0 ? (
                <p className={cn("px-2 py-6 text-center text-sm", muted)}>
                  {filter === "unread"
                    ? t("notifications.noUnread")
                    : t("notifications.noItems")}
                </p>
              ) : (
                <div
                  className={
                    compact ? "space-y-4" : "divide-y dark:divide-neutral-800"
                  }
                >
                  {Array.from(new Set(items.map((item) => item.day)), (day) => {
                    const group = items.filter((item) => item.day === day);
                    if (group.length === 0) return null;
                    return (
                      <div key={day}>
                        <h3
                          className={cn(
                            "m-0 font-mono text-xs tracking-wide uppercase",
                            compact
                              ? "px-0.5 py-2"
                              : "border-b bg-muted/30 px-5 py-3 dark:border-neutral-800 dark:bg-neutral-950/40",
                            muted,
                          )}
                        >
                          {day}
                        </h3>
                        <ul
                          className={cn(
                            "overflow-hidden",
                            !compact &&
                              "divide-y divide-border dark:divide-neutral-800",
                            border,
                          )}
                        >
                          {group.map((item) => {
                            const Icon = categoryIcons[item.category];
                            const read = isNotificationRead(
                              item,
                              readIds,
                              persisted,
                            );
                            const rowId = `${feedId}-${filter}-${item.id}`;
                            const isPersisted = persistedIds.has(item.id);
                            const rowProps = {
                              "aria-label": read
                                ? `${item.title}, read`
                                : `${item.title}, unread`,
                              "aria-describedby": `${rowId}-description ${rowId}-time`,
                              className: cn(
                                "flex w-full items-start gap-3 border-0 text-start focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring",
                                compact
                                  ? "rounded-lg px-1 py-3.5"
                                  : "rounded-none px-5 py-5",
                                item.route || !read
                                  ? "hover:bg-muted"
                                  : "cursor-default",
                                isPersisted && "flex-1",
                              ),
                            };
                            const content = (
                              <>
                                <span
                                  className={cn(
                                    "grid shrink-0 place-items-center rounded-lg",
                                    compact ? "size-9" : "size-10",
                                    item.category === "inventory"
                                      ? "bg-amber-500/15 text-amber-500"
                                      : item.category === "payments" ||
                                          item.category === "backups"
                                        ? "bg-emerald-500/15 text-emerald-500"
                                        : "bg-orange-500/15 text-orange-500",
                                  )}
                                >
                                  <Icon size={16} aria-hidden="true" />
                                </span>
                                <span className="min-w-0 flex-1">
                                  <span className="flex flex-wrap items-baseline justify-between gap-x-2">
                                    <span
                                      className={cn(
                                        "text-sm",
                                        read ? "font-medium" : "font-semibold",
                                      )}
                                    >
                                      {item.title}
                                      {!read && (
                                        <span
                                          aria-hidden="true"
                                          className={cn(
                                            "ms-1.5 inline-block size-1.5 rounded-full align-middle",
                                            "bg-primary",
                                          )}
                                        />
                                      )}
                                    </span>
                                    <time
                                      id={`${rowId}-time`}
                                      dateTime={item.time}
                                      className={cn(
                                        "shrink-0 text-xs tabular-nums",
                                        muted,
                                      )}
                                    >
                                      {item.clock}
                                    </time>
                                  </span>
                                  <span
                                    id={`${rowId}-description`}
                                    className={cn(
                                      "mt-0.5 block text-xs/relaxed",
                                      muted,
                                    )}
                                  >
                                    {item.description}
                                  </span>
                                </span>
                              </>
                            );
                            return (
                              <li
                                key={item.id}
                                className={cn(
                                  isPersisted && "flex items-start gap-1",
                                )}
                              >
                                {item.route ? (
                                  <Link
                                    {...rowProps}
                                    to={item.route}
                                    onClick={(event) => {
                                      if (
                                        event.defaultPrevented ||
                                        event.altKey ||
                                        event.ctrlKey ||
                                        event.metaKey ||
                                        event.shiftKey
                                      )
                                        return;
                                      if (!read) markRead(item.id);
                                      onNavigate?.();
                                    }}
                                  >
                                    {content}
                                  </Link>
                                ) : (
                                  <button
                                    {...rowProps}
                                    type="button"
                                    aria-disabled={read}
                                    tabIndex={read ? -1 : undefined}
                                    onClick={() => {
                                      if (read) return;
                                      if (filter === "unread")
                                        unreadTab.current?.focus();
                                      markRead(item.id);
                                    }}
                                  >
                                    {content}
                                  </button>
                                )}
                                {isPersisted && (
                                  <button
                                    type="button"
                                    aria-label={t("notifications.dismissItem", {
                                      title: item.title,
                                    })}
                                    title={t("notifications.dismissItem", {
                                      title: item.title,
                                    })}
                                    className="me-1 mt-3 inline-flex size-8 shrink-0 items-center justify-center rounded-md text-muted-foreground hover:bg-muted hover:text-foreground focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
                                    onClick={(event) => {
                                      event.preventDefault();
                                      event.stopPropagation();
                                      dismiss(item.id);
                                    }}
                                  >
                                    <X size={15} aria-hidden="true" />
                                  </button>
                                )}
                              </li>
                            );
                          })}
                        </ul>
                      </div>
                    );
                  })}
                </div>
              )}
            </Tabs.Panel>
          );
        })}
      </Tabs.Root>
    </div>
  );
}
