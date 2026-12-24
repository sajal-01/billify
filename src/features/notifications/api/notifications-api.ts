// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { commands, type NotificationSettings } from "@/types/generated/bindings";
import {
  normalizeNotificationSettings,
  useToastStore,
} from "../toast-store";

export const notificationSettingsKeys = {
  all: ["notification-settings"] as const,
};

export function useNotificationSettingsSync() {
  const query = useQuery({
    queryKey: notificationSettingsKeys.all,
    queryFn: async () => {
      try {
        return normalizeNotificationSettings(
          await unwrapCommand(commands.notificationSettingsGet()),
        );
      } catch {
        return null;
      }
    },
    staleTime: 60_000,
  });
  useEffect(() => {
    if (query.data) {
      useToastStore.getState().setSettings(query.data);
    }
  }, [query.data]);
  return query;
}

export function useSaveNotificationSettings() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: async (settings: NotificationSettings) => {
      const raw = await unwrapCommand(
        commands.notificationSettingsSet(settings, null),
      );
      return normalizeNotificationSettings(raw);
    },
    onSuccess: (saved) => {
      useToastStore.getState().setSettings(saved);
      client.setQueryData(notificationSettingsKeys.all, saved);
    },
  });
}
