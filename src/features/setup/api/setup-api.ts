// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { type QueryScope } from "@/lib/ipc/query-keys";
import {
  commands,
  type CompleteSetupInput,
  type UpdateBusinessProfileInput,
  type UpdateSeriesPrefixInput,
} from "@/types/generated/bindings";
import { setupKeys } from "@/features/setup/api/query-keys";
import { settingsKeys } from "@/features/settings/api/query-keys";
import { useUIStore } from "@/stores/ui-store";

export const setupQueryKeys = {
  status: () => [...setupKeys.all, "status"] as const,
  states: () => [...setupKeys.all, "states"] as const,
};

export function useSetupStatus() {
  return useQuery({
    queryKey: setupQueryKeys.status(),
    queryFn: () => unwrapCommand(commands.getSetupStatus()),
  });
}

export function useStates() {
  return useQuery({
    queryKey: setupQueryKeys.states(),
    queryFn: () => unwrapCommand(commands.listStates()),
  });
}

export function useCompleteSetup() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CompleteSetupInput) =>
      unwrapCommand(commands.completeSetup(input)),
    onSuccess: (status) => {
      useUIStore
        .getState()
        .setActiveContext(
          status.business_id ?? null,
          status.financial_year_id ?? null,
        );
      void queryClient.invalidateQueries({ queryKey: setupKeys.all });
      void queryClient.invalidateQueries({ queryKey: settingsKeys.all });
    },
  });
}

export function useBusinessSettings(scope: QueryScope | null) {
  return useQuery({
    queryKey: scope
      ? settingsKeys.detail(scope, "business-profile")
      : [...settingsKeys.all, "unscoped"],
    queryFn: () => unwrapCommand(commands.getBusinessSettings()),
    enabled: scope !== null,
  });
}

export function useUpdateBusinessProfile(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: UpdateBusinessProfileInput) =>
      unwrapCommand(commands.updateBusinessProfile(input)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({
          queryKey: settingsKeys.scope(scope),
        });
      }
    },
  });
}

export function useUploadBusinessLogo(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (bytes: number[]) =>
      unwrapCommand(commands.uploadBusinessLogo(bytes)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({
          queryKey: settingsKeys.scope(scope),
        });
      }
    },
  });
}

export function useUpdateDocumentSeriesPrefixes(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (updates: UpdateSeriesPrefixInput[]) =>
      unwrapCommand(commands.updateDocumentSeriesPrefixes(updates)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({
          queryKey: settingsKeys.scope(scope),
        });
      }
    },
  });
}
