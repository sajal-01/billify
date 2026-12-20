// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Check, Loader, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { i18n as appI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import { useUIStore } from "@/stores/ui-store";
import type {
  UpdateFlag,
  UpdateInfoDto,
  UpdateStatusDto,
} from "@/types/generated/bindings";
import {
  formatSizeMb,
  resolveDownloadPercent,
} from "@/features/updates/api/updates-api";

const i18nProps = { i18n: appI18n };

export function updateFlagBadgeClass(flag: UpdateFlag): string {
  switch (flag) {
    case "essential":
      return "border-red-600/50 bg-red-600/15 text-red-800 dark:text-red-200";
    case "auto":
      return "border-blue-600/50 bg-blue-600/15 text-blue-800 dark:text-blue-200";
    case "bugfix":
      return "border-amber-600/60 bg-amber-500/15 text-amber-900 dark:text-amber-200";
    case "feature":
      return "border-emerald-600/50 bg-emerald-600/15 text-emerald-800 dark:text-emerald-200";
  }
}

export function updateFlagDotClass(flag: UpdateFlag): string {
  switch (flag) {
    case "essential":
      return "bg-red-600";
    case "auto":
      return "bg-blue-600";
    case "bugfix":
      return "bg-amber-500";
    case "feature":
      return "bg-emerald-600";
  }
}

export function updateFlagRingClass(flag: UpdateFlag): string {
  switch (flag) {
    case "essential":
      return "ring-red-600/60";
    case "auto":
      return "ring-blue-600/60";
    case "bugfix":
      return "ring-amber-500/70";
    case "feature":
      return "ring-emerald-600/60";
  }
}

export function localizedUpdateTitle(
  update: UpdateInfoDto,
  language: "en" | "hi",
): string {
  const value =
    language === "hi" && update.i18n_hi_title
      ? update.i18n_hi_title
      : update.title;
  return value.slice(0, 120);
}

export function localizedUpdateDescription(
  update: UpdateInfoDto,
  language: "en" | "hi",
): string {
  const value =
    language === "hi" && update.i18n_hi_description
      ? update.i18n_hi_description
      : update.description;
  return value.slice(0, 600);
}

function formatCountdown(ms: number): string {
  const totalSeconds = Math.max(0, Math.ceil(ms / 1000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

function AutoInstallNotice({
  at,
  onCancel,
  busy,
}: {
  at: string;
  onCancel: () => void;
  busy?: boolean;
}) {
  const { t } = useTranslation(undefined, i18nProps);
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, []);
  const target = Date.parse(at);
  const remaining = Number.isFinite(target) ? Math.max(0, target - now) : null;
  return (
    <div
      data-auto-install="true"
      className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-blue-600/40 bg-blue-50 px-3 py-2 text-xs text-blue-950 dark:bg-blue-950/40 dark:text-blue-100"
    >
      <span>
        {remaining !== null
          ? t("updates.autoInstallIn", { time: formatCountdown(remaining) })
          : t("updates.autoInstallNotice", { time: at })}
      </span>
      <Button
        type="button"
        size="xs"
        variant="outline"
        disabled={busy}
        onClick={onCancel}
      >
        {t("updates.cancelAutoInstall")}
      </Button>
    </div>
  );
}

type StepState = "done" | "active" | "pending";

function StepRow({
  state,
  label,
  detail,
}: {
  state: StepState;
  label: string;
  detail?: string | null;
}) {
  return (
    <li
      data-step-state={state}
      aria-current={state === "active" ? "step" : undefined}
      className={cn(
        "flex items-start gap-2",
        state === "pending" && "text-muted-foreground",
      )}
    >
      <span
        className={cn(
          "mt-0.5 grid size-4 shrink-0 place-items-center rounded-full border",
          state === "done" && "border-emerald-600 bg-emerald-600 text-white",
          state === "active" && "border-primary text-primary",
          state === "pending" && "border-muted-foreground/40",
        )}
      >
        {state === "done" ? (
          <Check aria-hidden="true" className="size-3" />
        ) : state === "active" ? (
          <Loader
            aria-hidden="true"
            className="size-3 motion-safe:animate-spin"
          />
        ) : null}
      </span>
      <span className="min-w-0">
        <span className="block text-sm">{label}</span>
        {detail && (
          <span className="block text-xs text-muted-foreground">{detail}</span>
        )}
      </span>
    </li>
  );
}

export function UpdateDetails({
  status,
  onInstall,
  onRetry,
  onCancelAutoInstall,
  busy = false,
  errorMessage,
}: {
  status: UpdateStatusDto;
  onInstall: () => void;
  onRetry: () => void;
  onCancelAutoInstall: () => void;
  busy?: boolean;
  errorMessage?: string | null;
}) {
  const { t, i18n } = useTranslation(undefined, i18nProps);
  const storeLanguage = useUIStore((state) => state.language);
  const language: "en" | "hi" =
    storeLanguage === "hi" || i18n.language === "hi" ? "hi" : "en";
  const update = status.update;
  const phase = status.state;
  const isDownloading = phase.state === "downloading";
  const downloadPercent = isDownloading
    ? resolveDownloadPercent(
        phase.bytes,
        phase.total_bytes ?? update?.size_bytes ?? null,
        phase.percent,
      )
    : null;
  const bucket =
    downloadPercent === null
      ? null
      : Math.min(10, Math.floor(downloadPercent / 10));
  const [announcedBucket, setAnnouncedBucket] = useState<number | null>(bucket);
  useEffect(() => {
    if (bucket === null) return;
    // eslint-disable-next-line react-hooks/set-state-in-effect -- live-region announcement only changes at 10% steps
    setAnnouncedBucket((previous) => (previous === bucket ? previous : bucket));
  }, [bucket]);

  const liveText =
    isDownloading && announcedBucket !== null
      ? t("updates.announceProgress", { percent: announcedBucket * 10 })
      : "";

  const sizeMb = update ? formatSizeMb(update.size_bytes) : null;
  const title = update ? localizedUpdateTitle(update, language) : "";
  const description = update
    ? localizedUpdateDescription(update, language)
    : "";

  const showSteps =
    phase.state === "downloading" ||
    phase.state === "verifying" ||
    phase.state === "ready" ||
    phase.state === "installing" ||
    phase.state === "restarting";

  const stepDownloading: StepState =
    phase.state === "downloading" ? "active" : showSteps ? "done" : "pending";
  const stepVerifying: StepState =
    phase.state === "verifying"
      ? "active"
      : phase.state === "ready" ||
          phase.state === "installing" ||
          phase.state === "restarting"
        ? "done"
        : "pending";
  const stepInstalling: StepState =
    phase.state === "installing"
      ? "active"
      : phase.state === "restarting"
        ? "done"
        : "pending";

  let downloadDetail: string | null = null;
  if (isDownloading) {
    const doneMb = formatSizeMb(phase.bytes);
    const totalSource = phase.total_bytes ?? update?.size_bytes ?? null;
    const totalMb = formatSizeMb(totalSource);
    const doneLabel = doneMb ? `${doneMb} MB` : null;
    const totalLabel = totalMb ? `${totalMb} MB` : null;
    if (downloadPercent !== null && doneLabel && totalLabel) {
      downloadDetail = t("updates.downloadProgress", {
        percent: downloadPercent,
        done: doneLabel,
        total: totalLabel,
      });
    } else if (doneLabel) {
      downloadDetail = t("updates.downloadProgressNoTotal", {
        done: doneLabel,
      });
    }
  }

  return (
    <div className="space-y-3">
      <span className="sr-only" aria-live="polite" aria-atomic="true">
        {liveText}
      </span>

      {update && (
        <div className="space-y-2">
          <div className="flex flex-wrap items-center gap-2">
            <span
              data-flag={update.flag}
              className={cn(
                "inline-flex items-center rounded-full border px-2 py-0.5 text-[11px] font-semibold",
                updateFlagBadgeClass(update.flag),
              )}
            >
              {t(`updates.flags.${update.flag}`)}
            </span>
            <span className="font-mono text-xs font-medium tabular-nums">
              {status.current_version} → {update.version}
            </span>
          </div>
          <h3 className="m-0 text-sm font-semibold">{title}</h3>
          {description && (
            <p className="m-0 text-xs/relaxed text-muted-foreground">
              {description}
            </p>
          )}
          <p className="m-0 flex flex-wrap gap-x-3 gap-y-1 text-xs text-muted-foreground">
            {sizeMb && <span>{t("updates.size", { size: sizeMb })}</span>}
            {update.pub_date && (
              <span>
                {t("updates.releaseDate", {
                  date: update.pub_date.slice(0, 10),
                })}
              </span>
            )}
          </p>
        </div>
      )}

      {status.auto_install && status.auto_install_at && (
        <AutoInstallNotice
          at={status.auto_install_at}
          onCancel={onCancelAutoInstall}
          busy={busy}
        />
      )}

      {phase.state === "checking" && (
        <p role="status" className="m-0 flex items-center gap-2 text-sm">
          <Loader
            aria-hidden="true"
            className="size-4 motion-safe:animate-spin"
          />
          {t("updates.checking")}
        </p>
      )}

      {phase.state === "up_to_date" && (
        <p role="status" className="m-0 text-sm">
          {t("updates.upToDate")}
        </p>
      )}

      {phase.state === "ready" && (
        <p role="status" className="m-0 text-sm">
          {t("updates.ready")}
        </p>
      )}
      {phase.state === "installing" && (
        <p role="status" className="m-0 text-sm">
          {t("updates.installingState")}
        </p>
      )}
      {phase.state === "restarting" && (
        <p role="status" className="m-0 text-sm">
          {t("updates.restarting")}
        </p>
      )}

      {phase.state === "error" && (
        <div
          role="alert"
          className="space-y-2 rounded-lg border border-red-600/50 bg-red-50 px-3 py-2 text-sm text-red-900 dark:bg-red-950/40 dark:text-red-100"
        >
          <p className="m-0">
            {t("updates.error", { message: phase.message })}
          </p>
          <Button type="button" size="sm" variant="outline" onClick={onRetry}>
            <RefreshCw aria-hidden="true" /> {t("updates.retry")}
          </Button>
        </div>
      )}

      {errorMessage && (
        <p role="alert" className="m-0 text-xs text-destructive">
          {errorMessage}
        </p>
      )}

      {showSteps && (
        <div className="space-y-2">
          <ol
            aria-label={t("updates.progressLabel")}
            className="m-0 list-none space-y-1.5 p-0"
          >
            <StepRow
              state={stepDownloading}
              label={t("updates.steps.downloading")}
              detail={downloadDetail}
            />
            <StepRow
              state={stepVerifying}
              label={t("updates.steps.verifying")}
            />
            <StepRow
              state={stepInstalling}
              label={t("updates.steps.installing")}
            />
          </ol>
          {(phase.state === "downloading" ||
            phase.state === "verifying" ||
            phase.state === "installing" ||
            phase.state === "restarting") && (
            <p className="m-0 text-xs text-muted-foreground">
              {t("updates.continuesInBackground")}
            </p>
          )}
        </div>
      )}

      {(phase.state === "available" || phase.state === "ready") && update && (
        <Button type="button" size="sm" disabled={busy} onClick={onInstall}>
          {phase.state === "available"
            ? t("updates.downloadAction")
            : t("updates.header.ready")}
        </Button>
      )}
    </div>
  );
}
