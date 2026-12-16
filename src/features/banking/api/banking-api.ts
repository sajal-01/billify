// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import {
  commands,
  type CommitStatementInput,
  type CreateBankAccountInput,
  type ListStatementLinesInput,
  type PreviewStatementInput,
  type SaveStatementMappingInput,
  type SetBankChargeAccountInput,
} from "@/types/generated/bindings";

export const bankingKeys = {
  all: ["banking"] as const,
  accounts: (activeOnly: boolean) =>
    [...bankingKeys.all, "accounts", activeOnly] as const,
  chargeAccount: () => [...bankingKeys.all, "charge-account"] as const,
};

export function useBankAccounts(activeOnly = true) {
  return useQuery({
    queryKey: bankingKeys.accounts(activeOnly),
    queryFn: () => unwrapCommand(commands.listBankAccounts(activeOnly)),
  });
}

export function useCreateBankAccount() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateBankAccountInput) =>
      unwrapCommand(commands.createBankAccount(input, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: bankingKeys.all });
    },
  });
}

export function useSetBankAccountActive() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, isActive }: { id: string; isActive: boolean }) =>
      unwrapCommand(commands.setBankAccountActive(id, isActive, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: bankingKeys.all });
    },
  });
}

export function useBankChargeAccountSetting() {
  return useQuery({
    queryKey: bankingKeys.chargeAccount(),
    queryFn: () => unwrapCommand(commands.getBankChargeAccountSetting()),
  });
}

export function useSetBankChargeAccountSetting() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: SetBankChargeAccountInput) =>
      unwrapCommand(commands.setBankChargeAccountSetting(input, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: bankingKeys.all });
    },
  });
}


export function usePreviewBankStatementImport() {
  return useMutation({
    mutationFn: (input: PreviewStatementInput) =>
      unwrapCommand(commands.previewBankStatementImport(input)),
  });
}

export function useSaveBankStatementMapping() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: SaveStatementMappingInput) =>
      unwrapCommand(commands.saveBankStatementMapping(input, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: bankingKeys.all });
    },
  });
}

export function useCommitBankStatementImport() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CommitStatementInput) =>
      unwrapCommand(commands.commitBankStatementImport(input, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: bankingKeys.all });
    },
  });
}

export function useBankStatementLines(input: ListStatementLinesInput, enabled = true) {
  return useQuery({
    queryKey: [...bankingKeys.all, "lines", input] as const,
    queryFn: () => unwrapCommand(commands.listBankStatementLines(input)),
    enabled,
  });
}
