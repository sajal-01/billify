// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMemo } from "react";
import {
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import type { QueryScope } from "@/lib/ipc/query-keys";
import {
  commands,
  type ItemStockLedgerInput,
  type ListStockSummaryInput,
  type ListStockTransfersInput,
  type OpeningStockInput,
  type StockAdjustmentInput,
  type StockSummaryItemDto,
  type StockTransferInput,
  type UpdateItemTrackingFlagsInput,
  type WarehouseInput,
} from "@/types/generated/bindings";
import { inventoryKeys } from "@/features/inventory/api/query-keys";
import { catalogKeys } from "@/features/catalog/api/query-keys";

export type StockSummaryFilters = {
  search: string;
  warehouseId: string;
  lowStockOnly: boolean;
  includeUntracked: boolean;
  limit: number;
  offset: number;
};

export function toListStockSummaryInput(
  filters: StockSummaryFilters,
): ListStockSummaryInput {
  return {
    search: filters.search.trim() || null,
    warehouse_id: filters.warehouseId.trim() || null,
    low_stock_only: filters.lowStockOnly,
    include_untracked: filters.includeUntracked,
    limit: filters.limit,
    offset: filters.offset,
  };
}

export function useWarehouses(scope: QueryScope | null) {
  return useQuery({
    queryKey: scope
      ? [...inventoryKeys.scope(scope), "warehouses"]
      : ["inventory", "warehouses", "disabled"],
    queryFn: () => unwrapCommand(commands.listWarehouses()),
    enabled: scope !== null,
  });
}

/** All godowns, including inactive ones, for the master tab. */
export function useAllWarehouses(scope: QueryScope | null) {
  return useQuery({
    queryKey: scope
      ? [...inventoryKeys.scope(scope), "warehouses", "all"]
      : ["inventory", "warehouses", "all", "disabled"],
    queryFn: () => unwrapCommand(commands.listAllWarehouses()),
    enabled: scope !== null,
  });
}

export function useCreateWarehouse(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: WarehouseInput) =>
      unwrapCommand(commands.createWarehouse(input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
      }
    },
  });
}

export function useUpdateWarehouse(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: WarehouseInput }) =>
      unwrapCommand(commands.updateWarehouse(id, input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
      }
    },
  });
}

export function useSetWarehouseActive(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, isActive }: { id: string; isActive: boolean }) =>
      unwrapCommand(commands.setWarehouseActive(id, isActive)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
      }
    },
  });
}

export function useStockSummary(
  scope: QueryScope | null,
  filters: StockSummaryFilters,
) {
  return useQuery({
    queryKey: scope
      ? inventoryKeys.list(scope, {
          search: filters.search,
          warehouseId: filters.warehouseId,
          lowStockOnly: filters.lowStockOnly,
          includeUntracked: filters.includeUntracked,
          limit: filters.limit,
          offset: filters.offset,
        })
      : ["inventory", "disabled"],
    queryFn: () =>
      unwrapCommand(commands.getStockSummary(toListStockSummaryInput(filters))),
    enabled: scope !== null,
    placeholderData: keepPreviousData,
  });
}

export function useStockOnHandMap(scope: QueryScope | null) {
  const query = useStockSummary(scope, {
    search: "",
    warehouseId: "",
    lowStockOnly: false,
    includeUntracked: false,
    limit: 500,
    offset: 0,
  });

  const map = useMemo(() => {
    const out = new Map<string, StockSummaryItemDto>();
    for (const item of query.data?.items ?? []) {
      out.set(item.item_id, item);
    }
    return out;
  }, [query.data?.items]);

  return { map, isLoading: query.isLoading };
}

export function useLowStockItems(
  scope: QueryScope | null,
  warehouseId?: string,
) {
  return useQuery({
    queryKey: scope
      ? [...inventoryKeys.scope(scope), "low-stock", warehouseId ?? ""]
      : ["inventory", "low-stock", "disabled"],
    queryFn: () =>
      unwrapCommand(commands.getLowStockItems(warehouseId?.trim() || null)),
    enabled: scope !== null,
  });
}

export function useItemStockLedger(
  scope: QueryScope | null,
  input: ItemStockLedgerInput | null,
) {
  return useQuery({
    queryKey:
      scope && input
        ? [
            ...inventoryKeys.detail(scope, input.item_id),
            input.warehouse_id ?? "",
            input.from_date ?? "",
            input.to_date ?? "",
            input.limit ?? 100,
            input.offset ?? 0,
          ]
        : ["inventory", "ledger", "disabled"],
    queryFn: () => {
      if (!input) {
        throw new Error("Item stock ledger query missing input.");
      }
      return unwrapCommand(commands.getItemStockLedger(input));
    },
    enabled: scope !== null && input !== null && input.item_id.length > 0,
    placeholderData: keepPreviousData,
  });
}

export function useNegativeStockPolicy(scope: QueryScope | null) {
  return useQuery({
    queryKey: scope
      ? [...inventoryKeys.scope(scope), "neg-stock-policy"]
      : ["inventory", "neg-stock-policy", "disabled"],
    queryFn: () => unwrapCommand(commands.getNegativeStockPolicy()),
    enabled: scope !== null,
  });
}

export function useSetNegativeStockPolicy(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (policy: string) =>
      unwrapCommand(commands.setNegativeStockPolicy(policy)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
      }
    },
  });
}

export function useCreateStockAdjustment(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: StockAdjustmentInput) =>
      unwrapCommand(commands.createStockAdjustment(input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
        void qc.invalidateQueries({ queryKey: catalogKeys.scope(scope) });
      }
    },
  });
}

export function useSetOpeningStock(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: OpeningStockInput) =>
      unwrapCommand(commands.setOpeningStock(input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
        void qc.invalidateQueries({ queryKey: catalogKeys.scope(scope) });
      }
    },
  });
}

export function useUpdateItemTrackingFlags(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: UpdateItemTrackingFlagsInput) =>
      unwrapCommand(commands.updateItemTrackingFlags(input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
        void qc.invalidateQueries({ queryKey: catalogKeys.scope(scope) });
      }
    },
  });
}

export function useStockTransfers(
  scope: QueryScope | null,
  input: ListStockTransfersInput,
) {
  return useQuery({
    queryKey: scope
      ? [
          ...inventoryKeys.lists(scope),
          "transfers",
          input.financial_year_id ?? "",
          input.warehouse_id ?? "",
          input.status ?? "",
          input.limit ?? 50,
          input.offset ?? 0,
        ]
      : ["inventory", "transfers", "disabled"],
    queryFn: () => unwrapCommand(commands.listStockTransfers(input)),
    enabled: scope !== null,
    placeholderData: keepPreviousData,
  });
}

export function useCreateStockTransfer(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: StockTransferInput) =>
      unwrapCommand(commands.createStockTransfer(input, null)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
        void qc.invalidateQueries({ queryKey: catalogKeys.scope(scope) });
      }
    },
  });
}

export function useCancelStockTransfer(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) =>
      unwrapCommand(commands.cancelStockTransfer(id, reason, null)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
        void qc.invalidateQueries({ queryKey: catalogKeys.scope(scope) });
      }
    },
  });
}
