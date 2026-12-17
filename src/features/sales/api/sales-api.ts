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
  type ConstructionContextDto,
  type ConstructionDeductionsInput,
  type ConstructionInvoiceInput,
  type ExportSalesInvoicePdfInput,
  type InvoicePreviewInput,
  type ListSalesInvoicesInput,
  type ListWorkOrdersInput,
  type ProjectInput,
  type SalesInvoiceInput,
  type WorkOrderInput,
} from "@/types/generated/bindings";
import { salesKeys } from "@/features/sales/api/query-keys";
import { inventoryKeys } from "@/features/inventory/api/query-keys";

export type SalesListFilters = {
  docType:
    | "all"
    | "sales_invoice"
    | "proforma_invoice"
    | "quotation"
    | "delivery_challan"
    | "sales_order"
    | "credit_note"
    | "debit_note";
  status: "all" | "draft" | "issued" | "cancelled";
  partyId: string;
  projectId: string;
  dateFrom: string;
  dateTo: string;
  search: string;
  sortBy: "doc_date" | "doc_number" | "party_name" | "grand_total" | "status";
  sortDir: "asc" | "desc";
  limit: number;
  offset: number;
};

export function toListSalesInput(
  scope: QueryScope | null,
  filters: SalesListFilters,
): ListSalesInvoicesInput {
  return {
    financial_year_id: scope?.financialYearId ?? null,
    doc_type: filters.docType,
    status: filters.status,
    party_id: filters.partyId.trim() || null,
    date_from: filters.dateFrom.trim() || null,
    date_to: filters.dateTo.trim() || null,
    min_amount: null,
    max_amount: null,
    search: filters.search.trim() || null,
    project_id: filters.projectId.trim() || null,
    sort_by: filters.sortBy,
    sort_dir: filters.sortDir,
    limit: filters.limit,
    offset: filters.offset,
  };
}

export function useSalesInvoicesList(
  scope: QueryScope | null,
  filters: SalesListFilters,
) {
  return useQuery({
    queryKey: scope
      ? salesKeys.list(scope, filters)
      : [...salesKeys.all, "unscoped", filters],
    queryFn: () =>
      unwrapCommand(commands.listSalesInvoices(toListSalesInput(scope, filters))),
    enabled: scope !== null,
    placeholderData: keepPreviousData,
  });
}

export function useSalesInvoiceDetail(
  scope: QueryScope | null,
  id: string | undefined,
) {
  return useQuery({
    queryKey:
      scope && id
        ? salesKeys.detail(scope, id)
        : [...salesKeys.all, "detail-unscoped", id ?? ""],
    queryFn: () => unwrapCommand(commands.getSalesInvoice(id ?? "")),
    enabled: scope !== null && Boolean(id),
  });
}

export function useInvoicePreview(input: InvoicePreviewInput | null) {
  return useQuery({
    queryKey: [...salesKeys.all, "preview", input],
    queryFn: () => {
      if (!input) {
        throw new Error("Preview input required");
      }
      return unwrapCommand(commands.calcInvoicePreview(input));
    },
    enabled: input !== null && input.lines.length > 0,
    placeholderData: keepPreviousData,
  });
}

export function useLastSaleRates(
  scope: QueryScope | null,
  partyId: string | undefined,
  itemIds: readonly string[],
) {
  const uniqueItems = [...new Set(itemIds.filter(Boolean))].sort();
  return useQuery({
    queryKey: [
      ...salesKeys.all,
      "last-rates",
      scope?.financialYearId ?? "",
      partyId ?? "",
      uniqueItems.join(","),
    ],
    queryFn: () =>
      partyId
        ? unwrapCommand(commands.getLastSaleRates(partyId, uniqueItems))
        : Promise.resolve([]),
    enabled: scope !== null && Boolean(partyId) && uniqueItems.length > 0,
    staleTime: 60_000,
  });
}

export function useCreateSalesDraft(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: SalesInvoiceInput) =>
      unwrapCommand(commands.createSalesDraft(input)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: salesKeys.scope(scope) });
      }
    },
  });
}

export function useUpdateSalesDraft(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, input }: { id: string; input: SalesInvoiceInput }) =>
      unwrapCommand(commands.updateSalesDraft(id, input)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: salesKeys.scope(scope) });
      }
    },
  });
}

export function useIssueSalesInvoice(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrapCommand(commands.issueSalesInvoice(id, null)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: salesKeys.scope(scope) });
        void queryClient.invalidateQueries({
          queryKey: inventoryKeys.scope(scope),
        });
      }
    },
  });
}

export function useCancelSalesInvoice(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) =>
      unwrapCommand(commands.cancelSalesInvoice(id, reason, null)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: salesKeys.scope(scope) });
        void queryClient.invalidateQueries({
          queryKey: inventoryKeys.scope(scope),
        });
      }
    },
  });
}

export function useDuplicateSalesInvoice(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      sourceId,
      targetDocDate,
      targetFinancialYearId,
    }: {
      sourceId: string;
      targetDocDate: string;
      targetFinancialYearId: string;
    }) =>
      unwrapCommand(
        commands.duplicateSalesInvoiceAsDraft(
          sourceId,
          targetDocDate,
          targetFinancialYearId,
        ),
      ),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: salesKeys.scope(scope) });
      }
    },
  });
}

export function useDuplicateSalesAsDocType(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      sourceId,
      targetDocType,
      targetDocDate,
      targetFinancialYearId,
    }: {
      sourceId: string;
      targetDocType: string | null;
      targetDocDate: string;
      targetFinancialYearId: string;
    }) =>
      unwrapCommand(
        commands.duplicateSalesDocumentAsType(
          sourceId,
          targetDocType,
          targetDocDate,
          targetFinancialYearId,
        ),
      ),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: salesKeys.scope(scope) });
      }
    },
  });
}

export function useProjects(scope: QueryScope | null, partyId?: string) {
  return useQuery({
    queryKey: scope
      ? [...salesKeys.scope(scope), "projects", partyId ?? null]
      : [...salesKeys.all, "unscoped-projects", partyId ?? null],
    queryFn: () => unwrapCommand(commands.listProjects(partyId?.trim() || null)),
    enabled: scope !== null,
    staleTime: 60_000,
  });
}

export function useWorkOrders(scope: QueryScope | null, projectId: string) {
  const input: ListWorkOrdersInput = {
    project_id: projectId.trim() || null,
  };
  return useQuery({
    queryKey: scope
      ? [...salesKeys.scope(scope), "work-orders", projectId]
      : [...salesKeys.all, "unscoped-work-orders", projectId],
    queryFn: () => unwrapCommand(commands.listWorkOrders(input)),
    enabled: scope !== null && Boolean(projectId.trim()),
    staleTime: 30_000,
  });
}

export function useConstructionContext(
  scope: QueryScope | null,
  workOrderId: string,
  excludeInvoiceId?: string | null,
) {
  return useQuery<ConstructionContextDto>({
    queryKey: scope
      ? [...salesKeys.scope(scope), "construction-context", workOrderId, excludeInvoiceId ?? null]
      : [...salesKeys.all, "unscoped-construction-context", workOrderId],
    queryFn: () =>
      unwrapCommand(
        commands.getConstructionContext(
          workOrderId,
          excludeInvoiceId?.trim() || null,
        ),
      ),
    enabled: scope !== null && Boolean(workOrderId.trim()),
    staleTime: 10_000,
  });
}

export function useConstructionDeductions(
  input: ConstructionDeductionsInput | null,
) {
  return useQuery({
    queryKey: ["construction-deductions", input],
    queryFn: () => unwrapCommand(commands.calcConstructionDeductions(input!)),
    enabled: input !== null,
    staleTime: 5_000,
  });
}

export function useSaveConstructionDetails(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      invoiceId,
      input,
    }: {
      invoiceId: string;
      input: ConstructionInvoiceInput;
    }) => unwrapCommand(commands.saveConstructionDetails(invoiceId, input)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: salesKeys.scope(scope) });
      }
    },
  });
}

export function useCreateProject(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: ProjectInput) =>
      unwrapCommand(commands.createProject(input)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: salesKeys.scope(scope) });
      }
    },
  });
}

export function useCreateWorkOrder(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: WorkOrderInput) =>
      unwrapCommand(commands.createWorkOrder(input)),
    onSuccess: () => {
      if (scope) {
        void queryClient.invalidateQueries({ queryKey: salesKeys.scope(scope) });
      }
    },
  });
}

export function useExportGstPortalJson() {
  return useMutation({
    mutationFn: (input: Parameters<typeof commands.exportGstPortalJson>[0]) =>
      unwrapCommand<boolean>(commands.exportGstPortalJson(input)),
  });
}

export function useExportSalesInvoicePdf() {
  return useMutation({
    mutationFn: (input: ExportSalesInvoicePdfInput) =>
      unwrapCommand(commands.exportSalesInvoicePdf(input)),
  });
}
