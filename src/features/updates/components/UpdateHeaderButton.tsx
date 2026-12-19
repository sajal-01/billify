// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Popover } from "@base-ui/react/popover";
import type { TFunction } from "i18next";
import { Download } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { i18n as appI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import { useEdition } from "@/features/edition/api/edition-api";
import type { UpdateStatusDto } from "@/types/generated/bindings";
import {
  resolveDownloadPercent,
  useUpdateActions,
  useUpdateStatus,
} from "../api/updates-api";
import {
  UpdateDetails,
  updateFlagDotClass,
  updateFlagRingClass,
} from "./UpdateDetails";

const i18nProps = { i18n: appI18n };

export function isHeaderUpdateState(status: UpdateStatusDto | null): boolean {
  if (!status) return false;
  return [
    "available",
    "downloading",
    "verifying",
    "ready",
    "installing",
    "restarting",
  ].includes(status.state.state);
}

function updateButtonLabel(status: UpdateStatusDto, t: TFunction): string {
  const phase = status.state;
  switch (phase.state) {
    case "available":
      return status.update?.version
        ? t("updates.header.available", { version: status.update.version })
        : t("updates.header.availableGeneric");
    case "downloading": {
      const percent = resolveDownloadPercent(
        phase.bytes,
        phase.total_bytes ?? status.update?.size_bytes ?? null,
        phase.percent,
      );
      return percent !== null
        ? t("updates.header.downloading", { percent })
        : t("updates.header.downloadingGeneric");
    }
    case "verifying":
      return t("updates.header.verifying");
    case "ready":
      return t("updates.header.ready");
    case "installing":
      return t("updates.header.installing");
    case "restarting":
      return t("updates.header.restarting");
    default:
      return "";
  }
}

/**
 * Cloud-edition header update button. Free edition never shows it; all update
 * actions live in Settings. Clicking opens a mini panel; closing the panel
 * leaves the update running in Rust.
 */
export function UpdateHeaderButton() {
  const { t } = useTranslation(undefined, i18nProps);
  const edition = useEdition();
  const statusQuery = useUpdateStatus();
  const actions = useUpdateActions();
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const status = statusQuery.data ?? null;
  const isCloud = edition.data?.edition === "cloud";
  if (!isCloud || !isHeaderUpdateState(status) || !status) return null;

  const flag = status.update?.flag ?? "feature";
  const label = updateButtonLabel(status, t);

  const run = async (operation: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await operation();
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

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger
        aria-label={label}
        title={label}
        data-state={status.state.state}
        data-flag={flag}
        className={cn(
          "relative inline-flex h-7 shrink-0 items-center gap-1.5 rounded-full border border-[var(--chrome-hover)] bg-transparent px-2 text-[var(--chrome-fg)] ring-2 hover:bg-[var(--chrome-hover)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--chrome-fg)] motion-safe:animate-pulse aria-expanded:bg-[var(--chrome-selected)]",
          updateFlagRingClass(flag),
        )}
      >
        <span
          aria-hidden="true"
          className={cn("size-2 rounded-full", updateFlagDotClass(flag))}
        />
        <Download aria-hidden="true" className="size-3.5" />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner
          align="end"
          sideOffset={8}
          collisionPadding={8}
          className="z-50"
        >
          <Popover.Popup className="w-[min(360px,calc(100vw-16px))] rounded-[16px] border border-border bg-popover p-4 text-popover-foreground shadow-xl outline-none">
            <Popover.Title className="m-0 mb-2 font-heading text-base font-semibold">
              {t("updates.panelTitle")}
            </Popover.Title>
            <UpdateDetails
              status={status}
              busy={busy}
              errorMessage={error}
              onInstall={() => void run(actions.install)}
              onRetry={() => void run(actions.check)}
              onCancelAutoInstall={() => void run(actions.cancelAutoInstall)}
            />
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
