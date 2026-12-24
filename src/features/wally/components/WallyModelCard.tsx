// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useState } from "react";
import {
  CircleAlert,
  CircleCheck,
  Cpu,
  Download,
  Sparkles,
  Square,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";
import { formatBytes } from "@/lib/format";
import type {
  DownloadProgress,
  EngineProbe,
  ModelInfo,
  ModelTier,
  Requirement,
} from "@/types/generated/bindings";
import { getWallyRequirement } from "../api/wally-api";

export const TIER_LABEL: Record<ModelTier, string> = {
  e2b: "Gemma 4 E2B",
  e4b: "Gemma 4 E4B",
};

/**
 * Model and engine card.
 *
 * Ordering enforced here mirrors the backend: terms are accepted first, then a
 * download can start. The gate is shown, not hidden — the button explains why
 * it is disabled instead of silently doing nothing.
 */
export function WallyModelCard({
  status,
  progress,
  activeTier,
  onSelect,
  onAcceptTerms,
  onDownload,
  onCancelDownload,
  onRemove,
  busyTier,
  error,
}: {
  status: {
    probe: EngineProbe;
    models: ModelInfo[];
    settings: { model_tier: ModelTier; e4b_acknowledged: boolean };
    note: string | null;
  };
  progress: Partial<Record<ModelTier, DownloadProgress>>;
  activeTier: ModelTier;
  onSelect: (tier: ModelTier) => void;
  onAcceptTerms: (tier: ModelTier) => void;
  onDownload: (tier: ModelTier) => void;
  onCancelDownload: (tier: ModelTier) => void;
  onRemove: (tier: ModelTier) => void;
  busyTier: ModelTier | null;
  error: string | null;
}) {
  const { t } = useTranslation();

  return (
    <section className="flex flex-col gap-3" aria-label={t("wally.models.title")}>
      <header className="flex items-center gap-2">
        <Cpu aria-hidden="true" className="size-4 text-muted-foreground" />
        <h3 className="m-0 text-sm font-medium">{t("wally.models.title")}</h3>
        <ProbeBadge probe={status.probe} />
      </header>

      <ul className="m-0 flex list-none flex-col gap-2 p-0">
        {status.models.map((model) => (
          <ModelRow
            key={model.tier}
            model={model}
            progress={progress[model.tier]}
            selected={model.tier === activeTier}
            busy={busyTier === model.tier}
            anyBusy={busyTier !== null}
            onSelect={onSelect}
            onAcceptTerms={onAcceptTerms}
            onDownload={onDownload}
            onCancelDownload={onCancelDownload}
            onRemove={onRemove}
          />
        ))}
      </ul>

      <p className="m-0 text-xs text-muted-foreground">
        {t("wally.models.storageNote")}
      </p>
      {status.note && (
        <p className="m-0 flex items-start gap-1.5 text-xs text-muted-foreground">
          <CircleAlert aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
          <span>{status.note}</span>
        </p>
      )}
      {error && (
        <p className="m-0 text-xs text-destructive" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}

function ProbeBadge({ probe }: { probe: EngineProbe }) {
  const { t } = useTranslation();
  if (probe.kind === "ready") {
    return (
      <Badge variant="secondary" className="ms-auto gap-1">
        <Sparkles aria-hidden="true" />
        {t("wally.models.ready", { backend: probe.backend })}
      </Badge>
    );
  }
  return (
    <Badge variant="outline" className="ms-auto">
      {probe.kind === "needs_model"
        ? t("wally.models.needsModel")
        : t("wally.models.unavailable")}
    </Badge>
  );
}

function ModelRow({
  model,
  progress,
  selected,
  busy,
  anyBusy,
  onSelect,
  onAcceptTerms,
  onDownload,
  onCancelDownload,
  onRemove,
}: {
  model: ModelInfo;
  progress: DownloadProgress | undefined;
  selected: boolean;
  busy: boolean;
  anyBusy: boolean;
  onSelect: (tier: ModelTier) => void;
  onAcceptTerms: (tier: ModelTier) => void;
  onDownload: (tier: ModelTier) => void;
  onCancelDownload: (tier: ModelTier) => void;
  onRemove: (tier: ModelTier) => void;
}) {
  const { t } = useTranslation();
  const [requirement, setRequirement] = useState<Requirement | null>(null);
  const [termsOpen, setTermsOpen] = useState(false);

  const installed = model.state === "ready";
  const downloading = model.state === "downloading" || progress !== undefined;
  // Live event progress is finer, but the catalogue value keeps the bar honest
  // after a remount or when events are unavailable.
  const percent = Math.max(
    progress?.percent ?? 0,
    model.progress_percent ?? 0,
  );

  // Load the disk/terms requirement once per row so the explanation is exact.
  useEffect(() => {
    let cancelled = false;
    getWallyRequirement(model.tier)
      .then((value) => {
        if (!cancelled) setRequirement(value);
      })
      .catch(() => {
        if (!cancelled) setRequirement(null);
      });
    return () => {
      cancelled = true;
    };
  }, [model.tier, model.state]);

  const needsTerms = !model.terms_accepted;
  const diskProblem = requirement !== null && !requirement.enough_disk;
  const deviceLimit = requirement?.device_limit;

  return (
    <li
      className={cn(
        "flex min-w-0 flex-col gap-2 rounded-lg border p-3",
        selected && "border-primary/60 bg-accent/40",
      )}
    >
      <div className="flex min-w-0 items-center gap-2">
        <span className="truncate text-sm font-medium">
          {TIER_LABEL[model.tier]}
        </span>
        {selected && <Badge variant="secondary">{t("wally.models.active")}</Badge>}
        {installed && (
          <Badge variant="outline" className="gap-1">
            <CircleCheck aria-hidden="true" />
            {t("wally.models.installed")}
          </Badge>
        )}
        {model.requires_confirmation && !installed && (
          <Badge variant="outline">{t("wally.models.optIn")}</Badge>
        )}
        <span className="ms-auto shrink-0 text-xs text-muted-foreground tabular-nums">
          {formatBytes(model.size_bytes)}
        </span>
      </div>

      <p className="m-0 text-xs text-muted-foreground">
        {t("wally.models.peakRam", { ram: formatBytes(model.peak_ram_bytes) })}
        {model.backends.length > 0 &&
          ` · ${model.backends.join(", ").toUpperCase()}`}
      </p>

      {downloading && (
        <div className="flex flex-col gap-1.5">
          <Progress
            value={percent}
            aria-label={t("wally.models.downloading")}
            className="h-2"
          />
          <p className="m-0 flex justify-between text-[11px] text-muted-foreground tabular-nums">
            <span>
              {t("wally.models.downloadProgress", {
                percent,
                done: formatBytes(progress?.downloaded_bytes ?? "0"),
                total: formatBytes(progress?.total_bytes ?? model.size_bytes),
              })}
            </span>
            {progress && Number(progress.speed_bps) > 0 && (
              <span>{formatBytes(progress.speed_bps)}/s</span>
            )}
          </p>
        </div>
      )}

      <div className="flex flex-wrap gap-2">
        <Button
          size="sm"
          variant={selected ? "secondary" : "outline"}
          disabled={anyBusy || selected || !installed || Boolean(deviceLimit)}
          title={!installed ? t("wally.models.selectNeedsDownload") : undefined}
          onClick={() => onSelect(model.tier)}
        >
          {selected ? t("wally.models.selected") : t("wally.models.select")}
        </Button>

        {downloading ? (
          <Button
            size="sm"
            variant="outline"
            disabled={!busy}
            onClick={() => onCancelDownload(model.tier)}
          >
            <Square aria-hidden="true" data-icon="inline-start" />
            {t("wally.models.cancelDownload")}
          </Button>
        ) : installed ? (
          <Button
            size="sm"
            variant="ghost"
            disabled={anyBusy}
            onClick={() => onRemove(model.tier)}
          >
            {t("wally.models.remove")}
          </Button>
        ) : deviceLimit ? null : needsTerms ? (
          <Button size="sm" variant="ghost" onClick={() => setTermsOpen(true)}>
            {t("wally.models.reviewTerms")}
          </Button>
        ) : (
          <Button
            size="sm"
            variant="ghost"
            disabled={anyBusy || diskProblem}
            onClick={() => onDownload(model.tier)}
          >
            <Download aria-hidden="true" data-icon="inline-start" />
            {t("wally.models.download")}
          </Button>
        )}
      </div>

      {deviceLimit && (
        <p className="m-0 text-xs text-muted-foreground" role="status">
          {deviceLimit}
        </p>
      )}

      {!deviceLimit && needsTerms && termsOpen && (
        <div className="flex flex-col gap-2 rounded-md border bg-muted/40 p-2.5">
          <p className="m-0 text-xs font-medium">{t("wally.models.termsTitle")}</p>
          <ul className="m-0 flex list-disc flex-col gap-1 ps-4 text-[11px] text-muted-foreground">
            <li>{t("wally.models.termsBody.license")}</li>
            <li>{t("wally.models.termsBody.size", { size: formatBytes(model.size_bytes) })}</li>
            <li>{t("wally.models.termsBody.local")}</li>
            <li>{t("wally.models.termsBody.verify")}</li>
          </ul>
          <div className="flex gap-2">
            <Button
              size="sm"
              onClick={() => {
                onAcceptTerms(model.tier);
                setTermsOpen(false);
              }}
            >
              {t("wally.models.termsAccept")}
            </Button>
            <Button size="sm" variant="ghost" onClick={() => setTermsOpen(false)}>
              {t("wally.models.termsCancel")}
            </Button>
          </div>
        </div>
      )}

      {!deviceLimit && diskProblem && requirement && (
        <p className="m-0 flex items-start gap-1.5 text-[11px] text-destructive">
          <CircleAlert aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
          <span>
            {t("wally.models.notEnoughDisk", {
              required: formatBytes(requirement.bytes_required),
              free: formatBytes(requirement.bytes_free ?? "0"),
            })}
          </span>
        </p>
      )}

      {!downloading && requirement?.partial_bytes && (
        <p className="m-0 text-[11px] text-muted-foreground">
          {t("wally.models.resumeNote", {
            done: formatBytes(requirement.partial_bytes),
          })}
        </p>
      )}

      {model.requires_confirmation && !installed && !selected && (
        <p className="m-0 text-xs text-muted-foreground">
          {t("wally.models.e4bWarning")}
        </p>
      )}
    </li>
  );
}

/** Skeleton used while the status query resolves. */
export function WallyModelCardSkeleton() {
  return (
    <div className="flex flex-col gap-2">
      <Skeleton className="h-4 w-32" />
      <Skeleton className="h-16 w-full" />
      <Skeleton className="h-16 w-full" />
    </div>
  );
}
