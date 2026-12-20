// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Button } from "@/components/ui/button";
import { i18n as appI18n } from "@/lib/i18n";
import { useUIStore } from "@/stores/ui-store";
import {
  formatSizeMb,
  resolveDownloadPercent,
  useUpdateActions,
  useUpdateStatus,
} from "../api/updates-api";
import {
  localizedUpdateDescription,
  localizedUpdateTitle,
} from "./UpdateDetails";
import { ConnectivityButton } from "./ConnectivityButton";

const i18nProps = { i18n: appI18n };

/** Full-screen blocking screen shown while the installed version is below the
 * manifest's minimum supported version. Backup and export stay reachable. */
export function UpdateRequiredScreen() {
  const { t, i18n } = useTranslation(undefined, i18nProps);
  const storeLanguage = useUIStore((state) => state.language);
  const language: "en" | "hi" =
    storeLanguage === "hi" || i18n.language === "hi" ? "hi" : "en";
  const statusQuery = useUpdateStatus();
  const actions = useUpdateActions();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const status = statusQuery.data;
  const update = status?.update;
  const phase = status?.state;

  const install = async () => {
    setBusy(true);
    setError(null);
    try {
      if (phase?.state === "ready") await actions.install();
      else if (phase?.state === "available") await actions.download();
      else await actions.check();
    } catch (err) {
      setError(
        err instanceof Error && err.message
          ? err.message
          : t("updates.updateRequired.installFailed"),
      );
    } finally {
      setBusy(false);
    }
  };

  let progressText: string | null = null;
  if (phase?.state === "downloading") {
    const percent = resolveDownloadPercent(
      phase.bytes,
      phase.total_bytes ?? update?.size_bytes ?? null,
      phase.percent,
    );
    progressText =
      percent !== null
        ? t("updates.downloading", { percent })
        : t("updates.header.downloadingGeneric");
  } else if (phase?.state === "verifying") {
    progressText = t("updates.verifying");
  } else if (phase?.state === "installing") {
    progressText = t("updates.installingState");
  } else if (phase?.state === "restarting") {
    progressText = t("updates.restarting");
  }

  const sizeMb = update ? formatSizeMb(update.size_bytes) : null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="update-required-heading"
      className="fixed inset-0 z-[200] flex items-center justify-center overflow-auto bg-background p-6"
    >
      <section className="w-full max-w-md space-y-4 rounded-xl border border-border bg-card p-6 text-card-foreground shadow-xl">
        <h1 id="update-required-heading" className="m-0 text-2xl font-semibold">
          {t("updates.updateRequired.title")}
        </h1>
        <p className="m-0 text-sm text-muted-foreground">
          {t("updates.updateRequired.body")}
        </p>
        {update && (
          <div className="space-y-1 rounded-lg border border-border p-3">
            <p className="m-0 font-mono text-xs tabular-nums">
              {status?.current_version} → {update.version}
            </p>
            <p className="m-0 text-sm font-semibold">
              {localizedUpdateTitle(update, language)}
            </p>
            <p className="m-0 text-xs/relaxed text-muted-foreground">
              {localizedUpdateDescription(update, language)}
            </p>
            {sizeMb && (
              <p className="m-0 text-xs text-muted-foreground">
                {t("updates.size", { size: sizeMb })}
              </p>
            )}
          </div>
        )}
        {progressText && (
          <p role="status" className="m-0 text-sm">
            {progressText}
          </p>
        )}
        {error && (
          <p role="alert" className="m-0 text-sm text-destructive">
            {error}
          </p>
        )}
        <div className="flex flex-wrap items-center gap-2">
          <ConnectivityButton />
          <Button
            type="button"
            disabled={busy || Boolean(progressText)}
            onClick={() => void install()}
          >
            {phase?.state === "ready"
              ? t("updates.header.ready")
              : phase?.state === "available"
                ? t("updates.downloadAction")
                : t("updates.check")}
          </Button>
          <Link
            to="/settings?section=data-backup"
            className="inline-flex min-h-9 items-center rounded-lg border border-border px-3 text-sm font-medium hover:bg-muted focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
          >
            {t("updates.updateRequired.backupLink")}
          </Link>
        </div>
      </section>
    </div>
  );
}
