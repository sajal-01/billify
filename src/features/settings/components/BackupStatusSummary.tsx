// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useTranslation } from "react-i18next";
import type { BackupStatus_Serialize } from "@/types/generated/bindings";

export function BackupStatusSummary({
  status,
}: {
  status: BackupStatus_Serialize;
}) {
  const { t, i18n } = useTranslation();
  const timestamp = status.last_backup_at;
  const date = timestamp === null ? null : new Date(timestamp);

  return (
    <>
      <p>
        {t("backup.lastBackup")}{" "}
        {timestamp !== null && date && Number.isFinite(date.getTime()) ? (
          <time dateTime={timestamp}>
            {new Intl.DateTimeFormat(i18n.resolvedLanguage, {
              dateStyle: "medium",
              timeStyle: "short",
            }).format(date)}
          </time>
        ) : (
          t(timestamp === null ? "backup.never" : "backup.unknownTime")
        )}
      </p>
      {status.warning && (
        <p role="status" className="font-medium text-destructive">
          {t("backup.warning")}
        </p>
      )}
      {status.restore_failed && (
        <p role="alert" className="font-medium text-destructive">
          {t("backup.restoreFailed")}
        </p>
      )}
      {status.restore_pending && (
        <p role="status" className="font-medium">
          {t("backup.restartPending")}
        </p>
      )}
    </>
  );
}
