// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useId, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { HardDrive, History } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { Button, buttonVariants } from "@/components/ui/button";
import {
  Trace,
  TraceDescription,
  TraceIcon,
  TraceLine,
  TraceTitle,
} from "@/components/ui/trace";
import { useBackupStatus } from "@/features/settings/api/backup-api";
import { BackupStatusSummary } from "@/features/settings/components/BackupStatusSummary";
import { unwrapCommand } from "@/lib/ipc";
import { commands, type BackupActivity } from "@/types/generated/bindings";

function activityTitle({ action, kind }: BackupActivity) {
  if (action === "restore") return "Restored database backup";
  if (kind === "manual") return "Created manual backup";
  if (kind === "daily" || kind === "exit") return "Created automatic backup";
  return "Created database backup";
}

export function BackupStatus() {
  const { t, i18n } = useTranslation();
  const status = useBackupStatus();
  const activityId = useId();
  const [showAll, setShowAll] = useState(false);
  const activity = useQuery({
    queryKey: ["application", "backup-activity", showAll],
    queryFn: () => unwrapCommand(commands.getBackupActivity(showAll)),
    refetchInterval: 60_000,
  });
  const dateFormat = new Intl.DateTimeFormat(i18n.resolvedLanguage, {
    dateStyle: "medium",
    timeStyle: "short",
  });

  return (
    <section
      aria-label={t("backup.statusTitle")}
      className="diagnostic my-0 flex min-w-0 flex-col gap-3"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="m-0 text-base font-semibold">
          {t("backup.statusTitle")}
        </h2>
        <Link
          to="/settings?section=data-backup"
          className={buttonVariants({ variant: "outline", size: "sm" })}
        >
          <HardDrive aria-hidden="true" data-icon="inline-start" />
          {t("navigation.dataBackup")}
        </Link>
      </div>
      {status.isPending ? (
        <p role="status">{t("backup.loading")}</p>
      ) : status.data ? (
        <BackupStatusSummary status={status.data} />
      ) : (
        <p role="status">{t("backup.loadError")}</p>
      )}
      <section
        aria-label="Backup activity"
        className="flex flex-col gap-2 border-t pt-3"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="m-0 text-sm font-semibold">
            {showAll ? "All backup activity" : "Recent backup activity"}
          </h3>
          <Button
            variant="outline"
            size="sm"
            aria-controls={activityId}
            aria-expanded={showAll}
            onClick={() => setShowAll(!showAll)}
          >
            {showAll ? "Show recent" : "View all"}
          </Button>
        </div>
        <div id={activityId} className="max-h-96 overflow-y-auto">
          {activity.isPending ? (
            <p role="status" className="text-sm">
              Loading backup activity…
            </p>
          ) : activity.isError ? (
            <div
              role="alert"
              className="flex flex-wrap items-center gap-2 text-sm"
            >
              Unable to load backup activity.
              <Button
                variant="outline"
                size="sm"
                onClick={() => void activity.refetch()}
              >
                Retry
              </Button>
            </div>
          ) : activity.data.length === 0 ? (
            <p className="text-sm text-muted-foreground">
              No backup activity recorded yet.
            </p>
          ) : (
            <Trace role="list">
              {activity.data.map((entry) => {
                const Icon = entry.action === "restore" ? History : HardDrive;
                const time = Date.parse(entry.timestamp);
                return (
                  <div role="listitem" key={entry.id}>
                    <TraceLine className="flex-wrap">
                      <TraceIcon>
                        <Icon />
                      </TraceIcon>
                      <TraceTitle>{activityTitle(entry)}</TraceTitle>
                      <TraceDescription>
                        <time dateTime={entry.timestamp}>
                          {Number.isFinite(time)
                            ? dateFormat.format(time)
                            : entry.timestamp}
                        </time>
                      </TraceDescription>
                    </TraceLine>
                  </div>
                );
              })}
            </Trace>
          )}
        </div>
      </section>
    </section>
  );
}
