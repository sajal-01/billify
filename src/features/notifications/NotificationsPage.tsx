// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { BellPlus } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { i18n as appI18n } from "@/lib/i18n";
import { NotificationFeed } from "./NotificationFeed";
import { useNotificationState } from "./notification-state";

const i18nProps = { i18n: appI18n };

export function NotificationsPage() {
  const { t } = useTranslation(undefined, i18nProps);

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
          {t("notifications.title")}
        </h1>
        <p className="text-sm text-muted-foreground sm:text-base">
          {t("notifications.subtitle")}
        </p>
      </div>
      <NotificationFeed
        heading={<h2 className="sr-only">{t("notifications.inbox")}</h2>}
        actions={__BILLIFY_DEV__ ? <DemoNotificationAction /> : undefined}
      />
    </section>
  );
}

function DemoNotificationAction() {
  const { t } = useTranslation(undefined, i18nProps);
  const sendDemo = useNotificationState((state) => state.sendDemo);
  const [sentCount, setSentCount] = useState(0);
  return (
    <>
      <Button
        type="button"
        variant="outline"
        onClick={() => {
          sendDemo?.();
          setSentCount((count) => count + 1);
        }}
      >
        <BellPlus aria-hidden="true" /> {t("notifications.sendNew")}
      </Button>
      <span role="status" className="sr-only">
        {sentCount > 0
          ? `${sentCount} notification${sentCount === 1 ? "" : "s"} sent.`
          : ""}
      </span>
    </>
  );
}
