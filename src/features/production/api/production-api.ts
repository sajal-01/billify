// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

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
  type BomInput,
  type CancelProductionOrderInput,
  type CompleteProductionOrderInput,
  type ListBomsInput,
  type ListProductionOrdersInput,
  type ProductionOrderInput,
  type StartProductionOrderInput,
} from "@/types/generated/bindings";
import { productionKeys } from "@/features/production/api/query-keys";
import { inventoryKeys } from "@/features/inventory/api/query-keys";
import { catalogKeys } from "@/features/catalog/api/query-keys";

export type BomListFilters = {
  search: string;
  activeOnly: boolean;
  finishedItemId: string;
  limit: number;
  offset: number;
};

export type ProductionOrderListFilters = {
  status: "all" | "draft" | "in_progress" | "completed" | "cancelled";
  finishedItemId: string;
  dateFrom: string;
  dateTo: string;
  search: string;
  limit: number;
  offset: number;
};

export function toListBomsInput(filters: BomListFilters): ListBomsInput {
  return {
    search: filters.search.trim() || null,
    active_only: filters.activeOnly,
    finished_item_id: filters.finishedItemId.trim() || null,
    limit: filters.limit,
    offset: filters.offset,
  };
}

export function toListOrdersInput(
  scope: QueryScope | null,
  filters: ProductionOrderListFilters,
): ListProductionOrdersInput {
  return {
    financial_year_id: scope?.financialYearId ?? null,
    status: filters.status,
    finished_item_id: filters.finishedItemId.trim() || null,
    date_from: filters.dateFrom.trim() || null,
    date_to: filters.dateTo.trim() || null,
    search: filters.search.trim() || null,
    limit: filters.limit,
    offset: filters.offset,
  };
}

export function useBomsList(scope: QueryScope | null, filters: BomListFilters) {
  return useQuery({
    queryKey: scope
      ? [
          ...productionKeys.lists(scope),
          "boms",
          filters.search,
          filters.activeOnly,
          filters.finishedItemId,
          filters.limit,
          filters.offset,
        ]
      : ["production", "boms", "disabled"],
    queryFn: () => unwrapCommand(commands.listBoms(toListBomsInput(filters))),
    enabled: scope !== null,
    placeholderData: keepPreviousData,
  });
}

export function useBomDetail(scope: QueryScope | null, id?: string) {
  return useQuery({
    queryKey:
      scope && id
        ? [...productionKeys.detail(scope, id), "bom"]
        : ["production", "bom", "disabled"],
    queryFn: () => {
      if (!id) throw new Error("BOM id missing");
      return unwrapCommand(commands.getBom(id));
    },
    enabled: scope !== null && Boolean(id),
  });
}

export function useCreateBom(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: BomInput) => unwrapCommand(commands.createBom(input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: productionKeys.scope(scope) });
      }
    },
  });
}

export function useUpdateBom(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: BomInput }) =>
      unwrapCommand(commands.updateBom(id, input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: productionKeys.scope(scope) });
      }
    },
  });
}

export function useSetBomActive(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, isActive }: { id: string; isActive: boolean }) =>
      unwrapCommand(commands.setBomActive(id, isActive)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: productionKeys.scope(scope) });
      }
    },
  });
}

export function useProductionFeasibility(
  scope: QueryScope | null,
  finishedItemId: string,
  qty: string,
) {
  const cleanId = finishedItemId.trim();
  const cleanQty = qty.trim();
  const validQty =
    /^(0|[1-9]\d*)(\.\d{1,3})?$/.test(cleanQty) &&
    !/^0(\.0+)?$/.test(cleanQty);

  return useQuery({
    queryKey: scope
      ? [...productionKeys.scope(scope), "feasibility", cleanId, cleanQty]
      : ["production", "feasibility", "disabled"],
    queryFn: () =>
      unwrapCommand(commands.checkProductionFeasibility(cleanId, cleanQty)),
    enabled: scope !== null && cleanId.length > 0 && validQty,
  });
}

export function useProductionOrdersList(
  scope: QueryScope | null,
  filters: ProductionOrderListFilters,
) {
  return useQuery({
    queryKey: scope
      ? productionKeys.list(scope, {
          status: filters.status,
          finishedItemId: filters.finishedItemId,
          dateFrom: filters.dateFrom,
          dateTo: filters.dateTo,
          search: filters.search,
          limit: filters.limit,
          offset: filters.offset,
        })
      : ["production", "orders", "disabled"],
    queryFn: () =>
      unwrapCommand(
        commands.listProductionOrders(toListOrdersInput(scope, filters)),
      ),
    enabled: scope !== null,
    placeholderData: keepPreviousData,
  });
}

export function useProductionOrderDetail(scope: QueryScope | null, id?: string) {
  return useQuery({
    queryKey:
      scope && id
        ? productionKeys.detail(scope, id)
        : ["production", "order", "disabled"],
    queryFn: () => {
      if (!id) throw new Error("Production order id missing");
      return unwrapCommand(commands.getProductionOrder(id));
    },
    enabled: scope !== null && Boolean(id),
  });
}

export function useCreateProductionOrderDraft(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: ProductionOrderInput) =>
      unwrapCommand(commands.createProductionOrderDraft(input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: productionKeys.scope(scope) });
      }
    },
  });
}

export function useUpdateProductionOrderDraft(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: ProductionOrderInput }) =>
      unwrapCommand(commands.updateProductionOrderDraft(id, input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: productionKeys.scope(scope) });
      }
    },
  });
}

export function useStartProductionOrder(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: StartProductionOrderInput) =>
      unwrapCommand(commands.startProductionOrder(input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: productionKeys.scope(scope) });
      }
    },
  });
}

export function useCompleteProductionOrder(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CompleteProductionOrderInput) =>
      unwrapCommand(commands.completeProductionOrder(input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: productionKeys.scope(scope) });
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
        void qc.invalidateQueries({ queryKey: catalogKeys.scope(scope) });
      }
    },
  });
}

export function useCancelProductionOrder(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CancelProductionOrderInput) =>
      unwrapCommand(commands.cancelProductionOrder(input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: productionKeys.scope(scope) });
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
        void qc.invalidateQueries({ queryKey: catalogKeys.scope(scope) });
      }
    },
  });
}
