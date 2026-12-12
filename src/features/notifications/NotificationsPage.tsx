// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { BellPlus } from "lucide-react";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { NotificationFeed } from "./NotificationFeed";
import { useNotificationState } from "./notification-state";

export function NotificationsPage() {
  const sendDemo = useNotificationState((state) => state.sendDemo);
  const [sentCount, setSentCount] = useState(0);
  return (
    <section
      aria-labelledby="notifications-heading"
      className="mx-auto w-full border bg-background dark:border-neutral-800 dark:bg-neutral-950"
    >
      <div className="min-h-36 space-y-1.5 border-b px-5 pt-4 sm:min-h-44 sm:px-7 dark:border-neutral-800">
        <h1
          id="notifications-heading"
          className="m-0 text-3xl font-semibold tracking-tight sm:text-[2.75rem]"
        >
          Notifications
        </h1>
        <p className="text-sm text-muted-foreground sm:text-base">
          Everything that happened across your business, newest first.
        </p>
      </div>
      <NotificationFeed
        heading={<h2 className="sr-only">Inbox</h2>}
        actions={
          <>
            <Button
              type="button"
              variant="outline"
              onClick={() => {
                sendDemo();
                setSentCount((count) => count + 1);
              }}
            >
              <BellPlus aria-hidden="true" /> Send new notification
            </Button>
            <span role="status" className="sr-only">
              {sentCount > 0
                ? `${sentCount} notification${sentCount === 1 ? "" : "s"} sent.`
                : ""}
            </span>
          </>
        }
      />
    </section>
  );
}
