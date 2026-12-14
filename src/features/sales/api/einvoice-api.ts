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
  type ImportEinvoiceResponseInput,
  type ListPendingIrnInput,
  type RecordPortalCancellationInput,
} from "@/types/generated/bindings";
import { salesKeys } from "@/features/sales/api/query-keys";

const REGISTRATION_KEY = "einvoice-registration";
const PENDING_KEY = "einvoice-pending";

export const einvoiceKeys = {
  registration: (scope: QueryScope, invoiceId: string) =>
    [...salesKeys.scope(scope), REGISTRATION_KEY, invoiceId] as const,
  pending: (scope: QueryScope, asOfDate: string) =>
    [...salesKeys.scope(scope), PENDING_KEY, asOfDate] as const,
  pendingScope: (scope: QueryScope) =>
    [...salesKeys.scope(scope), PENDING_KEY] as const,
};

/**
 * Returns the imported IRP registration for one issued document, or null when
 * the response has not been imported yet.
 */
export function useEinvoiceRegistration(
  scope: QueryScope | null,
  invoiceId: string | undefined,
) {
  return useQuery({
    queryKey:
      scope && invoiceId
        ? einvoiceKeys.registration(scope, invoiceId)
        : [...salesKeys.all, REGISTRATION_KEY, "unscoped", invoiceId ?? ""],
    queryFn: () =>
      unwrapCommand(commands.getEinvoiceRegistration(invoiceId ?? "")),
    enabled: scope !== null && Boolean(invoiceId),
  });
}

export function useImportEinvoiceResponse(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: ImportEinvoiceResponseInput) =>
      unwrapCommand(commands.importEinvoiceResponse(input, "user")),
    onSuccess: (_registration, input) => {
      if (!scope) return;
      void queryClient.invalidateQueries({
        queryKey: einvoiceKeys.registration(scope, input.invoice_id),
      });
      void queryClient.invalidateQueries({
        queryKey: einvoiceKeys.pendingScope(scope),
      });
    },
  });
}

export function usePendingIrnInvoices(
  scope: QueryScope | null,
  asOfDate?: string,
) {
  const input: ListPendingIrnInput = {
    business_id: scope?.businessId ?? "",
    financial_year_id: scope?.financialYearId ?? null,
    as_of_date: asOfDate?.trim() || null,
  };
  const keyDate = input.as_of_date ?? "today";
  return useQuery({
    queryKey: scope
      ? einvoiceKeys.pending(scope, keyDate)
      : [...salesKeys.all, PENDING_KEY, "unscoped", keyDate],
    queryFn: () => unwrapCommand(commands.listPendingIrnInvoices(input)),
    enabled: scope !== null,
    placeholderData: keepPreviousData,
  });
}

export function useRecordPortalCancellation(scope: QueryScope | null) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: RecordPortalCancellationInput) =>
      unwrapCommand(commands.recordPortalEinvoiceCancellation(input, "user")),
    onSuccess: (_cancellation, input) => {
      if (!scope) return;
      void queryClient.invalidateQueries({
        queryKey: einvoiceKeys.registration(scope, input.invoice_id),
      });
      void queryClient.invalidateQueries({
        queryKey: einvoiceKeys.pendingScope(scope),
      });
    },
  });
}
