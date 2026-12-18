// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import {
  commands,
  type DueBillNotificationsInput,
  type MarkRemindedInput,
  type PaymentRemindersInput,
  type SetDueSoonSettingInput,
  type SetReminderOptOutInput,
} from "@/types/generated/bindings";

export const reminderKeys = {
  all: ["reminders"] as const,
  list: (input: PaymentRemindersInput) =>
    [...reminderKeys.all, "list", input] as const,
  settings: (partyId: string) =>
    [...reminderKeys.all, "settings", partyId] as const,
  dueSoon: () => [...reminderKeys.all, "due-soon"] as const,
  dueNotifications: (input: DueBillNotificationsInput) =>
    [...reminderKeys.all, "due-notifications", input] as const,
};

export function usePaymentReminders(input: PaymentRemindersInput) {
  return useQuery({
    queryKey: reminderKeys.list(input),
    queryFn: () => unwrapCommand(commands.listPaymentReminders(input)),
  });
}

export function usePartyReminderSettings(partyId: string | undefined) {
  return useQuery({
    queryKey: reminderKeys.settings(partyId ?? ""),
    queryFn: () =>
      unwrapCommand(commands.getPartyReminderSettings(partyId ?? "")),
    enabled: Boolean(partyId),
  });
}

export function useSetReminderOptOut() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: SetReminderOptOutInput) =>
      unwrapCommand(commands.setPartyReminderOptOut(input, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: reminderKeys.all });
    },
  });
}

export function useMarkReminded() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: MarkRemindedInput) =>
      unwrapCommand(commands.markPartyReminded(input, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: reminderKeys.all });
    },
  });
}

export function useDueSoonSetting() {
  return useQuery({
    queryKey: reminderKeys.dueSoon(),
    queryFn: () => unwrapCommand(commands.getDueSoonSetting()),
  });
}

export function useSetDueSoonSetting() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: SetDueSoonSettingInput) =>
      unwrapCommand(commands.setDueSoonSetting(input, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: reminderKeys.all });
    },
  });
}

export function useDueBillNotifications(
  input: DueBillNotificationsInput,
  enabled = true,
) {
  return useQuery({
    queryKey: reminderKeys.dueNotifications(input),
    queryFn: () => unwrapCommand(commands.getDueBillNotifications(input)),
    enabled,
  });
}

export function useOpenShareUrl() {
  return useMutation({
    mutationFn: (input: {
      kind: "whatsapp" | "email";
      phone?: string | null;
      email?: string | null;
      subject?: string | null;
      message: string;
    }) =>
      unwrapCommand(
        commands.openShareUrl(
          input.kind,
          input.phone ?? null,
          input.email ?? null,
          input.subject ?? null,
          input.message,
          "user",
        ),
      ),
  });
}

export function useRevealExportedFile() {
  return useMutation({
    mutationFn: (path: string) =>
      unwrapCommand(commands.revealExportedFile(path, "user")),
  });
}
