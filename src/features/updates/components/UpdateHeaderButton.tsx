// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Download, Info, Loader, RotateCw } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  Popover,
  PopoverContent,
  PopoverTitle,
  PopoverTrigger,
} from "@/components/ui/popover";
import { i18n as appI18n } from "@/lib/i18n";
import type { UpdateStatusDto } from "@/types/generated/bindings";
import {
  resolveDownloadPercent,
  useUpdateActions,
  useUpdateStatus,
} from "../api/updates-api";
import { useAutomationSession } from "./automation-controls";
import { UpdateDetails, updateFlagBadgeClass } from "./UpdateDetails";

const i18nProps = { i18n: appI18n };

export function isHeaderUpdateState(status: UpdateStatusDto | null): boolean {
  if (!status) return false;
  return (
    [
      "available",
      "downloading",
      "verifying",
      "ready",
      "installing",
      "restarting",
    ].includes(status.state.state) ||
    (status.state.state === "error" && Boolean(status.update))
  );
}

export function UpdateHeaderButton() {
  const { t } = useTranslation(undefined, i18nProps);
  const { isOwner } = useAutomationSession();
  const { data } = useUpdateStatus();
  const actions = useUpdateActions();
  const [details, setDetails] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  if (!data || !isHeaderUpdateState(data)) return null;

  const phase = data.state;
  const state = busy && phase.state === "available" ? "verifying" : phase.state;
  const actionable =
    phase.state === "available" ||
    phase.state === "ready" ||
    phase.state === "error";
  const percent =
    phase.state === "downloading"
      ? resolveDownloadPercent(
          phase.bytes,
          phase.total_bytes ?? data.update?.size_bytes,
          phase.percent,
        )
      : null;
  const label =
    state === "available"
      ? t("updates.header.availableGeneric")
      : state === "downloading"
        ? percent === null
          ? t("updates.header.downloadingGeneric")
          : t("updates.header.downloading", { percent })
        : state === "error"
          ? t("updates.retry")
          : t(`updates.header.${state}`);
  const operation =
    phase.state === "ready"
      ? actions.install
      : phase.state === "available"
        ? actions.download
        : actions.check;
  const Icon =
    state === "ready" ? RotateCw : actionable && !busy ? Download : Loader;
  const flag = data.update?.flag ?? "feature";

  async function run(action: () => Promise<unknown>) {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (cause) {
      setError(
        cause instanceof Error
          ? cause.message
          : t("updates.updateRequired.installFailed"),
      );
      setDetails(true);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="flex min-w-0 shrink-0 items-center gap-0.5">
      <Button
        type="button"
        size="xs"
        variant="outline"
        data-state={state}
        data-flag={flag}
        aria-label={label}
        title={
          data.update?.version ? `${label} · v${data.update.version}` : label
        }
        disabled={!isOwner || busy || !actionable}
        className={`rounded-full ${updateFlagBadgeClass(flag)}`}
        onClick={() => void run(operation)}
      >
        <Icon
          aria-hidden="true"
          data-icon="inline-start"
          className={
            state === "verifying" || state === "downloading"
              ? "motion-safe:animate-spin"
              : undefined
          }
        />
        <span className="truncate">{label}</span>
      </Button>
      <span className="sr-only" role="status">
        {state === "downloading"
          ? t("updates.header.downloadingGeneric")
          : label}
      </span>
      <Popover open={details} onOpenChange={setDetails}>
        <PopoverTrigger
          render={<Button type="button" size="icon-xs" variant="ghost" className="chrome-action chrome-action-icon" />}
          aria-label={t("updates.openDetails")}
        >
          <Info aria-hidden="true" />
        </PopoverTrigger>
        <PopoverContent
          align="end"
          sideOffset={8}
          className="w-[min(360px,calc(100vw-16px))]"
        >
          <PopoverTitle>{t("updates.panelTitle")}</PopoverTitle>
          <UpdateDetails
            status={data}
            busy={busy || !isOwner}
            errorMessage={error}
            onInstall={() => isOwner && void run(operation)}
            onRetry={() => isOwner && void run(actions.check)}
            onCancelAutoInstall={() =>
              isOwner && void run(actions.cancelAutoInstall)
            }
          />
        </PopoverContent>
      </Popover>
    </div>
  );
}
