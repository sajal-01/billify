// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { unwrapCommand } from "@/lib/ipc";
import {
  commands,
  type Edition,
  type UpdateFlag,
  type UpdateInfoDto,
  type UpdatePhase,
  type UpdateStatusDto,
} from "@/types/generated/bindings";

export const UPDATE_STATUS_EVENT = "update:status";

export const updateKeys = {
  all: ["update"] as const,
  status: () => ["update", "status"] as const,
};

export const workGuardKinds = [
  "dirty_form",
  "pos_cart",
  "backup",
  "export",
  "wally_task",
] as const;
export type WorkGuardKind = (typeof workGuardKinds)[number];

const phaseNames = [
  "idle",
  "checking",
  "available",
  "downloading",
  "verifying",
  "ready",
  "installing",
  "restarting",
  "error",
  "up_to_date",
] as const;

const updateFlags: readonly UpdateFlag[] = [
  "essential",
  "auto",
  "bugfix",
  "feature",
];

function normalizePhase(raw: unknown): UpdatePhase | null {
  if (typeof raw !== "object" || raw === null) return null;
  const value = raw as Record<string, unknown>;
  const name = value.state;
  if (
    typeof name !== "string" ||
    !phaseNames.includes(name as (typeof phaseNames)[number])
  ) {
    return null;
  }
  switch (name) {
    case "downloading":
      return {
        state: "downloading",
        bytes:
          typeof value.bytes === "string"
            ? value.bytes
            : typeof value.bytes === "number" && Number.isFinite(value.bytes)
              ? String(value.bytes)
              : "0",
        total_bytes:
          typeof value.total_bytes === "string"
            ? value.total_bytes
            : typeof value.total_bytes === "number" &&
                Number.isFinite(value.total_bytes)
              ? String(value.total_bytes)
              : null,
        percent:
          typeof value.percent === "number" && Number.isFinite(value.percent)
            ? value.percent
            : null,
      };
    case "error":
      return {
        state: "error",
        message:
          typeof value.message === "string" && value.message
            ? value.message
            : "Update failed.",
        retry: value.retry !== false,
      };
    case "up_to_date":
      return {
        state: "up_to_date",
        last_checked:
          typeof value.last_checked === "string" ? value.last_checked : "",
      };
    case "idle":
      return { state: "idle" };
    case "checking":
      return { state: "checking" };
    case "available":
      return { state: "available" };
    case "verifying":
      return { state: "verifying" };
    case "ready":
      return { state: "ready" };
    case "installing":
      return { state: "installing" };
    case "restarting":
      return { state: "restarting" };
    default:
      return null;
  }
}

function normalizeUpdateInfo(raw: unknown): UpdateInfoDto | null {
  if (typeof raw !== "object" || raw === null) return null;
  const value = raw as Record<string, unknown>;
  if (typeof value.version !== "string") return null;
  const flag = updateFlags.includes(value.flag as UpdateFlag)
    ? (value.flag as UpdateFlag)
    : "feature";
  const stringOrNull = (candidate: unknown): string | null =>
    typeof candidate === "string" ? candidate : null;
  const sizeBytes =
    typeof value.size_bytes === "string"
      ? value.size_bytes
      : typeof value.size_bytes === "number" &&
          Number.isFinite(value.size_bytes)
        ? String(value.size_bytes)
        : null;
  return {
    version: value.version,
    flag,
    title: typeof value.title === "string" ? value.title : "",
    description:
      typeof value.description === "string" ? value.description : "",
    notes: typeof value.notes === "string" ? value.notes : "",
    pub_date: stringOrNull(value.pub_date),
    size_bytes: sizeBytes,
    min_supported_version: stringOrNull(value.min_supported_version),
    kind: typeof value.kind === "string" ? value.kind : "full",
    i18n_hi_title: stringOrNull(value.i18n_hi_title),
    i18n_hi_description: stringOrNull(value.i18n_hi_description),
  };
}

export function normalizeUpdateStatus(raw: unknown): UpdateStatusDto | null {
  if (typeof raw !== "object" || raw === null) return null;
  const value = raw as Record<string, unknown>;
  const state = normalizePhase(value.state);
  if (!state) return null;
  const edition: Edition = value.edition === "cloud" ? "cloud" : "free";
  return {
    state,
    current_version:
      typeof value.current_version === "string" ? value.current_version : "",
    last_checked:
      typeof value.last_checked === "string" ? value.last_checked : null,
    update: normalizeUpdateInfo(value.update),
    update_required: value.update_required === true,
    auto_install: value.auto_install === true,
    auto_install_at:
      typeof value.auto_install_at === "string"
        ? value.auto_install_at
        : null,
    channel: typeof value.channel === "string" ? value.channel : "production",
    edition,
  };
}

export async function fetchUpdateStatus(): Promise<UpdateStatusDto | null> {
  try {
    return normalizeUpdateStatus(await unwrapCommand(commands.updateStatus()));
  } catch {
    return null;
  }
}

export function useUpdateStatus() {
  return useQuery({
    queryKey: updateKeys.status(),
    queryFn: fetchUpdateStatus,
    networkMode: "always",
    staleTime: 0,
    refetchOnWindowFocus: false,
    refetchInterval: (query) => {
      const status = query.state.data;
      if (!status) return 30_000;
      switch (status.state.state) {
        case "checking":
        case "downloading":
        case "verifying":
        case "installing":
        case "restarting":
          return 800;
        case "error":
          return false;
        default:
          if (status.auto_install || status.update_required) return 2_000;
          return status.edition === "cloud" ? 2_000 : 30_000;
      }
    },
  });
}

/**
 * Subscribe to Rust's `update:status` event as an accelerator. Polling
 * `updateStatus` stays the source of truth. Missing event capability is not an
 * error: the returned disposer is simply a no-op.
 */
export async function subscribeToUpdateEvents(
  onStatus: (status: UpdateStatusDto) => void,
): Promise<UnlistenFn> {
  try {
    const unlisten = await listen<unknown>(UPDATE_STATUS_EVENT, (event) => {
      const status = normalizeUpdateStatus(event.payload);
      if (status) onStatus(status);
    });
    return typeof unlisten === "function" ? unlisten : () => {};
  } catch {
    return () => {};
  }
}

export async function checkForUpdate(): Promise<UpdateStatusDto | null> {
  const raw = await unwrapCommand(commands.updateCheck());
  return normalizeUpdateStatus(raw);
}

export async function downloadUpdate(): Promise<UpdateStatusDto | null> {
  return normalizeUpdateStatus(await unwrapCommand(commands.updateDownload()));
}

export async function installUpdate(): Promise<UpdateStatusDto | null> {
  const raw = await unwrapCommand(commands.updateInstall(null));
  return normalizeUpdateStatus(raw);
}

export async function cancelAutoInstall(): Promise<UpdateStatusDto | null> {
  const raw = await unwrapCommand(commands.updateCancelAutoInstall(null));
  return normalizeUpdateStatus(raw);
}

/** Run update actions and mirror their result into the shared query cache. */
export function useUpdateActions() {
  const client = useQueryClient();
  return useMemo(() => {
    const apply = (status: UpdateStatusDto | null) => {
      if (status) client.setQueryData(updateKeys.status(), status);
      return status;
    };
    return {
      check: async () => apply(await checkForUpdate()),
      download: async () => apply(await downloadUpdate()),
      install: async () => apply(await installUpdate()),
      cancelAutoInstall: async () => apply(await cancelAutoInstall()),
    };
  }, [client]);
}

export async function reportWorkGuard(
  kind: WorkGuardKind,
  active: boolean,
): Promise<void> {
  try {
    await unwrapCommand(commands.updateSetWorkGuard(kind, active, null));
  } catch {
    // Work guard reporting is best-effort; the backend default is inactive.
  }
}

/**
 * Report unsaved work to Rust so an update install waits for it. The guard is
 * cleared when the work becomes clean or the component unmounts.
 */
export function useWorkGuard(kind: WorkGuardKind, active: boolean) {
  useEffect(() => {
    if (!active) return;
    void reportWorkGuard(kind, true);
    return () => {
      void reportWorkGuard(kind, false);
    };
  }, [kind, active]);
}

/** Forward Rust `update:status` events into the shared status cache. */
export function useUpdateStatusBridge() {
  const client = useQueryClient();
  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;
    void subscribeToUpdateEvents((status) => {
      client.setQueryData(updateKeys.status(), status);
    }).then((dispose) => {
      if (disposed) dispose();
      else unlisten = dispose;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [client]);
}

export function formatSizeMb(
  sizeBytes: string | null | undefined,
): string | null {
  if (sizeBytes === null || sizeBytes === undefined) return null;
  if (!/^\d+(?:\.\d+)?$/.test(sizeBytes.trim())) return null;
  const bytes = Number(sizeBytes);
  if (!Number.isFinite(bytes) || bytes < 0) return null;
  return (bytes / 1_048_576).toFixed(1);
}

export function resolveDownloadPercent(
  bytes: string,
  totalBytes: string | null | undefined,
  reported: number | null | undefined,
): number | null {
  if (typeof reported === "number" && Number.isFinite(reported)) {
    return Math.max(0, Math.min(100, Math.round(reported)));
  }
  if (totalBytes) {
    const total = Number(totalBytes);
    const done = Number(bytes);
    if (Number.isFinite(total) && total > 0 && Number.isFinite(done)) {
      return Math.max(0, Math.min(100, Math.floor((done / total) * 100)));
    }
  }
  return null;
}
