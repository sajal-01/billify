// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import {
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import { type QueryScope } from "@/lib/ipc/query-keys";
import {
  commands,
  type TransitionDocumentInput,
} from "@/types/generated/bindings";
import { salesKeys } from "@/features/sales/api/query-keys";
import { purchasesKeys } from "@/features/purchases/api/query-keys";
import { paymentsKeys } from "@/features/payments/api/query-keys";

/**
 * Document workflow data is shared across the sales and purchase pages, so all
 * keys live under one prefix. Mutations invalidate that prefix plus the
 * accounting scopes they can affect.
 */
export const documentWorkflowKeys = {
  all: ["document-workflow"] as const,
  workflow: (docType: string, id: string) =>
    ["document-workflow", "workflow", docType, id] as const,
  links: (docType: string, id: string) =>
    ["document-workflow", "links", docType, id] as const,
  pendingReturns: (asOfDate: string) =>
    ["document-workflow", "pending-returns", asOfDate] as const,
  openPurchaseOrders: (businessId: string, financialYearId: string) =>
    ["document-workflow", "open-purchase-orders", businessId, financialYearId] as const,
  advanceCandidates: (scope: QueryScope, partyId: string) =>
    ["document-workflow", "advance-candidates", scope, partyId] as const,
};

function invalidateDocumentScopes(
  queryClient: ReturnType<typeof useQueryClient>,
  scope: QueryScope | null,
  options: { sales?: boolean; purchases?: boolean; payments?: boolean } = {},
) {
  void queryClient.invalidateQueries({ queryKey: documentWorkflowKeys.all });
  if (!scope) return;
  if (options.sales !== false) {
    void queryClient.invalidateQueries({ queryKey: salesKeys.scope(scope) });
  }
  if (options.purchases !== false) {
    void queryClient.invalidateQueries({ queryKey: purchasesKeys.scope(scope) });
  }
  if (options.payments) {
    void queryClient.invalidateQueries({ queryKey: paymentsKeys.scope(scope) });
  }
}

export function useDocumentWorkflow(
  docType: string,
  id: string,
  enabled = true,
) {
  return useQuery({
    queryKey: documentWorkflowKeys.workflow(docType, id),
    queryFn: () => unwrapCommand(commands.getDocumentWorkflow(docType, id)),
    enabled: enabled && Boolean(docType) && Boolean(id),
  });
}

export function useTransitionDocument(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: TransitionDocumentInput) =>
      unwrapCommand(commands.transitionDocument(input)),
    onSuccess: () => invalidateDocumentScopes(queryClient, scope),
  });
}

/**
 * A single line selected for partial conversion. Quantities are decimal
 * strings with at most three decimals; never JS numbers.
 */
export type ConversionLineQuantity = {
  line_no: number;
  quantity: string;
};

export type ConversionSelection = {
  lines: ConversionLineQuantity[];
};

/**
 * The backend is gaining an optional per-line quantity selection while keeping
 * `line_numbers: []` as the full-conversion path. The generated binding does
 * not carry the field yet, so this type widens `ConvertDocumentInput`
 * structurally and is assignable to the generated command argument.
 */
/**
 * Construction (BOQ) details required when converting into a construction
 * invoice. The target is still a real sales invoice draft; these fields attach
 * the project/work-order linkage. Dates are ISO date strings.
 */
export type ConstructionConversionDetails = {
  project_id: string;
  work_order_id: string;
  bill_type?: string;
  role_preset?: string;
  bill_period_from?: string;
  bill_period_to?: string;
};

export type ConvertDocumentRequest = {
  source_doc_type: string;
  source_doc_id: string;
  target_doc_type: string;
  target_doc_date: string;
  target_financial_year_id: string;
  line_numbers?: number[];
  lock_quoted_prices?: boolean;
  line_quantities?: ConversionLineQuantity[];
  construction?: ConstructionConversionDetails;
};

export function useConvertDocument(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: ConvertDocumentRequest) =>
      unwrapCommand(commands.convertDocument(input)),
    onSuccess: () => invalidateDocumentScopes(queryClient, scope),
  });
}

export function useDocumentLinks(
  docType: string,
  id: string,
  enabled = true,
) {
  return useQuery({
    queryKey: documentWorkflowKeys.links(docType, id),
    queryFn: () => unwrapCommand(commands.listDocumentLinks(docType, id)),
    enabled: enabled && Boolean(docType) && Boolean(id),
  });
}

export function useLinkAdvanceReceipt(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      proformaId,
      paymentId,
    }: {
      proformaId: string;
      paymentId: string;
    }) =>
      unwrapCommand(commands.linkAdvanceReceipt(proformaId, paymentId)),
    onSuccess: () =>
      invalidateDocumentScopes(queryClient, scope, { payments: true }),
  });
}

export function useReviseQuotation(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (quotationId: string) =>
      unwrapCommand(commands.reviseQuotation(quotationId)),
    onSuccess: () => invalidateDocumentScopes(queryClient, scope),
  });
}

export function useMarkChallanDelivered(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      id,
      receiverName,
      ackAt,
    }: {
      id: string;
      receiverName: string;
      ackAt: string;
    }) =>
      unwrapCommand(
        commands.markChallanDelivered(id, receiverName, ackAt),
      ),
    onSuccess: () => invalidateDocumentScopes(queryClient, scope),
  });
}

export function usePendingReturns(asOfDate: string, enabled = true) {
  return useQuery({
    queryKey: documentWorkflowKeys.pendingReturns(asOfDate),
    queryFn: () => unwrapCommand(commands.listPendingReturns(asOfDate)),
    enabled: enabled && Boolean(asOfDate),
  });
}

export function useOpenPurchaseOrders(
  businessId: string,
  financialYearId: string,
  enabled = true,
) {
  return useQuery({
    queryKey: documentWorkflowKeys.openPurchaseOrders(
      businessId,
      financialYearId,
    ),
    queryFn: () =>
      unwrapCommand(
        commands.listOpenPurchaseOrders(businessId, financialYearId),
      ),
    enabled: enabled && Boolean(businessId) && Boolean(financialYearId),
  });
}

/**
 * Read-only list of posted receipts for the advance-receipt picker. Reuses the
 * payments command rather than duplicating the query shape.
 */
export function useAdvanceReceiptCandidates(
  scope: QueryScope | null,
  partyId: string,
  enabled = true,
) {
  return useQuery({
    queryKey: scope
      ? documentWorkflowKeys.advanceCandidates(scope, partyId)
      : [...documentWorkflowKeys.all, "advance-candidates", "unscoped"],
    queryFn: () =>
      unwrapCommand(
        commands.listPayments({
          financial_year_id: scope?.financialYearId ?? null,
          party_id: partyId,
          payment_type: "receipt",
          mode: "all",
          status: "posted",
          date_from: null,
          date_to: null,
          unallocated_only: false,
          search: null,
          sort_by: "payment_date",
          sort_dir: "desc",
          limit: 50,
          offset: 0,
        }),
      ),
    enabled: enabled && scope !== null && Boolean(partyId),
  });
}
