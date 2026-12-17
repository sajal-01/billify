// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import {
  commands,
  type CommitReceivedInvoiceInput,
  type FollowupMessageInput,
  type ListReceivedInvoicesInput,
  type PeriodInput,
  type PreviewReceivedInvoiceInput,
  type ReconciliationInput,
  type SaveReceivedInvoiceMappingInput,
  type SetGstr2bToleranceInput,
  type SetImsDecisionInput,
} from "@/types/generated/bindings";

export const gstr2bKeys = {
  all: ["gstr2b"] as const,
  period: (gstin: string, taxPeriod: string) =>
    [...gstr2bKeys.all, gstin, taxPeriod] as const,
  reconciliation: (
    gstin: string,
    taxPeriod: string,
    days: number | null,
    paise: number | null,
  ) => [...gstr2bKeys.period(gstin, taxPeriod), "reconciliation", days, paise] as const,
  invoices: (input: ListReceivedInvoicesInput) =>
    [...gstr2bKeys.period(input.gstin, input.tax_period), "invoices", input.bucket ?? "all"] as const,
  itc: (gstin: string, taxPeriod: string) =>
    [...gstr2bKeys.period(gstin, taxPeriod), "itc"] as const,
  followups: (gstin: string, taxPeriod: string) =>
    [...gstr2bKeys.period(gstin, taxPeriod), "followups"] as const,
  tolerance: () => [...gstr2bKeys.all, "tolerance"] as const,
  exportStatus: () => [...gstr2bKeys.all, "export-status"] as const,
};

export function useGstr2bTolerance() {
  return useQuery({
    queryKey: gstr2bKeys.tolerance(),
    queryFn: () => unwrapCommand(commands.getGstr2bToleranceSettings()),
  });
}

export function useSetGstr2bTolerance() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: SetGstr2bToleranceInput) =>
      unwrapCommand(commands.setGstr2bToleranceSettings(input, "user")),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: gstr2bKeys.all });
    },
  });
}

export function useImsExportStatus() {
  return useQuery({
    queryKey: gstr2bKeys.exportStatus(),
    queryFn: () => Promise.resolve(commands.getImsExportStatus()),
  });
}

export function useGstr2bReconciliation(
  input: ReconciliationInput,
  enabled: boolean,
) {
  return useQuery({
    queryKey: gstr2bKeys.reconciliation(
      input.gstin,
      input.tax_period,
      input.date_tolerance_days ?? null,
      input.amount_tolerance_paise ?? null,
    ),
    queryFn: () => unwrapCommand(commands.getGstr2bReconciliation(input)),
    enabled,
  });
}

export function useReceivedInvoices(input: ListReceivedInvoicesInput, enabled: boolean) {
  return useQuery({
    queryKey: gstr2bKeys.invoices(input),
    queryFn: () => unwrapCommand(commands.listReceivedInvoices(input)),
    enabled,
  });
}

export function useItcSummary(input: PeriodInput, enabled: boolean) {
  return useQuery({
    queryKey: gstr2bKeys.itc(input.gstin, input.tax_period),
    queryFn: () => unwrapCommand(commands.getItcSummary(input)),
    enabled,
  });
}

export function useSupplierFollowups(input: PeriodInput, enabled: boolean) {
  return useQuery({
    queryKey: gstr2bKeys.followups(input.gstin, input.tax_period),
    queryFn: () => unwrapCommand(commands.listSupplierFollowups(input)),
    enabled,
  });
}

export function usePreviewReceivedInvoiceImport() {
  return useMutation({
    mutationFn: (input: PreviewReceivedInvoiceInput) =>
      unwrapCommand(commands.previewReceivedInvoiceImport(input)),
  });
}

export function useSaveReceivedInvoiceMapping() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: SaveReceivedInvoiceMappingInput) =>
      unwrapCommand(commands.saveReceivedInvoiceMapping(input, "user")),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: gstr2bKeys.all });
    },
  });
}

export function useCommitReceivedInvoiceImport() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CommitReceivedInvoiceInput) =>
      unwrapCommand(commands.commitReceivedInvoiceImport(input, "user")),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: gstr2bKeys.all });
    },
  });
}

export function useSetImsDecision() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: SetImsDecisionInput) =>
      unwrapCommand(commands.setImsDecision(input, "user")),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: gstr2bKeys.all });
    },
  });
}

export function useSupplierFollowupMessage() {
  return useMutation({
    mutationFn: (input: FollowupMessageInput) =>
      unwrapCommand(commands.buildSupplierFollowupMessage(input)),
  });
}
