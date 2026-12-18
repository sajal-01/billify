// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import {
  commands,
  type MsmeAgeingInput,
  type ProfitabilityInput,
  type SalesSummaryInput,
  type SetMsmeSettingsInput,
  type TopSlowInput,
} from "@/types/generated/bindings";

export const profitabilityKeys = {
  all: ["profitability"] as const,
  report: (input: ProfitabilityInput) =>
    [...profitabilityKeys.all, "report", input] as const,
  topSlow: (input: TopSlowInput) =>
    [...profitabilityKeys.all, "top-slow", input] as const,
  cashCredit: (input: SalesSummaryInput) =>
    [...profitabilityKeys.all, "cash-credit", input] as const,
  paymentModes: (input: SalesSummaryInput) =>
    [...profitabilityKeys.all, "payment-modes", input] as const,
  msmeAgeing: (input: MsmeAgeingInput) =>
    [...profitabilityKeys.all, "msme-ageing", input] as const,
  msmeSettings: () => [...profitabilityKeys.all, "msme-settings"] as const,
};

export function useProfitabilityReport(input: ProfitabilityInput, enabled: boolean) {
  return useQuery({
    queryKey: profitabilityKeys.report(input),
    queryFn: () => unwrapCommand(commands.getProfitabilityReport(input)),
    enabled,
  });
}

export function useTopSlowSellers(input: TopSlowInput, enabled: boolean) {
  return useQuery({
    queryKey: profitabilityKeys.topSlow(input),
    queryFn: () => unwrapCommand(commands.getTopSlowSellers(input)),
    enabled,
  });
}

export function useCashCreditSummary(input: SalesSummaryInput, enabled: boolean) {
  return useQuery({
    queryKey: profitabilityKeys.cashCredit(input),
    queryFn: () => unwrapCommand(commands.getCashCreditSalesSummary(input)),
    enabled,
  });
}

export function usePaymentModeSummary(input: SalesSummaryInput, enabled: boolean) {
  return useQuery({
    queryKey: profitabilityKeys.paymentModes(input),
    queryFn: () => unwrapCommand(commands.getPaymentModeSummary(input)),
    enabled,
  });
}

export function useMsmeAgeing(input: MsmeAgeingInput, enabled: boolean) {
  return useQuery({
    queryKey: profitabilityKeys.msmeAgeing(input),
    queryFn: () => unwrapCommand(commands.getMsmePayablesAgeing(input)),
    enabled,
  });
}

export function useMsmeSettings() {
  return useQuery({
    queryKey: profitabilityKeys.msmeSettings(),
    queryFn: () => unwrapCommand(commands.getMsmeSettings()),
  });
}

export function useSetMsmeSettings() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: SetMsmeSettingsInput) =>
      unwrapCommand(commands.setMsmeSettings(input, "user")),
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: profitabilityKeys.all });
    },
  });
}

export function useExportProfitability() {
  return useMutation({
    mutationFn: ({ input, excel }: { input: ProfitabilityInput; excel: boolean }) =>
      unwrapCommand(commands.exportProfitabilityReport(input, excel, "user")),
  });
}

export function useExportTopSlow() {
  return useMutation({
    mutationFn: ({ input, excel }: { input: TopSlowInput; excel: boolean }) =>
      unwrapCommand(commands.exportTopSlowSellers(input, excel, "user")),
  });
}

export function useExportCashCredit() {
  return useMutation({
    mutationFn: ({ input, excel }: { input: SalesSummaryInput; excel: boolean }) =>
      unwrapCommand(commands.exportCashCreditSummary(input, excel, "user")),
  });
}

export function useExportPaymentModes() {
  return useMutation({
    mutationFn: ({ input, excel }: { input: SalesSummaryInput; excel: boolean }) =>
      unwrapCommand(commands.exportPaymentModeSummary(input, excel, "user")),
  });
}

export function useExportMsmeAgeing() {
  return useMutation({
    mutationFn: ({ input, excel }: { input: MsmeAgeingInput; excel: boolean }) =>
      unwrapCommand(commands.exportMsmePayablesReport(input, excel, "user")),
  });
}
