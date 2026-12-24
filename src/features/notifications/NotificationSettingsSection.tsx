// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { BellRing } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { i18n as appI18n } from "@/lib/i18n";
import type { NotificationSettings } from "@/types/generated/bindings";
import {
  useNotificationSettingsSync,
  useSaveNotificationSettings,
} from "./api/notifications-api";
import {
  toastPositions,
  useToast,
  useToastStore,
  type ToastPosition,
} from "./toast-store";

const i18nProps = { i18n: appI18n };

function isPosition(value: string): value is ToastPosition {
  return (toastPositions as readonly string[]).includes(value);
}

function TestNotificationButton() {
  const { t } = useTranslation(undefined, i18nProps);
  const toast = useToast();
  return (
    <Button
      type="button"
      variant="outline"
      onClick={() =>
        toast.info({
          title: t("notifications.settings.testTitle"),
          body: t("notifications.settings.testBody"),
          persist: false,
        })
      }
    >
      <BellRing aria-hidden="true" />
      {t("notifications.settings.test")}
    </Button>
  );
}

export function NotificationSettingsSection() {
  const { t } = useTranslation(undefined, i18nProps);
  useNotificationSettingsSync();
  const saveMutation = useSaveNotificationSettings();

  const settings = useToastStore((state) => state.settings);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const save = async (next: NotificationSettings) => {
    const previous = useToastStore.getState().settings;
    useToastStore.getState().setSettings(next);
    setMessage(null);
    setError(null);
    try {
      await saveMutation.mutateAsync(next);
      setMessage(t("notifications.settings.saved"));
    } catch (err) {
      useToastStore.getState().setSettings(previous);
      setError(
        err instanceof Error && err.message
          ? err.message
          : t("notifications.settings.saveFailed"),
      );
    }
  };

  return (
    <section
      id="notifications"
      aria-labelledby="notifications-settings-heading"
      className="diagnostic max-w-3xl space-y-4"
    >
      <div>
        <h2 id="notifications-settings-heading" className="m-0">
          {t("notifications.settings.title")}
        </h2>
        <p className="m-0 mt-1 text-sm text-muted-foreground">
          {t("notifications.settings.description")}
        </p>
      </div>

      <div className="flex max-w-prose items-center justify-between gap-4">
        <div>
          <Label htmlFor="toast-enabled-switch">
            {t("notifications.settings.showToasts")}
          </Label>
          <p className="m-0 mt-1 text-xs text-muted-foreground">
            {t("notifications.settings.showToastsHint")}
          </p>
        </div>
        <Switch
          id="toast-enabled-switch"
          aria-label={t("notifications.settings.showToasts")}
          checked={settings.toast_enabled}
          disabled={saveMutation.isPending}
          onCheckedChange={(checked) =>
            void save({ ...settings, toast_enabled: checked })
          }
        />
      </div>

      <div className="max-w-prose">
        <Label htmlFor="toast-position-select">
          {t("notifications.settings.position")}
        </Label>
        <select
          id="toast-position-select"
          aria-label={t("notifications.settings.position")}
          value={settings.toast_position}
          disabled={saveMutation.isPending}
          onChange={(event) => {
            const value = event.target.value;
            if (isPosition(value)) {
              void save({ ...settings, toast_position: value });
            }
          }}
          className="mt-1 block min-h-10 w-full max-w-xs rounded-md border border-input bg-background px-3 py-2 text-sm"
        >
          {toastPositions.map((position) => (
            <option key={position} value={position}>
              {t(`notifications.settings.positions.${position}`)}
            </option>
          ))}
        </select>
      </div>

      {__BILLIFY_DEV__ && <TestNotificationButton />}

      {message && (
        <p role="status" className="m-0 text-sm text-success">
          {message}
        </p>
      )}
      {error && (
        <p role="alert" className="m-0 text-sm text-destructive">
          {error}
        </p>
      )}
    </section>
  );
}
