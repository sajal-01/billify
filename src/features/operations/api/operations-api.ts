// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import {
  commands,
  type CommissionReportInput,
  type CostCentreInput,
  type CostCentreSummaryInput,
  type CreateRecurringInvoiceInput,
  type ExpenseVoucherInput,
  type ListExpenseVouchersInput,
  type PendingOrdersInput,
  type SalesmanInput,
} from "@/types/generated/bindings";

export const operationsKeys = {
  all: ["b14-operations"] as const,
};

export function usePendingSalesOrders(input: PendingOrdersInput, enabled = true) {
  return useQuery({
    queryKey: [...operationsKeys.all, "pending-orders", input] as const,
    queryFn: () => unwrapCommand(commands.listPendingSalesOrders(input)),
    enabled,
  });
}

export function useSalesmen(activeOnly = false) {
  return useQuery({
    queryKey: [...operationsKeys.all, "salesmen", activeOnly] as const,
    queryFn: () => unwrapCommand(commands.listSalesmen(activeOnly)),
  });
}

export function useCreateSalesman() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: SalesmanInput) =>
      unwrapCommand(commands.createSalesman(input, "user")),
    onSuccess: () => void qc.invalidateQueries({ queryKey: operationsKeys.all }),
  });
}

export function useSalesmanCommissionReport(input: CommissionReportInput, enabled = true) {
  return useQuery({
    queryKey: [...operationsKeys.all, "commission", input] as const,
    queryFn: () => unwrapCommand(commands.getSalesmanCommissionReport(input)),
    enabled,
  });
}

export function useCostCentres(activeOnly = false) {
  return useQuery({
    queryKey: [...operationsKeys.all, "cost-centres", activeOnly] as const,
    queryFn: () => unwrapCommand(commands.listCostCentres(activeOnly)),
  });
}

export function useCreateCostCentre() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CostCentreInput) =>
      unwrapCommand(commands.createCostCentre(input, "user")),
    onSuccess: () => void qc.invalidateQueries({ queryKey: operationsKeys.all }),
  });
}

export function useCostCentreSummary(input: CostCentreSummaryInput, enabled = true) {
  return useQuery({
    queryKey: [...operationsKeys.all, "cost-centre-summary", input] as const,
    queryFn: () => unwrapCommand(commands.getCostCentreSummary(input)),
    enabled,
  });
}

export function useExpenseVouchers(input: ListExpenseVouchersInput) {
  return useQuery({
    queryKey: [...operationsKeys.all, "expenses", input] as const,
    queryFn: () => unwrapCommand(commands.listExpenseVouchers(input)),
  });
}

export function usePreviewExpenseVoucher() {
  return useMutation({
    mutationFn: (input: ExpenseVoucherInput) =>
      unwrapCommand(commands.previewExpenseVoucher(input)),
  });
}

export function useCreateExpenseVoucher() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: ExpenseVoucherInput) =>
      unwrapCommand(commands.createExpenseVoucherDraft(input, "user")),
    onSuccess: () => void qc.invalidateQueries({ queryKey: operationsKeys.all }),
  });
}

export function usePostExpenseVoucher() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => unwrapCommand(commands.postExpenseVoucher(id, "user")),
    onSuccess: () => void qc.invalidateQueries({ queryKey: operationsKeys.all }),
  });
}

export function useCancelExpenseVoucher() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) =>
      unwrapCommand(commands.cancelExpenseVoucher(id, reason, "user")),
    onSuccess: () => void qc.invalidateQueries({ queryKey: operationsKeys.all }),
  });
}

export function useRecurringInvoices() {
  return useQuery({
    queryKey: [...operationsKeys.all, "recurring"] as const,
    queryFn: () => unwrapCommand(commands.listRecurringInvoices()),
  });
}

export function useCreateRecurringInvoice() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateRecurringInvoiceInput) =>
      unwrapCommand(commands.createRecurringInvoice(input, "user")),
    onSuccess: () => void qc.invalidateQueries({ queryKey: operationsKeys.all }),
  });
}

export function useSetRecurringInvoiceActive() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, isActive }: { id: string; isActive: boolean }) =>
      unwrapCommand(commands.setRecurringInvoiceActive(id, isActive, "user")),
    onSuccess: () => void qc.invalidateQueries({ queryKey: operationsKeys.all }),
  });
}

export function useGenerateDueRecurringInvoices() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (today: string) =>
      unwrapCommand(commands.generateDueRecurringInvoices(today, "user")),
    onSuccess: () => void qc.invalidateQueries({ queryKey: operationsKeys.all }),
  });
}
