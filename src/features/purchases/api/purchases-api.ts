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
  type ExportPurchasePdfInput,
  type ListPurchaseBillsInput,
  type PurchaseBillInput,
} from "@/types/generated/bindings";
import { purchasesKeys } from "@/features/purchases/api/query-keys";
import { paymentsKeys } from "@/features/payments/api/query-keys";
import { inventoryKeys } from "@/features/inventory/api/query-keys";

export type PurchaseListFilters = {
  docType: "all" | "purchase_bill" | "purchase_order" | "purchase_return";
  status: "all" | "draft" | "posted" | "cancelled";
  vendorId: string;
  dateFrom: string;
  dateTo: string;
  search: string;
  sortBy:
    | "bill_date"
    | "vendor_invoice_no"
    | "vendor_name"
    | "grand_total"
    | "eligible_itc"
    | "vendor_payable"
    | "status";
  sortDir: "asc" | "desc";
  limit: number;
  offset: number;
};

export function toListPurchaseInput(
  scope: QueryScope | null,
  filters: PurchaseListFilters,
): ListPurchaseBillsInput {
  return {
    financial_year_id: scope?.financialYearId ?? null,
    doc_type: filters.docType,
    status: filters.status,
    vendor_id: filters.vendorId.trim() || null,
    date_from: filters.dateFrom.trim() || null,
    date_to: filters.dateTo.trim() || null,
    search: filters.search.trim() || null,
    sort_by: filters.sortBy,
    sort_dir: filters.sortDir,
    limit: filters.limit,
    offset: filters.offset,
  };
}

export function usePurchaseBillsList(
  scope: QueryScope | null,
  filters: PurchaseListFilters,
) {
  return useQuery({
    queryKey: scope
      ? purchasesKeys.list(scope, filters)
      : [...purchasesKeys.all, "unscoped", filters],
    queryFn: () =>
      unwrapCommand(
        commands.listPurchaseBills(toListPurchaseInput(scope, filters)),
      ),
    enabled: scope !== null,
    placeholderData: keepPreviousData,
  });
}

export function usePurchaseBillDetail(
  scope: QueryScope | null,
  id: string | undefined,
) {
  return useQuery({
    queryKey:
      scope && id
        ? purchasesKeys.detail(scope, id)
        : [...purchasesKeys.all, "detail-unscoped", id ?? ""],
    queryFn: () => unwrapCommand(commands.getPurchaseBill(id ?? "")),
    enabled: scope !== null && Boolean(id),
  });
}

export function useVendorInvoiceDuplicateCheck(params: {
  vendorId: string;
  financialYearId: string | null;
  vendorInvoiceNo: string;
  docType: string;
  excludeId: string | null;
}) {
  const trimmedNo = params.vendorInvoiceNo.trim();
  return useQuery({
    queryKey: [
      ...purchasesKeys.all,
      "dup-check",
      params.vendorId,
      params.financialYearId,
      trimmedNo,
      params.docType,
      params.excludeId,
    ],
    queryFn: () =>
      unwrapCommand(
        commands.checkVendorInvoiceDuplicate(
          params.vendorId,
          params.financialYearId ?? "",
          trimmedNo,
          params.docType,
          params.excludeId,
        ),
      ),
    enabled: Boolean(
      params.vendorId &&
        params.financialYearId &&
        trimmedNo.length > 0 &&
        params.docType !== "purchase_order",
    ),
  });
}

export function useCreatePurchaseDraft(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: PurchaseBillInput) =>
      unwrapCommand(commands.createPurchaseDraft(input)),
    onSuccess: (created) => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: purchasesKeys.lists(scope) });
        qc.setQueryData(purchasesKeys.detail(scope, created.id), created);
      }
    },
  });
}

export function useUpdatePurchaseDraft(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: PurchaseBillInput }) =>
      unwrapCommand(commands.updatePurchaseDraft(id, input)),
    onSuccess: (updated) => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: purchasesKeys.lists(scope) });
        qc.setQueryData(purchasesKeys.detail(scope, updated.id), updated);
      }
    },
  });
}

export function usePostPurchaseBill(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrapCommand(commands.postPurchaseBill(id)),
    onSuccess: (posted) => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: purchasesKeys.lists(scope) });
        qc.setQueryData(purchasesKeys.detail(scope, posted.id), posted);
        void qc.invalidateQueries({ queryKey: paymentsKeys.all });
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
      }
    },
  });
}

export function useCancelPurchaseBill(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) =>
      unwrapCommand(commands.cancelPurchaseBill(id, reason)),
    onSuccess: (cancelled) => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: purchasesKeys.lists(scope) });
        qc.setQueryData(purchasesKeys.detail(scope, cancelled.id), cancelled);
        void qc.invalidateQueries({ queryKey: paymentsKeys.all });
        void qc.invalidateQueries({ queryKey: inventoryKeys.scope(scope) });
      }
    },
  });
}

export function useDuplicatePurchaseAsDocType(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({
      sourceId,
      targetDocType,
      targetBillDate,
      targetFinancialYearId,
    }: {
      sourceId: string;
      targetDocType: string | null;
      targetBillDate: string;
      targetFinancialYearId: string;
    }) =>
      unwrapCommand(
        commands.duplicatePurchaseAsDocType(
          sourceId,
          targetDocType,
          targetBillDate,
          targetFinancialYearId,
        ),
      ),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: purchasesKeys.lists(scope) });
      }
    },
  });
}

export function useExportPurchasePdf() {
  return useMutation({
    mutationFn: (input: ExportPurchasePdfInput) =>
      unwrapCommand(commands.exportPurchasePdf(input)),
  });
}
