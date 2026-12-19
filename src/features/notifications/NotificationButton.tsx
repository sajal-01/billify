// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Popover } from "@base-ui/react/popover";
import { ArrowRight, Bell } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { i18n as appI18n } from "@/lib/i18n";
import { NotificationFeed } from "./NotificationFeed";
import { countUnread, useNotificationState } from "./notification-state";

const i18nProps = { i18n: appI18n };

export function NotificationButton() {
  const { t } = useTranslation(undefined, i18nProps);
  const unread = useNotificationState(
    ({ readIds, sentDemos, dueNotifications, persisted }) =>
      countUnread(readIds, sentDemos, dueNotifications, persisted),
  );
  const [open, setOpen] = useState(false);

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger
        aria-label={
          unread
            ? t("notifications.unreadAria", { count: unread })
            : t("notifications.ariaLabel")
        }
        title={t("notifications.ariaLabel")}
        className="relative inline-flex size-9 min-h-0 min-w-0 shrink-0 items-center justify-center rounded-xl border-0 bg-transparent p-0 text-[var(--chrome-fg)] hover:bg-[var(--chrome-hover)] focus-visible:outline-2 focus-visible:outline-[var(--chrome-fg)] aria-expanded:bg-[var(--chrome-selected)]"
      >
        <span className="relative inline-flex size-4" aria-hidden="true">
          <Bell size={16} />
          {unread > 0 && (
            <span className="pointer-events-none absolute -top-1.5 -right-2 min-w-4 rounded-full bg-red-700 px-0.5 text-center text-[9px]/3.5 font-bold text-white tabular-nums dark:bg-white dark:text-black">
              +{unread}
            </span>
          )}
        </span>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner
          align="end"
          sideOffset={8}
          collisionPadding={8}
          className="z-50"
        >
          <Popover.Popup className="flex max-h-[min(46.75rem,var(--available-height,90dvh))] w-[min(450px,calc(100vw-16px))] flex-col overflow-hidden rounded-[16px] border border-border bg-popover text-popover-foreground shadow-xl outline-none">
            <NotificationFeed
              compact
              onNavigate={() => setOpen(false)}
              heading={
                <Popover.Title className="font-heading text-base font-semibold">
                  {t("notifications.heading")}
                </Popover.Title>
              }
            />
            <Link
              to="/notifications"
              onClick={(event) => {
                if (
                  !event.defaultPrevented &&
                  !event.altKey &&
                  !event.ctrlKey &&
                  !event.metaKey &&
                  !event.shiftKey
                ) {
                  setOpen(false);
                }
              }}
              className="flex shrink-0 items-center justify-center gap-2 border-t border-border px-4 py-3 text-sm font-medium hover:bg-muted focus-visible:-outline-offset-2 focus-visible:outline-ring"
            >
              {t("notifications.viewAll")}{" "}
              <ArrowRight size={16} aria-hidden="true" />
            </Link>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
