// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import type { QueryScope } from "@/lib/ipc/query-keys";
import {
  commands,
  type AccountLedgerInput,
  type AccountingPeriodInput,
  type BalanceSheetInput,
  type CreateAccountInput,
  type DayBookInput,
} from "@/types/generated/bindings";
import { reportsKeys } from "@/features/reports/api/query-keys";

export function useAccountsList(scope: QueryScope | null, activeOnly = false) {
  return useQuery({
    queryKey: scope
      ? reportsKeys.list(scope, { kind: "accounts", activeOnly })
      : ["reports", "accounts", "disabled"],
    enabled: scope !== null,
    queryFn: () => unwrapCommand(commands.listAccounts(activeOnly)),
  });
}

export function useCreateAccount(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateAccountInput) =>
      unwrapCommand(commands.createAccount(input)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: reportsKeys.scope(scope) });
      }
    },
  });
}

export function useSetAccountActive(scope: QueryScope | null) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, isActive }: { id: string; isActive: boolean }) =>
      unwrapCommand(commands.setAccountActive(id, isActive)),
    onSuccess: () => {
      if (scope) {
        void qc.invalidateQueries({ queryKey: reportsKeys.scope(scope) });
      }
    },
  });
}

export function useTrialBalance(
  scope: QueryScope | null,
  input: AccountingPeriodInput,
) {
  return useQuery({
    queryKey: scope
      ? reportsKeys.list(scope, {
          kind: "trial-balance",
          fy: input.financial_year_id ?? null,
          from: input.date_from ?? null,
          to: input.date_to ?? null,
        })
      : ["reports", "trial-balance", "disabled"],
    enabled: scope !== null,
    queryFn: () => unwrapCommand(commands.getTrialBalance(input)),
  });
}

export function useAccountLedger(
  scope: QueryScope | null,
  input: AccountLedgerInput,
) {
  return useQuery({
    queryKey: scope
      ? reportsKeys.list(scope, {
          kind: "account-ledger",
          accountId: input.account_id,
          fy: input.financial_year_id ?? null,
          from: input.date_from ?? null,
          to: input.date_to ?? null,
          limit: input.limit ?? 200,
          offset: input.offset ?? 0,
        })
      : ["reports", "account-ledger", "disabled"],
    enabled: scope !== null && Boolean(input.account_id),
    queryFn: () => unwrapCommand(commands.getAccountLedger(input)),
  });
}

export function useDayBook(scope: QueryScope | null, input: DayBookInput) {
  return useQuery({
    queryKey: scope
      ? reportsKeys.list(scope, {
          kind: "day-book",
          fy: input.financial_year_id ?? null,
          from: input.date_from ?? null,
          to: input.date_to ?? null,
          src: input.source_doc_type ?? null,
          limit: input.limit ?? 50,
          offset: input.offset ?? 0,
        })
      : ["reports", "day-book", "disabled"],
    enabled: scope !== null,
    queryFn: () => unwrapCommand(commands.getDayBook(input)),
  });
}

export function useProfitAndLoss(
  scope: QueryScope | null,
  input: AccountingPeriodInput,
) {
  return useQuery({
    queryKey: scope
      ? reportsKeys.list(scope, {
          kind: "pnl",
          fy: input.financial_year_id ?? null,
          from: input.date_from ?? null,
          to: input.date_to ?? null,
        })
      : ["reports", "pnl", "disabled"],
    enabled: scope !== null,
    queryFn: () => unwrapCommand(commands.getProfitAndLoss(input)),
  });
}

export function useBalanceSheet(
  scope: QueryScope | null,
  input: BalanceSheetInput,
) {
  return useQuery({
    queryKey: scope
      ? reportsKeys.list(scope, {
          kind: "balance-sheet",
          fy: input.financial_year_id ?? null,
          asOf: input.as_of_date ?? null,
        })
      : ["reports", "balance-sheet", "disabled"],
    enabled: scope !== null,
    queryFn: () => unwrapCommand(commands.getBalanceSheet(input)),
  });
}

export function useAccountingReconciliation(scope: QueryScope | null) {
  return useQuery({
    queryKey: scope
      ? reportsKeys.list(scope, { kind: "reconciliation" })
      : ["reports", "reconciliation", "disabled"],
    enabled: scope !== null,
    queryFn: () => unwrapCommand(commands.getAccountingReconciliation()),
  });
}
