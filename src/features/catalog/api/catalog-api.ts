// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo, useState } from "react";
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
  type BulkUpdateItemsInput,
  type CreateHsnSacInput,
  type CreateUnitInput,
  type ItemInput,
  type ListItemsInput,
  type SetHsnRateInput,
} from "@/types/generated/bindings";
import { catalogKeys } from "@/features/catalog/api/query-keys";

export type ItemListFilters = {
  search: string;
  itemType: "all" | "goods" | "services";
  activeFilter: "active" | "inactive" | "all";
  lowStockOnly: boolean;
  sortBy:
    | "name"
    | "sku"
    | "category"
    | "brand"
    | "sale_price"
    | "purchase_price"
    | "created_at";
  sortDir: "asc" | "desc";
  limit: number;
  offset: number;
};

export function toListItemsInput(filters: ItemListFilters): ListItemsInput {
  return {
    search: filters.search.trim() || null,
    item_type: filters.itemType,
    active_filter: filters.activeFilter,
    low_stock_only: filters.lowStockOnly,
    sort_by: filters.sortBy,
    sort_dir: filters.sortDir,
    limit: filters.limit,
    offset: filters.offset,
  };
}

export function useItemsList(
  scope: QueryScope | null,
  filters: ItemListFilters,
) {
  return useQuery({
    queryKey: scope
      ? catalogKeys.list(scope, filters)
      : [...catalogKeys.all, "unscoped", filters],
    queryFn: () => unwrapCommand(commands.listItems(toListItemsInput(filters))),
    enabled: scope !== null,
    placeholderData: keepPreviousData,
  });
}

export function useUnitsList(activeOnly = true) {
  return useQuery({
    queryKey: [...catalogKeys.all, "units", activeOnly],
    queryFn: () => unwrapCommand(commands.listUnits(activeOnly)),
  });
}

export function useCreateUnit() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateUnitInput) =>
      unwrapCommand(commands.createUnit(input)),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: [...catalogKeys.all, "units"],
      });
    },
  });
}

export function useToggleUnitActive() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ code, isActive }: { code: string; isActive: boolean }) =>
      unwrapCommand(commands.toggleUnitActive(code, isActive)),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: [...catalogKeys.all, "units"],
      });
    },
  });
}

export function useTaxRatesList() {
  return useQuery({
    queryKey: [...catalogKeys.all, "tax-rates"],
    queryFn: () => unwrapCommand(commands.listTaxRates()),
  });
}

export function useSearchHsnOptions(
  search: string,
  itemType: "goods" | "services",
) {
  const request = useMemo(
    () => ({ search: search.trim(), itemType }),
    [search, itemType],
  );
  const [debouncedRequest, setDebouncedRequest] = useState<typeof request>();

  useEffect(() => {
    if (!request.search) return;
    const timer = setTimeout(() => setDebouncedRequest(request), 200);
    return () => clearTimeout(timer);
  }, [request]);

  const enabled = Boolean(request.search) && request === debouncedRequest;
  const query = useQuery({
    queryKey: [...catalogKeys.all, "hsn-sac", itemType, request.search],
    queryFn: async () => {
      const options = await unwrapCommand(
        commands.searchHsnOptions(request.search, itemType),
      );
      return options.slice(0, 10);
    },
    enabled,
    retry: false,
  });

  return {
    options: enabled && query.isSuccess && !query.isFetching ? query.data : [],
    searching: Boolean(request.search) && (!enabled || query.isFetching),
    failed: enabled && query.isError,
  };
}

export function useCreateHsnSac() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateHsnSacInput) =>
      unwrapCommand(commands.createHsnSac(input)),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: [...catalogKeys.all, "hsn-sac"],
      });
    },
  });
}

export function useCreateItem(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: ItemInput) =>
      unwrapCommand(commands.createItem(input)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: catalogKeys.scope(scope) });
      }
    },
  });
}

export function useUpdateItem(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: ItemInput }) =>
      unwrapCommand(commands.updateItem(id, input)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: catalogKeys.scope(scope) });
      }
    },
  });
}

export function useDeactivateItem(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrapCommand(commands.deactivateItem(id)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: catalogKeys.scope(scope) });
      }
    },
  });
}

export function useRestoreItem(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrapCommand(commands.restoreItem(id, null)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: catalogKeys.scope(scope) });
      }
    },
  });
}

export function usePreviewItemsCsv() {
  return useMutation({
    mutationFn: (contentsBase64: string) =>
      unwrapCommand(commands.previewItemsCsvImport(contentsBase64)),
  });
}

export function useCommitItemsCsv(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (contentsBase64: string) =>
      unwrapCommand(commands.commitItemsCsvImport(contentsBase64)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: catalogKeys.scope(scope) });
      }
    },
  });
}

export function exportItemsCsv(filters: ItemListFilters): Promise<string> {
  return unwrapCommand(commands.exportItemsCsv(toListItemsInput(filters)));
}

export function useFindItemByBarcode(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (barcode: string) =>
      unwrapCommand(commands.findItemByBarcode(barcode)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({
          queryKey: catalogKeys.scope(scope),
        });
      }
    },
  });
}

export function useBulkUpdateItems(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: BulkUpdateItemsInput) =>
      unwrapCommand(commands.bulkUpdateItems(input)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({
          queryKey: catalogKeys.scope(scope),
        });
      }
    },
  });
}

export function useSetHsnRate() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: SetHsnRateInput) =>
      unwrapCommand(commands.setHsnRate(input)),
    onSuccess: (_row, input) => {
      void queryClient.invalidateQueries({
        queryKey: [...catalogKeys.all, "hsn-rate-history", input.hsn_sac_id],
      });
      void queryClient.invalidateQueries({
        queryKey: [...catalogKeys.all, "hsn-sac"],
      });
    },
  });
}

export function useListHsnRateHistory(hsnSacId: string | undefined) {
  return useQuery({
    queryKey: [...catalogKeys.all, "hsn-rate-history", hsnSacId ?? ""],
    queryFn: () =>
      unwrapCommand(commands.listHsnRateHistory(hsnSacId ?? "")),
    enabled: Boolean(hsnSacId),
  });
}
