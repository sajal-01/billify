// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { DevUpdateEndpointOverride } from "@/features/edition/DeveloperSection";
import { useAppInfo } from "@/lib/ipc";
import { i18n as appI18n } from "@/lib/i18n";
import { useUpdateActions, useUpdateStatus } from "../api/updates-api";
import { AutomationSettings } from "./AutomationSettings";
import { UpdateDetails } from "./UpdateDetails";

const i18nProps = { i18n: appI18n };

export function UpdatesSection() {
  const { t } = useTranslation(undefined, i18nProps);
  const statusQuery = useUpdateStatus();
  const actions = useUpdateActions();
  const appInfo = useAppInfo();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const status = statusQuery.data ?? null;
  const phase = status?.state;
  const checking = busy || phase?.state === "checking";
  const currentVersion =
    status?.current_version || appInfo.data?.version || "";
  const lastChecked =
    status?.last_checked ||
    (phase?.state === "up_to_date" ? phase.last_checked : null) ||
    null;

  const run = async (operation: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await operation();
    } catch (err) {
      setError(
        err instanceof Error && err.message
          ? err.message
          : t("updates.error", { message: t("updates.updateRequired.installFailed") }),
      );
    } finally {
      setBusy(false);
    }
  };

  const showResult =
    status !== null &&
    (status.update !== null || status.state.state !== "idle");

  return (
    <section
      id="updates"
      aria-labelledby="updates-heading"
      className="diagnostic max-w-3xl space-y-4"
    >
      <div>
        <h2 id="updates-heading" className="m-0">
          {t("updates.title")}
        </h2>
        <p className="m-0 mt-1 text-sm text-muted-foreground">
          {t("updates.description")}
        </p>
      </div>

      <dl className="m-0 grid grid-cols-1 gap-2 text-sm sm:grid-cols-2">
        <div>
          <dt className="text-muted-foreground">
            {t("updates.currentVersion")}
          </dt>
          <dd className="m-0 font-medium tabular-nums">
            {currentVersion || "—"}
          </dd>
        </div>
        <div>
          <dt className="text-muted-foreground">
            {t("updates.lastChecked")}
          </dt>
          <dd className="m-0 font-medium tabular-nums">
            {lastChecked ?? t("updates.neverChecked")}
          </dd>
        </div>
      </dl>

      <Button
        type="button"
        variant="outline"
        disabled={checking}
        onClick={() => void run(actions.check)}
      >
        <RefreshCw aria-hidden="true" />
        {checking ? t("updates.checkingButton") : t("updates.check")}
      </Button>

      {error && (
        <p role="alert" className="m-0 text-sm text-destructive">
          {error}
        </p>
      )}

      {showResult && status && (
        <div className="rounded-lg border border-border bg-card p-4">
          <UpdateDetails
            status={status}
            busy={busy}
            errorMessage={null}
            onInstall={() => void run(phase?.state === "available" ? actions.download : actions.install)}
            onRetry={() => void run(actions.check)}
            onCancelAutoInstall={() =>
              void run(actions.cancelAutoInstall)
            }
          />
        </div>
      )}

      <AutomationSettings />

      {__BILLIFY_DEV__ ? <DevUpdateEndpointOverride /> : null}
    </section>
  );
}
