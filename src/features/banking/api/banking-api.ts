// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { unwrapCommand } from "@/lib/ipc";
import {
  commands,
  type CommitStatementInput,
  type ConfirmMatchInput,
  type CreateBankAccountInput,
  type CreateBankDraftInput,
  type ListBankDraftsInput,
  type ListStatementLinesInput,
  type MatchProposalsInput,
  type PreviewStatementInput,
  type PdcRegisterInput,
  type PdcRemindersInput,
  type ReconciliationStatementInput,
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


export function useMatchProposals(input: MatchProposalsInput, enabled = true) {
  return useQuery({
    queryKey: [...bankingKeys.all, "proposals", input] as const,
    queryFn: () => unwrapCommand(commands.listBankMatchProposals(input)),
    enabled,
  });
}

export function useConfirmBankMatch() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: ConfirmMatchInput) =>
      unwrapCommand(commands.confirmBankMatch(input, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: bankingKeys.all });
    },
  });
}

export function useUnmatchBankLine() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (lineId: string) =>
      unwrapCommand(commands.unmatchBankLine(lineId, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: bankingKeys.all });
    },
  });
}

export function useCreateBankDraft() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (input: CreateBankDraftInput) =>
      unwrapCommand(commands.createBankDraft(input, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: bankingKeys.all });
    },
  });
}

export function useBankDrafts(input: ListBankDraftsInput, enabled = true) {
  return useQuery({
    queryKey: [...bankingKeys.all, "drafts", input] as const,
    queryFn: () => unwrapCommand(commands.listBankDrafts(input)),
    enabled,
  });
}

export function usePostBankDraft() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (draftId: string) =>
      unwrapCommand(commands.postBankDraft(draftId, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: bankingKeys.all });
    },
  });
}

export function useDiscardBankDraft() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (draftId: string) =>
      unwrapCommand(commands.discardBankDraft(draftId, "user")),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: bankingKeys.all });
    },
  });
}


export function useReconciliationStatement(
  input: ReconciliationStatementInput,
  enabled = true,
) {
  return useQuery({
    queryKey: [...bankingKeys.all, "statement", input] as const,
    queryFn: () => unwrapCommand(commands.getBankReconciliationStatement(input)),
    enabled,
  });
}


export function usePdcRegister(input: PdcRegisterInput, enabled = true) {
  return useQuery({
    queryKey: [...bankingKeys.all, "pdc", input] as const,
    queryFn: () => unwrapCommand(commands.listPdcRegister(input)),
    enabled,
  });
}

export function usePdcReminders(input: PdcRemindersInput, enabled = true) {
  return useQuery({
    queryKey: [...bankingKeys.all, "pdc-reminders", input] as const,
    queryFn: () => unwrapCommand(commands.getPdcReminders(input)),
    enabled,
  });
}
