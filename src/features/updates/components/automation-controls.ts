// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  useIsMutating,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { useAuthSession } from "@/features/auth/auth-api";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";

const statusKey = ["automation"] as const;
const activityKey = ["automation", "activity"] as const;
const changeKey = ["automation", "change"] as const;
const refreshMs = 30_000;

export function useAutomationSession() {
  const session = useAuthSession();
  return {
    signedIn: Boolean(session.data?.user),
    isOwner: session.data?.user?.role === "owner",
  };
}

export function useAutomationStatus(enabled: boolean) {
  return useQuery({
    queryKey: statusKey,
    queryFn: async () => {
      const result = await unwrapCommand(commands.automationStatus());
      if (
        !result ||
        typeof result.online !== "boolean" ||
        !Array.isArray(result.jobs)
      ) {
        throw new Error("Billify's local network settings are unavailable.");
      }
      return result;
    },
    enabled,
    networkMode: "always",
    retry: false,
    staleTime: 5_000,
    refetchInterval: (query) => {
      if (!query.state.data?.online) return refreshMs;
      return query.state.data.connectivity === "checking" ? 2_000 : 15_000;
    },
  });
}

export function useAutomationActivity(enabled: boolean) {
  return useQuery({
    queryKey: activityKey,
    queryFn: async () => {
      const entries = await unwrapCommand(commands.automationActivity());
      return Array.isArray(entries) ? entries : [];
    },
    enabled,
    networkMode: "always",
    retry: false,
    refetchInterval: refreshMs,
  });
}

type AutomationChange =
  | { type: "online"; online: boolean }
  | { type: "save"; input: Parameters<typeof commands.automationSaveJob>[0] }
  | { type: "delete"; id: string };

export function useAutomationChange() {
  const client = useQueryClient();
  const busy = useIsMutating({ mutationKey: changeKey }) > 0;
  const mutation = useMutation({
    mutationKey: changeKey,
    scope: { id: "automation" },
    networkMode: "always",
    retry: false,
    mutationFn: (change: AutomationChange) => {
      switch (change.type) {
        case "online":
          return unwrapCommand(commands.automationSetOnline(change.online));
        case "save":
          return unwrapCommand(commands.automationSaveJob(change.input));
        case "delete":
          return unwrapCommand(commands.automationDeleteJob(change.id));
      }
    },
    onSuccess: async (status) => {
      // A read started before this write may still contain the old status.
      await client.cancelQueries({ queryKey: statusKey, exact: true });
      client.setQueryData(statusKey, status);
      void client.invalidateQueries({ queryKey: activityKey });
    },
  });
  return { ...mutation, busy };
}

export function automationError(error: unknown, fallback: string) {
  return error instanceof IpcError && error.message ? error.message : fallback;
}
