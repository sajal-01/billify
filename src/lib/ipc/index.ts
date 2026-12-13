// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useQuery } from "@tanstack/react-query";
import { commands, type AppError } from "@/types/generated/bindings";

export class IpcError extends Error {
  readonly code: string;
  readonly fields?: Record<string, string>;

  constructor(error: AppError) {
    super(error.message);
    this.name = "IpcError";
    this.code = error.code;
    this.fields = error.fields ?? undefined;
  }
}

type CommandResult<T> =
  { status: "ok"; data: T } | { status: "error"; error: AppError };

function isAppError(value: unknown): value is AppError {
  if (typeof value !== "object" || value === null) return false;
  if (!("code" in value) || typeof value.code !== "string") return false;
  if (!("message" in value) || typeof value.message !== "string") return false;
  if (!("fields" in value) || value.fields == null) return true;
  return (
    typeof value.fields === "object" &&
    !Array.isArray(value.fields) &&
    Object.values(value.fields).every(
      (field: unknown) => typeof field === "string",
    )
  );
}

export async function unwrapCommand<T>(
  pending: Promise<CommandResult<T>>,
): Promise<T> {
  try {
    const result = await pending;
    if (result.status === "error") {
      if (!isAppError(result.error))
        throw new Error("Invalid IPC error contract");
      throw new IpcError(result.error);
    }
    return result.data;
  } catch (error: unknown) {
    if (error instanceof IpcError) throw error;
    throw new IpcError({
      code: "IPC_UNAVAILABLE",
      message:
        "The application service is unavailable. Please restart and try again.",
    });
  }
}

export const appQueryKeys = {
  all: ["application"] as const,
  info: () => ["application", "info"] as const,
  health: () => ["application", "database-health"] as const,
  systemStats: () => ["application", "system-stats"] as const,
};

export const getAppInfo = () => unwrapCommand(commands.appInfo());
export const getDbHealth = () => unwrapCommand(commands.dbHealth());
export const getSystemStats = () => unwrapCommand(commands.systemStats());

// These are device-level metadata, not business/FY-owned records.
export function useAppInfo() {
  return useQuery({ queryKey: appQueryKeys.info(), queryFn: getAppInfo });
}

export function useDbHealth() {
  return useQuery({ queryKey: appQueryKeys.health(), queryFn: getDbHealth });
}

/** Poll CPU/memory only while a consumer (the AI health card) is mounted. */
export function useSystemStats(enabled = true) {
  return useQuery({
    queryKey: appQueryKeys.systemStats(),
    queryFn: getSystemStats,
    enabled,
    refetchInterval: enabled ? 5_000 : false,
    staleTime: 0,
  });
}
