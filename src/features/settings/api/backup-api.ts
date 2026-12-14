// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useQuery } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { commands, type BackupSettings } from "@/types/generated/bindings";

export const backupCommands = {
  getStatus: () => unwrapCommand(commands.getBackupStatus()),
  setSettings: (settings: BackupSettings) =>
    unwrapCommand(commands.setBackupSettings(settings)),
  create: (password: string | null) =>
    unwrapCommand(commands.createManualBackup(password, null)),
  restore: (password: string | null) =>
    unwrapCommand(commands.restoreBackup(password, null)),
  saveExport: () => unwrapCommand(commands.exportAllData()),
};

export const backupStatusKey = ["application", "backup-status"] as const;

export function useBackupStatus() {
  return useQuery({
    queryKey: backupStatusKey,
    refetchInterval: 60_000,
    refetchOnWindowFocus: true,
    queryFn: async () => {
      try {
        return await backupCommands.getStatus();
      } catch {
        // Do not expose native error details (such as filesystem paths).
        throw new Error("Backup status unavailable");
      }
    },
  });
}
