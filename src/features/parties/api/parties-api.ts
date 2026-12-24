// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { type QueryScope } from "@/lib/ipc/query-keys";
import {
  commands,
  type ListPartiesInput,
  type PartyInput,
} from "@/types/generated/bindings";
import { partiesKeys } from "@/features/parties/api/query-keys";

export type PartyListFilters = {
  search: string;
  partyType: "all" | "customer" | "vendor" | "both";
  activeFilter: "active" | "inactive" | "all";
  sortBy: "name" | "party_type" | "gstin" | "opening_balance" | "created_at";
  sortDir: "asc" | "desc";
  limit: number;
  offset: number;
};

export function toListInput(filters: PartyListFilters): ListPartiesInput {
  return {
    search: filters.search.trim() || null,
    party_type: filters.partyType,
    active_filter: filters.activeFilter,
    sort_by: filters.sortBy,
    sort_dir: filters.sortDir,
    limit: filters.limit,
    offset: filters.offset,
  };
}

export function usePartiesList(
  scope: QueryScope | null,
  filters: PartyListFilters,
) {
  return useQuery({
    queryKey: scope
      ? partiesKeys.list(scope, filters)
      : [...partiesKeys.all, "unscoped", filters],
    queryFn: () => unwrapCommand(commands.listParties(toListInput(filters))),
    enabled: scope !== null,
    placeholderData: keepPreviousData,
  });
}

export function usePartyDetail(scope: QueryScope | null, id: string | undefined) {
  return useQuery({
    queryKey:
      scope && id
        ? partiesKeys.detail(scope, id)
        : [...partiesKeys.all, "detail-unscoped", id ?? ""],
    queryFn: () => unwrapCommand(commands.getParty(id ?? "")),
    enabled: scope !== null && Boolean(id),
  });
}

export function usePartyDuplicateCheck(
  name: string,
  gstin: string,
  excludeId?: string,
) {
  const cleanName = name.trim();
  const cleanGstin = gstin.trim().toUpperCase();
  return useQuery({
    queryKey: [
      ...partiesKeys.all,
      "duplicates",
      cleanName,
      cleanGstin,
      excludeId ?? "",
    ],
    queryFn: () =>
      unwrapCommand(
        commands.checkPartyDuplicates(
          cleanName || null,
          cleanGstin || null,
          excludeId ?? null,
        ),
      ),
    enabled: cleanName.length > 0 || cleanGstin.length === 15,
  });
}

export function useCreateParty(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: PartyInput) =>
      unwrapCommand(commands.createParty(input)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: partiesKeys.scope(scope) });
      }
    },
  });
}

export function useUpdateParty(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: PartyInput }) =>
      unwrapCommand(commands.updateParty(id, input)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: partiesKeys.scope(scope) });
      }
    },
  });
}

export function useDeactivateParty(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrapCommand(commands.deactivateParty(id)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: partiesKeys.scope(scope) });
      }
    },
  });
}

export function useRestoreParty(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrapCommand(commands.restoreParty(id, null)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: partiesKeys.scope(scope) });
      }
    },
  });
}

export function usePreviewPartiesCsv() {
  return useMutation({
    mutationFn: (contentsBase64: string) =>
      unwrapCommand(commands.previewPartiesCsvImport(contentsBase64)),
  });
}

export function useCommitPartiesCsv(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (contentsBase64: string) =>
      unwrapCommand(commands.commitPartiesCsvImport(contentsBase64)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: partiesKeys.scope(scope) });
      }
    },
  });
}

export function exportPartiesCsv(filters: PartyListFilters): Promise<string> {
  return unwrapCommand(commands.exportPartiesCsv(toListInput(filters)));
}
