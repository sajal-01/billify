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
import { partiesKeys } from "@/features/parties/api/query-keys";
import { purchasesKeys } from "@/features/purchases/api/query-keys";
import { salesKeys } from "@/features/sales/api/query-keys";
import { paymentsKeys } from "@/features/payments/api/query-keys";
import {
  commands,
  type AgeingQueryInput,
  type ExportPartyLedgerPdfInput,
  type ListPaymentsInput,
  type PartyLedgerInput,
  type PaymentAllocationInput,
  type RecordPaymentInput,
} from "@/types/generated/bindings";

export type PaymentsListFilters = {
  paymentType: "all" | "receipt" | "payment";
  mode: "all" | "cash" | "bank" | "upi" | "cheque" | "card" | "other";
  status: "all" | "posted" | "reversed";
  partyId: string;
  unallocatedOnly: boolean;
  search: string;
  sortBy: "payment_date" | "doc_number" | "party_name" | "mode" | "amount" | "unallocated_amount" | "status";
  sortDir: "asc" | "desc";
  limit: number;
  offset: number;
};

export function usePaymentsList(
  scope: QueryScope | null,
  filters: PaymentsListFilters,
) {
  const input: ListPaymentsInput | null = scope
    ? {
        financial_year_id: scope.financialYearId,
        party_id: filters.partyId || null,
        payment_type: filters.paymentType,
        mode: filters.mode,
        status: filters.status,
        date_from: null,
        date_to: null,
        unallocated_only: filters.unallocatedOnly,
        search: filters.search.trim() || null,
        sort_by: filters.sortBy,
        sort_dir: filters.sortDir,
        limit: filters.limit,
        offset: filters.offset,
      }
    : null;

  return useQuery({
    queryKey: scope
      ? paymentsKeys.list(scope, filters)
      : [...paymentsKeys.all, "unscoped-list"],
    queryFn: () => {
      if (!input) throw new Error("Scope required");
      return unwrapCommand(commands.listPayments(input));
    },
    enabled: scope !== null,
    placeholderData: keepPreviousData,
  });
}

export function usePaymentDetail(scope: QueryScope | null, id?: string) {
  return useQuery({
    queryKey:
      scope && id
        ? paymentsKeys.detail(scope, id)
        : [...paymentsKeys.all, "unscoped-detail"],
    queryFn: () => {
      if (!id) throw new Error("Payment ID required");
      return unwrapCommand(commands.getPayment(id));
    },
    enabled: scope !== null && Boolean(id),
  });
}

export function usePartyOpenInvoices(
  scope: QueryScope | null,
  partyId?: string,
  asOfDate?: string,
) {
  return useQuery({
    queryKey:
      scope && partyId
        ? [...paymentsKeys.scope(scope), "open-invoices", partyId, asOfDate ?? ""]
        : [...paymentsKeys.all, "unscoped-open-invoices"],
    queryFn: () => {
      if (!partyId) throw new Error("Party ID required");
      return unwrapCommand(
        commands.listPartyOpenInvoices(partyId, asOfDate ?? null),
      );
    },
    enabled: scope !== null && Boolean(partyId),
  });
}

export function usePartyOpenPurchaseBills(
  scope: QueryScope | null,
  partyId?: string,
  asOfDate?: string,
) {
  return useQuery({
    queryKey:
      scope && partyId
        ? [
            ...paymentsKeys.scope(scope),
            "open-purchase-bills",
            partyId,
            asOfDate ?? "",
          ]
        : [...paymentsKeys.all, "unscoped-open-purchase-bills"],
    queryFn: () => {
      if (!partyId) throw new Error("Party ID required");
      return unwrapCommand(
        commands.listPartyOpenPurchaseBills(partyId, asOfDate ?? null),
      );
    },
    enabled: scope !== null && Boolean(partyId),
  });
}

export function useOutstandingAgeing(
  scope: QueryScope | null,
  query: AgeingQueryInput,
) {
  return useQuery({
    queryKey: scope
      ? [...paymentsKeys.scope(scope), "ageing", query]
      : [...paymentsKeys.all, "unscoped-ageing"],
    queryFn: () => unwrapCommand(commands.getOutstandingAgeing(query)),
    enabled: scope !== null,
    placeholderData: keepPreviousData,
  });
}

export function usePartyLedger(
  scope: QueryScope | null,
  query: PartyLedgerInput,
) {
  return useQuery({
    queryKey:
      scope && query.party_id
        ? [...paymentsKeys.scope(scope), "ledger", query]
        : [...paymentsKeys.all, "unscoped-ledger"],
    queryFn: () => unwrapCommand(commands.getPartyLedger(query)),
    enabled: scope !== null && Boolean(query.party_id),
    placeholderData: keepPreviousData,
  });
}

function invalidatePaymentRelated(
  queryClient: ReturnType<typeof useQueryClient>,
  scope: QueryScope | null,
) {
  if (!scope) return;
  void queryClient.invalidateQueries({ queryKey: paymentsKeys.scope(scope) });
  void queryClient.invalidateQueries({ queryKey: salesKeys.scope(scope) });
  void queryClient.invalidateQueries({ queryKey: purchasesKeys.scope(scope) });
  void queryClient.invalidateQueries({ queryKey: partiesKeys.scope(scope) });
}

export function useRecordPayment(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: RecordPaymentInput) =>
      unwrapCommand(commands.recordPayment(input)),
    onSuccess: () => invalidatePaymentRelated(queryClient, scope),
  });
}

export function useEditPaymentAllocations(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      paymentId,
      allocations,
    }: {
      paymentId: string;
      allocations: PaymentAllocationInput[];
    }) =>
      unwrapCommand(commands.editPaymentAllocations(paymentId, allocations)),
    onSuccess: () => invalidatePaymentRelated(queryClient, scope),
  });
}

export function useUpdateChequeStatus(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      paymentId,
      chequeStatus,
    }: {
      paymentId: string;
      chequeStatus: string;
    }) =>
      unwrapCommand(commands.updateChequeStatus(paymentId, chequeStatus)),
    onSuccess: () => invalidatePaymentRelated(queryClient, scope),
  });
}

export function useReversePayment(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({
      paymentId,
      reversalDate,
      reason,
      markChequeBounced,
    }: {
      paymentId: string;
      reversalDate: string;
      reason: string;
      markChequeBounced: boolean;
    }) =>
      unwrapCommand(
        commands.reversePayment(
          paymentId,
          reversalDate,
          reason,
          markChequeBounced,
        ),
      ),
    onSuccess: () => invalidatePaymentRelated(queryClient, scope),
  });
}

export function useExportPartyLedgerPdf() {
  return useMutation({
    mutationFn: (input: ExportPartyLedgerPdfInput) =>
      unwrapCommand(commands.exportPartyLedgerPdf(input)),
  });
}
